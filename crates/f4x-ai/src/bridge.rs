//! Ship bridges: a parked ship walkers cross.

use crate::lever::Levered;
use crate::roles::{Crossing, Role};
use crate::view::is_ship;
use crate::Ai;
use f4x_core::fast::{FastMap, FastSet};
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::world::serial::Serial;
use f4x_core::world::{Command, Event};
use f4x_master::Seat;
use std::collections::VecDeque;

fn land_region(view: &PlayerView, from: Position) -> FastSet<Position> {
    let is_land = |p: Position| {
        view.terrain_class(p)
            .is_some_and(|t| t != TerrainClass::Ocean)
    };
    let mut seen = FastSet::default();
    if !is_land(from) {
        return seen;
    }
    let mut queue = VecDeque::from([from]);
    seen.insert(from);
    while let Some(at) = queue.pop_front() {
        for next in crate::military::neighbours(view, at) {
            if is_land(next) && seen.insert(next) {
                queue.push_back(next);
            }
        }
    }
    seen
}

pub(crate) fn strait_between(
    view: &PlayerView,
    from: Position,
    target: Position,
) -> Option<Position> {
    if from.plane != target.plane {
        return None;
    }
    let here = land_region(view, from);
    if here.is_empty() || here.contains(&target) {
        return None;
    }
    let there = land_region(view, target);
    if there.is_empty() {
        return None;
    }
    let mut best: Option<(u32, Position)> = None;
    for &shore in &here {
        for sea in crate::military::neighbours(view, shore) {
            if view.terrain_class(sea) != Some(TerrainClass::Ocean) {
                continue;
            }
            let both = crate::military::neighbours(view, sea)
                .iter()
                .any(|p| there.contains(p));
            if !both {
                continue;
            }
            let d = crate::view::distance(view, from, sea).unwrap_or(u32::MAX);
            if best.is_none_or(|(b, p)| (d, sea.y, sea.x) < (b, p.y, p.x)) {
                best = Some((d, sea));
            }
        }
    }
    best.map(|(_, p)| p)
}

pub fn run(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    keep_posts(ai, game, events);
    serve(ai, game, events);
}

fn keep_posts(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let turn = game.view().round();
    let keep = game.levers().engineers.bridge_keep_turns;
    let stale: Vec<Serial> = {
        let tasks = ai.tasks(game);
        tasks
            .roles
            .members(Role::Bridge)
            .into_iter()
            .filter(|&s| tasks.roles.target_of(s, Role::Bridge).is_some())
            .filter(|&s| {
                let asked = tasks.roles.get(s).map_or(turn, |a| a.planned);
                turn.saturating_sub(asked) > keep
            })
            .collect()
    };
    for s in stale {
        ai.write(game).release_any(s);
    }
    let parked = {
        let view = game.view();
        view.my_units().into_iter().any(|u| view.is_bridge(u))
    };
    if parked || ai.tasks(game).roles.any(Role::Bridge) {
        ai.keep_bridges(game, events);
    }
}

fn serve(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let units: FastMap<Serial, hecs::Entity> = {
        let view = game.view();
        view.my_units()
            .into_iter()
            .map(|u| (view.serial_of(u), u))
            .collect()
    };
    let needing = ai.tasks(game).roles.needing(Crossing::Bridge);
    for (s, to) in needing {
        let Some(&u) = units.get(&s) else {
            continue;
        };
        let (walks, strait) = {
            let view = game.view();
            let from = view.own_position(u);
            (
                view.path(&[u], to).is_some(),
                from.and_then(|f| strait_between(&view, f, to)),
            )
        };
        if walks {
            ai.write(game).set_crossing(s, None);
        } else if !strait.is_some_and(|p| posted_at(ai, &game.view(), p)) {
            ai.write(game).set_crossing(s, Some(Crossing::Sea));
        } else if let Some(p) = strait {
            renew(ai, game, p);
        }
    }
    let waiting = ai.tasks(game).roles.waiting_for_ship();
    for (s, to) in waiting {
        let Some(&u) = units.get(&s) else {
            continue;
        };
        let strait = {
            let view = game.view();
            view.own_position(u)
                .and_then(|f| strait_between(&view, f, to))
        };
        let Some(strait) = strait else {
            continue;
        };
        if posted_at(ai, &game.view(), strait) || send_a_ship(ai, game, strait, events) {
            renew(ai, game, strait);
            ai.write(game).set_crossing(s, Some(Crossing::Bridge));
        }
    }
}

