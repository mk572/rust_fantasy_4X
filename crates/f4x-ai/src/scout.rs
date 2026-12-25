//! Scouting (`docs/ai-design.md` 3).

use f4x_def::rules::ai_strategy::ScoutingLevers;

use crate::lever::Levered;
use f4x_core::fast::FastSet;
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::{Plane, Position};
use f4x_core::player::view::PlayerView;
use f4x_core::world::serial::Serial;
use f4x_core::world::{Command, Event, Rejection};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::Stat;

use crate::view::{distance, is_fighter, is_ship};
use crate::{Ai, SendError};
use f4x_master::Seat;

pub(crate) fn wanted(levers: &ScoutingLevers, cities: usize, building: bool) -> usize {
    let base = match cities {
        0 => 0,
        n if n <= levers.few_cities => {
            levers.few_scouts + usize::from(building) * levers.builder_scouts
        }
        _ => levers.many_scouts,
    };
    base + levers.scouts as usize
}

pub(crate) fn wanted_now(view: &PlayerView, cities: usize, building: bool) -> usize {
    let shares: Vec<f32> = Plane::all().map(|p| 1.0 - view.explored_share(p)).collect();
    let unseen = shares.iter().sum::<f32>() / shares.len().max(1) as f32;
    (wanted(&view.levers().scouting, cities, building) as f32 * unseen.clamp(0.0, 1.0)).ceil()
        as usize
}

fn across(at: Position) -> Position {
    let plane = match at.plane {
        Plane::Arcanus => Plane::Myrror,
        Plane::Myrror => Plane::Arcanus,
    };
    Position { plane, ..at }
}

pub(crate) fn worth_crossing(view: &PlayerView, tower: Position) -> bool {
    let sight = HalfInt::from_raw(view.levers().scouting.across_sight_halves);
    view.unexplored_near(across(tower), sight) > 0
}

fn blind_across(view: &PlayerView, tower: Position, round: u32) -> bool {
    let far = across(tower).plane;
    crate::phase::phase(view, round) != crate::phase::Phase::Build
        && !view
            .my_units()
            .into_iter()
            .any(|u| view.own_position(u).is_some_and(|p| p.plane == far))
        && view.explored_share(far) < view.levers().scouting.blind_share
}

pub fn scout(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    planar_scout(ai, game, events);
    ai.write(game).tidy_musters();
    let (scouts, wanted) = {
        let view = game.view();
        let building = crate::phase::phase(&view, game.round()) == crate::phase::Phase::Build;
        (
            search_scouts(ai, &view),
            wanted_now(&view, view.my_cities().len(), building),
        )
    };
    if scouts.len() < wanted {
        let recruit = recruit(&game.view(), None).filter(|&u| {
            game.view()
                .own_position(u)
                .is_some_and(|at| next_target(ai, &game.view(), u, at).is_some())
        });
        if let Some(unit) = recruit {
            let serial = game.view().serial_of(unit);
            crate::go_on(
                ai.write(game)
                    .claim(serial, crate::roles::Role::Scout, None),
            );
        }
    }
    let scouts = search_scouts(ai, &game.view());
    let ship_out = {
        let view = game.view();
        scouts.iter().any(|&u| is_ship(&view, u))
    };
    let scouts: Vec<hecs::Entity> = if ship_out {
        scouts
    } else {
        ai.write(game).release_role(crate::roles::Role::SeaParty);
        let view = game.view();
        let tasks = view.tasks();
        scouts
            .into_iter()
            .filter(|&u| tasks.roles.is_scouting(view.serial_of(u)))
            .collect()
    };
    let mut found_any = scouts.is_empty();
    for unit in scouts {
        found_any |= send_on(ai, game, unit, events);
    }
    if ai.sea_scouting && !ship_out {
        ai.sea_scouting = false;
    }
    ai.nothing_on_foot = {
        let view = game.view();
        let tasks = view.tasks();
        let left = search_scouts(ai, &view);
        !left.is_empty()
            && left.iter().all(|&u| {
                tasks
                    .roles
                    .target_of(view.serial_of(u), crate::roles::Role::Scout)
                    .is_none_or(|t| view.explored(t) && !view.can_reach(&[u], t))
            })
    };
    if !found_any {
        let over: Vec<Serial> = {
            let view = game.view();
            search_scouts(ai, &view)
                .into_iter()
                .map(|u| view.serial_of(u))
                .collect()
        };
        if ai.sea_scouting {
            ai.sea_done = ship_out;
            ai.sea_scouting = false;
        }
        ai.write(game)
            .release_many(&over, crate::roles::Role::Scout);
        ai.write(game).release_role(crate::roles::Role::SeaParty);
    }
}

pub(crate) fn search_scouts(ai: &Ai, view: &PlayerView) -> Vec<hecs::Entity> {
    let tasks = view.tasks();
    let mut list: Vec<hecs::Entity> = tasks
        .roles
        .scouting()
        .into_iter()
        .filter_map(|s| view.my_unit(s))
        .filter(|&u| ai.sea_scouting || !is_ship(view, u))
        .collect();
    view.sort_by_serial(&mut list);
    list
}

fn next_target(ai: &Ai, view: &PlayerView, unit: hecs::Entity, pos: Position) -> Option<Position> {
    let serial = view.serial_of(unit);
    let claimed: Vec<Position> = ai
        .tasks(view)
        .roles
        .targeted(crate::roles::Role::Scout)
        .into_iter()
        .filter(|(s, _)| *s != serial)
        .map(|(_, p)| p)
        .chain(ai.bad_scout_targets.iter().copied())
        .chain(ai.planar_tower.map(f4x_core::unit::travel::mirror))
        .collect();
    best_target_with(view, unit, pos, &claimed, &ai.war_plan.recon)
        .or_else(|| far_target(view, unit, pos, &claimed))
}

