//! Ships come for units that cannot walk to their target.

use crate::lever::Levered;
use crate::roles::Role;
use crate::view::is_ship;
use crate::Ai;
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::unit::voyage::Pickup;
use f4x_core::unit::voyage::{self, can_walk_onto, plan_group, Plan};
use f4x_core::world::serial::Serial;
use f4x_core::world::{Command, Event};
use f4x_master::Seat;

pub fn voyages(ai: &Ai, from: &(impl crate::task_writer::Tasked + ?Sized)) -> Vec<Pickup> {
    voyage::voyages(&ai.tasks(from).roles)
}

fn rides_along(view: &PlayerView, a: Position, b: Position, range: u32) -> bool {
    view.distance(a, b).is_some_and(|d| d <= range) && same_landmass(view, a, b)
}

fn same_landmass(view: &PlayerView, a: Position, b: Position) -> bool {
    use f4x_core::fast::FastSet;
    use std::collections::VecDeque;
    let mut seen: FastSet<Position> = FastSet::from_iter([a]);
    let mut queue = VecDeque::from([a]);
    while let Some(here) = queue.pop_front() {
        if here == b {
            return true;
        }
        if seen.len() > 1500 {
            break;
        }
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                let Some(next) = view.shift(here, dx, dy) else {
                    continue;
                };
                if view
                    .terrain_class(next)
                    .is_some_and(|t| t != TerrainClass::Ocean)
                    && seen.insert(next)
                {
                    queue.push_back(next);
                }
            }
        }
    }
    false
}

pub fn run(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    tidy_unit_registry(ai, game);
    if ai.tasks(game).roles.waiting_for_ship().is_empty() && voyages(ai, game).is_empty() {
        return;
    }
    call_off_a_scout_ship(ai, game, events);
    adopt_passengers(ai, game);
    assign_ships(ai, game);
    walk_to_shore(ai, game, events);
    ai.sail_voyages(game, events);
}

fn call_off_a_scout_ship(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    if ai.tasks(game).roles.waiting_for_ship().is_empty() || !voyages(ai, game).is_empty() {
        return;
    }
    let ship = {
        let view = game.view();
        let tasks = view.tasks();
        let mut ships: Vec<hecs::Entity> = view
            .my_units()
            .into_iter()
            .filter(|&u| is_ship(&view, u))
            .collect();
        view.sort_by_serial(&mut ships);
        if ships
            .iter()
            .any(|&u| !tasks.roles.has_role(view.serial_of(u)) && view.passengers_of(u).is_empty())
        {
            return;
        }
        ships.into_iter().find(|&u| {
            tasks.roles.is(view.serial_of(u), Role::Scout) && view.passengers_of(u).is_empty()
        })
    };
    let Some(ship) = ship else {
        return;
    };
    let serial = game.view().serial_of(ship);
    ai.write(game).release(serial, Role::Scout);
    ai.order(game, Command::ClearOrders { units: vec![ship] }, events);
}

pub(crate) fn tidy_unit_registry(ai: &mut Ai, game: &mut Seat) {
    ai.look_over_passengers(game);
}

fn walk_to_shore(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    ai.walk_to_boarding(game, events);
}

fn adopt_passengers(ai: &mut Ai, game: &mut Seat) {
    let mut plans: Vec<(Serial, Position, Position, Vec<Serial>, Position)> = Vec::new();
    {
        let view = game.view();
        let tasks = view.tasks();
        let waiting = tasks.roles.waiting_for_ship();
        let mut ships: Vec<hecs::Entity> = view
            .my_units()
            .into_iter()
            .filter(|&u| is_ship(&view, u) && !tasks.roles.has_role(view.serial_of(u)))
            .collect();
        view.sort_by_serial(&mut ships);
        for ship in ships {
            let Some(at) = view.own_position(ship) else {
                continue;
            };
            let passengers = view.passengers_of(ship);
            if passengers.is_empty() || view.terrain_class(at) != Some(TerrainClass::Ocean) {
                continue;
            }
            let serials: Vec<Serial> = passengers.iter().map(|&u| view.serial_of(u)).collect();
            if !serials.iter().all(|s| waiting.iter().any(|(w, _)| w == s)) {
                continue;
            }
            let Some(shore) = crate::military::neighbours(&view, at)
                .into_iter()
                .find(|&p| can_walk_onto(&view, p))
            else {
                continue;
            };
            let lead = serials
                .iter()
                .copied()
                .find(|&s| tasks.roles.is(s, Role::Settle))
                .unwrap_or(serials[0]);
            let Some(&(_, dest)) = waiting.iter().find(|(w, _)| *w == lead) else {
                continue;
            };
            plans.push((view.serial_of(ship), at, shore, serials, dest));
        }
    }
    for (ship, at, shore, serials, dest) in plans {
        let capacity = {
            let view = game.view();
            view.my_unit(ship)
                .map_or(1, |u| game.view().ship_room(u) as usize + serials.len())
        };
        book(ai, game, ship, &serials, capacity, at, shore, dest);
    }
}

