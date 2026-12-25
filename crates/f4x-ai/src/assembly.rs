//! Gathering a force (`docs/ai-design.md` 4).

use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::unit::movement::MoveError;
use f4x_core::unit::travel::{Travel, Trip};
use f4x_core::world::serial::Serial;
use f4x_core::world::{Event, Rejection};
use f4x_master::Seat;

use crate::roles::{MusterKind, Role};
use crate::view::distance;
use crate::{Ai, SendError};
use f4x_core::unit::task::{Assembly, Tasks};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MarchError {
    NoUnits,
    NoOpenSquare,
    Unreachable,
    NoWay,
    Refused(MoveError),
}

pub(crate) fn send(
    ai: &Ai,
    game: &mut Seat,
    units: &[hecs::Entity],
    square: Position,
    events: &mut Vec<Event>,
) -> Result<(), MarchError> {
    let from = units
        .first()
        .and_then(|&u| game.view().own_position(u))
        .ok_or(MarchError::NoUnits)?;
    if from == square {
        return Ok(());
    }
    match ai.try_walk(game, units.to_vec(), events) {
        Ok(()) => Ok(()),
        Err(SendError::Rejected(Rejection::Move(why)) | SendError::Stopped(why)) => {
            Err(MarchError::Refused(why))
        }
        Err(SendError::Rejected(Rejection::NoPath(_))) => Err(MarchError::NoWay),
        Err(_) => Err(MarchError::Unreachable),
    }
}

pub(crate) fn by_square(
    view: &PlayerView,
    units: &[hecs::Entity],
) -> Vec<(Position, Vec<hecs::Entity>)> {
    let mut found: Vec<(Position, Vec<hecs::Entity>)> = Vec::new();
    for &u in units {
        let Some(p) = view.own_position(u) else {
            continue;
        };
        match found.iter_mut().find(|(q, _)| *q == p) {
            Some((_, list)) => list.push(u),
            None => found.push((p, vec![u])),
        }
    }
    found
}

fn force_for(view: &PlayerView, target: Position, units: &[hecs::Entity]) -> Vec<hecs::Entity> {
    let mut force = units.to_vec();
    let tasks = view.tasks();
    for u in view.my_units() {
        let s = view.serial_of(u);
        let bound = [Role::March, Role::Raid, Role::Perimeter]
            .into_iter()
            .any(|r| tasks.roles.objective_of(s, r) == Some(target))
            || tasks
                .roles
                .muster_of(s)
                .is_some_and(|(_, m)| m.objective == Some(target));
        if bound && !force.contains(&u) {
            force.push(u);
        }
    }
    force
}

fn open(view: &PlayerView, square: Position, force: &[hecs::Entity]) -> bool {
    if view.hostile_at(square).is_some_and(|u| !u.is_empty())
        || view.city_at(square).is_some()
        || view.has_lair(square)
        || view.towers().iter().any(|&(p, _)| p == square)
    {
        return false;
    }
    let others = view
        .known_army_at(square)
        .into_iter()
        .filter(|u| !force.contains(u))
        .count();
    others + force.len().min(view.max_tile()) <= view.max_tile()
}

fn record(ai: &Ai, game: &mut Seat, target: Position, change: impl FnOnce(&mut Assembly)) {
    let mut assembly = ai
        .tasks(game)
        .assemblies
        .iter()
        .find(|a| a.target == target)
        .copied()
        .unwrap_or(Assembly {
            target,
            beside: None,
            rally: None,
        });
    change(&mut assembly);
    ai.write(game).set_assembly(assembly);
}

pub(crate) fn rally_of(tasks: &Tasks, target: Position) -> Option<Position> {
    tasks
        .assemblies
        .iter()
        .find(|a| a.target == target)
        .and_then(|a| a.rally)
}

pub(crate) fn set_beside(ai: &Ai, game: &mut Seat, target: Position, square: Position) {
    record(ai, game, target, |a| a.beside = Some(square));
}