fn far_target(
    view: &PlayerView,
    unit: hecs::Entity,
    from: Position,
    claimed: &[Position],
) -> Option<Position> {
    if is_ship(view, unit) {
        return None;
    }
    let (width, height) = view.map_size()?;
    let levers = view.levers().scouting;
    let keep_apart = levers.keep_apart;
    let look = view.unit_sight(unit);
    let reachable = view.reachable(&[unit]);
    let taken = |p: Position| {
        claimed
            .iter()
            .any(|&c| distance(view, c, p).is_some_and(|d| d < keep_apart))
    };
    let walker = view.is_walker(unit);
    let towers: Vec<(Position, Position, FastSet<Position>)> = if view.planar_seal_active() {
        Vec::new()
    } else {
        view.towers()
            .into_iter()
            .filter(|&(p, intact)| !intact && p.plane == from.plane && reachable.contains(&p))
            .map(|(p, _)| (p, f4x_core::unit::travel::mirror(p)))
            .filter(|&(_, exit)| !(walker && view.terrain_class(exit) == Some(TerrainClass::Ocean)))
            .map(|(entry, exit)| (entry, exit, view.reachable_from(&[unit], exit)))
            .collect()
    };
    let way = |p: Position| -> Option<u32> {
        if p.plane == from.plane {
            return distance(view, from, p);
        }
        towers
            .iter()
            .filter(|(_, _, on)| on.contains(&p))
            .filter_map(|&(entry, exit, _)| {
                Some(distance(view, from, entry)? + distance(view, exit, p)?)
            })
            .min()
    };
    let mut best: Option<(f32, Position)> = None;
    let mut consider = |p: Position| {
        if p == from || taken(p) || reachable.contains(&p) {
            return;
        }
        let fresh = view.unexplored_near(p, look);
        if fresh == 0 {
            return;
        }
        let Some(walk) = way(p) else {
            return;
        };
        let value = fresh as f32 - walk as f32 * levers.walk_cost * levers.walk_weight;
        let better = match best {
            None => true,
            Some((v, b)) => {
                value > v || (value == v && (p.plane as u8, p.y, p.x) < (b.plane as u8, b.y, b.x))
            }
        };
        if better {
            best = Some((value, p));
        }
    };
    for (_, exit, _) in &towers {
        consider(*exit);
    }
    for plane in Plane::all() {
        for y in 0..height {
            for x in 0..width {
                let p = Position { plane, x, y };
                if view.explored(p)
                    && view
                        .terrain_class(p)
                        .is_some_and(|t| t != TerrainClass::Ocean)
                {
                    consider(p);
                }
            }
        }
    }
    best.map(|(_, p)| p)
}

/// Whether the unit cannot get to `to` for want of a ship, not because the square itself is held or shut.
fn a_ship_helps(view: &PlayerView, unit: hecs::Entity, to: Position) -> bool {
    use f4x_core::unit::pathing::failure::NoPath;
    matches!(
        view.why_no_path(&[unit], to),
        NoPath::CutOff { .. } | NoPath::OtherPlane
    )
}

fn send_on(ai: &mut Ai, game: &mut Seat, unit: hecs::Entity, events: &mut Vec<Event>) -> bool {
    let (serial, pos, idle) = {
        let view = game.view();
        let Some(pos) = view.own_position(unit) else {
            return false;
        };
        (view.serial_of(unit), pos, !view.unit_has_order(unit))
    };
    let riding = {
        let tasks = ai.tasks(game);
        tasks.roles.is(serial, crate::roles::Role::SeaParty)
            || tasks.roles.is(serial, crate::roles::Role::PlanarScout)
    };
    if riding {
        return true;
    }
    let stood = ai.write(game).track(serial, pos, !idle);
    let stuck = stood >= game.levers().scouting.stuck_turns;
    if stuck {
        let bound_for = ai
            .tasks(game)
            .roles
            .target_of(serial, crate::roles::Role::Scout);
        if let Some(t) = bound_for {
            ai.bad_scout_targets.push(t);
            ai.write(game)
                .set_target(serial, crate::roles::Role::Scout, None);
        }
        ai.write(game).clear_track(serial);
        ai.order(game, Command::ClearOrders { units: vec![unit] }, events);
    } else if !idle {
        return true;
    }
    let waits = {
        let tasks = ai.tasks(game);
        tasks.roles.crossing_of(serial) == Some(crate::roles::Crossing::Sea)
            && tasks
                .roles
                .target_of(serial, crate::roles::Role::Scout)
                .is_some()
    };
    if waits {
        let shut = {
            let view = game.view();
            let to = ai
                .tasks(&view)
                .roles
                .target_of(serial, crate::roles::Role::Scout);
            to.filter(|&t| !a_ship_helps(&view, unit, t))
        };
        let Some(to) = shut else {
            return true;
        };
        let sea = game.view().terrain_class(to) == Some(TerrainClass::Ocean);
        if !sea {
            ai.bad_scout_targets.push(to);
        }
        ai.write(game).set_crossing(serial, None);
    }
    let is_sea_scout = is_ship(&game.view(), unit);
    if is_sea_scout && put_ashore(ai, game, pos, events) {
        return true;
    }
    match next_target(ai, &game.view(), unit, pos) {
        Some(to) => {
            ai.write(game)
                .set_target(serial, crate::roles::Role::Scout, Some(to));
            let mut units = vec![unit];
            if is_sea_scout && ai.sea_scouting {
                units.extend(board(ai, game, unit, pos));
            }
            let on_foot = to.plane != pos.plane || {
                let view = game.view();
                if view.explored(to) {
                    view.can_reach(&[unit], to)
                } else if view.can_plan_to(&[unit], to) {
                    true
                } else {
                    ai.bad_scout_targets.push(to);
                    ai.write(game)
                        .set_target(serial, crate::roles::Role::Scout, None);
                    return true;
                }
            };
            if !on_foot {
                if to.plane == pos.plane && !a_ship_helps(&game.view(), unit, to) {
                    ai.bad_scout_targets.push(to);
                    ai.write(game)
                        .set_target(serial, crate::roles::Role::Scout, None);
                }
                return true;
            }
            let room = game.view().room_at(to, units.len());
            let sent = if room {
                Some(ai.walk(game, units, events))
            } else {
                None
            };
            let no_way = matches!(sent, Some(Err(SendError::Rejected(Rejection::NoPath(_)))));
            if !room || no_way {
                ai.bad_scout_targets.push(to);
                ai.write(game)
                    .set_target(serial, crate::roles::Role::Scout, None);
            } else if matches!(
                sent,
                Some(Err(
                    SendError::Stopped(_) | SendError::Rejected(Rejection::Move(_))
                ))
            ) {
                ai.bad_scout_targets.push(to);
            }
            true
        }
        None => {
            ai.write(game).release(serial, crate::roles::Role::Scout);
            false
        }
    }
}

pub(crate) fn recall_spare_ships(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    if ai.sea_scouting || ai.tasks(game).roles.waiting_for_ship().is_empty() {
        return;
    }
    let (ships, serials): (Vec<hecs::Entity>, Vec<Serial>) = {
        let view = game.view();
        let tasks = view.tasks();
        tasks
            .roles
            .members(crate::roles::Role::Scout)
            .into_iter()
            .filter_map(|s| Some((view.my_unit(s)?, s)))
            .filter(|&(u, _)| is_ship(&view, u) && view.passengers_of(u).is_empty())
            .unzip()
    };
    if ships.is_empty() {
        return;
    }
    ai.write(game)
        .release_many(&serials, crate::roles::Role::Scout);
    ai.order(game, Command::ClearOrders { units: ships }, events);
}

