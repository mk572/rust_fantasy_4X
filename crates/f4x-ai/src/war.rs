//! The war job (`docs/ai-design.md` 3 and 4).

use crate::assembly;
use crate::lever::Levered;
use crate::military::{average_strength, stacks};
use crate::rank::Rank;
use crate::roles::{MusterKind, Role};
use crate::view::{distance, fighting_strength, is_fighter, stack_strength, unit_strength};
use crate::{race, Ai};
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::unit::travel::{mirror, Travel};
use f4x_core::world::serial::Serial;
use f4x_core::world::{Command, Event};
use f4x_master::Seat;
use std::collections::HashMap;

pub fn run(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let own_cities: Vec<Position> = game
        .view()
        .my_cities()
        .into_iter()
        .map(|(_, p)| p)
        .collect();

    let pool = {
        let others: Vec<Position> = ai.fronts.iter().filter_map(|f| f.target).collect();
        crate::dispatch::soldiers(&game.view(), |roles, s| {
            roles.is_free(s)
                || roles.muster_of(s).is_some_and(|(_, m)| {
                    m.kind == MusterKind::Campaign
                        && m.objective.is_none_or(|o| !others.contains(&o))
                })
        })
    };

    let (free, capital) = {
        let view = game.view();
        let free: Vec<hecs::Entity> = stacks(&view, pool)
            .into_iter()
            .flat_map(|(_, units)| units)
            .collect();
        let capital = view.fortress().or_else(|| own_cities.first().copied());
        (free, capital)
    };
    let Some(capital) = capital else {
        return;
    };

    choose_target(ai, game, events, capital, &free);
    let Some(target) = ai.campaign else {
        ai.march_target = None;
        crate::front::run(ai, game, events, capital);
        return;
    };

    march_on(ai, game, events, &free, capital, target);
    crate::front::run(ai, game, events, capital);
}

fn choose_target(
    ai: &mut Ai,
    game: &mut Seat,
    events: &mut Vec<Event>,
    capital: Position,
    free: &[hecs::Entity],
) {
    let me = ai.player;
    let mut new_crossing: Option<Position> = None;
    {
        let view = game.view();
        for (_, owner, pos) in view.known_cities() {
            if owner != me && view.sees(pos) {
                let strength = fighting_strength(&view, &view.hostile_at(pos).unwrap_or_default());
                ai.city_memory.insert(pos, (strength, game.round()));
            }
        }
        if ai.campaign.is_some_and(|c| {
            view.city_at(c)
                .and_then(|e| view.city_owner(e))
                .is_none_or(|o| o == me || !crate::attack::may_target(&view, o))
        }) {
            ai.campaign = None;
        }
        if ai
            .crossing
            .is_some_and(|c| !crate::wizardry::crossing_stands(&view, c))
        {
            ai.campaign = None;
            ai.crossing = None;
        }
        if let (Some(c), Some(f)) = (ai.campaign, race::enemy(ai, &view)) {
            let owner = view.city_at(c).and_then(|e| view.city_owner(e));
            let other = view
                .known_cities()
                .iter()
                .any(|&(_, o, p)| o == f && !ai.unreachable.contains(&p));
            if owner != Some(f) && other {
                ai.campaign = None;
            }
        }
        if ai.naval.is_none() && ai.crossing.is_none() {
            ai.campaign = None;
        }
        while ai.campaign.is_none() {
            let focus = race::enemy(ai, &view);
            let towns = crate::war_plan::towns(
                &view,
                &ai.city_memory,
                game.round(),
                capital,
                &ai.unreachable,
                focus,
            );
            let before = ai.war_plan.clone();
            let revised = crate::war_plan::revise(&mut ai.war_plan, &view, &towns, capital);
            for (old, new, goal) in [
                (before.goal, ai.war_plan.goal, true),
                (before.next, ai.war_plan.next, false),
            ] {
                if old.is_some() && new.is_some() && old != new {
                    events.push(Event::WarPlanChanged { player: me, goal });
                }
            }
            match revised {
                Some(c) => ai.campaign = Some(c),
                None => {
                    let Some(goal) = ai.war_plan.goal.filter(|g| g.plane == capital.plane) else {
                        break;
                    };
                    ai.unreachable.push(goal);
                    ai.unreachable_since = game.round();
                }
            }
        }
        if ai.campaign.is_none() {
            if let Some((tower, city)) = planar_target(
                &view,
                capital,
                &ai.unreachable,
                &ai.city_memory,
                race::enemy(ai, &view),
            ) {
                ai.campaign = Some(city);
                ai.crossing = Some(tower);
                new_crossing = Some(city);
            }
        }
        if ai.campaign.is_none() {
            let far = mirror(capital);
            if let Some((city, square)) = best_enemy_city(
                &view,
                far,
                &ai.unreachable,
                &ai.city_memory,
                race::enemy(ai, &view),
            )
            .filter(|c| c.plane == far.plane)
            .and_then(|city| Some((city, crate::wizardry::crossing_square(&view, free, city)?)))
            {
                ai.campaign = Some(city);
                ai.crossing = Some(square);
            }
        }
        if let Some(plan) = ai.naval {
            ai.campaign = Some(plan.target);
        }
        if ai.campaign.is_none_or(|c| c.plane == capital.plane) {
            ai.crossing = None;
        }
    }
    if let Some(city) = new_crossing {
        if !crate::naval::declare_war_on_city(ai, game, city, events) {
            ai.campaign = None;
            ai.crossing = None;
            ai.unreachable.push(city);
            ai.unreachable_since = game.round();
        }
    }
}

pub(crate) fn march_on(
    ai: &mut Ai,
    game: &mut Seat,
    events: &mut Vec<Event>,
    free: &[hecs::Entity],
    capital: Position,
    target: Position,
) {
    let me = ai.player;
    if game.round().saturating_sub(ai.unreachable_since) > game.levers().attack.unreachable_turns {
        ai.unreachable.clear();
    }
    let trip = {
        let view = game.view();
        let from = assembly::rally_of(&view.tasks(), target).unwrap_or(capital);
        distance(&view, from, target).unwrap_or(0)
    };
    let marching_on = |ai: &Ai, game: &Seat, to: Position| -> Vec<Serial> {
        let tasks = ai.tasks(game);
        let mut on = tasks.roles.members(Role::March);
        on.retain(|&s| tasks.roles.objective_of(s, Role::March) == Some(to));
        on
    };
    let too_long = !marching_on(ai, game, target).is_empty()
        && march_called_off(
            game.round(),
            ai.march_started,
            trip,
            game.levers().attack.march_turns,
        );
    if too_long || ai.march_target != Some(target) {
        let old = ai.march_target.unwrap_or(target);
        let marching = marching_on(ai, game, old);
        if !marching.is_empty() {
            events.push(Event::MarchCalledOff {
                player: me,
                target: old,
                units: marching.len() as u32,
                turns: game.round().saturating_sub(ai.march_started),
                target_changed: !too_long,
            });
        }
        ai.write(game).release_many(&marching, Role::March);
        crate::assembly::end_campaign_musters(ai, game, old);
        ai.march_target = Some(target);
    }
    match ai.naval.filter(|p| p.target == target) {
        Some(plan) => land_on(ai, game, events, free, target, plan.land),
        None => gather(ai, game, events, free, target),
    }
}