pub(crate) fn tidy(ai: &Ai, game: &mut Seat) {
    let gone: Vec<Position> = {
        let tasks = ai.tasks(game);
        let mut live: Vec<Position> = ai.operations();
        for role in [Role::March, Role::Raid, Role::Perimeter] {
            live.extend(tasks.roles.objectives(role));
        }
        live.extend(
            tasks
                .roles
                .musters()
                .into_iter()
                .filter_map(|m| m.1.objective),
        );
        tasks
            .assemblies
            .iter()
            .map(|a| a.target)
            .filter(|t| !live.contains(t))
            .collect()
    };
    ai.write(game).drop_assemblies(gone);
}

pub(crate) fn beside(
    ai: &mut Ai,
    game: &mut Seat,
    travel: &mut Travel,
    target: Position,
    units: &[hecs::Entity],
) -> Result<Position, MarchError> {
    beside_skipping(ai, game, travel, target, units, &[])
}

fn beside_skipping(
    ai: &mut Ai,
    game: &mut Seat,
    travel: &mut Travel,
    target: Position,
    units: &[hecs::Entity],
    full: &[Position],
) -> Result<Position, MarchError> {
    if units.is_empty() {
        return Err(MarchError::NoUnits);
    }
    let stored = ai
        .tasks(game)
        .assemblies
        .iter()
        .find(|a| a.target == target)
        .and_then(|a| a.beside);
    let view = game.view();
    let force = force_for(&view, target, units);
    if let Some(square) = stored.filter(|&s| !full.contains(&s) && open(&view, s, &force)) {
        return Ok(square);
    }
    let mut candidates: Vec<Position> = crate::military::neighbours(&view, target)
        .into_iter()
        .filter(|&p| !full.contains(&p) && open(&view, p, &force))
        .collect();
    if candidates.is_empty() {
        return Err(MarchError::NoOpenSquare);
    }
    if !travel.any_gets_to(&view, units, &candidates) {
        return Err(MarchError::Unreachable);
    }
    let slowest = units
        .iter()
        .filter_map(|&u| Some((travel.trip(&view, &[u], target)?, view.serial_of(u))))
        .max_by_key(|(trip, serial)| (trip.turns, std::cmp::Reverse(*serial)))
        .map(|(trip, _)| trip);
    let wanted = stored.filter(|s| !full.contains(s)).or_else(|| {
        slowest
            .as_ref()
            .and_then(|t| t.way.iter().rev().nth(1))
            .map(|&(p, _)| p)
    });
    let from = view.own_position(units[0]).unwrap_or(target);
    let near = wanted.unwrap_or(from);
    candidates.sort_by_key(|&p| (distance(&view, near, p), p.y, p.x));
    let able: Vec<hecs::Entity> = units
        .iter()
        .copied()
        .filter(|&u| travel.trip(&view, &[u], target).is_some())
        .collect();
    let asked = if able.is_empty() { units } else { &able };
    let mut some = None;
    let mut chosen = None;
    for &square in &candidates {
        let reached = asked
            .iter()
            .filter(|&&u| {
                view.own_position(u) == Some(square) || travel.trip(&view, &[u], square).is_some()
            })
            .count();
        if reached == asked.len() {
            chosen = Some(square);
            break;
        }
        if reached > 0 && some.is_none() {
            some = Some(square);
        }
    }
    let square = chosen.or(some).ok_or(MarchError::Unreachable)?;
    record(ai, game, target, |a| a.beside = Some(square));
    Ok(square)
}