fn assign_ships(ai: &mut Ai, game: &mut Seat) {
    let mut plans: Vec<(Plan, Position)> = Vec::new();
    {
        let view = game.view();
        let tasks = view.tasks();
        let mut free: Vec<(hecs::Entity, usize)> = view
            .my_units()
            .into_iter()
            .filter(|&u| is_ship(&view, u))
            .filter(|&u| {
                let s = view.serial_of(u);
                !tasks.roles.has_role(s) && view.passengers_of(u).is_empty()
            })
            .map(|u| (u, game.view().ship_room(u) as usize))
            .collect();
        free.sort_by_key(|&(u, _)| view.serial_of(u));
        let waiting: Vec<(hecs::Entity, Position)> = view
            .my_units()
            .into_iter()
            .filter_map(|u| {
                let s = view.serial_of(u);
                if !view.is_walker(u) {
                    return None;
                }
                let to = tasks
                    .roles
                    .waiting_for_ship()
                    .into_iter()
                    .find(|&(w, _)| w == s)?
                    .1;
                Some((u, to))
            })
            .collect();
        let mut dests: Vec<Position> = waiting.iter().map(|&(_, d)| d).collect();
        dests.sort_by_key(|p| (p.plane as u8, p.y, p.x));
        dests.dedup();
        let mut groups: Vec<(Position, Vec<hecs::Entity>)> = Vec::new();
        for dest in dests {
            let mut left: Vec<hecs::Entity> = waiting
                .iter()
                .filter(|&&(_, d)| d == dest)
                .map(|&(u, _)| u)
                .collect();
            while let Some(&first) = left.first() {
                let (region, rest): (Vec<_>, Vec<_>) = left.iter().partition(|&&u| {
                    u == first
                        || view.own_position(u).is_some_and(|p| {
                            view.own_position(first) == Some(p) || view.can_reach(&[first], p)
                        })
                });
                left = rest;
                groups.push((dest, region));
            }
        }
        let settler = |u: &hecs::Entity| view.unit_is_settler(*u);
        groups.sort_by_key(|(_, units)| !units.iter().any(settler));
        let mut groups = groups
            .into_iter()
            .collect::<std::collections::VecDeque<_>>();
        while let Some((dest, lead)) = groups.pop_front() {
            let mut region = lead.clone();
            let mut rest = std::collections::VecDeque::new();
            while let Some((d, units)) = groups.pop_front() {
                let together = rides_along(&view, dest, d, view.levers().transport.merge_range)
                    && view.own_position(units[0]).is_some_and(|p| {
                        view.own_position(lead[0]) == Some(p) || view.can_reach(&[lead[0]], p)
                    });
                if together {
                    region.extend(units);
                } else {
                    rest.push_back((d, units));
                }
            }
            groups = rest;
            let Some(plan) = plan_group(
                &view,
                &region,
                &lead,
                dest,
                &free,
                &view.content().rules.config.voyage,
            ) else {
                continue;
            };
            free.retain(|&(s, _)| s != plan.ship);
            plans.push((plan, dest));
        }
    }
    for (plan, dest) in plans {
        let (ship, units) = {
            let view = game.view();
            (
                view.serial_of(plan.ship),
                plan.units
                    .iter()
                    .map(|&u| view.serial_of(u))
                    .collect::<Vec<_>>(),
            )
        };
        let room = (game.view().ship_room(plan.ship) as usize).max(1);
        book(ai, game, ship, &units, room, plan.sea, plan.tile, dest);
    }
}