struct Need {
    strength: f32,
    units: usize,
    wanted: f32,
    gathered: f32,
}

impl Need {
    fn of(ai: &Ai, view: &PlayerView, round: u32, target: Position) -> Self {
        let tasks = view.tasks();
        let marching: Vec<hecs::Entity> = tasks
            .roles
            .members(Role::March)
            .into_iter()
            .filter(|&s| tasks.roles.objective_of(s, Role::March) == Some(target))
            .filter_map(|s| view.my_unit(s))
            .collect();
        let wanted = crate::war_plan::strength_wanted(view, &ai.city_memory, round, target);
        let gathered = if crate::phase::phase(view, round) == crate::phase::Phase::Win {
            f32::INFINITY
        } else {
            wanted
        };
        Self {
            strength: stack_strength(view, &marching),
            units: marching.len(),
            wanted,
            gathered,
        }
    }

    fn enough(&self, view: &PlayerView, strength: f32, count: usize) -> bool {
        strength >= self.wanted && count >= view.levers().attack.min_march
    }

    fn pick(&self, view: &PlayerView, candidates: &[hecs::Entity]) -> Vec<hecs::Entity> {
        let (mut strength, mut count) = (self.strength, self.units);
        let mut picked = Vec::new();
        for &u in candidates {
            if (strength >= self.gathered && count >= view.levers().attack.min_march)
                || count >= view.max_battle_side()
            {
                break;
            }
            strength += unit_strength(view, u);
            count += 1;
            picked.push(u);
        }
        picked
    }
}

fn by_arrival(view: &PlayerView, mut timed: Vec<(u32, hecs::Entity)>) -> Vec<hecs::Entity> {
    let tasks = view.tasks();
    timed.sort_by_key(|&(turns, u)| {
        let serial = view.serial_of(u);
        let member = tasks.roles.in_muster(serial, MusterKind::Campaign);
        (!member, turns, serial)
    });
    timed.into_iter().map(|(_, u)| u).collect()
}

fn gather(
    ai: &mut Ai,
    game: &mut Seat,
    events: &mut Vec<Event>,
    free: &[hecs::Entity],
    target: Position,
) {
    let stragglers: Vec<hecs::Entity> = {
        let view = game.view();
        let tasks = view.tasks();
        tasks
            .roles
            .members(Role::March)
            .into_iter()
            .filter(|&s| tasks.roles.objective_of(s, Role::March) == Some(target))
            .filter_map(|s| view.my_unit(s))
            .filter(|&u| !view.unit_has_order(u))
            .filter(|&u| {
                view.own_position(u)
                    .is_some_and(|p| distance(&view, p, target) == Some(1))
            })
            .collect()
    };
    if !stragglers.is_empty() {
        crate::go_on(assembly::march(
            ai,
            game,
            Role::March,
            &stragglers,
            target,
            events,
        ));
    }
    let mut candidates: Vec<hecs::Entity> = {
        let view = game.view();
        let tasks = view.tasks();
        free.iter()
            .copied()
            .filter(|&u| !tasks.roles.is(view.serial_of(u), Role::March))
            .collect()
    };
    let crossing = ai.crossing.filter(|c| c.plane != target.plane);
    if let Some(square) = crossing {
        candidates = cross(ai, game, events, &candidates, target, square);
    }
    let mut travel = Travel::of(&game.view(), ai.crossing);
    let (need, force, none_gets_there) = {
        let view = game.view();
        let need = Need::of(ai, &view, game.round(), target);
        let timed: Vec<(u32, hecs::Entity)> = candidates
            .iter()
            .filter_map(|&u| Some((travel.trip(&view, &[u], target)?.turns, u)))
            .collect();
        let min = view.levers().attack.min_march;
        let none_gets_there = timed.is_empty() && candidates.len() >= min;
        let force = if timed.len() + need.units < min {
            Vec::new()
        } else {
            need.pick(&view, &by_arrival(&view, timed))
        };
        (need, force, none_gets_there)
    };
    if force.is_empty() {
        if none_gets_there && need.units == 0 {
            give_up(ai, game.round(), target);
        }
        return;
    }
    let Ok(beside) = assembly::beside(ai, game, &mut travel, target, &force) else {
        give_up(ai, game.round(), target);
        return;
    };
    let (near, away): (Vec<hecs::Entity>, Vec<hecs::Entity>) = {
        let view = game.view();
        force.iter().copied().partition(|&u| {
            view.own_position(u)
                .is_some_and(|p| distance(&view, p, target) == Some(1))
        })
    };
    let point = assembly::rally(ai, game, &mut travel, target, beside, &away).unwrap_or(beside);
    let crossing_and_point: Vec<Position> = [Some(point), crossing].into_iter().flatten().collect();
    if !near.is_empty() && need.units == 0 {
        ai.march_started = game.round();
    }
    let (_, staged) = assembly::take(ai, game, Role::March, &near, beside, target);
    for u in staged {
        let (at, ordered) = {
            let view = game.view();
            (view.own_position(u), view.unit_has_order(u))
        };
        if at != Some(beside) && !ordered {
            crate::go_on(assembly::send(ai, game, &[u], beside, events));
        }
    }
    for &u in &away {
        muster_and_walk(ai, game, events, u, (target, point, &crossing_and_point));
    }
    assembly::campaign_muster(ai, game, target, point, &crossing_and_point, &[]);
    let ready: Vec<hecs::Entity> = {
        let view = game.view();
        let mut ready: Vec<hecs::Entity> = force
            .iter()
            .copied()
            .filter(|&u| near.contains(&u) || view.own_position(u) == Some(point))
            .collect();
        let strength = need.strength + stack_strength(&view, &ready);
        if !need.enough(&view, strength, need.units + ready.len()) {
            return;
        }
        view.sort_by_serial(&mut ready);
        ready
    };
    set_out(ai, game, events, &ready, target);
}

fn set_out(
    ai: &mut Ai,
    game: &mut Seat,
    events: &mut Vec<Event>,
    units: &[hecs::Entity],
    target: Position,
) {
    let me = ai.player;
    match assembly::march(ai, game, Role::March, units, target, events) {
        Ok(()) => {}
        Err(assembly::MarchError::Refused(_)) => return,
        Err(_) => {
            give_up(ai, game.round(), target);
            return;
        }
    }
    events.push(Event::MarchLaunched {
        player: me,
        target,
        units: units.len() as u32,
    });
    crate::assembly::end_campaign_musters(ai, game, target);
    ai.march_started = game.round();
}