pub(crate) fn rally(
    ai: &mut Ai,
    game: &mut Seat,
    travel: &mut Travel,
    target: Position,
    beside: Position,
    units: &[hecs::Entity],
) -> Option<Position> {
    let stored = rally_of(&ai.tasks(game), target);
    let view = game.view();
    let force = force_for(&view, target, units);
    let usable = |view: &PlayerView, p: Position| {
        distance(view, p, target).is_none_or(|d| d > 1) && open(view, p, &force)
    };
    if let Some(point) = stored.filter(|&p| usable(&view, p)) {
        return Some(point);
    }
    let trips: Vec<(Trip, hecs::Entity)> = units
        .iter()
        .filter_map(|&u| Some((travel.trip(&view, &[u], beside)?, u)))
        .collect();
    let (slowest, last) = trips
        .iter()
        .max_by_key(|(trip, u)| (trip.turns, std::cmp::Reverse(view.serial_of(*u))))?;
    let point = slowest.way.iter().find_map(|&(square, by)| {
        let all_there = usable(&view, square)
            && trips.iter().filter(|(_, u)| u != last).all(|&(_, u)| {
                view.own_position(u) == Some(square)
                    || travel
                        .trip(&view, &[u], square)
                        .is_some_and(|t| t.turns <= by)
            });
        all_there.then_some(square)
    });
    record(ai, game, target, |a| a.rally = point);
    point
}

pub(crate) fn march(
    ai: &mut Ai,
    game: &mut Seat,
    role: Role,
    units: &[hecs::Entity],
    target: Position,
    events: &mut Vec<Event>,
) -> Result<(), MarchError> {
    let mut travel = Travel::of(&game.view(), ai.crossing);
    let mut full: Vec<Position> = Vec::new();
    let mut newly_all: Vec<Serial> = Vec::new();
    loop {
        let square = match beside_skipping(ai, game, &mut travel, target, units, &full) {
            Ok(square) => square,
            Err(why) => {
                ai.write(game).release_many(&newly_all, role);
                return Err(why);
            }
        };
        let (newly, holders) = take(ai, game, role, units, square, target);
        newly_all.extend(newly);
        let groups = by_square(&game.view(), &holders);
        let mut sent = false;
        let mut refused = None;
        for (at, group) in groups {
            if at == square {
                sent = true;
                continue;
            }
            match send(ai, game, &group, square, events) {
                Ok(()) => sent = true,
                Err(why) => refused = refused.or(Some(why)),
            }
        }
        match refused {
            Some(MarchError::Refused(MoveError::StackFull)) if !sent => {
                full.push(square);
            }
            Some(why) if !sent => {
                ai.write(game).release_many(&newly_all, role);
                return Err(why);
            }
            _ => return Ok(()),
        }
    }
}

pub(crate) fn take(
    ai: &Ai,
    game: &mut Seat,
    role: Role,
    units: &[hecs::Entity],
    square: Position,
    target: Position,
) -> (Vec<Serial>, Vec<hecs::Entity>) {
    let serials: Vec<(hecs::Entity, Serial)> = {
        let view = game.view();
        units.iter().map(|&u| (u, view.serial_of(u))).collect()
    };
    let (mut newly, mut holders) = (Vec::new(), Vec::new());
    for (unit, serial) in serials {
        let held = ai.tasks(game).roles.is(serial, role);
        if ai.write(game).claim(serial, role, None).is_err() {
            continue;
        }
        ai.write(game).stage(serial, role, Some(square), target);
        if !held {
            newly.push(serial);
        }
        holders.push(unit);
    }
    (newly, holders)
}

pub(crate) fn march_detail(view: &PlayerView, units: &[hecs::Entity], target: Position) -> String {
    let squares: Vec<String> = crate::military::neighbours(view, target)
        .into_iter()
        .filter(|&p| !view.known_army_at(p).is_empty())
        .map(|p| format!("({}, {}) holds {}", p.x, p.y, view.known_army_at(p).len()))
        .collect();
    format!(
        "party of {} to ({}, {}), room for {} on a square; beside it: {}",
        units.len(),
        target.x,
        target.y,
        view.max_tile(),
        if squares.is_empty() {
            "no square with units".to_string()
        } else {
            squares.join(", ")
        }
    )
}