pub(crate) fn spare_ships(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    if !ai.sea_scouting {
        let out: Vec<hecs::Entity> = {
            let view = game.view();
            let tasks = view.tasks();
            let mut out: Vec<hecs::Entity> = tasks
                .roles
                .members(crate::roles::Role::Scout)
                .into_iter()
                .filter_map(|s| view.my_unit(s))
                .filter(|&u| is_ship(&view, u))
                .collect();
            view.sort_by_serial(&mut out);
            out
        };
        for ship in out {
            send_on(ai, game, ship, events);
        }
    }
    if ai.naval.is_some() || !ai.tasks(game).roles.waiting_for_ship().is_empty() {
        return;
    }
    let free: Vec<(hecs::Entity, Position)> = {
        let view = game.view();
        let tasks = view.tasks();
        let mut free: Vec<hecs::Entity> = view
            .my_units()
            .into_iter()
            .filter(|&u| {
                is_ship(&view, u)
                    && !tasks.roles.has_role(view.serial_of(u))
                    && !view.unit_has_order(u)
                    && view.passengers_of(u).is_empty()
            })
            .collect();
        view.sort_by_serial(&mut free);
        free.into_iter()
            .filter_map(|u| Some((u, view.own_position(u)?)))
            .collect()
    };
    for (ship, pos) in free {
        if next_target(ai, &game.view(), ship, pos).is_none() {
            continue;
        }
        let serial = game.view().serial_of(ship);
        if ai
            .write(game)
            .claim(serial, crate::roles::Role::Scout, None)
            .is_ok()
        {
            send_on(ai, game, ship, events);
        }
    }
}

fn board(ai: &mut Ai, game: &mut Seat, ship: hecs::Entity, at: Position) -> Vec<hecs::Entity> {
    let (party, taken, carried, ship_serial, in_city) = {
        let view = game.view();
        let tasks = view.tasks();
        let mut party: Vec<hecs::Entity> = tasks
            .roles
            .members(crate::roles::Role::SeaParty)
            .into_iter()
            .filter_map(|s| view.my_unit(s))
            .filter(|&u| view.own_position(u) == Some(at))
            .collect();
        let carried: Vec<Serial> = party.iter().map(|&u| view.serial_of(u)).collect();
        let in_city = view.city_at(at).is_some();
        let mut taken = Vec::new();
        if in_city {
            let room = (view.unit_stat(ship, Stat::Transport).max(0) as usize)
                .min(view.levers().scouting.sea_party);
            let mut spare: Vec<hecs::Entity> = view
                .garrison(at)
                .into_iter()
                .filter(|&u| is_fighter(&view, u) && tasks.roles.is_free(view.serial_of(u)))
                .collect();
            view.sort_by_serial(&mut spare);
            let free = spare.len();
            let more: Vec<hecs::Entity> = spare
                .into_iter()
                .take(room.saturating_sub(party.len()).min(free))
                .collect();
            taken = more.iter().map(|&u| view.serial_of(u)).collect();
            party.extend(more);
        }
        (party, taken, carried, view.serial_of(ship), in_city)
    };
    let mut aboard = carried;
    if in_city {
        aboard.extend(
            ai.write(game)
                .claim_all(taken, crate::roles::Role::SeaParty),
        );
    }
    for serial in aboard {
        ai.write(game).tie(serial, ship_serial);
    }
    party
}

fn land_unclaimed(view: &PlayerView, start: Position) -> bool {
    use f4x_core::fast::FastSet;
    use std::collections::VecDeque;
    let mine: FastSet<Position> = view
        .my_cities()
        .into_iter()
        .map(|(_, p)| p)
        .chain(
            view.my_units()
                .into_iter()
                .filter_map(|u| view.own_position(u)),
        )
        .collect();
    let mut seen: FastSet<Position> = FastSet::from_iter([start]);
    let mut queue: VecDeque<Position> = VecDeque::from([start]);
    let mut open_edge = false;
    while let Some(here) = queue.pop_front() {
        if mine.contains(&here) {
            return false;
        }
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                let Some(next) = view.shift(here, dx, dy) else {
                    continue;
                };
                if !view.explored(next) {
                    open_edge = true;
                } else if view.terrain_class(next) != Some(TerrainClass::Ocean) && seen.insert(next)
                {
                    queue.push_back(next);
                }
            }
        }
    }
    open_edge
}

fn put_ashore(ai: &mut Ai, game: &mut Seat, ship_at: Position, events: &mut Vec<Event>) -> bool {
    let (rider, shore) = {
        let view = game.view();
        let tasks = view.tasks();
        let Some(rider) = tasks
            .roles
            .members(crate::roles::Role::SeaParty)
            .into_iter()
            .filter_map(|s| view.my_unit(s))
            .find(|&u| view.own_position(u) == Some(ship_at))
        else {
            return false;
        };
        let shore = (-1i32..=1)
            .flat_map(|dy| (-1i32..=1).map(move |dx| (dx, dy)))
            .filter_map(|(dx, dy)| view.shift(ship_at, dx, dy))
            .filter(|&p| {
                view.terrain_class(p)
                    .is_some_and(|t| t != TerrainClass::Ocean)
                    && view.hostile_at(p).is_none()
                    && !view.has_lair(p)
                    && view.city_at(p).is_none()
                    && land_unclaimed(&view, p)
            })
            .find(|&p| view.can_reach(&[rider], p));
        (rider, shore)
    };
    let Some(shore) = shore else {
        return false;
    };
    let serial = game.view().serial_of(rider);
    if !ai
        .send(
            game,
            Command::GoTo {
                units: vec![rider],
                to: shore,
            },
            events,
        )
        .is_ok()
    {
        return false;
    }
    if game.view().own_position(rider) == Some(ship_at) {
        return true;
    }
    ai.write(game).release(serial, crate::roles::Role::SeaParty);
    crate::go_on(
        ai.write(game)
            .claim(serial, crate::roles::Role::Scout, None),
    );
    true
}