#[allow(clippy::too_many_arguments)]
fn book(
    ai: &Ai,
    game: &mut Seat,
    ship: Serial,
    units: &[Serial],
    capacity: usize,
    sea: Position,
    tile: Position,
    dest: Position,
) {
    if !ai
        .write(game)
        .plan_ship(ship, units.len(), capacity, sea, dest)
    {
        return;
    }
    let (party, role) = {
        let tasks = ai.tasks(game);
        let role = tasks.roles.role_of(ship).unwrap_or(Role::TransportSpace);
        (tasks.roles.new_party(), role)
    };
    ai.write(game).group(&[ship], role, party, None);
    for &s in units {
        ai.write(game).board_at(s, ship, tile);
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::roles::Crossing;
    use crate::testworld::{at, game, spawn, spawn_site, COAST_CITY, ENEMY_CITY, P0};
    use crate::testworld::{feed, levers};
    use f4x_core::map::terrain::TerrainClass;
    use f4x_core::unit::voyage::{candidates, sea_beside, turns};
    use f4x_core::world::World;
    use f4x_def::rules::UnitId;
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn strand(ai: &mut Ai, w: &mut Game, units: &[hecs::Entity], dest: Position) {
        for &u in units {
            let s = PlayerView::new(w, P0).serial_of(u);
            let _ = ai
                .write(&mut Seat::new(w, P0))
                .claim(s, Role::Reinforce, Some(dest));
            ai.write(&mut Seat::new(w, P0))
                .set_crossing(s, Some(Crossing::Sea));
        }
    }

    fn port() -> Position {
        at(COAST_CITY.0, COAST_CITY.1)
    }

    fn shore(w: &World) -> Result<Position, Box<dyn std::error::Error>> {
        let view = PlayerView::new(w, P0);
        let (land, _) = crate::naval::landing(&view, at(ENEMY_CITY.0, ENEMY_CITY.1))
            .ok_or("a shore tile near the far city")?;
        Ok(land)
    }

    fn island_squares(w: &World, unit: hecs::Entity, near: Position, n: usize) -> Vec<Position> {
        let view = PlayerView::new(w, P0);
        let mut found: Vec<Position> = Vec::new();
        for r in 0..30i32 {
            for dy in -r..=r {
                for dx in -r..=r {
                    if dx.abs().max(dy.abs()) != r {
                        continue;
                    }
                    let Some(p) = view.shift(near, dx, dy) else {
                        continue;
                    };
                    if view
                        .terrain_class(p)
                        .is_some_and(|t| t != TerrainClass::Ocean)
                        && (p == near || view.can_reach(&[unit], p))
                    {
                        found.push(p);
                    }
                }
            }
        }
        found.truncate(n);
        found
    }

    fn voyage_with_all_aboard(
        ai: &mut Ai,
        w: &mut Game,
        units: &[hecs::Entity],
        sea: Position,
        land: Position,
    ) -> Vec<Serial> {
        strand(ai, w, units, land);
        let (ship, group): (Serial, Vec<Serial>) = {
            let view = PlayerView::new(w, P0);
            let ship = view.my_units().into_iter().find(|&u| is_ship(&view, u));
            let group = units.iter().map(|&u| view.serial_of(u)).collect();
            (view.serial_of(ship.expect("a ship")), group)
        };
        assert!(ai.write(&mut Seat::new(w, P0)).plan_ship(
            ship,
            group.len(),
            group.len(),
            sea,
            land
        ));
        for &s in &group {
            ai.write(&mut Seat::new(w, P0)).board_at(s, ship, land);
        }
        group
    }

    fn run_turns(ai: &mut Ai, w: &mut Game, n: usize) {
        for _ in 0..n {
            run(ai, &mut Seat::new(w, P0), &mut Vec::new());
            w.play_round();
            w.balance_farmers(P0);
        }
    }

    #[test]
    fn units_that_need_a_ship_are_fetched_and_brought_to_their_destination() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let soldiers = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, 3);
        spawn(&mut w, P0, port(), 36 /* galley */, 1);
        w.balance_farmers(P0);
        let mut ai = Ai::new(P0);
        strand(&mut ai, &mut w, &soldiers, port());
        for _ in 0..60 {
            run_turns(&mut ai, &mut w, 1);
            let view = PlayerView::new(&w, P0);
            if soldiers
                .iter()
                .all(|&u| ai.tasks(&w).roles.crossing_of(view.serial_of(u)).is_none())
            {
                break;
            }
        }
        let view = PlayerView::new(&w, P0);
        for &u in &soldiers {
            let s = view.serial_of(u);
            assert_eq!(
                ai.tasks(&w).roles.crossing_of(s),
                None,
                "{:?}",
                ai.tasks(&w).roles
            );
            assert_eq!(view.own_position(u), Some(port()), "in the port");
            assert_eq!(ai.tasks(&w).roles.boarding_of(s), None);
        }
        assert!(voyages(&ai, &w).is_empty(), "{:?}", ai.tasks(&w).roles);
        Ok(())
    }

    #[test]
    fn units_on_different_squares_board_at_one_tile_where_the_last_arrives_soonest() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let first = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, 1);
        let squares = island_squares(&w, first[0], land, 60);
        let spots: Vec<Position> = squares.iter().copied().step_by(8).take(4).collect();
        assert!(spots.len() >= 3, "land to scatter the units on: {spots:?}");
        let mut soldiers: Vec<hecs::Entity> = first;
        soldiers.extend(
            spots
                .iter()
                .flat_map(|&p| spawn(&mut w, P0, p, 104 /* high_men_spearmen */, 1)),
        );
        spawn(&mut w, P0, port(), 36 /* galley */, 1);
        w.balance_farmers(P0);
        let mut ai = Ai::new(P0);
        strand(&mut ai, &mut w, &soldiers, port());
        assign_ships(&mut ai, &mut Seat::new(&mut w, P0));
        let view = PlayerView::new(&w, P0);
        let tiles: Vec<Position> = soldiers
            .iter()
            .filter_map(|&u| ai.tasks(&w).roles.boarding_of(view.serial_of(u)))
            .collect();
        assert!(!tiles.is_empty(), "a ship was assigned");
        let tile = tiles[0];
        assert!(tiles.iter().all(|&t| t == tile), "one tile: {tiles:?}");
        let ship = view
            .my_units()
            .into_iter()
            .find(|&u| is_ship(&view, u))
            .ok_or("the ship")?;
        let boarded: Vec<hecs::Entity> = soldiers
            .iter()
            .copied()
            .filter(|&u| ai.tasks(&w).roles.boarding_of(view.serial_of(u)).is_some())
            .collect();
        let cost = |t: Position| -> Option<u32> {
            let last = boarded
                .iter()
                .map(|&u| turns(&view, u, t))
                .collect::<Option<Vec<_>>>()?
                .into_iter()
                .max()
                .unwrap_or(0);
            Some(last.max(turns(&view, ship, sea_beside(&view, t)?)?))
        };
        let chosen = cost(tile).ok_or("the chosen tile is reachable")?;
        for p in candidates(
            &view,
            &boarded,
            &crate::testworld::shipped().rules.config.voyage,
        ) {
            if let Some(other) = cost(p) {
                assert!(chosen <= other, "{tile:?} {chosen} vs {p:?} {other}");
            }
        }
        Ok(())
    }

    #[test]
    fn units_aboard_an_idle_ship_at_sea_are_carried_to_their_destination() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let soldiers = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, 2);
        let sea = {
            let view = PlayerView::new(&w, P0);
            sea_beside(&view, land).ok_or("a sea square beside the shore")?
        };
        let ship = spawn(&mut w, P0, sea, 36 /* galley */, 1)[0];
        w.move_stack(&soldiers, sea).map_err(|e| format!("{e:?}"))?;
        assert_eq!(w.economy().carrier_of(soldiers[0]), Some(ship), "aboard");
        w.balance_farmers(P0);
        let mut ai = Ai::new(P0);
        strand(&mut ai, &mut w, &soldiers, port());
        for _ in 0..40 {
            run_turns(&mut ai, &mut w, 1);
            let view = PlayerView::new(&w, P0);
            if soldiers
                .iter()
                .all(|&u| ai.tasks(&w).roles.crossing_of(view.serial_of(u)).is_none())
            {
                break;
            }
        }
        let view = PlayerView::new(&w, P0);
        for &u in &soldiers {
            assert_eq!(
                view.own_position(u),
                Some(port()),
                "{:?}",
                ai.tasks(&w).roles
            );
        }
        Ok(())
    }

    #[test]
    fn a_ship_that_is_full_sails_and_the_unit_left_behind_is_let_off_the_plan() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let ship = spawn(&mut w, P0, port(), 36 /* galley */, 1)[0];
        let room = w.economy().ship_room(ship) as usize;
        let soldiers = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, room + 1);
        feed(&mut w, port());
        let mut ai = Ai::new(P0);
        strand(&mut ai, &mut w, &soldiers, port());
        assign_ships(&mut ai, &mut Seat::new(&mut w, P0));
        let (ship_serial, tile) = {
            let view = PlayerView::new(&w, P0);
            let first = view.serial_of(soldiers[0]);
            (
                ai.tasks(&w).roles.with_of(first).ok_or("a ship was sent")?,
                ai.tasks(&w)
                    .roles
                    .boarding_of(first)
                    .ok_or("a tile was chosen")?,
            )
        };
        for &u in &soldiers {
            let serial = PlayerView::new(&w, P0).serial_of(u);
            ai.write(&mut Seat::new(&mut w, P0))
                .board_at(serial, ship_serial, tile);
        }
        let at_port = |w: &World| {
            let view = PlayerView::new(w, P0);
            soldiers
                .iter()
                .filter(|&&u| view.own_position(u) == Some(port()))
                .count()
        };
        for _ in 0..30 {
            run_turns(&mut ai, &mut w, 1);
            if at_port(&w) >= room {
                break;
            }
        }
        let view = PlayerView::new(&w, P0);
        assert_eq!(at_port(&w), room, "{:?}", ai.tasks(&w).roles);
        let left = soldiers
            .iter()
            .copied()
            .find(|&u| view.own_position(u) != Some(port()))
            .ok_or("a unit stayed on the shore")?;
        let s = view.serial_of(left);
        assert_eq!(ai.tasks(&w).roles.boarding_of(s), None);
        assert_eq!(ai.tasks(&w).roles.with_of(s), None);
        assert_eq!(ai.tasks(&w).roles.crossing_of(s), Some(Crossing::Sea));
        Ok(())
    }

    #[test]
    fn units_far_behind_the_fastest_are_left_for_the_next_ship() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let near = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, 2);
        let squares = island_squares(&w, near[0], land, 100_000);
        let far = squares
            .iter()
            .copied()
            .max_by_key(|&p| {
                let view = PlayerView::new(&w, P0);
                turns(&view, near[0], p).unwrap_or(0)
            })
            .ok_or("land")?;
        let laggard = spawn(&mut w, P0, far, 104, 1);
        spawn(&mut w, P0, port(), 36 /* galley */, 1);
        w.balance_farmers(P0);
        let mut ai = Ai::new(P0);
        let all: Vec<hecs::Entity> = near.iter().chain(&laggard).copied().collect();
        strand(&mut ai, &mut w, &all, port());
        assign_ships(&mut ai, &mut Seat::new(&mut w, P0));
        let view = PlayerView::new(&w, P0);
        let tile = all
            .iter()
            .find_map(|&u| ai.tasks(&w).roles.boarding_of(view.serial_of(u)))
            .ok_or("a plan was made")?;
        let walks: Vec<(hecs::Entity, u32)> = all
            .iter()
            .map(|&u| Ok((u, turns(&view, u, tile).ok_or("a walk to the tile")?)))
            .collect::<Result<_, Box<dyn std::error::Error>>>()?;
        let fastest = walks.iter().map(|&(_, t)| t).min().unwrap_or(0);
        for (u, t) in walks {
            let aboard = ai.tasks(&w).roles.boarding_of(view.serial_of(u)).is_some();
            assert_eq!(
                aboard,
                t <= fastest
                    + crate::testworld::shipped()
                        .rules
                        .config
                        .voyage
                        .straggler_turns,
                "{t} turns vs {fastest}"
            );
        }
        Ok(())
    }

    #[test]
    fn a_scouting_ship_is_called_off_to_carry_units_that_wait_for_a_ship() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let soldiers = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, 3);
        let boat = spawn(&mut w, P0, port(), 36 /* galley */, 1)[0];
        w.balance_farmers(P0);
        let mut ai = Ai::new(P0);
        let ship = PlayerView::new(&w, P0).serial_of(boat);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(ship, Role::Scout, None);
        strand(&mut ai, &mut w, &soldiers, port());
        for _ in 0..60 {
            run_turns(&mut ai, &mut w, 1);
            let view = PlayerView::new(&w, P0);
            if soldiers
                .iter()
                .all(|&u| ai.tasks(&w).roles.crossing_of(view.serial_of(u)).is_none())
            {
                break;
            }
        }
        let view = PlayerView::new(&w, P0);
        for &u in &soldiers {
            assert_eq!(
                view.own_position(u),
                Some(port()),
                "{:?}",
                ai.tasks(&w).roles
            );
        }
        assert!(
            !ai.tasks(&w).roles.is(ship, Role::Scout),
            "no longer scouting"
        );
        Ok(())
    }

    #[test]
    fn a_ship_fetches_the_walkers_and_not_a_unit_with_flight() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let soldiers = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, 2);
        let flier = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, 1)[0];
        w.scenario_enchant_unit(flier, f4x_def::rules::SpellId::new(55 /* flight */), P0);
        spawn(&mut w, P0, port(), 36 /* galley */, 1);
        w.balance_farmers(P0);
        let mut ai = Ai::new(P0);
        let mut all = soldiers.clone();
        all.push(flier);
        strand(&mut ai, &mut w, &all, port());
        run_turns(&mut ai, &mut w, 6);
        let view = PlayerView::new(&w, P0);
        let boarded = |u| ai.tasks(&w).roles.boarding_of(view.serial_of(u)).is_some();
        assert!(
            soldiers.iter().any(|&u| boarded(u)),
            "{:?}",
            ai.tasks(&w).roles
        );
        assert!(!boarded(flier), "the flier is not a passenger");
        Ok(())
    }

    #[test]
    fn without_a_free_ship_the_units_wait_where_they_stand() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let soldiers = spawn(&mut w, P0, land, 104, 2);
        w.balance_farmers(P0);
        let mut ai = Ai::new(P0);
        strand(&mut ai, &mut w, &soldiers, port());
        run_turns(&mut ai, &mut w, 3);
        assert!(voyages(&ai, &w).is_empty());
        let view = PlayerView::new(&w, P0);
        for &u in &soldiers {
            assert_eq!(view.own_position(u), Some(land));
            assert_eq!(
                ai.tasks(&w).roles.crossing_of(view.serial_of(u)),
                Some(Crossing::Sea)
            );
        }
        Ok(())
    }

    fn far_land(w: &World) -> Vec<Position> {
        let view = PlayerView::new(w, P0);
        let centre = at(ENEMY_CITY.0, ENEMY_CITY.1);
        let mut found: Vec<Position> = Vec::new();
        for y in 0..14 {
            for x in 20..40 {
                let p = at(x, y);
                if view
                    .terrain_class(p)
                    .is_some_and(|t| t != TerrainClass::Ocean)
                    && same_landmass(&view, centre, p)
                {
                    found.push(p);
                }
            }
        }
        found
    }

    #[test]
    fn groups_for_the_same_landmass_ride_one_ship() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = far_land(&w);
        let view = PlayerView::new(&w, P0);
        let a = *land.first().ok_or("land")?;
        let b = *land
            .iter()
            .find(|&&p| {
                view.distance(a, p)
                    .is_some_and(|d| (3..=levers().transport.merge_range).contains(&d))
            })
            .ok_or("a second destination")?;
        drop(view);
        let first = spawn(&mut w, P0, port(), 104 /* high_men_spearmen */, 2);
        let second = spawn(&mut w, P0, port(), 104 /* high_men_spearmen */, 1);
        spawn(&mut w, P0, port(), 36 /* galley */, 2);
        w.balance_farmers(P0);
        let mut ai = Ai::new(P0);
        strand(&mut ai, &mut w, &first, a);
        strand(&mut ai, &mut w, &second, b);
        run_turns(&mut ai, &mut w, 1);
        let trips = voyages(&ai, &w);
        assert_eq!(trips.len(), 1, "one ship: {:?}", ai.tasks(&w).roles);
        assert_eq!(trips[0].group.len(), 3);
        Ok(())
    }

    #[test]
    fn a_shared_ship_sails_for_the_lead_groups_destination() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = far_land(&w);
        let view = PlayerView::new(&w, P0);
        let a = *land.first().ok_or("land")?;
        let b = *land
            .iter()
            .find(|&&p| {
                view.distance(a, p)
                    .is_some_and(|d| (3..=levers().transport.merge_range).contains(&d))
            })
            .ok_or("a second destination")?;
        drop(view);
        let key = |p: Position| (p.plane as u8, p.y, p.x);
        let (lead_to, rider_to) = if key(a) < key(b) { (a, b) } else { (b, a) };
        let rider = spawn(&mut w, P0, port(), 104 /* high_men_spearmen */, 1);
        let lead = spawn(&mut w, P0, port(), 104 /* high_men_spearmen */, 2);
        spawn(&mut w, P0, port(), 36 /* galley */, 1);
        w.balance_farmers(P0);
        let mut ai = Ai::new(P0);
        strand(&mut ai, &mut w, &rider, rider_to);
        strand(&mut ai, &mut w, &lead, lead_to);
        run_turns(&mut ai, &mut w, 1);
        let trips = voyages(&ai, &w);
        assert_eq!(trips.len(), 1, "one ship: {:?}", ai.tasks(&w).roles);
        assert_eq!(trips[0].group.len(), 3, "the rider rides along");
        assert_eq!(trips[0].dest, lead_to, "the lead group's destination");
        Ok(())
    }

    #[test]
    fn a_settler_sets_the_course_of_a_shared_ship() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = far_land(&w);
        let view = PlayerView::new(&w, P0);
        let a = *land.first().ok_or("land")?;
        let b = *land
            .iter()
            .find(|&&p| {
                view.distance(a, p)
                    .is_some_and(|d| (3..=levers().transport.merge_range).contains(&d))
            })
            .ok_or("a second destination")?;
        drop(view);
        let soldiers = spawn(&mut w, P0, port(), 104, 2);
        let settler = spawn(&mut w, P0, port(), 111 /* high_men_settlers */, 1);
        spawn(&mut w, P0, port(), 36 /* galley */, 1);
        w.balance_farmers(P0);
        let mut ai = Ai::new(P0);
        strand(&mut ai, &mut w, &soldiers, a);
        let s = PlayerView::new(&w, P0).serial_of(settler[0]);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(s, Role::Settle, Some(b));
        ai.write(&mut Seat::new(&mut w, P0))
            .set_crossing(s, Some(Crossing::Sea));
        run_turns(&mut ai, &mut w, 1);
        let trips = voyages(&ai, &w);
        assert_eq!(trips.len(), 1, "{:?}", ai.tasks(&w).roles);
        assert_eq!(trips[0].dest, b, "the settler's site is the drop");
        assert!(trips[0].group.contains(&s));
        Ok(())
    }

    #[test]
    fn a_far_destination_does_not_ride_along() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = far_land(&w);
        let view = PlayerView::new(&w, P0);
        let a = *land.first().ok_or("land")?;
        let b = *land
            .iter()
            .find(|&&p| view.distance(a, p) == Some(3))
            .ok_or("a square 3 away")?;
        assert!(rides_along(&view, a, b, 3));
        assert!(!rides_along(&view, a, b, 2));
        let home = at(COAST_CITY.0, COAST_CITY.1);
        assert!(!rides_along(&view, a, home, 100), "another landmass");
        Ok(())
    }

    #[test]
    fn a_settler_gets_the_only_free_ship_before_soldiers() -> TestResult {
        use crate::roles::{Crossing, Role};
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = {
            let view = PlayerView::new(&w, P0);
            crate::naval::landing(&view, at(ENEMY_CITY.0, ENEMY_CITY.1))
                .ok_or("a shore on the far island")?
                .0
        };
        let site = {
            let view = PlayerView::new(&w, P0);
            (0..8i32)
                .flat_map(|dy| (-6..=6i32).map(move |dx| (dx, dy)))
                .filter_map(|(dx, dy)| view.shift(land, dx, dy))
                .find(|&p| {
                    p.y > port().y
                        && view.terrain_class(p) != Some(TerrainClass::Ocean)
                        && crate::view::is_coastal(&view, p)
                })
                .ok_or("a coastal tile on the far island south of the port")?
        };
        let soldiers = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, 2);
        let settler = spawn(&mut w, P0, port(), 111 /* high_men_settlers */, 1)[0];
        spawn(&mut w, P0, port(), 36 /* galley */, 1);
        let mut ai = Ai::new(P0);
        let serials: Vec<(hecs::Entity, f4x_core::world::serial::Serial, Position)> = {
            let view = PlayerView::new(&w, P0);
            soldiers
                .iter()
                .map(|&u| (u, view.serial_of(u), port()))
                .chain([(settler, view.serial_of(settler), site)])
                .collect()
        };
        for &(_, s, to) in &serials {
            let _ = ai
                .write(&mut Seat::new(&mut w, P0))
                .claim(s, Role::Settle, Some(to));
            ai.write(&mut Seat::new(&mut w, P0))
                .set_crossing(s, Some(Crossing::Sea));
        }
        crate::pickup::run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let boards = |u: hecs::Entity| {
            serials
                .iter()
                .find(|&&(e, _, _)| e == u)
                .and_then(|&(_, s, _)| ai.tasks(&w).roles.boarding_of(s))
        };
        assert!(boards(settler).is_some(), "the settler has the ship");
        assert!(soldiers.iter().all(|&u| boards(u).is_none()));
        Ok(())
    }

    fn booked(w: &mut Game, ai: &mut Ai, at_: Position, tile: Position) -> hecs::Entity {
        let soldier = spawn(w, P0, at_, 104 /* high_men_spearmen */, 1)[0];
        let ship = spawn(w, P0, port(), 36 /* galley */, 1)[0];
        let view = PlayerView::new(w, P0);
        let (s, ship_serial) = (view.serial_of(soldier), view.serial_of(ship));
        let _ = ai
            .write(&mut Seat::new(w, P0))
            .claim(s, Role::Reinforce, Some(port()));
        ai.write(&mut Seat::new(w, P0))
            .set_crossing(s, Some(Crossing::Sea));
        ai.write(&mut Seat::new(w, P0))
            .board_at(s, ship_serial, tile);
        soldier
    }

    fn said(ai: &Ai) -> Vec<String> {
        ai.take_refusals().into_iter().map(|r| r.reason).collect()
    }

    #[test]
    fn a_passenger_on_its_way_to_the_ship_passes_the_check() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let soldier = booked(&mut w, &mut ai, land, land);
        tidy_unit_registry(&mut ai, &mut Seat::new(&mut w, P0));
        let s = PlayerView::new(&w, P0).serial_of(soldier);
        assert!(said(&ai).is_empty());
        assert!(ai.tasks(&w).roles.boarding_of(s).is_some(), "still booked");
        Ok(())
    }

    #[test]
    fn a_passenger_that_is_neither_aboard_nor_on_its_way_is_let_off_and_keeps_its_tag() -> TestResult
    {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let soldier = booked(&mut w, &mut ai, land, land);
        let s = PlayerView::new(&w, P0).serial_of(soldier);
        let elsewhere = island_squares(&w, soldier, land, 6)
            .into_iter()
            .last()
            .ok_or("another square on the island")?;
        let ship = ai.tasks(&w).roles.with_of(s).ok_or("a ship")?;
        ai.write(&mut Seat::new(&mut w, P0))
            .board_at(s, ship, elsewhere);
        tidy_unit_registry(&mut ai, &mut Seat::new(&mut w, P0));
        let said = said(&ai);
        assert!(
            said.iter().any(|r| r.contains("not aboard ship")),
            "{said:?}"
        );
        assert_eq!(ai.tasks(&w).roles.boarding_of(s), None);
        assert_eq!(
            ai.tasks(&w).roles.crossing_of(s),
            Some(Crossing::Sea),
            "still waits"
        );
        assert!(ai
            .tasks(&w)
            .roles
            .waiting_for_ship()
            .iter()
            .any(|&(waiting, _)| waiting == s));
        Ok(())
    }

    #[test]
    fn a_passenger_whose_target_needs_no_sea_crossing_loses_the_tag_and_the_booking() -> TestResult
    {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let soldier = booked(&mut w, &mut ai, land, land);
        let s = PlayerView::new(&w, P0).serial_of(soldier);
        let near = island_squares(&w, soldier, land, 4)
            .into_iter()
            .last()
            .ok_or("another square on the island")?;
        ai.write(&mut Seat::new(&mut w, P0))
            .set_target(s, Role::Reinforce, Some(near));
        tidy_unit_registry(&mut ai, &mut Seat::new(&mut w, P0));
        assert!(said(&ai).is_empty());
        assert_eq!(ai.tasks(&w).roles.boarding_of(s), None);
        assert_eq!(ai.tasks(&w).roles.crossing_of(s), None, "no tag");
        Ok(())
    }

    #[test]
    fn a_waiting_unit_with_a_target_it_can_walk_to_loses_its_tag_quietly() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let soldier = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, 1)[0];
        let s = PlayerView::new(&w, P0).serial_of(soldier);
        let near = island_squares(&w, soldier, land, 4)
            .into_iter()
            .last()
            .ok_or("another square on the island")?;
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(s, Role::Reinforce, Some(near));
        ai.write(&mut Seat::new(&mut w, P0))
            .set_crossing(s, Some(Crossing::Sea));
        tidy_unit_registry(&mut ai, &mut Seat::new(&mut w, P0));
        assert!(said(&ai).is_empty());
        assert_eq!(ai.tasks(&w).roles.crossing_of(s), None);
        let far = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, 1)[0];
        let f = PlayerView::new(&w, P0).serial_of(far);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(f, Role::Reinforce, Some(port()));
        ai.write(&mut Seat::new(&mut w, P0))
            .set_crossing(f, Some(Crossing::Sea));
        tidy_unit_registry(&mut ai, &mut Seat::new(&mut w, P0));
        assert_eq!(ai.tasks(&w).roles.crossing_of(f), Some(Crossing::Sea));
        Ok(())
    }

    #[test]
    fn a_passenger_whose_plan_ended_is_let_off_without_a_word() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let soldier = booked(&mut w, &mut ai, land, land);
        let s = PlayerView::new(&w, P0).serial_of(soldier);
        ai.write(&mut Seat::new(&mut w, P0)).set_crossing(s, None);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(s, Role::Reinforce, None);
        ai.write(&mut Seat::new(&mut w, P0))
            .set_target(s, Role::Reinforce, None);
        tidy_unit_registry(&mut ai, &mut Seat::new(&mut w, P0));
        assert!(said(&ai).is_empty());
        assert_eq!(ai.tasks(&w).roles.boarding_of(s), None);
        assert_eq!(ai.tasks(&w).roles.crossing_of(s), None);
        Ok(())
    }

    #[test]
    fn a_passenger_that_flies_loses_the_tag_and_the_booking() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let flier = booked(&mut w, &mut ai, land, land);
        w.scenario_enchant_unit(flier, f4x_def::rules::SpellId::new(55 /* flight */), P0);
        tidy_unit_registry(&mut ai, &mut Seat::new(&mut w, P0));
        let said_flier = said(&ai);
        assert!(
            said_flier.iter().any(|r| r.contains("no walker")),
            "{said_flier:?}"
        );
        let s = PlayerView::new(&w, P0).serial_of(flier);
        assert_eq!(ai.tasks(&w).roles.boarding_of(s), None);
        assert_eq!(
            ai.tasks(&w).roles.crossing_of(s),
            None,
            "a flier waits for no ship"
        );
        Ok(())
    }

    #[test]
    fn a_passenger_whose_ship_is_gone_waits_for_another_without_a_word() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let soldier = booked(&mut w, &mut ai, land, land);
        let s = PlayerView::new(&w, P0).serial_of(soldier);
        let ship = ai.tasks(&w).roles.with_of(s).ok_or("a ship")?;
        let ship = {
            let view = PlayerView::new(&w, P0);
            view.my_unit(ship).ok_or("the ship")?
        };
        w.apply(P0, Command::DismissUnit { unit: ship });
        tidy_unit_registry(&mut ai, &mut Seat::new(&mut w, P0));
        assert!(said(&ai).is_empty());
        assert_eq!(ai.tasks(&w).roles.boarding_of(s), None);
        assert_eq!(
            ai.tasks(&w).roles.crossing_of(s),
            Some(Crossing::Sea),
            "still waits"
        );
        Ok(())
    }

    #[test]
    fn a_passenger_whose_boarding_square_gets_a_guarded_site_is_let_off() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let soldier = booked(&mut w, &mut ai, land, land);
        let s = PlayerView::new(&w, P0).serial_of(soldier);
        let tile = island_squares(&w, soldier, land, 6)
            .into_iter()
            .last()
            .ok_or("another square on the island")?;
        spawn_site(
            &mut w,
            tile,
            vec![(UnitId::new(174 /* zombies */), 1)],
            Vec::new(),
        )?;
        let ship = ai.tasks(&w).roles.with_of(s).ok_or("a ship")?;
        ai.write(&mut Seat::new(&mut w, P0)).board_at(s, ship, tile);
        tidy_unit_registry(&mut ai, &mut Seat::new(&mut w, P0));
        assert!(said(&ai).is_empty());
        assert_eq!(ai.tasks(&w).roles.boarding_of(s), None);
        assert_eq!(
            ai.tasks(&w).roles.crossing_of(s),
            Some(Crossing::Sea),
            "still waits"
        );
        Ok(())
    }

    #[test]
    fn units_are_fetched_past_a_guarded_site_on_the_best_beach() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let first = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, 1)[0];
        let start = island_squares(&w, first, land, 20)
            .into_iter()
            .last()
            .ok_or("a square away from the shore")?;
        let soldiers = spawn(&mut w, P0, start, 104 /* high_men_spearmen */, 2);
        w.apply(P0, Command::DismissUnit { unit: first });
        spawn(&mut w, P0, port(), 36 /* galley */, 1);
        w.balance_farmers(P0);
        let best = {
            let mut ai = Ai::new(P0);
            strand(&mut ai, &mut w, &soldiers, port());
            assign_ships(&mut ai, &mut Seat::new(&mut w, P0));
            let s = PlayerView::new(&w, P0).serial_of(soldiers[0]);
            ai.tasks(&w)
                .roles
                .boarding_of(s)
                .ok_or("a tile was chosen")?
        };
        assert_ne!(best, start, "the units have to walk to the beach");
        spawn_site(
            &mut w,
            best,
            vec![(UnitId::new(174 /* zombies */), 1)],
            Vec::new(),
        )?;
        let mut ai = Ai::new(P0);
        strand(&mut ai, &mut w, &soldiers, port());
        for _ in 0..60 {
            run_turns(&mut ai, &mut w, 1);
            let view = PlayerView::new(&w, P0);
            if soldiers
                .iter()
                .all(|&u| view.own_position(u) == Some(port()))
            {
                break;
            }
        }
        let view = PlayerView::new(&w, P0);
        for &u in &soldiers {
            assert_eq!(
                view.own_position(u),
                Some(port()),
                "{:?}",
                ai.tasks(&w).roles
            );
        }
        Ok(())
    }

    #[test]
    fn units_step_ashore_beside_a_guarded_site() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let soldiers = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, 2);
        let sea = {
            let view = PlayerView::new(&w, P0);
            sea_beside(&view, land).ok_or("a sea square beside the shore")?
        };
        spawn(&mut w, P0, sea, 36 /* galley */, 1);
        w.move_stack(&soldiers, sea).map_err(|e| format!("{e:?}"))?;
        w.balance_farmers(P0);
        spawn_site(
            &mut w,
            land,
            vec![(UnitId::new(174 /* zombies */), 1)],
            Vec::new(),
        )?;
        let mut ai = Ai::new(P0);
        voyage_with_all_aboard(&mut ai, &mut w, &soldiers, sea, land);
        for _ in 0..3 {
            ai.sail_voyages(&mut Seat::new(&mut w, P0), &mut Vec::new());
            w.play_round();
        }
        let view = PlayerView::new(&w, P0);
        for &u in &soldiers {
            let at = view.own_position(u).ok_or("a position")?;
            assert_eq!(view.terrain_class(at), view.terrain_class(land), "ashore");
            assert_ne!(at, land, "off the site");
        }
        Ok(())
    }

    #[test]
    fn a_ship_keeps_the_units_booked_until_they_have_stepped_ashore() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let soldiers = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, 2);
        let sea = {
            let view = PlayerView::new(&w, P0);
            sea_beside(&view, land).ok_or("a sea square beside the shore")?
        };
        spawn(&mut w, P0, sea, 36 /* galley */, 1);
        w.move_stack(&soldiers, sea).map_err(|e| format!("{e:?}"))?;
        crate::testworld::set_moves(&mut w, &soldiers, 0);
        w.balance_farmers(P0);
        let mut ai = Ai::new(P0);
        let group = voyage_with_all_aboard(&mut ai, &mut w, &soldiers, sea, land);
        let aboard = |w: &Game| {
            let view = PlayerView::new(w, P0);
            soldiers
                .iter()
                .filter(|&&u| view.own_position(u) == Some(sea))
                .count()
        };
        ai.sail_voyages(&mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(aboard(&w), soldiers.len(), "no moves");
        for &s in &group {
            assert_eq!(ai.tasks(&w).roles.boarding_of(s), Some(land), "booked");
            assert_eq!(ai.tasks(&w).roles.crossing_of(s), Some(Crossing::Sea));
        }
        w.play_round();
        ai.sail_voyages(&mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(aboard(&w), 0, "ashore");
        for &s in &group {
            assert_eq!(ai.tasks(&w).roles.boarding_of(s), None);
            assert_eq!(ai.tasks(&w).roles.crossing_of(s), None);
        }
        Ok(())
    }

    #[test]
    fn a_boarding_tile_with_little_room_takes_what_fits_and_the_rest_wait() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let land = shore(&w)?;
        let waiting = spawn(&mut w, P0, land, 104 /* high_men_spearmen */, 1)[0];
        let start = island_squares(&w, waiting, land, 6)
            .into_iter()
            .last()
            .ok_or("another square on the island")?;
        let fill = w.max_tile() - 1 - w.economy().army_at(land).len();
        spawn(&mut w, P0, land, 104, fill);
        let ship = spawn(&mut w, P0, port(), 36 /* galley */, 1)[0];
        let soldiers = spawn(&mut w, P0, start, 104, 3);
        w.balance_farmers(P0);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        strand(&mut ai, &mut w, &soldiers, port());
        let serials: Vec<_> = {
            let view = PlayerView::new(&w, P0);
            soldiers.iter().map(|&u| view.serial_of(u)).collect()
        };
        let ship = PlayerView::new(&w, P0).serial_of(ship);
        for &s in &serials {
            ai.write(&mut Seat::new(&mut w, P0)).board_at(s, ship, land);
        }
        walk_to_shore(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let view = PlayerView::new(&w, P0);
        let sent = soldiers
            .iter()
            .filter(|&&u| view.own_position(u) == Some(land) || view.unit_has_order(u))
            .count();
        assert_eq!(sent, 1, "the one place is taken");
        tidy_unit_registry(&mut ai, &mut Seat::new(&mut w, P0));
        assert!(said(&ai).is_empty());
        for &s in &serials {
            assert_eq!(
                ai.tasks(&w).roles.boarding_of(s),
                Some(land),
                "still booked"
            );
        }
        Ok(())
    }
}