pub(crate) fn end_campaign_musters(ai: &Ai, game: &mut Seat, target: Position) {
    let musters = ai.tasks(game).roles.musters();
    for (id, muster, _) in musters {
        if muster.kind == MusterKind::Campaign && muster.objective == Some(target) {
            ai.write(game).end_muster(id);
        }
    }
}

pub(crate) fn campaign_muster(
    ai: &Ai,
    game: &mut Seat,
    target: Position,
    rally: Position,
    rallies: &[Position],
    members: &[f4x_core::world::serial::Serial],
) {
    let mut standing = None;
    let musters = ai.tasks(game).roles.musters();
    for (id, muster, _) in musters {
        if muster.kind != MusterKind::Campaign {
            continue;
        }
        let other = muster.objective != Some(target);
        if other
            && muster
                .objective
                .is_some_and(|o| ai.operations().contains(&o))
        {
            continue;
        }
        if other || !rallies.contains(&muster.rally) {
            ai.write(game).end_muster(id);
        } else if muster.rally == rally {
            standing = Some(id);
        }
    }
    match standing {
        Some(id) => {
            ai.write(game).join_muster(id, members);
        }
        None => {
            ai.write(game)
                .begin_muster(MusterKind::Campaign, rally, Some(target), members);
        }
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, spawn_site, COAST_CITY, INLAND_CITY, P0};
    use f4x_core::world::{Command, World};
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn target() -> Position {
        at(4, 4)
    }

    fn world() -> Result<Game, Box<dyn std::error::Error>> {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        spawn_site(&mut w, target(), Vec::new(), Vec::new())?;
        Ok(w)
    }

    fn turns(ai: &Ai, w: &World, unit: hecs::Entity, to: Position) -> Option<Trip> {
        Travel::new(w, ai.player, ai.crossing).trip(&PlayerView::new(w, P0), &[unit], to)
    }

    fn earth_gates(w: &mut World, at_squares: &[Position]) -> TestResult {
        for &p in at_squares {
            let city = w.economy().city_at(p).ok_or("a city")?;
            w.scenario_enchant_city(city, f4x_def::rules::SpellId::new(36 /* earth_gate */), P0);
        }
        Ok(())
    }

    #[test]
    fn the_rally_point_lies_on_the_way_of_the_last_to_arrive_and_is_no_city() -> TestResult {
        let mut w = world()?;
        let far = spawn(&mut w, P0, at(10, 10), 113 /* high_men_paladins */, 1)[0];
        let mut units = spawn(&mut w, P0, at(10, 3), 113 /* high_men_paladins */, 1);
        units.extend(spawn(
            &mut w,
            P0,
            at(7, 9),
            113, /* high_men_paladins */
            1,
        ));
        units.push(far);
        let mut ai = Ai::new(P0);
        let mut travel = Travel::new(&w, ai.player, ai.crossing);
        let square = beside(
            &mut ai,
            &mut Seat::new(&mut w, P0),
            &mut travel,
            target(),
            &units,
        )
        .map_err(|e| format!("{e:?}"))?;
        let point = rally(
            &mut ai,
            &mut Seat::new(&mut w, P0),
            &mut travel,
            target(),
            square,
            &units,
        )
        .ok_or("a point")?;
        let view = PlayerView::new(&w, P0);
        let slowest = units
            .iter()
            .filter_map(|&u| Some((turns(&ai, &w, u, square)?, u)))
            .max_by_key(|(t, u)| (t.turns, std::cmp::Reverse(view.serial_of(*u))))
            .ok_or("a slowest unit")?;
        assert_eq!(slowest.1, far, "the far one arrives last");
        let by = slowest
            .0
            .way
            .iter()
            .find(|w| w.0 == point)
            .ok_or("the point is on its way")?
            .1;
        for &u in &units {
            let there = turns(&ai, &w, u, point).map_or(0, |t| t.turns);
            assert!(u == far || there <= by, "{there} turns against {by}");
        }
        assert!(view.city_at(point).is_none());
        assert!(distance(&view, point, target()).is_some_and(|d| d > 1));
        assert_eq!(rally_of(&ai.tasks(&w), target()), Some(point), "it is kept");
        let more = spawn(&mut w, P0, at(3, 9), 113 /* high_men_paladins */, 1);
        let mut travel = Travel::new(&w, ai.player, ai.crossing);
        assert_eq!(
            rally(
                &mut ai,
                &mut Seat::new(&mut w, P0),
                &mut travel,
                target(),
                square,
                &more
            ),
            Some(point)
        );
        let full = w.max_tile();
        spawn(&mut w, P0, point, 104 /* high_men_spearmen */, full);
        let mut travel = Travel::new(&w, ai.player, ai.crossing);
        assert_ne!(
            rally(
                &mut ai,
                &mut Seat::new(&mut w, P0),
                &mut travel,
                target(),
                square,
                &units
            ),
            Some(point)
        );
        Ok(())
    }

    #[test]
    fn a_chosen_square_filled_out_of_sight_is_given_up_for_another() -> TestResult {
        use crate::testworld::P1;
        let mut w = world()?;
        let south = spawn(&mut w, P0, at(4, 9), 113 /* high_men_paladins */, 2);
        let east = spawn(&mut w, P0, at(9, 3), 113 /* high_men_paladins */, 2);
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        let chosen_for = |ai: &Ai, w: &Game| {
            ai.tasks(w)
                .assemblies
                .iter()
                .find(|a| a.target == target())
                .and_then(|a| a.beside)
        };
        march(
            &mut ai,
            &mut Seat::new(&mut w, P0),
            Role::March,
            &south,
            target(),
            &mut events,
        )
        .map_err(|e| format!("{e:?}"))?;
        let first = chosen_for(&ai, &w).ok_or("a square")?;
        for &u in &south {
            w.cheat_move_unit(u, at(4, 9));
        }
        let full = w.max_tile();
        spawn(&mut w, P1, first, 104 /* high_men_spearmen */, full);
        assert!(
            !PlayerView::new(&w, P0).sees(first),
            "the stack is out of sight, or the test shows nothing"
        );
        march(
            &mut ai,
            &mut Seat::new(&mut w, P0),
            Role::March,
            &east,
            target(),
            &mut events,
        )
        .map_err(|e| format!("the second party is refused: {e:?}"))?;
        let second = chosen_for(&ai, &w).ok_or("a square")?;
        assert_ne!(second, first, "the full square is given up");
        Ok(())
    }

    #[test]
    fn all_units_sent_against_a_target_use_one_square_until_it_is_blocked() -> TestResult {
        let mut w = world()?;
        let south = spawn(&mut w, P0, at(4, 9), 113 /* high_men_paladins */, 2);
        let east = spawn(&mut w, P0, at(9, 3), 113 /* high_men_paladins */, 2);
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        march(
            &mut ai,
            &mut Seat::new(&mut w, P0),
            Role::March,
            &south,
            target(),
            &mut events,
        )
        .map_err(|e| format!("{e:?}"))?;
        let mut travel = Travel::new(&w, ai.player, ai.crossing);
        let first = beside(
            &mut ai,
            &mut Seat::new(&mut w, P0),
            &mut travel,
            target(),
            &south,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert_eq!(PlayerView::new(&w, P0).distance(first, target()), Some(1));
        assert_eq!(
            beside(
                &mut ai,
                &mut Seat::new(&mut w, P0),
                &mut travel,
                target(),
                &east
            ),
            Ok(first)
        );
        let full = w.max_tile();
        spawn(&mut w, P0, first, 104 /* high_men_spearmen */, full);
        let mut travel = Travel::new(&w, ai.player, ai.crossing);
        let next = beside(
            &mut ai,
            &mut Seat::new(&mut w, P0),
            &mut travel,
            target(),
            &east,
        )
        .map_err(|e| format!("{e:?}"))?;
        let view = PlayerView::new(&w, P0);
        assert_ne!(next, first);
        assert_eq!(view.distance(next, target()), Some(1));
        assert_eq!(view.distance(next, first), Some(1), "the nearest to it");
        Ok(())
    }

    #[test]
    fn a_gate_changes_who_arrives_last() -> TestResult {
        let mut w = world()?;
        let seat = at(4, 6);
        w.command(Command::FoundCity {
            owner: P0,
            pos: seat,
            name: "Seat".into(),
            race: w.content().rules.races.id_numbered(8 /* high_men */),
            population: 6,
        });
        let slow = crate::testworld::slowest_soldier();
        let by_gate = spawn(&mut w, P0, at(COAST_CITY.0, COAST_CITY.1), slow, 1)[0];
        let walker = spawn(&mut w, P0, at(INLAND_CITY.0, 10), slow, 1)[0];
        let ai = Ai::new(P0);
        let square = at(4, 5);
        let walks = |w: &World, u| turns(&ai, w, u, square).ok_or("a way");
        let (before, other) = (walks(&w, by_gate)?, walks(&w, walker)?);
        assert!(before.door.is_none());
        assert!(before.turns > other.turns, "{before:?} {other:?}");
        earth_gates(&mut w, &[at(COAST_CITY.0, COAST_CITY.1), seat])?;
        let after = walks(&w, by_gate)?;
        assert_eq!(after.door.map(|d| d.exit), Some(seat));
        assert!(after.turns < walks(&w, walker)?.turns, "{after:?}");
        assert_eq!(
            after.way.first().map(|w| w.0),
            Some(seat),
            "walked from the exit"
        );
        take(
            &ai,
            &mut Seat::new(&mut w, P0),
            Role::March,
            &[by_gate],
            square,
            target(),
        );
        send(
            &ai,
            &mut Seat::new(&mut w, P0),
            &[by_gate],
            square,
            &mut Vec::new(),
        )
        .map_err(|e| format!("{e:?}"))?;
        assert_eq!(w.units().unit_position(by_gate), Some(seat));
        Ok(())
    }

    #[test]
    fn a_cleared_tower_is_a_way_to_the_other_plane_and_a_guarded_one_is_not() -> TestResult {
        use crate::testworld::spawn_tower;
        let tower = at(8, 6);
        let far = Position {
            plane: f4x_core::map::Plane::Myrror,
            ..at(6, 6)
        };
        for (intact, through) in [(true, false), (false, true)] {
            let mut w = world()?;
            spawn_tower(&mut w, tower, intact)?;
            let unit = spawn(&mut w, P0, at(5, 5), 104 /* high_men_spearmen */, 1)[0];
            let ai = Ai::new(P0);
            let trip = turns(&ai, &w, unit, far);
            assert_eq!(
                trip.as_ref().and_then(|t| t.door).map(|d| d.entry),
                through.then_some(tower),
                "intact {intact}: {trip:?}"
            );
            let travel = Travel::new(&w, ai.player, ai.crossing);
            let view = PlayerView::new(&w, P0);
            assert_eq!(travel.any_gets_to(&view, &[unit], &[far]), through);
            assert!(
                !travel.any_gets_to(&view, &[unit], &[at(30, 6)]),
                "a tower is no way over the sea of this plane"
            );
        }
        Ok(())
    }

    #[test]
    fn units_beside_the_target_have_no_rally_point() -> TestResult {
        let mut w = world()?;
        let units = spawn(&mut w, P0, at(5, 5), 113 /* high_men_paladins */, 3);
        let mut ai = Ai::new(P0);
        let mut travel = Travel::new(&w, ai.player, ai.crossing);
        let square = beside(
            &mut ai,
            &mut Seat::new(&mut w, P0),
            &mut travel,
            target(),
            &units,
        )
        .map_err(|e| format!("{e:?}"))?;
        assert_eq!(
            rally(
                &mut ai,
                &mut Seat::new(&mut w, P0),
                &mut travel,
                target(),
                square,
                &units
            ),
            None
        );
        Ok(())
    }
}