fn muster_and_walk(
    ai: &mut Ai,
    game: &mut Seat,
    events: &mut Vec<Event>,
    unit: hecs::Entity,
    (target, rally, rallies): (Position, Position, &[Position]),
) -> Option<assembly::MarchError> {
    let (serial, at, ordered) = {
        let view = game.view();
        (
            view.serial_of(unit),
            view.own_position(unit),
            view.unit_has_order(unit),
        )
    };
    let member = ai.tasks(game).roles.in_muster(serial, MusterKind::Campaign);
    assembly::campaign_muster(ai, game, target, rally, rallies, &[serial]);
    if at == Some(rally) || ordered || !ai.tasks(game).roles.is(serial, Role::Muster) {
        return None;
    }
    let why = assembly::send(ai, game, &[unit], rally, events).err()?;
    if !member {
        ai.write(game).release(serial, Role::Muster);
    }
    Some(why)
}

fn give_up(ai: &mut Ai, round: u32, target: Position) {
    ai.unreachable.push(target);
    ai.unreachable_since = round;
    ai.campaign = None;
}

fn cross(
    ai: &mut Ai,
    game: &mut Seat,
    events: &mut Vec<Event>,
    candidates: &[hecs::Entity],
    target: Position,
    square: Position,
) -> Vec<hecs::Entity> {
    let near: Vec<hecs::Entity> = {
        let view = game.view();
        candidates
            .iter()
            .copied()
            .filter(|&u| {
                view.own_position(u)
                    .is_some_and(|p| p.plane == square.plane)
            })
            .collect()
    };
    let side = game.view().max_battle_side();
    let mut there: Vec<hecs::Entity> = Vec::new();
    let mut members: Vec<Serial> = Vec::new();
    let mut full = false;
    for &u in &near {
        let (serial, at, ordered, by_itself) = {
            let view = game.view();
            (
                view.serial_of(u),
                view.own_position(u),
                view.unit_has_order(u),
                view.unit_has_flag(u, f4x_def::rules::unit_flag::UnitFlag::PlanarTravel)
                    && view.can_shift_plane(&[u]),
            )
        };
        if by_itself {
            ai.order(game, Command::ShiftPlane { units: vec![u] }, events);
            continue;
        }
        if at == Some(square) {
            there.push(u);
            members.push(serial);
        } else if ordered {
            if ai.tasks(game).roles.in_muster(serial, MusterKind::Campaign) {
                members.push(serial);
            }
        } else if !full && members.len() < side && game.view().room_at(square, 1) {
            let point = assembly::rally_of(&ai.tasks(game), target);
            let rallies: Vec<Position> = [Some(square), point].into_iter().flatten().collect();
            let walk = (target, square, rallies.as_slice());
            match muster_and_walk(ai, game, events, u, walk) {
                None => members.push(serial),
                Some(why) => {
                    full = why
                        == assembly::MarchError::Refused(
                            f4x_core::unit::movement::MoveError::StackFull,
                        );
                }
            }
        }
    }
    let point = assembly::rally_of(&ai.tasks(game), target);
    let rallies: Vec<Position> = [Some(square), point].into_iter().flatten().collect();
    assembly::campaign_muster(ai, game, target, square, &rallies, &members);
    let min = game.levers().attack.min_crossing.min(near.len());
    for chunk in there.chunks(side) {
        if chunk.len() < min || !game.view().can_shift_plane(chunk) {
            continue;
        }
        ai.order(
            game,
            Command::ShiftPlane {
                units: chunk.to_vec(),
            },
            events,
        );
    }
    let view = game.view();
    candidates
        .iter()
        .copied()
        .filter(|&u| {
            view.own_position(u)
                .is_some_and(|p| p.plane == target.plane)
        })
        .collect()
}

fn land_on(
    ai: &mut Ai,
    game: &mut Seat,
    events: &mut Vec<Event>,
    free: &[hecs::Entity],
    target: Position,
    land: Position,
) {
    let me = ai.player;
    let (need, force, begun) = {
        let view = game.view();
        let need = Need::of(ai, &view, game.round(), target);
        let tasks = view.tasks();
        let timed: Vec<(u32, hecs::Entity)> = free
            .iter()
            .copied()
            .filter(|&u| !tasks.roles.is(view.serial_of(u), Role::March))
            .filter_map(|u| {
                let p = view.own_position(u)?;
                Some((distance(&view, p, land)?, u))
            })
            .collect();
        let force = need.pick(&view, &by_arrival(&view, timed));
        let begun = need.units > 0
            || tasks.roles.musters().iter().any(|(_, m, _)| {
                m.kind == MusterKind::Campaign && m.objective == Some(target) && m.rally == land
            });
        let strength = need.strength + stack_strength(&view, &force);
        if force.is_empty() || !(begun || need.enough(&view, strength, need.units + force.len())) {
            return;
        }
        (need, force, begun)
    };
    if !crate::naval::declare_war_on_city(ai, game, target, events) {
        ai.naval_bad.push(target);
        ai.naval = None;
        ai.campaign = None;
        return;
    }
    let beside_target = distance(&game.view(), land, target) == Some(1);
    if beside_target {
        assembly::set_beside(ai, game, target, land);
    }
    let members: Vec<Serial> = {
        let view = game.view();
        force.iter().map(|&u| view.serial_of(u)).collect()
    };
    assembly::campaign_muster(ai, game, target, land, &[land], &members);
    if !begun {
        events.push(Event::MarchLaunched {
            player: me,
            target,
            units: members.len() as u32,
        });
    }
    let mut travel = Travel::of(&game.view(), ai.crossing);
    for (&u, &serial) in force.iter().zip(&members) {
        let (at, ordered, walker, walks) = {
            let view = game.view();
            (
                view.own_position(u),
                view.unit_has_order(u),
                view.is_walker(u),
                travel.trip(&view, &[u], land).is_some(),
            )
        };
        if at == Some(land) {
            ai.write(game).set_crossing(serial, None);
        } else if !walks && walker {
            ai.write(game)
                .set_crossing(serial, Some(crate::roles::Crossing::Sea));
        } else if !ordered {
            // A square that is full for now: the next turn tries again.
            if ai.tasks(game).roles.is(serial, Role::Muster) {
                crate::go_on(assembly::send(ai, game, &[u], land, events));
            }
        }
    }
    let ashore: Vec<hecs::Entity> = {
        let view = game.view();
        let ashore: Vec<hecs::Entity> = force
            .iter()
            .copied()
            .filter(|&u| {
                view.own_position(u)
                    .is_some_and(|p| p == land || distance(&view, p, target) == Some(1))
            })
            .collect();
        let strength = need.strength + stack_strength(&view, &ashore);
        if !need.enough(&view, strength, need.units + ashore.len()) {
            return;
        }
        ashore
    };
    set_out(ai, game, events, &ashore, target);
}

