//! Idle units never fill a square (task 970): a full square stops every walk of the wizard's own
//! that would pass through it, and a full city cannot finish a unit. After the jobs have taken
//! the units they need, the units still awaiting orders on a full land square step aside to the
//! nearest square they can reach that has room, until the square is one below the limit. A stack
//! that a job gathers (an army, a raid, an escort) holds a role and is left full.

use f4x_core::fast::FastMap;
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::world::{Command, Event};
use f4x_master::Seat;

use crate::roles::Role;
use crate::view::is_ship;
use crate::Ai;

/// The units of a full square that may step aside: awaiting orders, with no order of their own,
/// not waiting for a ship and not ships; the last made first.
fn idle_on(view: &PlayerView, units: &[hecs::Entity]) -> Vec<hecs::Entity> {
    let tasks = view.tasks();
    let mut idle: Vec<hecs::Entity> = units
        .iter()
        .copied()
        .filter(|&u| {
            let serial = view.serial_of(u);
            tasks.roles.is(serial, Role::AwaitingOrders)
                && tasks.roles.crossing_of(serial).is_none()
                && !view.unit_has_order(u)
                && !is_ship(view, u)
        })
        .collect();
    view.sort_by_serial(&mut idle);
    idle.reverse();
    idle
}

/// The nearest square `unit` can reach, other than `here`, where one more unit leaves room: on
/// land, with no enemy, no lair and no city but the wizard's own.
fn room_for(
    view: &PlayerView,
    unit: hecs::Entity,
    here: Position,
    count: &FastMap<Position, usize>,
) -> Option<Position> {
    let max = view.max_tile();
    view.reachable(&[unit])
        .into_iter()
        .filter(|&q| q != here)
        .filter(|&q| count.get(&q).copied().unwrap_or(0) + 1 < max)
        .filter(|&q| matches!(view.terrain_class(q), Some(c) if c != TerrainClass::Ocean))
        .filter(|&q| view.hostile_at(q).is_none() && !view.has_lair(q))
        .filter(|&q| {
            view.city_at(q)
                .is_none_or(|c| view.city_owner(c) == Some(view.me()))
        })
        .filter_map(|q| view.distance(here, q).map(|d| (d, q)))
        .min_by_key(|&(d, q)| (d, q.plane as u8, q.y, q.x))
        .map(|(_, q)| q)
}

/// One turn: the idle units of each full land square step aside (see the module).
pub fn run(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let moves: Vec<(hecs::Entity, Position)> = {
        let view = game.view();
        let max = view.max_tile();
        let mut on: FastMap<Position, Vec<hecs::Entity>> = FastMap::default();
        for u in view.my_units() {
            if let Some(at) = view.own_position(u) {
                on.entry(at).or_default().push(u);
            }
        }
        let mut count: FastMap<Position, usize> =
            on.iter().map(|(&at, units)| (at, units.len())).collect();
        let mut full: Vec<Position> = on
            .iter()
            .filter(|&(&at, units)| {
                units.len() >= max
                    && matches!(view.terrain_class(at), Some(c) if c != TerrainClass::Ocean)
            })
            .map(|(&at, _)| at)
            .collect();
        full.sort_by_key(|p| (p.plane as u8, p.y, p.x));
        let mut moves = Vec::new();
        for at in full {
            let excess = on[&at].len() + 1 - max;
            for u in idle_on(&view, &on[&at]).into_iter().take(excess) {
                let Some(to) = room_for(&view, u, at, &count) else {
                    continue;
                };
                *count.entry(to).or_default() += 1;
                *count.entry(at).or_default() -= 1;
                moves.push((u, to));
            }
        }
        moves
    };
    for (unit, to) in moves {
        ai.order(
            game,
            Command::GoTo {
                units: vec![unit],
                to,
            },
            events,
        );
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types)] // a test builds the world, then plays through a seat (task 906)
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, COAST_CITY, P0};
    use f4x_core::player::view::PlayerView;

    /// A full square of idle soldiers in the field leaves one place free: the extra one steps aside
    /// to a square next to it, the others stay.
    #[test]
    fn a_full_square_of_idle_soldiers_leaves_room() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let max = PlayerView::new(&w, P0).max_tile();
        let field = at(8, 6);
        spawn(&mut w, P0, field, 104 /* high_men_spearmen */, max);
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let view = PlayerView::new(&w, P0);
        let on = |p| {
            view.my_units()
                .into_iter()
                .filter(|&u| view.own_position(u) == Some(p))
                .count()
        };
        assert_eq!(on(field), max - 1);
        let moved: Vec<Position> = view
            .my_units()
            .into_iter()
            .filter_map(|u| view.own_position(u))
            .filter(|&p| p != field && view.city_at(p).is_none())
            .collect();
        assert_eq!(moved.len(), 1, "{moved:?}");
        assert_eq!(view.distance(field, moved[0]), Some(1));
    }

    /// A stack that a job gathers keeps its place, full or not: only units awaiting orders step aside.
    #[test]
    fn a_full_stack_with_a_role_stays_whole() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let max = PlayerView::new(&w, P0).max_tile();
        let field = at(8, 6);
        let units = spawn(&mut w, P0, field, 104 /* high_men_spearmen */, max);
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        for &u in &units {
            let serial = PlayerView::new(&w, P0).serial_of(u);
            ai.write(&mut Seat::new(&mut w, P0))
                .claim(serial, Role::Raid, Some(at(20, 6)))
                .expect("a raid takes the soldier");
        }
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let view = PlayerView::new(&w, P0);
        assert!(units.iter().all(|&u| view.own_position(u) == Some(field)));
    }
}