fn planar_scout(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    ai.write(game).tidy_musters();
    let tower = {
        let view = game.view();
        view.towers()
            .into_iter()
            .filter(|&(p, intact)| {
                !intact
                    && !ai.bad_scout_targets.contains(&p)
                    && view.hostile_at(p).is_none()
                    && (worth_crossing(&view, p) || blind_across(&view, p, game.round()))
            })
            .map(|(p, _)| p)
            .min_by_key(|&p| (p.plane as u8, p.y, p.x))
    };
    let (gone, unit) = {
        let view = game.view();
        let serial = view.tasks().roles.planar();
        let unit = serial.and_then(|s| view.my_unit(s));
        (serial, unit)
    };
    let Some(tower) = tower else {
        ai.planar_tower = None;
        if let Some(serial) = gone {
            ai.write(game)
                .release(serial, crate::roles::Role::PlanarScout);
            if let Some(unit) = unit {
                ai.order(game, Command::ClearOrders { units: vec![unit] }, events);
            }
        }
        return;
    };
    let unit = match unit {
        Some(u) => u,
        None => {
            let Some(u) = recruit(&game.view(), Some(tower)) else {
                return;
            };
            let serial = game.view().serial_of(u);
            crate::go_on(ai.write(game).claim(
                serial,
                crate::roles::Role::PlanarScout,
                Some(tower),
            ));
            ai.planar_tower = Some(tower);
            u
        }
    };
    let (at, idle, shifts) = {
        let view = game.view();
        (
            view.own_position(unit),
            !view.unit_has_order(unit),
            view.can_shift_plane(&[unit]),
        )
    };
    if at == Some(tower) {
        if shifts
            && ai
                .send(game, Command::ShiftPlane { units: vec![unit] }, events)
                .is_ok()
        {
            let serial = game.view().serial_of(unit);
            ai.write(game)
                .release(serial, crate::roles::Role::PlanarScout);
            crate::go_on(
                ai.write(game)
                    .claim(serial, crate::roles::Role::Scout, None),
            );
            ai.bad_scout_targets.clear();
        }
    } else if idle {
        if !game.view().can_reach(&[unit], tower) {
            let serial = game.view().serial_of(unit);
            ai.write(game)
                .release(serial, crate::roles::Role::PlanarScout);
            return;
        }
        let serial = game.view().serial_of(unit);
        ai.write(game)
            .set_target(serial, crate::roles::Role::PlanarScout, Some(tower));
        crate::go_on(ai.walk(game, vec![unit], events));
    }
}

fn recruit(view: &PlayerView, reach: Option<Position>) -> Option<hecs::Entity> {
    let tasks = view.tasks();
    let mut best: Option<(i32, std::cmp::Reverse<Serial>, hecs::Entity)> = None;
    let mut reached = crate::view::ReachCache::default();
    for u in view.my_units() {
        let spirit = crate::meld::is_melder(view, u);
        if !(is_fighter(view, u) || spirit) || !tasks.roles.is_free(view.serial_of(u)) {
            continue;
        }
        if view.own_position(u).is_none() {
            continue;
        }
        if reach.is_some_and(|to| !reached.can_reach(view, &[u], to)) {
            continue;
        }
        let key = (
            view.unit_stat(u, Stat::Moves)
                + i32::from(view.unit_has_flag(u, f4x_core::rules::unit_flag::UnitFlag::Flies))
                    * view.levers().scouting.flier_moves,
            std::cmp::Reverse(view.serial_of(u)),
            u,
        );
        if best.as_ref().is_none_or(|b| (key.0, &key.1) > (b.0, &b.1)) {
            best = Some(key);
        }
    }
    best.map(|b| b.2)
}

pub(crate) fn best_target(
    view: &PlayerView,
    unit: hecs::Entity,
    from: Position,
    claimed: &[Position],
) -> Option<Position> {
    best_target_with(view, unit, from, claimed, &[])
}