fn march_called_off(now: u32, started: u32, trip: u32, march_turns: u32) -> bool {
    now.saturating_sub(started) > march_turns + trip
}

fn open_towers(view: &PlayerView, capital: Position) -> Vec<Position> {
    let Some(walker) = view
        .garrison(capital)
        .into_iter()
        .find(|&u| is_fighter(view, u))
    else {
        return Vec::new();
    };
    let mut towers: Vec<Position> = view
        .towers()
        .into_iter()
        .filter(|&(p, intact)| !intact && p.plane == capital.plane && view.can_reach(&[walker], p))
        .map(|(p, _)| p)
        .collect();
    towers.sort_by_key(|&p| (distance(view, capital, p), p.y, p.x));
    towers
}

fn planar_target(
    view: &PlayerView,
    capital: Position,
    skip: &[Position],
    memory: &HashMap<Position, (f32, u32)>,
    focus: Option<PlayerId>,
) -> Option<(Position, Position)> {
    let towers = view.towers();
    open_towers(view, capital).into_iter().find_map(|tower| {
        let far = towers
            .iter()
            .map(|&(p, _)| p)
            .find(|p| p.plane != tower.plane && (p.x, p.y) == (tower.x, tower.y))?;
        let city = best_enemy_city(view, far, skip, memory, focus)?;
        Some((tower, city))
    })
}

fn strategic_bonus(view: &PlayerView, from: Position, owner: PlayerId, city: Position) -> f32 {
    if !view.is_rival_wizard(owner) {
        return 0.0;
    }
    let known = view.known_cities();
    let Some(&(_, _, fort)) = known
        .iter()
        .find(|&&(c, o, _)| o == owner && view.is_fortress_city(c))
    else {
        return 0.0;
    };
    if fort == city {
        return view.levers().target.fortress_bonus;
    }
    let (Some(direct), Some(to_city), Some(on)) = (
        distance(view, from, fort),
        distance(view, from, city),
        distance(view, city, fort),
    ) else {
        return 0.0;
    };
    if to_city + on <= direct + view.levers().target.route_slack && to_city < direct {
        view.levers().target.route_bonus
    } else {
        0.0
    }
}