fn posted_at(ai: &Ai, view: &PlayerView, square: Position) -> bool {
    let tasks = ai.tasks(view);
    tasks
        .roles
        .members(Role::Bridge)
        .into_iter()
        .any(|s| tasks.roles.target_of(s, Role::Bridge) == Some(square))
}

fn renew(ai: &Ai, game: &mut Seat, square: Position) {
    let ships = ai.tasks(game).roles.members(Role::Bridge);
    for s in ships {
        if ai.tasks(game).roles.target_of(s, Role::Bridge) == Some(square) {
            ai.write(game).restart_plan(s);
        }
    }
}

fn send_a_ship(ai: &mut Ai, game: &mut Seat, square: Position, events: &mut Vec<Event>) -> bool {
    let ship = {
        let view = game.view();
        let tasks = view.tasks();
        let mut free: Vec<(u32, hecs::Entity)> = tasks
            .roles
            .members(Role::TransportFree)
            .into_iter()
            .filter_map(|s| view.my_unit(s))
            .filter(|&u| is_ship(&view, u))
            .filter(|&u| view.passengers_of(u).is_empty())
            .filter_map(|u| {
                let d = crate::view::distance(&view, view.own_position(u)?, square)?;
                Some((d, u))
            })
            .collect();
        free.sort_by_key(|&(d, u)| (d, view.serial_of(u)));
        free.into_iter()
            .map(|(_, u)| u)
            .find(|&u| view.own_position(u) == Some(square) || view.can_reach(&[u], square))
    };
    let Some(ship) = ship else {
        return false;
    };
    if !game.view().room_at(square, 1) {
        return false;
    }
    let serial = game.view().serial_of(ship);
    if ai
        .write(game)
        .claim(serial, Role::Bridge, Some(square))
        .is_err()
    {
        return false;
    }
    let at = game.view().own_position(ship);
    if at != Some(square)
        && ai
            .send(
                game,
                Command::GoTo {
                    units: vec![ship],
                    to: square,
                },
                events,
            )
            .is_err()
    {
        ai.write(game).release_any(serial);
        return false;
    }
    true
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game_with_strait, spawn, COAST_CITY, P0};
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    const STRAIT_X: u32 = 27;

    fn waiting() -> Result<(Game, Ai, hecs::Entity, hecs::Entity), Box<dyn std::error::Error>> {
        let mut w = game_with_strait(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let walker = spawn(&mut w, P0, at(9, 6), 104 /* high_men_spearmen */, 1)[0];
        let ship = spawn(&mut w, P0, at(25, 1), 36 /* galley */, 1)[0];
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let s = PlayerView::new(&w, P0).serial_of(walker);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(s, Role::Reinforce, Some(at(30, 6)));
        ai.write(&mut Seat::new(&mut w, P0))
            .set_crossing(s, Some(Crossing::Sea));
        Ok((w, ai, walker, ship))
    }

    fn sail(w: &mut Game, ship: hecs::Entity, post: Position) -> TestResult {
        let _ = w.command(Command::ClearOrders { units: vec![ship] });
        if PlayerView::new(w, P0).own_position(ship) == Some(post) {
            return Ok(());
        }
        for step in w.find_path(&[ship], post).ok_or("a way to the post")? {
            w.move_stack(&[ship], step).map_err(|e| format!("{e:?}"))?;
        }
        Ok(())
    }

    #[test]
    fn the_strait_is_the_sea_square_that_touches_both_land_masses() -> TestResult {
        let (w, _, walker, _) = waiting()?;
        let view = PlayerView::new(&w, P0);
        let from = view.own_position(walker).ok_or("a position")?;
        let strait = strait_between(&view, from, at(30, 6)).ok_or("a strait")?;
        assert_eq!(strait.x, STRAIT_X);
        assert_eq!(strait_between(&view, from, at(5, 5)), None, "one land mass");
        Ok(())
    }

    #[test]
    fn a_free_ship_is_sent_to_the_strait_and_parks_there_as_a_bridge() -> TestResult {
        let (mut w, mut ai, walker, ship) = waiting()?;
        let mut events = Vec::new();
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        let view = PlayerView::new(&w, P0);
        let (s, ship_serial) = (view.serial_of(walker), view.serial_of(ship));
        assert!(ai.tasks(&w).roles.is(ship_serial, Role::Bridge));
        assert_eq!(ai.tasks(&w).roles.crossing_of(s), Some(Crossing::Bridge));
        assert!(
            ai.tasks(&w).roles.waiting_for_ship().is_empty(),
            "no ferry is sent for it"
        );
        let post = ai
            .tasks(&w)
            .roles
            .target_of(ship_serial, Role::Bridge)
            .ok_or("a post")?;
        assert_eq!(post.x, STRAIT_X);
        sail(&mut w, ship, post)?;
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert!(w.economy().is_bridge(ship));
        assert!(w.find_path(&[walker], at(30, 6)).is_some());
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(ai.tasks(&w).roles.crossing_of(s), None);
        Ok(())
    }

    #[test]
    fn a_ship_on_other_waters_is_not_sent_as_the_bridge() -> TestResult {
        let (mut w, mut ai, _, ship) = waiting()?;
        let lake = at(23, 3);
        let land = w
            .map()
            .and_then(|m| m.plane(f4x_core::map::Plane::Arcanus).get(5, 5))
            .ok_or("land at (5, 5)")?;
        for y in 2..=4 {
            for x in 22..=24 {
                if at(x, y) != lake {
                    w.scenario_set_terrain(at(x, y), land);
                }
            }
        }
        let landlocked = spawn(&mut w, P0, lake, 36 /* galley */, 1)[0];
        w.cheat_move_unit(ship, at(15, 12));
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        ai.record_refusals(true);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let view = PlayerView::new(&w, P0);
        let tasks = ai.tasks(&w);
        assert!(!tasks.roles.is(view.serial_of(landlocked), Role::Bridge));
        assert!(tasks.roles.is(view.serial_of(ship), Role::Bridge));
        let refused = ai.take_refusals();
        assert!(refused.is_empty(), "{refused:?}");
        Ok(())
    }

    #[test]
    fn the_audit_counts_the_bridge_ship_and_the_unit_waiting_for_it() -> TestResult {
        let (mut w, mut ai, _, _) = waiting()?;
        let mut events = Vec::new();
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        crate::roles::audit(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert!(
            events.iter().any(|e| matches!(
                e,
                Event::RolesAudited {
                    bridges: 1,
                    waiting_bridge: 1,
                    ..
                }
            )),
            "{events:?}"
        );
        Ok(())
    }

    #[test]
    fn with_no_free_ship_the_unit_keeps_waiting_for_a_ferry() -> TestResult {
        let (mut w, mut ai, walker, ship) = waiting()?;
        let ship_serial = PlayerView::new(&w, P0).serial_of(ship);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(ship_serial, Role::Scout, None);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let s = PlayerView::new(&w, P0).serial_of(walker);
        assert_eq!(ai.tasks(&w).roles.crossing_of(s), Some(Crossing::Sea));
        assert!(!ai.tasks(&w).roles.any(Role::Bridge));
        Ok(())
    }

    #[test]
    fn a_bridge_nobody_asks_for_goes_back_to_the_fleet() -> TestResult {
        let (mut w, mut ai, walker, ship) = waiting()?;
        let mut events = Vec::new();
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        let ship_serial = PlayerView::new(&w, P0).serial_of(ship);
        let post = ai
            .tasks(&w)
            .roles
            .target_of(ship_serial, Role::Bridge)
            .ok_or("a post")?;
        sail(&mut w, ship, post)?;
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert!(w.economy().is_bridge(ship));
        w.command(Command::DismissUnit { unit: walker });
        w.set_round(w.round() + w.levers().engineers.bridge_keep_turns + 2);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert!(!ai.tasks(&w).roles.is(ship_serial, Role::Bridge));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert!(!w.economy().is_bridge(ship));
        Ok(())
    }
}