pub(crate) fn best_target_with(
    view: &PlayerView,
    unit: hecs::Entity,
    from: Position,
    claimed: &[Position],
    recon: &[Position],
) -> Option<Position> {
    let reachable = view.reachable(&[unit]);
    let look = view.unit_sight(unit);
    let mut best: Option<(f32, Position)> = None;
    let reach = look.ceil() * 3;
    let unexplored = view.map_size().into_iter().flat_map(|(width, height)| {
        (-reach..=reach).flat_map(move |dy| {
            (-reach..=reach).filter_map(move |dx| {
                let y = from.y.checked_add_signed(dy).filter(|&y| y < height)?;
                let x = (from.x + width).wrapping_add_signed(dx) % width;
                Some(Position {
                    plane: from.plane,
                    x,
                    y,
                })
            })
        })
    });
    let unexplored = unexplored.filter(|&p| !view.explored(p));
    for p in reachable.iter().copied().chain(unexplored) {
        if p == from
            || claimed.iter().any(|&c| {
                distance(view, c, p).is_some_and(|d| d < view.levers().scouting.keep_apart)
            })
        {
            continue;
        }
        let fresh = view.unexplored_near(p, look);
        if fresh == 0 {
            continue;
        }
        let walk = distance(view, from, p).unwrap_or(99) as f32;
        let levers = view.levers().scouting;
        let mut value = fresh as f32 - walk * levers.walk_cost * levers.walk_weight;
        if recon
            .iter()
            .any(|&r| distance(view, r, p).is_some_and(|d| d <= view.levers().target.recon_near))
        {
            value += view.levers().target.recon_bonus;
        }
        // Ties break by position, so the choice does not depend on set order.
        let better = match best {
            None => true,
            Some((v, b)) => value > v || (value == v && (p.y, p.x) < (b.y, b.x)),
        };
        if better {
            best = Some((value, p));
        }
    }
    best.map(|(_, p)| p)
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::levers;
    use crate::testworld::{at, game, spawn, spawn_tower, COAST_CITY, P0};
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn city() -> Position {
        at(COAST_CITY.0, COAST_CITY.1)
    }

    #[test]
    fn the_number_of_scouts_grows_with_the_cities() {
        let k = levers().scouting;
        let (few, many) = (
            k.few_scouts + k.scouts as usize,
            k.many_scouts + k.scouts as usize,
        );
        assert_eq!(wanted(&k, 0, true), 0);
        assert_eq!(wanted(&k, 1, false), few);
        assert_eq!(wanted(&k, k.few_cities, false), few);
        assert_eq!(wanted(&k, k.few_cities + 1, false), many);
        assert_eq!(wanted(&k, 4 * k.few_cities, false), many);
    }

    fn idle_ship() -> (Game, Ai, hecs::Entity, Serial) {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let ship = spawn(&mut w, P0, city(), 36 /* galley */, 1)[0];
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let serial = PlayerView::new(&w, P0).serial_of(ship);
        (w, ai, ship, serial)
    }

    fn waiting_walker(w: &mut Game, ai: &mut Ai) {
        let walker = spawn(w, P0, at(5, 5), 111 /* high_men_settlers */, 1)[0];
        let serial = PlayerView::new(w, P0).serial_of(walker);
        let _ = ai.write(&mut Seat::new(w, P0)).claim(
            serial,
            crate::roles::Role::Settle,
            Some(at(30, 9)),
        );
        ai.write(&mut Seat::new(w, P0))
            .set_crossing(serial, Some(crate::roles::Crossing::Sea));
        assert!(!ai.tasks(w).roles.waiting_for_ship().is_empty());
    }

    #[test]
    fn a_ship_with_nothing_to_carry_scouts_and_takes_nobody_along() {
        let (mut w, mut ai, ship, serial) = idle_ship();
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 3);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        spare_ships(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(ai.tasks(&w).roles.is(serial, crate::roles::Role::Scout));
        assert_ne!(w.units().unit_position(ship), Some(city()));
        assert!(w.economy().passengers_of(ship).is_empty());
        assert!(ai
            .tasks(&w)
            .roles
            .members(crate::roles::Role::SeaParty)
            .is_empty());
        assert!(!ai.sea_scouting);
    }

    #[test]
    fn a_spare_ship_takes_no_scouts_place_in_the_search_by_land() {
        let (mut w, mut ai, _, serial) = idle_ship();
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 3);
        spare_ships(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(search_scouts(&ai, &PlayerView::new(&w, P0)).is_empty());
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let by_land = search_scouts(&ai, &PlayerView::new(&w, P0));
        assert!(!by_land.is_empty(), "a scout is recruited on land");
        assert!(ai.tasks(&w).roles.is(serial, crate::roles::Role::Scout));
    }

    #[test]
    fn a_ship_stays_free_while_a_unit_waits_for_one() {
        let (mut w, mut ai, _, serial) = idle_ship();
        waiting_walker(&mut w, &mut ai);
        spare_ships(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(!ai.tasks(&w).roles.is(serial, crate::roles::Role::Scout));
    }

    #[test]
    fn a_spare_ship_stops_scouting_when_a_unit_waits_for_a_ship() {
        let (mut w, mut ai, ship, serial) = idle_ship();
        spare_ships(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        recall_spare_ships(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(ai.tasks(&w).roles.is(serial, crate::roles::Role::Scout));
        waiting_walker(&mut w, &mut ai);
        recall_spare_ships(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(!ai.tasks(&w).roles.is(serial, crate::roles::Role::Scout));
        assert!(!PlayerView::new(&w, P0).unit_has_order(ship));
    }

    #[test]
    fn a_ship_with_nothing_new_in_reach_is_left_free() {
        let (mut w, mut ai, ship, serial) = idle_ship();
        w.reveal_map(P0);
        spare_ships(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(!ai.tasks(&w).roles.is(serial, crate::roles::Role::Scout));
        assert_eq!(w.units().unit_position(ship), Some(city()));
    }

    #[test]
    fn a_wizard_that_builds_up_wants_a_second_scout() {
        let k = levers().scouting;
        for cities in [1, k.few_cities] {
            assert_eq!(
                wanted(&k, cities, true),
                wanted(&k, cities, false) + k.builder_scouts
            );
        }
    }

    #[test]
    fn of_the_two_starting_units_one_scouts_from_the_first_turn() -> TestResult {
        use crate::roles::Role;
        let mut w = crate::testworld::fresh_game()?;
        let mut ai = Ai::new(crate::testworld::P0);
        ai.play_turn(&mut Seat::new(&mut w, crate::testworld::P0));
        let view = PlayerView::new(&w, crate::testworld::P0);
        let roles: Vec<Option<Role>> = view
            .my_units()
            .iter()
            .map(|&u| ai.tasks(&w).roles.role_of(view.serial_of(u)))
            .collect();
        assert_eq!(roles.len(), 2, "a wizard starts with two units: {roles:?}");
        assert!(roles.contains(&Some(Role::Garrison)), "{roles:?}");
        assert!(roles.contains(&Some(Role::Scout)), "{roles:?}");
        Ok(())
    }

    #[test]
    fn unexplored_ground_is_counted_within_the_look_and_vanishes_when_seen() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let far = at(4, 4);
        let view = PlayerView::new(&w, P0);
        assert_eq!(
            view.unexplored_near(far, HalfInt::from_raw(5)),
            25,
            "all 25 squares of a look of 2.5 squares unseen"
        );
        assert_eq!(view.unexplored_near(city(), HalfInt::from_raw(1)), 0);
        w.reveal_map(P0);
        let view = PlayerView::new(&w, P0);
        assert_eq!(view.unexplored_near(far, HalfInt::from_raw(5)), 0);
    }

    #[test]
    fn the_best_target_is_new_ground_the_unit_can_walk_to() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let walker = spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 1)[0];
        let view = PlayerView::new(&w, P0);
        let target =
            best_target(&view, walker, city(), &[]).ok_or("there is something to explore")?;
        assert_ne!(target, city());
        assert!(!view.explored(target) || view.reachable(&[walker]).contains(&target));
        assert!(view.unexplored_near(target, HalfInt::from_raw(3)) > 0);
        assert_eq!(best_target(&view, walker, city(), &[]), Some(target));
        Ok(())
    }

    #[test]
    fn a_target_near_another_scouts_is_left_to_it() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let walker = spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 1)[0];
        let view = PlayerView::new(&w, P0);
        let first = best_target(&view, walker, city(), &[]).ok_or("a first target")?;
        let second = best_target(&view, walker, city(), &[first]).ok_or("a second target")?;
        let apart = distance(&view, first, second).ok_or("the targets are on one plane")?;
        assert!(apart >= levers().scouting.keep_apart, "{apart}");
        Ok(())
    }

    #[test]
    fn nothing_is_a_target_once_the_whole_map_is_explored() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let walker = spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 1)[0];
        w.reveal_map(P0);
        let view = PlayerView::new(&w, P0);
        assert_eq!(best_target(&view, walker, city(), &[]), None);
    }

    #[test]
    fn the_fastest_spare_fighter_becomes_the_scout() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 2);
        let rider = spawn(&mut w, P0, city(), 107 /* high_men_cavalry */, 1)[0];
        let ai = Ai::new(P0);
        assert_eq!(recruit(&PlayerView::new(&w, ai.player), None), Some(rider));
    }

    #[test]
    fn a_city_keeps_its_last_fighter() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 1);
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        assert_eq!(recruit(&PlayerView::new(&w, ai.player), None), None);
        let outside = spawn(&mut w, P0, at(5, 5), 104 /* high_men_spearmen */, 1)[0];
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        assert_eq!(
            recruit(&PlayerView::new(&w, ai.player), None),
            Some(outside)
        );
    }

    #[test]
    fn a_scout_is_recruited_and_sent_to_new_ground() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 2);
        let mut ai = Ai::new(P0);
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(ai.tasks(&w).roles.scouting().len(), 1);
        assert_eq!(ai.scout_targets(&PlayerView::new(&w, P0)).len(), 1);
        assert!(!ai.nothing_on_foot, "the scout walks to its ground");
    }

    #[test]
    fn a_spirit_with_no_node_to_meld_with_is_a_scout() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let spirit = spawn(&mut w, P0, city(), 154 /* magic_spirit */, 1)[0];
        let mut ai = Ai::new(P0);
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let serial = PlayerView::new(&w, P0).serial_of(spirit);
        assert!(ai.tasks(&w).roles.is(serial, crate::roles::Role::Scout));
        assert_eq!(ai.scout_targets(&PlayerView::new(&w, P0)).len(), 1);
    }

    #[test]
    fn with_no_spare_fighter_nobody_scouts_and_the_search_stays_open() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 1);
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(ai.tasks(&w).roles.scouting().is_empty());
        assert!(!ai.nothing_on_foot, "no scout, no search by sea");
    }

    fn explore_columns(w: &mut Game, plane: Plane, xs: std::ops::RangeInclusive<u32>) {
        let height = PlayerView::new(w, P0).map_size().map_or(0, |(_, h)| h);
        for x in xs {
            for y in 0..height {
                w.explore(P0, Position { plane, x, y }, HalfInt::from_raw(2));
            }
        }
    }

    #[test]
    fn a_scout_with_nothing_new_on_its_island_waits_for_a_ship_to_new_ground() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 2);
        explore_columns(&mut w, Plane::Arcanus, 0..=26);
        explore_columns(&mut w, Plane::Arcanus, 28..=28);
        let mut ai = Ai::new(P0);
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let &(serial, to) = ai
            .tasks(&w)
            .roles
            .targeted(crate::roles::Role::Scout)
            .first()
            .ok_or("a scout bound for new ground")?;
        crate::dispatch::revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(to.plane, Plane::Arcanus);
        assert!(to.x >= 28, "on the east island: {to:?}");
        assert_eq!(
            ai.tasks(&w).roles.crossing_of(serial),
            Some(crate::roles::Crossing::Sea)
        );
        assert!(ai.nothing_on_foot, "the search by sea may start");
        Ok(())
    }

    #[test]
    fn a_scout_bound_over_the_sea_waits_without_walking() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 2);
        explore_columns(&mut w, Plane::Arcanus, 0..=26);
        explore_columns(&mut w, Plane::Arcanus, 28..=28);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        for _ in 0..3 {
            scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
            crate::dispatch::revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        }
        let &(serial, to) = ai
            .tasks(&w)
            .roles
            .targeted(crate::roles::Role::Scout)
            .first()
            .ok_or("a scout bound for new ground")?;
        assert!(to.x >= 28, "on the east island: {to:?}");
        assert_eq!(
            ai.tasks(&w).roles.crossing_of(serial),
            Some(crate::roles::Crossing::Sea)
        );
        let refused = ai.take_refusals();
        assert!(refused.is_empty(), "{refused:?}");
        Ok(())
    }

    #[test]
    fn a_scout_whose_target_turns_out_to_be_sea_picks_another_and_waits_for_no_ship() -> TestResult
    {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let unit = spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 2)[0];
        explore_columns(&mut w, Plane::Arcanus, 15..=39);
        let (height, serial) = (w.map().ok_or("a map")?.height(), w.units().serial_of(unit));
        let sea = (0..height)
            .map(|y| at(27, y))
            .find(|&p| PlayerView::new(&w, P0).terrain_class(p) == Some(TerrainClass::Ocean))
            .ok_or("sea beside the island")?;
        let mut ai = Ai::new(P0);
        let mut seat = Seat::new(&mut w, P0);
        let role = crate::roles::Role::Scout;
        crate::go_on(ai.write(&mut seat).claim(serial, role, None));
        ai.write(&mut seat).set_target(serial, role, Some(sea));
        ai.write(&mut seat)
            .set_crossing(serial, Some(crate::roles::Crossing::Sea));
        scout(&mut ai, &mut seat, &mut Vec::new());
        let tasks = ai.tasks(&w);
        let to = tasks.roles.target_of(serial, role).ok_or("a new target")?;
        assert_ne!(to, sea);
        assert_eq!(tasks.roles.crossing_of(serial), None, "no ship would help");
        assert!(PlayerView::new(&w, P0).unit_has_order(unit), "it walks on");
        Ok(())
    }

    #[test]
    fn a_scout_with_its_plane_seen_walks_through_a_cleared_tower_to_the_other() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let tower = at(4, 4);
        spawn_tower(&mut w, tower, false)?;
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 3);
        explore_columns(&mut w, Plane::Arcanus, 0..=39);
        explore_columns(&mut w, Plane::Myrror, 0..=5);
        let mut ai = Ai::new(P0);
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let &(serial, to) = ai
            .tasks(&w)
            .roles
            .targeted(crate::roles::Role::Scout)
            .first()
            .ok_or("a scout bound for the other plane")?;
        assert_eq!(ai.tasks(&w).roles.planar(), None, "no planar scout");
        assert_eq!(to.plane, Plane::Myrror);
        assert_eq!(
            ai.tasks(&w).roles.crossing_of(serial),
            None,
            "a way through the tower"
        );
        let view = PlayerView::new(&w, P0);
        let unit = view.my_unit(serial).ok_or("the scout")?;
        assert!(view.unit_has_order(unit) || view.own_position(unit) == Some(tower));
        Ok(())
    }

    #[test]
    fn a_scout_on_a_full_tower_goes_through_it() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let tower = at(4, 4);
        spawn_tower(&mut w, tower, false)?;
        let full = w.max_tile();
        spawn(&mut w, P0, tower, 104 /* high_men_spearmen */, full);
        explore_columns(&mut w, Plane::Arcanus, 0..=39);
        explore_columns(&mut w, Plane::Myrror, 0..=5);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let refused = ai.take_refusals();
        assert!(refused.is_empty(), "{refused:?}");
        let across = w
            .units()
            .all_units()
            .into_iter()
            .filter(|&u| {
                w.units()
                    .unit_position(u)
                    .is_some_and(|p| p.plane == Plane::Myrror)
            })
            .count();
        assert_eq!(across, 1, "the scout went through");
        Ok(())
    }

    fn bound_across(ai: &Ai, w: &Game) -> Option<Position> {
        ai.tasks(w)
            .roles
            .targeted(crate::roles::Role::Scout)
            .into_iter()
            .map(|(_, to)| to)
            .find(|to| to.plane == Plane::Myrror)
    }

    #[test]
    fn a_tower_the_scout_cannot_walk_to_is_no_way_across() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn_tower(&mut w, at(32, 4), false)?;
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 3);
        explore_columns(&mut w, Plane::Arcanus, 0..=39);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(bound_across(&ai, &w), None);
        let refused = ai.take_refusals();
        assert!(refused.is_empty(), "{refused:?}");
        Ok(())
    }

    #[test]
    fn under_planar_seal_no_scout_is_sent_across() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn_tower(&mut w, at(4, 4), false)?;
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 3);
        explore_columns(&mut w, Plane::Arcanus, 0..=39);
        explore_columns(&mut w, Plane::Myrror, 0..=5);
        let seal = f4x_def::rules::SpellId::new(134 /* planar_seal */);
        w.cheat_learn_spell(crate::testworld::P1, seal);
        w.scenario_add_global(crate::testworld::P1, seal);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(bound_across(&ai, &w), None);
        let refused = ai.take_refusals();
        assert!(refused.is_empty(), "{refused:?}");
        Ok(())
    }

    #[test]
    fn the_scouts_wanted_shrink_with_the_ground_seen() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let count = |w: &Game| wanted_now(&PlayerView::new(w, P0), 1, true);
        let full = wanted(&levers().scouting, 1, true);
        assert!(count(&w) <= full && count(&w) > 0);
        explore_columns(&mut w, Plane::Arcanus, 0..=39);
        let half = count(&w);
        assert!(half > 0 && half <= full.div_ceil(2), "{half} of {full}");
        w.reveal_map(P0);
        assert_eq!(count(&w), 0);
    }

    #[test]
    fn with_both_planes_seen_nobody_scouts() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 2);
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(ai.tasks(&w).roles.scouting().is_empty());
        assert!(ai.scout_targets(&PlayerView::new(&w, P0)).is_empty());
    }

    #[test]
    fn a_ship_scout_that_finds_nothing_ends_the_search_by_sea_but_a_lost_ship_does_not() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let ship = spawn(
            &mut w,
            P0,
            at(COAST_CITY.0, COAST_CITY.1),
            36, /* galley */
            1,
        )[0];
        let walker = spawn(&mut w, P0, at(5, 5), 104 /* high_men_spearmen */, 1)[0];
        for (scout_unit, done) in [(ship, true), (walker, false)] {
            let mut ai = Ai::new(P0);
            ai.sea_scouting = true;
            let serial = PlayerView::new(&w, P0).serial_of(scout_unit);
            let _ =
                ai.write(&mut Seat::new(&mut w, P0))
                    .claim(serial, crate::roles::Role::Scout, None);
            scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
            assert!(!ai.tasks(&w).roles.is(serial, crate::roles::Role::Scout));
            assert!(!ai.sea_scouting);
            assert_eq!(ai.sea_done, done);
        }
    }

    #[test]
    fn the_search_by_sea_ends_when_the_ship_is_gone_though_land_scouts_go_on() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 2);
        let mut ai = Ai::new(P0);
        ai.sea_scouting = true;
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(
            !ai.tasks(&w).roles.scouting().is_empty(),
            "a scout is recruited on land"
        );
        assert!(!ai.nothing_on_foot, "land scouting goes on");
        assert!(!ai.sea_scouting, "the flag does not outlive the ship");
        assert!(!ai.sea_done, "a lost ship is built again");
    }

    #[test]
    fn a_sea_scout_in_port_takes_spare_fighters_aboard_and_leaves_the_city_one() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let ship = spawn(&mut w, P0, city(), 36 /* galley */, 1)[0];
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 3);
        let mut ai = Ai::new(P0);
        let serial = PlayerView::new(&w, P0).serial_of(ship);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(serial, crate::roles::Role::Scout, None);
        ai.sea_scouting = true;
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(
            ai.tasks(&w).roles.count(crate::roles::Role::SeaParty),
            levers().scouting.sea_party
        );
        let tasks = ai.tasks(&w);
        let carrier = PlayerView::new(&w, P0).serial_of(ship);
        assert_eq!(
            tasks.roles.tied_with(carrier),
            tasks.roles.members(crate::roles::Role::SeaParty),
            "the ship that carries each of the party is recorded"
        );
        assert!(tasks
            .roles
            .members(crate::roles::Role::SeaParty)
            .iter()
            .all(|s| tasks.roles.is_scouting(*s)));
    }

    #[test]
    fn a_sea_scout_puts_a_fighter_ashore_on_land_nobody_holds() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let sea = at(27, 9);
        let boat = spawn(&mut w, P0, sea, 36 /* galley */, 1)[0];
        let walker = spawn(&mut w, P0, sea, 104 /* high_men_spearmen */, 1)[0];
        w.explore(P0, sea, HalfInt::from_raw(3));
        let (ship, rider) = {
            let view = PlayerView::new(&w, P0);
            (view.serial_of(boat), view.serial_of(walker))
        };
        let mut ai = Ai::new(P0);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(ship, crate::roles::Role::Scout, None);
        let _ =
            ai.write(&mut Seat::new(&mut w, P0))
                .claim(rider, crate::roles::Role::SeaParty, None);
        ai.sea_scouting = true;
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(
            !ai.tasks(&w).roles.any(crate::roles::Role::SeaParty),
            "the rider went ashore"
        );
        let landed = w.units().unit_position(walker);
        assert!(landed.is_some_and(|p| p.x == 28), "{landed:?}");
    }

    #[test]
    fn a_rider_with_no_moves_stays_booked_and_the_ship_waits_until_it_is_ashore() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let sea = at(27, 9);
        let boat = spawn(&mut w, P0, sea, 36 /* galley */, 1)[0];
        let walker = spawn(&mut w, P0, at(28, 9), 104 /* high_men_spearmen */, 1)[0];
        w.explore(P0, sea, HalfInt::from_raw(3));
        w.move_stack(&[walker], sea).expect("aboard");
        crate::testworld::set_moves(&mut w, &[walker], 0);
        let (ship, rider) = {
            let view = PlayerView::new(&w, P0);
            (view.serial_of(boat), view.serial_of(walker))
        };
        let mut ai = Ai::new(P0);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(ship, crate::roles::Role::Scout, None);
        let _ =
            ai.write(&mut Seat::new(&mut w, P0))
                .claim(rider, crate::roles::Role::SeaParty, None);
        ai.sea_scouting = true;
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(w.units().unit_position(walker), Some(sea), "no moves");
        assert!(
            ai.tasks(&w).roles.is(rider, crate::roles::Role::SeaParty),
            "still booked"
        );
        assert_eq!(w.units().unit_position(boat), Some(sea));
        w.balance_farmers(P0);
        w.play_round();
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(w.units().unit_position(boat), Some(sea), "the ship waited");
        let landed = w.units().unit_position(walker);
        assert!(landed.is_some_and(|p| p.x == 28), "{landed:?}");
        assert!(ai.tasks(&w).roles.is(rider, crate::roles::Role::Scout));
    }

    #[test]
    fn a_rider_whose_ship_no_longer_scouts_is_set_free() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let sea = at(27, 9);
        let boat = spawn(&mut w, P0, sea, 36 /* galley */, 1)[0];
        let walker = spawn(&mut w, P0, sea, 104 /* high_men_spearmen */, 1)[0];
        let view = PlayerView::new(&w, P0);
        let (ship, rider) = (view.serial_of(boat), view.serial_of(walker));
        let mut ai = Ai::new(P0);
        let _ =
            ai.write(&mut Seat::new(&mut w, P0))
                .claim(rider, crate::roles::Role::SeaParty, None);
        assert!(!ai.tasks(&w).roles.is_scouting(ship));
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(
            !ai.tasks(&w).roles.is(rider, crate::roles::Role::SeaParty),
            "no ship scouts, so nobody waits for one"
        );
    }

    #[test]
    fn a_sea_scout_does_not_land_on_its_own_island() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let sea = at(11, 8);
        let boat = spawn(&mut w, P0, sea, 36 /* galley */, 1)[0];
        let walker = spawn(&mut w, P0, sea, 104 /* high_men_spearmen */, 1)[0];
        w.explore(P0, sea, HalfInt::from_raw(3));
        let (ship, rider) = {
            let view = PlayerView::new(&w, P0);
            (view.serial_of(boat), view.serial_of(walker))
        };
        let mut ai = Ai::new(P0);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(ship, crate::roles::Role::Scout, None);
        let _ =
            ai.write(&mut Seat::new(&mut w, P0))
                .claim(rider, crate::roles::Role::SeaParty, None);
        ai.sea_scouting = true;
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(ai.tasks(&w).roles.count(crate::roles::Role::SeaParty), 1);
    }

    #[test]
    fn a_scout_walks_to_a_tower_nobody_guards_and_changes_plane_there() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let tower = at(8, 6);
        spawn_tower(&mut w, tower, false)?;
        w.explore(P0, tower, HalfInt::from_raw(3));
        let scouts = spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 2);
        crate::testworld::set_moves(&mut w, &scouts, 1);
        let mut ai = Ai::new(P0);
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let serial = ai
            .tasks(&w)
            .roles
            .planar()
            .ok_or("a scout is sent to the tower")?;
        let unit = PlayerView::new(&w, P0)
            .my_unit(serial)
            .ok_or("the scout lives")?;
        assert!(PlayerView::new(&w, P0).unit_has_order(unit));
        let spare = spawn(&mut w, P0, tower, 104 /* high_men_spearmen */, 1)[0];
        ai.write(&mut Seat::new(&mut w, P0))
            .release_role(crate::roles::Role::PlanarScout);
        let serial = PlayerView::new(&w, P0).serial_of(spare);
        let _ = ai.write(&mut Seat::new(&mut w, P0)).claim(
            serial,
            crate::roles::Role::PlanarScout,
            None,
        );
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(
            w.units().unit_position(spare).map(|p| p.plane),
            Some(Plane::Myrror)
        );
        assert_eq!(ai.tasks(&w).roles.planar(), None);
        Ok(())
    }

    #[test]
    fn a_tower_with_an_enemy_unit_on_it_is_no_way_across_and_a_scout_bound_for_it_is_let_go(
    ) -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let tower = at(8, 6);
        spawn_tower(&mut w, tower, false)?;
        w.explore(P0, tower, HalfInt::from_raw(3));
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 2);
        let mut ai = Ai::new(P0);
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(
            ai.tasks(&w).roles.planar().is_some(),
            "the open tower is chosen"
        );
        spawn(
            &mut w,
            crate::testworld::P1,
            tower,
            104, /* high_men_spearmen */
            1,
        );
        assert!(
            PlayerView::new(&w, P0).hostile_at(tower).is_some(),
            "the unit on the tower is hostile to the scout"
        );
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(ai.tasks(&w).roles.planar(), None);
        assert_eq!(ai.planar_tower, None);
        assert!(ai.tasks(&w).roles.planar().is_none());
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(ai.tasks(&w).roles.planar(), None);
        Ok(())
    }

    #[test]
    fn a_guarded_tower_is_not_a_way_across() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn_tower(&mut w, at(8, 6), true)?;
        w.explore(P0, at(8, 6), HalfInt::from_raw(3));
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 2);
        let mut ai = Ai::new(P0);
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(ai.tasks(&w).roles.planar(), None);
        Ok(())
    }

    #[test]
    fn a_scout_that_stands_still_on_its_order_gives_the_target_up_and_chooses_another() -> TestResult
    {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 2);
        let mut ai = Ai::new(P0);
        scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let (serial, first) = *ai
            .tasks(&w)
            .roles
            .targeted(crate::roles::Role::Scout)
            .first()
            .ok_or("the scout has a target")?;
        for _ in 0..=levers().scouting.stuck_turns {
            scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        }
        assert!(
            ai.bad_scout_targets.contains(&first),
            "{:?}",
            ai.bad_scout_targets
        );
        assert_ne!(
            ai.tasks(&w)
                .roles
                .target_of(serial, crate::roles::Role::Scout),
            Some(first)
        );
        Ok(())
    }

    #[test]
    fn a_plane_hardly_seen_is_worth_a_crossing_after_the_build_up_and_not_before() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn_tower(&mut w, at(4, 4), false)?;
        let tower = at(4, 4);
        assert!(!blind_across(&PlayerView::new(&w, P0), tower, w.round()));
        w.set_round(400);
        assert!(blind_across(&PlayerView::new(&w, P0), tower, w.round()));
        let far = Position {
            plane: f4x_core::map::Plane::Myrror,
            ..tower
        };
        let scout = spawn(&mut w, P0, far, 113 /* high_men_paladins */, 1);
        assert!(!blind_across(&PlayerView::new(&w, P0), tower, w.round()));
        w.cheat_remove_unit(scout[0]);
        assert!(blind_across(&PlayerView::new(&w, P0), tower, w.round()));
        w.reveal_map(P0);
        assert!(!blind_across(&PlayerView::new(&w, P0), tower, w.round()));
        Ok(())
    }
}