fn best_enemy_city(
    view: &PlayerView,
    from: Position,
    skip: &[Position],
    memory: &HashMap<Position, (f32, u32)>,
    focus: Option<PlayerId>,
) -> Option<Position> {
    let average = average_strength(view).max(crate::military::LEAST_STRENGTH);
    let cities = view.known_cities();
    let focus = focus.filter(|&f| {
        cities
            .iter()
            .any(|&(_, owner, p)| owner == f && !skip.contains(&p))
    });
    cities
        .into_iter()
        .filter(|(_, owner, p)| !skip.contains(p) && focus.is_none_or(|f| *owner == f))
        .filter(|&(_, owner, _)| crate::attack::may_target(view, owner))
        .filter_map(|(_, owner, p)| {
            let d = distance(view, from, p)? as f32;
            let guess = view.levers().attack.guess;
            let held = memory.get(&p).map_or(guess, |m| m.0 / average);
            Some((
                d + view.levers().target.defence_squares * held
                    - strategic_bonus(view, from, owner, p),
                p,
            ))
        })
        .min_by(|a, b| a.0.rank_cmp(&b.0).then((a.1.y, a.1.x).cmp(&(b.1.y, b.1.x))))
        .map(|(_, p)| p)
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;

    fn min_march() -> usize {
        crate::testworld::shipped()
            .rules
            .ai_strategy
            .attack
            .min_march
    }

    fn march_turns() -> u32 {
        crate::testworld::shipped()
            .rules
            .ai_strategy
            .attack
            .march_turns
    }
    use crate::testworld::{at, feed, game, spawn, COAST_CITY, P0, P1};
    use f4x_core::world::World;
    use f4x_def::half_int::HalfInt;
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn rival_with_a_seat(seat: (u32, u32)) -> Result<Game, Box<dyn std::error::Error>> {
        use f4x_core::wizard::fortress::Fortress;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.make_contact(P0, P1);
        let capital = at(
            crate::testworld::ENEMY_CITY.0,
            crate::testworld::ENEMY_CITY.1,
        );
        let events = w.command(Command::FoundCity {
            owner: P1,
            pos: at(seat.0, seat.1),
            name: "Seat".into(),
            race: w.content().rules.races.id_numbered(8 /* high_men */),
            population: 8,
        });
        assert!(
            !events.iter().any(|e| matches!(e, Event::Rejected(_))),
            "{events:?}"
        );
        w.wizard_mut(P1)
            .ok_or("player 1 is a wizard")?
            .put(Some(Fortress(at(seat.0, seat.1))));
        for p in [capital, at(seat.0, seat.1)] {
            w.explore(P0, p, HalfInt::from_raw(3));
        }
        w.declare_war(P0, P1);
        Ok(w)
    }

    #[test]
    fn the_rivals_fortress_is_taken_before_a_nearer_city() -> TestResult {
        let w = rival_with_a_seat((30, 10))?;
        let here = at(COAST_CITY.0, COAST_CITY.1);
        let pick = best_enemy_city(&PlayerView::new(&w, P0), here, &[], &HashMap::new(), None);
        assert_eq!(pick, Some(at(30, 10)));
        Ok(())
    }

    #[test]
    fn a_wizard_with_a_pact_is_not_marched_on_but_one_at_war_is() {
        use f4x_core::diplomacy::Treaty;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.make_contact(P0, P1);
        let east = at(
            crate::testworld::ENEMY_CITY.0,
            crate::testworld::ENEMY_CITY.1,
        );
        w.explore(P0, east, HalfInt::from_raw(3));
        let here = at(COAST_CITY.0, COAST_CITY.1);
        let pick =
            |w: &World| best_enemy_city(&PlayerView::new(w, P0), here, &[], &HashMap::new(), None);
        assert_eq!(pick(&w), Some(east), "at peace the city is a target");
        w.start_treaty(P0, P1, Treaty::Pact);
        assert_eq!(pick(&w), None, "a pact partner is left alone");
        w.start_treaty(P0, P1, Treaty::None);
        w.declare_war(P0, P1);
        assert_eq!(pick(&w), Some(east));
    }

    fn taken(ai: &Ai, w: &World, units: &[hecs::Entity]) -> usize {
        use crate::roles::Role;
        let view = PlayerView::new(w, P0);
        units
            .iter()
            .filter(|&&u| {
                let s = view.serial_of(u);
                ai.tasks(w).roles.is(s, Role::Muster) || ai.tasks(w).roles.is(s, Role::March)
            })
            .count()
    }

    #[test]
    fn in_the_win_phase_every_free_soldier_is_sent_and_early_only_those_needed() -> TestResult {
        let sent = |turn: u32| -> Result<usize, Box<dyn std::error::Error>> {
            let mut w = rival_with_a_seat((4, 4))?;
            w.set_round(turn);
            let troops = spawn(&mut w, P0, at(5, 9), 113 /* high_men_paladins */, 9);
            w.reveal_map(P0);
            let mut ai = Ai::new(P0);
            crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
            run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
            Ok(taken(&ai, &w, &troops))
        };
        let (early, late) = (sent(1)?, sent(400)?);
        assert_eq!(early, min_march());
        assert!(late > early, "{late} against {early}");
        Ok(())
    }

    #[test]
    fn soldiers_gathering_for_the_campaign_hold_a_muster_until_the_march_leaves() -> TestResult {
        use crate::roles::Role;
        let mut w = rival_with_a_seat((4, 4))?;
        let target = at(4, 4);
        let mut troops = Vec::new();
        for p in [at(9, 9), at(9, 3), at(7, 10), at(10, 9), at(10, 3)] {
            troops.extend(spawn(&mut w, P0, p, 113 /* high_men_paladins */, 1));
        }
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(ai.campaign, Some(target));
        let musters = ai.tasks(&w).roles.musters();
        assert_eq!(musters.len(), 1, "one muster");
        let (_, muster, members) = &musters[0];
        assert_eq!(muster.kind, MusterKind::Campaign);
        assert_eq!(muster.objective, Some(target));
        assert_eq!(
            Some(muster.rally),
            ai.tasks(&w)
                .assemblies
                .iter()
                .find(|a| a.target == target)
                .and_then(|a| a.rally.or(a.beside)),
            "the rally point, or the square beside the target when all arrive together"
        );
        assert_eq!(members.len(), min_march(), "{members:?}");
        let view = PlayerView::new(&w, P0);
        assert!(view.city_at(muster.rally).is_none(), "no city: {muster:?}");
        let (sent, left): (Vec<_>, Vec<_>) = troops
            .iter()
            .copied()
            .partition(|&u| ai.tasks(&w).roles.is(view.serial_of(u), Role::Muster));
        assert_eq!(sent.len(), min_march());
        for u in left {
            assert!(!view.unit_has_order(u), "left alone");
        }
        let rally = muster.rally;
        for &u in &sent {
            w.cheat_move_unit(u, rally);
        }
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(
            ai.tasks(&w).roles.musters().is_empty(),
            "the muster ended: {:?} {:?}",
            ai.tasks(&w).roles.musters(),
            ai.campaign
        );
        assert!(ai.tasks(&w).roles.any(Role::March), "the march left");
        Ok(())
    }

    #[test]
    fn a_force_that_stands_together_marches_at_once() -> TestResult {
        use crate::roles::Role;
        let mut w = rival_with_a_seat((4, 4))?;
        let troops = spawn(&mut w, P0, at(8, 9), 113 /* high_men_paladins */, 3);
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let mut events = Vec::new();
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        let view = PlayerView::new(&w, P0);
        assert!(
            troops.iter().all(|&u| ai
                .tasks(&w)
                .roles
                .objective_of(view.serial_of(u), Role::March)
                == Some(at(4, 4))),
            "{events:?}"
        );
        Ok(())
    }

    #[test]
    fn a_weak_force_at_the_target_gets_more_units() -> TestResult {
        use crate::roles::Role;
        let mut w = rival_with_a_seat((4, 4))?;
        let target = at(4, 4);
        spawn(&mut w, P1, target, 113 /* high_men_paladins */, 3);
        let front = at(5, 5);
        let weak = spawn(&mut w, P0, front, 104 /* high_men_spearmen */, 1);
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let marching = PlayerView::new(&w, P0).serial_of(weak[0]);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(marching, Role::March, Some(target));
        ai.march_target = Some(target);
        ai.march_started = w.round();
        crate::assembly::set_beside(&ai, &mut Seat::new(&mut w, P0), target, front);
        let more = spawn(&mut w, P0, at(8, 9), 113 /* high_men_paladins */, 8);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let mut events = Vec::new();
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        let view = PlayerView::new(&w, P0);
        let sent = more
            .iter()
            .filter(|&&u| {
                ai.tasks(&w)
                    .roles
                    .objective_of(view.serial_of(u), Role::March)
                    == Some(target)
            })
            .count();
        assert!(sent > 0, "{events:?} {:?}", ai.tasks(&w).roles);
        assert!(sent < w.max_battle_side(), "one battle party");
        Ok(())
    }

    #[test]
    fn hurt_soldiers_are_kept_out_of_the_muster() -> TestResult {
        use crate::roles::Role;
        let mut w = rival_with_a_seat((4, 4))?;
        let troops = spawn(&mut w, P0, at(5, 9), 113 /* high_men_paladins */, 6);
        let (hurt, healthy) = troops.split_at(3);
        for &u in hurt {
            let (_, max) = PlayerView::new(&w, P0).unit_hits(u);
            w.scenario_set_hurt(u, max * 4 / 5); // damage taken
        }
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let view = PlayerView::new(&w, P0);
        for &u in hurt {
            assert!(crate::recover::needs_rest(&view, u));
            assert!(
                !ai.tasks(&w).roles.is(view.serial_of(u), Role::Muster),
                "hurt unit mustered"
            );
            assert!(
                !ai.tasks(&w).roles.is(view.serial_of(u), Role::March),
                "hurt unit marched"
            );
        }
        assert_eq!(
            taken(&ai, &w, healthy),
            min_march(),
            "the healthy ones are sent"
        );
        Ok(())
    }

    #[test]
    fn after_a_capture_the_marching_units_stay_put_and_are_available() -> TestResult {
        use crate::roles::Role;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        w.make_contact(P0, P1);
        let town = at(4, 4);
        let events = w.command(Command::FoundCity {
            owner: P1,
            pos: town,
            name: "Town".into(),
            race: w.content().rules.races.id_numbered(8 /* high_men */),
            population: 8,
        });
        assert!(
            !events.iter().any(|e| matches!(e, Event::Rejected(_))),
            "{events:?}"
        );
        w.explore(P0, town, HalfInt::from_raw(3));
        w.declare_war(P0, P1);
        let capital = at(COAST_CITY.0, COAST_CITY.1);
        let tile = w.max_tile();
        let troops = spawn(&mut w, P0, capital, 113 /* high_men_paladins */, tile);
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(ai.campaign, Some(town));
        assert!(ai.tasks(&w).roles.any(Role::March), "the march left");
        let city = w
            .economy()
            .cities_of(P1)
            .into_iter()
            .find(|&(_, p)| p == town)
            .ok_or("the town is a city of P1")?
            .0;
        w.conquer_city(city, P0, 0);
        w.explore(P0, town, HalfInt::from_raw(3));
        let before: Vec<_> = {
            let view = PlayerView::new(&w, P0);
            troops.iter().map(|&u| view.own_position(u)).collect()
        };
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_ne!(ai.campaign, Some(town), "the taken town is no target");
        assert!(!ai.tasks(&w).roles.any(Role::March), "the march is over");
        assert!(ai.tasks(&w).roles.musters().is_empty());
        let view = PlayerView::new(&w, P0);
        for (&u, was) in troops.iter().zip(before) {
            assert_eq!(view.own_position(u), was, "stays where it stands");
            assert!(
                !ai.tasks(&w).roles.has_role(view.serial_of(u)),
                "no task: {:?}",
                ai.tasks(&w).roles.role_of(view.serial_of(u))
            );
        }
        Ok(())
    }

    fn besieged(war: bool) -> (Game, Vec<hecs::Entity>) {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, at(10, 6), 104 /* high_men_spearmen */, 1);
        spawn(&mut w, P1, at(8, 6), 105 /* high_men_swordsmen */, 4);
        let spare = spawn(&mut w, P0, at(6, 3), 105 /* high_men_swordsmen */, 3);
        w.make_contact(P0, P1);
        if war {
            w.declare_war(P0, P1);
        }
        (w, spare)
    }

    #[test]
    fn a_city_with_a_stronger_enemy_stack_near_calls_in_the_troops_and_asks_for_more() {
        let (mut w, spare) = besieged(true);
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        crate::dispatch::run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(ai.threatened, vec![at(10, 6)], "{events:?}");
        let view = PlayerView::new(&w, P0);
        assert!(
            spare.iter().all(|&u| view.unit_has_order(u)),
            "the spare troops are on their way: {events:?}"
        );
    }

    #[test]
    fn at_peace_the_same_stack_is_no_threat() {
        let (mut w, spare) = besieged(false);
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert!(ai.threatened.is_empty());
        let _ = spare;
        assert!(
            !ai.tasks(&w).roles.any(crate::roles::Role::March)
                && !ai.tasks(&w).roles.any(crate::roles::Role::Raid)
        );
    }

    #[test]
    fn the_force_wanted_grows_with_the_garrison_the_ai_remembers_in_the_target() {
        let (w, _) = besieged(true);
        let view = PlayerView::new(&w, P0);
        let target = at(2, 12);
        let none = HashMap::new();
        let weak = HashMap::from([(target, (1.0, 1))]);
        let strong = HashMap::from([(target, (average_strength(&view) * 9.0, 1))]);
        let wanted = |m: &HashMap<_, _>| {
            crate::war_plan::units_for(&view, crate::war_plan::strength_wanted(&view, m, 2, target))
        };
        let least = view.levers().attack.min_march;
        assert_eq!(wanted(&weak), least, "the fewest a march starts with");
        assert!(wanted(&none) >= least);
        assert!(
            wanted(&strong) > wanted(&none),
            "{} {}",
            wanted(&strong),
            wanted(&none)
        );
        assert!(
            wanted(&strong)
                <= crate::testworld::shipped()
                    .rules
                    .ai_strategy
                    .target
                    .max_force
        );
        assert!(wanted(&strong) <= view.max_battle_side());
    }

    #[test]
    fn the_march_is_one_stack_from_the_rally_square_and_the_rest_stay_available() -> TestResult {
        use crate::roles::Role;
        let mut w = rival_with_a_seat((4, 4))?;
        let capital = at(COAST_CITY.0, COAST_CITY.1);
        let (max, tile) = (w.max_battle_side(), w.max_tile());
        let stack = spawn(&mut w, P0, capital, 113 /* high_men_paladins */, tile);
        let beside = spawn(&mut w, P0, at(COAST_CITY.0 - 1, COAST_CITY.1), 113, 2);
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let view = PlayerView::new(&w, P0);
        let marching: Vec<_> = stack
            .iter()
            .chain(&beside)
            .copied()
            .filter(|&u| ai.tasks(&w).roles.is(view.serial_of(u), Role::March))
            .collect();
        assert!(!marching.is_empty(), "the march left");
        assert!(marching.len() <= max);
        let ahead = ai.campaign;
        assert!(ahead.is_some());
        assert!(marching.iter().all(|&u| ai
            .tasks(&w)
            .roles
            .objective_of(view.serial_of(u), Role::March)
            == ahead));
        assert!(marching.iter().all(|&u| ai
            .tasks(&w)
            .roles
            .target_of(view.serial_of(u), Role::March)
            .zip(ahead)
            .is_some_and(|(from, target)| view.distance(from, target) == Some(1))));
        let squares: std::collections::HashSet<_> = marching
            .iter()
            .filter_map(|&u| view.unit_destination(u))
            .collect();
        assert_eq!(squares.len(), 1, "one square: {squares:?}");
        assert!(
            marching.iter().all(|u| stack.contains(u)),
            "only the rally square's units march"
        );
        Ok(())
    }

    #[test]
    fn an_army_with_nothing_to_walk_to_crosses_by_an_open_tower_to_a_city_on_the_other_plane(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use crate::testworld::spawn_tower;
        use f4x_core::map::Plane;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let tower = at(8, 6);
        spawn_tower(&mut w, tower, false)?;
        let on_myrror = |p: Position| Position {
            plane: Plane::Myrror,
            ..p
        };
        let far_city = on_myrror(at(28, 7));
        w.command(Command::FoundCity {
            owner: P1,
            pos: far_city,
            name: "Farport".into(),
            race: None,
            population: 3,
        });
        for p in [tower, on_myrror(tower), far_city, at(28, 6)] {
            w.explore(P0, p, HalfInt::from_raw(3));
        }
        let troops = spawn(
            &mut w,
            P0,
            at(COAST_CITY.0, COAST_CITY.1),
            104, /* high_men_spearmen */
            6,
        );
        crate::testworld::set_moves(&mut w, &troops, 1);
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(ai.crossing, Some(tower), "{events:?}");
        assert_eq!(ai.campaign, Some(far_city));
        assert!(
            troops
                .iter()
                .any(|&u| PlayerView::new(&w, P0).unit_has_order(u)),
            "the troops walk to the tower"
        );
        let party = spawn(&mut w, P0, tower, 104 /* high_men_spearmen */, 4);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert!(
            party
                .iter()
                .any(|&u| w.units().unit_position(u).map(|p| p.plane) == Some(Plane::Myrror)),
            "{events:?}"
        );
        Ok(())
    }

    #[test]
    fn a_crossing_to_a_rivals_city_declares_war_first() -> Result<(), Box<dyn std::error::Error>> {
        use crate::testworld::spawn_tower;
        use f4x_core::map::Plane;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let tower = at(8, 6);
        spawn_tower(&mut w, tower, false)?;
        let on_myrror = |p: Position| Position {
            plane: Plane::Myrror,
            ..p
        };
        let far_city = on_myrror(at(28, 7));
        w.command(Command::FoundCity {
            owner: P1,
            pos: far_city,
            name: "Farport".into(),
            race: None,
            population: 3,
        });
        for p in [tower, on_myrror(tower), far_city, at(28, 6)] {
            w.explore(P0, p, HalfInt::from_raw(3));
        }
        spawn(&mut w, P0, at(COAST_CITY.0, COAST_CITY.1), 104, 6);
        w.make_contact(P0, P1);
        assert_ne!(w.treaty(P0, P1), f4x_core::diplomacy::Treaty::War);
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(ai.crossing, Some(tower), "{events:?}");
        assert_eq!(w.treaty(P0, P1), f4x_core::diplomacy::Treaty::War);
        Ok(())
    }

    /// A rival's stack in the nearest tower is on both planes (the original's `in_tower`).
    #[test]
    fn a_tower_held_by_a_rival_is_walked_onto_and_fought() -> Result<(), Box<dyn std::error::Error>>
    {
        use crate::testworld::spawn_tower;
        use f4x_core::map::Plane;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let near = at(8, 6);
        spawn_tower(&mut w, near, false)?;
        let on_myrror = |p: Position| Position {
            plane: Plane::Myrror,
            ..p
        };
        let far_city = on_myrror(at(28, 7));
        w.command(Command::FoundCity {
            owner: P1,
            pos: far_city,
            name: "Farport".into(),
            race: None,
            population: 3,
        });
        for p in [near, on_myrror(near), far_city, at(28, 6)] {
            w.explore(P0, p, HalfInt::from_raw(3));
        }
        let holder = spawn(
            &mut w,
            P1,
            on_myrror(near),
            104, /* high_men_spearmen */
            1,
        );
        let troops = spawn(&mut w, P0, at(COAST_CITY.0, COAST_CITY.1), 104, 6);
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(
            ai.crossing,
            Some(near),
            "the tower is not set aside: {events:?}"
        );
        let mover = spawn(&mut w, P0, at(7, 6), 104 /* high_men_spearmen */, 1)[0];
        assert!(!troops.is_empty());
        match w.economy().plan_step(&[mover], near) {
            Ok((_, f4x_core::unit::movement::Entry::Hostile(found))) => assert_eq!(found, holder),
            other => panic!("the holder is not met: {other:?}"),
        }
        Ok(())
    }

    #[test]
    fn shadow_demons_shift_to_the_plane_of_the_campaign_by_themselves(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use f4x_core::map::Plane;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let far_city = Position {
            plane: Plane::Myrror,
            ..at(28, 7)
        };
        w.command(Command::FoundCity {
            owner: P1,
            pos: far_city,
            name: "Farport".into(),
            race: None,
            population: 3,
        });
        w.explore(P0, far_city, HalfInt::from_raw(3));
        w.cheat_learn_spell(P0, f4x_def::rules::SpellId::new(131 /* plane_shift */));
        w.treasury_mut(P0).ok_or("a treasury")?.mana = HalfInt::from_int(5_000);
        w.wizard_mut(P0)
            .ok_or("a wizard")?
            .get_mut::<f4x_core::wizard::sheet::Skill>()
            .left = 500;
        let demons = spawn(
            &mut w,
            P0,
            at(COAST_CITY.0, COAST_CITY.1),
            171, /* shadow_demons */
            12,
        );
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        let shifted = demons
            .iter()
            .filter(|&&u| w.units().unit_position(u).map(|p| p.plane) == Some(Plane::Myrror))
            .count();
        assert!(shifted > 0, "{events:?} {:?}", ai.campaign);
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, f4x_core::world::Event::PlaneShifted { .. })),
            "no spell was cast: {events:?}"
        );
        Ok(())
    }

    #[test]
    fn a_wizard_with_plane_shift_carries_the_army_to_a_city_on_the_other_plane(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use f4x_core::map::Plane;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let far_city = Position {
            plane: Plane::Myrror,
            ..at(28, 7)
        };
        w.command(Command::FoundCity {
            owner: P1,
            pos: far_city,
            name: "Farport".into(),
            race: None,
            population: 3,
        });
        w.explore(P0, far_city, HalfInt::from_raw(3));
        w.cheat_learn_spell(P0, f4x_def::rules::SpellId::new(131 /* plane_shift */));
        w.treasury_mut(P0).ok_or("a treasury")?.mana = HalfInt::from_int(5_000);
        w.wizard_mut(P0)
            .ok_or("a wizard")?
            .get_mut::<f4x_core::wizard::sheet::Skill>()
            .left = 500;
        let troops = spawn(
            &mut w,
            P0,
            at(COAST_CITY.0, COAST_CITY.1),
            104, /* high_men_spearmen */
            12,
        );
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(ai.campaign, Some(far_city), "{events:?}");
        let square = ai.crossing.ok_or("a square to cross by")?;
        assert!(
            PlayerView::new(&w, P0).city_at(square).is_none(),
            "no city: {square:?}"
        );
        assert_eq!(square.plane, Plane::Arcanus);
        for _ in 0..30 {
            run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            crate::wizardry::run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            if events
                .iter()
                .any(|e| matches!(e, f4x_core::world::Event::PlaneShifted { .. }))
            {
                break;
            }
            w.play_round();
        }
        let shifted = troops
            .iter()
            .filter(|&&u| w.units().unit_position(u).map(|p| p.plane) == Some(Plane::Myrror))
            .count();
        assert!(shifted >= 6, "{shifted} crossed: {events:?}");
        Ok(())
    }

    #[test]
    fn a_march_to_a_target_far_from_the_cities_is_not_called_off_on_the_way() -> TestResult {
        use crate::roles::Role;
        let mut w = rival_with_a_seat((4, 4))?;
        let capital = at(COAST_CITY.0, COAST_CITY.1);
        let tile = w.max_tile();
        spawn(&mut w, P0, capital, 113 /* high_men_paladins */, tile);
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(ai.tasks(&w).roles.any(Role::March), "the march left");
        let target = ai.campaign.ok_or("a campaign")?;
        let trip = distance(&PlayerView::new(&w, P0), capital, target).ok_or("a way")?;
        assert!(trip > 3, "the target is far from the rally: {trip}");
        ai.march_started = w.round();
        for _ in 0..=march_turns() {
            w.play_round();
        }
        let mut events = Vec::new();
        ai.march_started = w.round() - (march_turns() + 1);
        let before = events.len();
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert!(
            !events[before..]
                .iter()
                .any(|e| matches!(e, Event::MarchCalledOff { .. })),
            "{events:?}"
        );
        Ok(())
    }

    #[test]
    fn a_march_to_a_far_target_gets_the_walk_on_top_of_the_usual_time() {
        assert!(!march_called_off(
            100 + march_turns(),
            100,
            0,
            march_turns()
        ));
        assert!(march_called_off(
            100 + march_turns() + 1,
            100,
            0,
            march_turns()
        ));
        assert!(!march_called_off(
            100 + march_turns() + 30,
            100,
            30,
            march_turns()
        ));
        assert!(march_called_off(
            100 + march_turns() + 31,
            100,
            30,
            march_turns()
        ));
        assert!(!march_called_off(5, 100, 0, march_turns()));
    }

    fn landing_world(n: usize) -> Result<(Game, Ai), Box<dyn std::error::Error>> {
        use crate::testworld::{build, ENEMY_CITY};
        let mut w = game(COAST_CITY, 8 /* high_men */);
        build(
            &mut w,
            at(COAST_CITY.0, COAST_CITY.1),
            &[
                9,  /* ship_wrights_guild */
                12, /* sawmill */
                10, /* ship_yard */
            ],
        );
        w.reveal_map(P0);
        w.make_contact(P0, P1);
        w.treasury_mut(P0).ok_or("a treasury")?.gold = HalfInt::from_int(1_000_000);
        spawn(
            &mut w,
            P0,
            at(COAST_CITY.0, COAST_CITY.1),
            36, /* galley */
            1,
        );
        let keep =
            crate::view::garrison_wanted(&PlayerView::new(&w, P0), at(COAST_CITY.0, COAST_CITY.1));
        spawn(
            &mut w,
            P0,
            at(COAST_CITY.0, COAST_CITY.1),
            113, /* high_men_paladins */
            n + keep,
        );
        w.balance_farmers(P0);
        let mut ai = Ai::new(P0);
        ai.unreachable.push(at(ENEMY_CITY.0, ENEMY_CITY.1));
        Ok((w, ai))
    }

    #[test]
    fn the_army_is_tagged_for_a_ship_to_the_landing_site_and_the_war_is_declared() -> TestResult {
        use crate::roles::Crossing;
        let (mut w, mut ai) = landing_world(6)?;
        assert_ne!(w.treaty(P0, P1), f4x_core::diplomacy::Treaty::War);
        for _ in 0..3 {
            crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
            crate::naval::run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
            run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        }
        assert_eq!(w.treaty(P0, P1), f4x_core::diplomacy::Treaty::War);
        let tagged = ai.tasks(&w).roles.needing(Crossing::Sea);
        assert!(tagged.len() >= min_march(), "{:?}", ai.tasks(&w).roles);
        let land = ai.naval.ok_or("a landing")?.land;
        assert!(tagged
            .iter()
            .all(|&(s, to)| to == land && ai.tasks(&w).roles.in_muster(s, MusterKind::Campaign)));
        Ok(())
    }

    #[test]
    fn a_pact_stops_the_landing_before_the_army_is_tagged() -> TestResult {
        use crate::roles::Crossing;
        let (mut w, mut ai) = landing_world(6)?;
        w.start_treaty(P0, P1, f4x_core::diplomacy::Treaty::Pact);
        for _ in 0..3 {
            crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
            crate::naval::run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
            run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        }
        assert!(ai.tasks(&w).roles.needing(Crossing::Sea).is_empty());
        assert_eq!(w.treaty(P0, P1), f4x_core::diplomacy::Treaty::Pact);
        Ok(())
    }

    #[test]
    fn the_army_is_carried_across_the_sea_and_lands_beside_the_city() -> TestResult {
        use crate::testworld::ENEMY_CITY;
        let (mut w, mut ai) = landing_world(6)?;
        let enemy = at(ENEMY_CITY.0, ENEMY_CITY.1);
        let theirs = w
            .economy()
            .cities_of(P1)
            .first()
            .ok_or("the enemy has a city")?
            .0;
        let mut landed = false;
        for _ in 0..60 {
            let mut events = Vec::new();
            w.balance_farmers(P0);
            crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
            crate::dispatch::revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            crate::naval::run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            crate::pickup::run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            w.play_round();
            let view = PlayerView::new(&w, P0);
            landed = view.my_units().into_iter().any(|u| {
                is_fighter(&view, u)
                    && view.own_position(u).is_some_and(|p| {
                        p.x >= 26 && distance(&view, p, enemy).is_some_and(|d| d <= 3)
                    })
            });
            if landed {
                break;
            }
        }
        assert!(
            landed,
            "no soldier came ashore near the enemy city: {:?}",
            ai.tasks(&w).roles
        );
        for _ in 0..20 {
            if w.economy().city_owner(theirs) != Some(P1) {
                break;
            }
            let mut events = Vec::new();
            w.balance_farmers(P0);
            crate::dispatch::run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            w.play_round();
        }
        assert_ne!(
            w.economy().city_owner(theirs),
            Some(P1),
            "the army ashore did not attack: {:?}",
            ai.tasks(&w).roles
        );
        Ok(())
    }

    #[test]
    fn the_army_is_carried_across_the_sea_to_a_guarded_tower() -> TestResult {
        use crate::testworld::{build, spawn_tower};
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let port = at(COAST_CITY.0, COAST_CITY.1);
        build(&mut w, port, &[12, 15, 13]);
        let tower = at(33, 9);
        spawn_tower(&mut w, tower, true)?;
        w.explore(P0, tower, HalfInt::from_raw(5));
        for (x, y) in [
            (10, 6),
            (14, 8),
            (17, 11),
            (20, 13),
            (23, 13),
            (26, 13),
            (29, 13),
            (31, 11),
        ] {
            w.explore(P0, at(x, y), HalfInt::from_int(3));
        }
        w.treasury_mut(P0).ok_or("a treasury")?.gold = HalfInt::from_int(1_000_000);
        spawn(&mut w, P0, port, 36 /* galley */, 1);
        let keep = crate::view::garrison_wanted(&PlayerView::new(&w, P0), port);
        let side = w.max_battle_side();
        spawn(
            &mut w,
            P0,
            port,
            113, /* high_men_paladins */
            side + keep,
        );
        feed(&mut w, port);
        let mut ai = Ai::new(P0);
        let mut landed = false;
        for _ in 0..60 {
            let mut events = Vec::new();
            feed(&mut w, port);
            crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
            crate::dispatch::revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            crate::naval::run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            crate::pickup::run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            w.play_round();
            let view = PlayerView::new(&w, P0);
            landed = view.my_units().into_iter().any(|u| {
                is_fighter(&view, u)
                    && view
                        .own_position(u)
                        .is_some_and(|p| distance(&view, p, tower).is_some_and(|d| d <= 2))
            });
            if landed {
                break;
            }
        }
        assert!(
            landed,
            "no soldier came ashore at the tower: {:?}",
            ai.tasks(&w).roles
        );
        Ok(())
    }
}
