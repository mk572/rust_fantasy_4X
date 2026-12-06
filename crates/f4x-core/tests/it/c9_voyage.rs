//! Class 9, the ship handling: what it reads (`unit/voyage.rs`: the voyages recorded in the army
//! ledger, the choice of the boarding tile and the square a ship drops its load on) and what the
//! helper does with it (`unit/voyage_walk.rs`: the passengers looked over, walked aboard and
//! carried over), and the ship bridges it keeps (`unit/bridge_walk.rs`).

use crate::support::{around, worlds};
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::{Plane, Position, TerrainId};
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::rules::UnitId;
use f4x_core::unit::task::{Change, Crossing, Role};
use f4x_core::unit::task_walk::Check;
use f4x_core::unit::voyage::{drop_for, plan_group, shore_of, voyages, Pickup};
use f4x_core::unit::voyage_walk::PassengerFault;
use f4x_core::unit::Order;
use f4x_core::world::serial::Serial;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event, World};
use f4x_def::half_int::HalfInt;

/// A galley at sea and two spearmen on one square of the shore beside it.
struct Coast {
    player: PlayerId,
    ship: hecs::Entity,
    sea: Position,
    units: Vec<hecs::Entity>,
    land: Position,
}

fn ocean(w: &World, at: Position) -> bool {
    w.economy().terrain_class_at(at) == Some(TerrainClass::Ocean)
}

fn empty(w: &World, at: Position) -> bool {
    w.units().units_at(at).is_empty()
        && w.economy().city_at(at).is_none()
        && w.economy().feature_entity_at(at).is_none()
}

fn create(w: &mut Table, owner: PlayerId, pos: Position, unit: u16) -> hecs::Entity {
    w.apply(Command::CreateUnit {
        owner,
        pos,
        unit: UnitId::new(unit),
    });
    *w.units().all_units().last().expect("the new unit")
}

/// The first wizard, who has seen the whole map, beside an empty stretch of coast.
fn coast(w: &mut Table) -> Option<Coast> {
    let player = w.wizards()[0];
    w.reveal_map(player);
    let (width, height) = {
        let map = w.map().expect("a map");
        (map.width(), map.height())
    };
    let squares = (0..height).flat_map(|y| {
        (0..width).map(move |x| Position {
            x,
            y,
            plane: Plane::Arcanus,
        })
    });
    let (sea, land) = squares.filter(|&sea| ocean(w, sea)).find_map(|sea| {
        let near = around(w, sea);
        if !empty(w, sea) || !near.iter().all(|&p| empty(w, p)) {
            return None;
        }
        // A shore with room for a second ship beside it, for the tests that put one there.
        near.into_iter()
            .find(|&p| {
                !ocean(w, p)
                    && around(w, p)
                        .iter()
                        .filter(|&&q| q != sea && ocean(w, q) && empty(w, q))
                        .count()
                        > 0
            })
            .map(|land| (sea, land))
    })?;
    let ship = create(w, player, sea, 36 /* galley */);
    let units = (0..2)
        .map(|_| create(w, player, land, 104 /* high_men_spearmen */))
        .collect();
    Some(Coast {
        player,
        ship,
        sea,
        units,
        land,
    })
}

fn change(w: &mut Table, player: PlayerId, change: Change) {
    assert_eq!(w.apply(Command::Task { player, change }), Vec::new());
}

fn read(w: &Table, player: PlayerId) -> Vec<Pickup> {
    voyages(&w.player_tasks(player).roles)
}

#[test]
fn a_voyage_is_read_back_from_the_ledger_and_a_settler_sets_where_it_goes() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let player = case.player;
        let ship = w.units().serial_of(case.ship);
        let group: Vec<Serial> = case.units.iter().map(|&u| w.units().serial_of(u)).collect();
        let (first_to, settler_to) = (case.land, w.economy().cities_of(player)[0].1);
        for (&serial, role, to) in [
            (&group[0], Role::Reinforce, first_to),
            (&group[1], Role::Settle, settler_to),
        ]
        .iter()
        .map(|(s, r, t)| (*s, *r, *t))
        {
            change(
                &mut w,
                player,
                Change::Claim {
                    serial,
                    role,
                    to: Some(to),
                },
            );
        }
        change(
            &mut w,
            player,
            Change::PlanShip {
                ship,
                planned: 2,
                capacity: 2,
                to: case.sea,
                dest: None,
            },
        );
        assert_eq!(read(&w, player), Vec::new(), "{name}: nobody is booked");
        for &serial in &group {
            change(
                &mut w,
                player,
                Change::BoardAt {
                    serial,
                    ship,
                    tile: case.land,
                },
            );
        }
        assert_eq!(
            read(&w, player),
            vec![Pickup {
                ship,
                tile: case.land,
                sea: case.sea,
                dest: settler_to,
                group,
            }],
            "{name}"
        );
        tried += 1;
    }
    assert!(tried > 0, "no world had a coast to try");
}

#[test]
fn the_boarding_tile_lies_on_the_coast_and_the_ship_offered_takes_what_it_has_room_for() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let settings = &w.content().rules.ai_strategy.transport;
        let view = PlayerView::new(&w, case.player);
        for room in [1, case.units.len()] {
            let plan = plan_group(
                &view,
                &case.units,
                &case.units,
                case.land,
                &[(case.ship, room)],
                settings,
            )
            .unwrap_or_else(|| panic!("{name}: no plan"));
            assert_eq!(plan.ship, case.ship, "{name}");
            assert_eq!(plan.units.len(), room, "{name}");
            assert!(!ocean(&w, plan.tile), "{name}: {plan:?}");
            assert!(ocean(&w, plan.sea), "{name}: {plan:?}");
            assert_eq!(view.distance(plan.tile, plan.sea), Some(1), "{name}");
        }
        assert!(
            plan_group(&view, &case.units, &case.units, case.land, &[], settings).is_none(),
            "{name}: no ship, no plan"
        );
        tried += 1;
    }
    assert!(tried > 0, "no world had a coast to try");
}

#[test]
fn a_ship_drops_its_load_on_the_sea_beside_the_target_and_the_units_step_onto_land() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let view = PlayerView::new(&w, case.player);
        let drop = drop_for(&view, case.ship, case.land)
            .unwrap_or_else(|| panic!("{name}: nowhere to drop"));
        assert!(ocean(&w, drop), "{name}: {drop:?}");
        assert_eq!(view.distance(drop, case.land), Some(1), "{name}");
        let shore = shore_of(&view, drop, case.land).expect("a shore");
        assert_eq!(shore, case.land, "{name}: the target itself is free");
        tried += 1;
    }
    assert!(tried > 0, "no world had a coast to try");
}

fn check(w: &mut Table, player: PlayerId, check: Check) -> Vec<Event> {
    w.apply(Command::CheckTasks {
        player,
        check,
        door: None,
    })
}

/// The units wait for a ship to take them to `to` and are booked on it, to board at `tile`.
/// Their creation numbers and the ship's.
fn book(w: &mut Table, case: &Coast, to: Position, tile: Position) -> (Serial, Vec<Serial>) {
    let player = case.player;
    let ship = w.units().serial_of(case.ship);
    let group: Vec<Serial> = case.units.iter().map(|&u| w.units().serial_of(u)).collect();
    let (role, party) = (
        Role::TransportReady,
        w.player_tasks(player).roles.new_party(),
    );
    change(
        w,
        player,
        Change::PlanShip {
            ship,
            planned: 2,
            capacity: 2,
            to: case.sea,
            dest: None,
        },
    );
    change(
        w,
        player,
        Change::Group {
            serials: vec![ship],
            role,
            party,
            with: None,
        },
    );
    for &serial in &group {
        change(
            w,
            player,
            Change::Claim {
                serial,
                role: Role::Reinforce,
                to: Some(to),
            },
        );
        change(
            w,
            player,
            Change::SetCrossing {
                serial,
                crossing: Some(Crossing::Sea),
            },
        );
        change(w, player, Change::BoardAt { serial, ship, tile });
    }
    (ship, group)
}

/// The empty land squares the units can walk to, their own left out.
fn walkable(w: &World, units: &[hecs::Entity], from: Position) -> Vec<Position> {
    let mut squares: Vec<Position> = w
        .reachable_squares(units)
        .into_iter()
        .filter(|&p| p != from && !ocean(w, p) && empty(w, p))
        .collect();
    squares.sort_by_key(|p| (p.plane as u8, p.y, p.x));
    squares
}

/// An empty land square of the coast's plane that the units cannot walk to for the water between.
fn over_the_sea(w: &World, case: &Coast) -> Option<Position> {
    let map = w.map().expect("a map");
    (0..map.height())
        .flat_map(|y| {
            (0..map.width()).map(move |x| Position {
                x,
                y,
                plane: case.land.plane,
            })
        })
        .filter(|&p| !ocean(w, p) && empty(w, p))
        .find(|&p| {
            w.find_path(&case.units, p).is_none()
                && matches!(
                    w.why_no_path(&case.units, p),
                    f4x_core::unit::pathing::failure::NoPath::CutOff { .. }
                )
        })
}

#[test]
fn booked_units_walk_to_their_boarding_tile() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let Some(&tile) = walkable(&w, &case.units, case.land).first() else {
            continue;
        };
        book(&mut w, &case, case.land, tile);
        check(&mut w, case.player, Check::Boarding);
        for &u in &case.units {
            assert!(
                w.unit_has_order(u) || w.units().unit_position(u) != Some(case.land),
                "{name}: did not set out"
            );
        }
        tried += 1;
    }
    assert!(tried > 0, "no world had a coast to try");
}

#[test]
fn units_with_no_walk_to_their_boarding_tile_are_taken_off_the_list_and_told() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let Some(far) = over_the_sea(&w, &case) else {
            continue;
        };
        let (_, group) = book(&mut w, &case, far, far);
        let events = check(&mut w, case.player, Check::Boarding);
        assert!(
            matches!(
                events.as_slice(),
                [Event::BoardingBlocked { units, tile, .. }] if *units == group && *tile == far
            ),
            "{name}: {events:?}"
        );
        let tasks = w.player_tasks(case.player);
        for &s in &group {
            assert_eq!(tasks.roles.boarding_of(s), None, "{name}");
            assert_eq!(tasks.roles.crossing_of(s), Some(Crossing::Sea), "{name}");
        }
        tried += 1;
    }
    assert!(tried > 0, "no world had land over the sea");
}

#[test]
fn a_booked_unit_that_is_not_on_its_way_is_told_and_one_that_can_walk_loses_its_tag_quietly() {
    let (mut astray, mut walking) = (0, 0);
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let Some(&near) = walkable(&w, &case.units, case.land).first() else {
            continue;
        };
        // The units stand on their boarding tile and the target needs no ship: the booking is
        // over, which is the world's doing.
        let (ship, group) = book(&mut w, &case, near, case.land);
        let events = check(&mut w, case.player, Check::Passengers);
        assert_eq!(events, Vec::new(), "{name}");
        let tasks = w.player_tasks(case.player);
        for &s in &group {
            assert_eq!(tasks.roles.boarding_of(s), None, "{name}");
            assert_eq!(tasks.roles.crossing_of(s), None, "{name}");
        }
        assert!(
            tasks.roles.is(ship, Role::AwaitingOrders),
            "{name}: the ship has nobody left to fetch"
        );
        walking += 1;
    }
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let (Some(far), Some(&tile)) = (
            over_the_sea(&w, &case),
            walkable(&w, &case.units, case.land).first(),
        ) else {
            continue;
        };
        // Booked to board elsewhere, and standing there with no walk.
        let (ship, group) = book(&mut w, &case, far, tile);
        let events = check(&mut w, case.player, Check::Passengers);
        assert_eq!(events.len(), group.len(), "{name}: {events:?}");
        for (event, &serial) in events.iter().zip(&group) {
            assert_eq!(
                *event,
                Event::PassengerLeft {
                    player: case.player,
                    unit: serial,
                    faults: vec![PassengerFault::Astray {
                        ship,
                        tile,
                        at: Some(case.land),
                    }],
                },
                "{name}"
            );
        }
        let tasks = w.player_tasks(case.player);
        for &s in &group {
            assert_eq!(tasks.roles.boarding_of(s), None, "{name}");
            assert_eq!(tasks.roles.crossing_of(s), Some(Crossing::Sea), "{name}");
        }
        astray += 1;
    }
    assert!(walking > 0 && astray > 0, "no world had a case to try");
}

/// A turn of the owner passes: the walks go on and the moves come back.
fn pass_turn(w: &mut Table, player: PlayerId, turn: u32) {
    w.end_player_turn(player);
    w.start_player_turn(player, turn);
}

#[test]
fn a_voyage_takes_the_units_aboard_sails_and_puts_them_ashore() {
    let mut landed = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let player = case.player;
        // A square of another coast the ship can reach.
        let far = {
            let view = PlayerView::new(&w, player);
            walkable(&w, &case.units, case.land).into_iter().find(|&p| {
                view.distance(p, case.land).is_some_and(|d| d > 2)
                    && drop_for(&view, case.ship, p).is_some()
            })
        };
        let Some(far) = far else {
            continue;
        };
        let (ship, group) = book(&mut w, &case, far, case.land);
        for &serial in &group {
            let role = Role::March;
            change(
                &mut w,
                player,
                Change::Claim {
                    serial,
                    role,
                    to: Some(far),
                },
            );
        }
        check(&mut w, player, Check::Voyages);
        assert!(
            case.units
                .iter()
                .all(|&u| w.units().unit_position(u) == Some(case.sea)),
            "{name}: aboard"
        );
        for turn in 2..40 {
            if voyages(&w.player_tasks(player).roles).is_empty() {
                break;
            }
            pass_turn(&mut w, player, turn);
            check(&mut w, player, Check::Voyages);
        }
        let tasks = w.player_tasks(player);
        assert_eq!(voyages(&tasks.roles), Vec::new(), "{name}: still under way");
        for (&u, &s) in case.units.iter().zip(&group) {
            let at = w.units().unit_position(u).expect("a square");
            assert!(!ocean(&w, at), "{name}: at sea {at:?}");
            assert_ne!(at, case.land, "{name}: not carried");
            assert_eq!(tasks.roles.crossing_of(s), None, "{name}");
            assert_eq!(tasks.roles.boarding_of(s), None, "{name}");
            assert!(!tasks.roles.is(s, Role::March), "{name}: free once ashore");
        }
        assert!(
            tasks.roles.is(ship, Role::AwaitingOrders),
            "{name}: the ship"
        );
        landed += 1;
    }
    assert!(landed > 0, "no world had a voyage to try");
}

/// A ship that stops in a port on its way keeps its group: in the city the units are no
/// passengers, yet they are not walked back to their boarding tile, and the ship sails out with
/// them (task 917: it sailed alone, and the units were called to it over the sea every round).
#[test]
fn a_ship_in_a_port_on_its_way_sails_on_with_its_units() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let player = case.player;
        let Some(&tile) = walkable(&w, &case.units, case.land).first() else {
            continue;
        };
        // The units stand in a port on the shore, and the ship comes in.
        w.scenario_found_city(player, case.land, "Port", None, 1);
        let entered = w.apply(Command::GoTo {
            units: vec![case.ship],
            to: case.land,
        });
        if w.units().unit_position(case.ship) != Some(case.land) {
            panic!("{name}: the ship did not enter the port: {entered:?}");
        }
        let far = {
            let view = PlayerView::new(&w, player);
            walkable(&w, &case.units, case.land).into_iter().find(|&p| {
                view.distance(p, case.land).is_some_and(|d| d > 2)
                    && drop_for(&view, case.ship, p).is_some_and(|d| d != case.land)
            })
        };
        let Some(far) = far else {
            continue;
        };
        book(&mut w, &case, far, tile);
        pass_turn(&mut w, player, 2);
        check(&mut w, player, Check::Boarding);
        for &u in &case.units {
            assert!(!w.unit_has_order(u), "{name}: walked off the ship");
            assert_eq!(w.units().unit_position(u), Some(case.land), "{name}");
        }
        check(&mut w, player, Check::Voyages);
        let ship_at = w.units().unit_position(case.ship);
        assert_ne!(ship_at, Some(case.land), "{name}: the ship sailed");
        for &u in &case.units {
            assert_eq!(w.units().unit_position(u), ship_at, "{name}: left behind");
        }
        tried += 1;
    }
    assert!(tried > 0, "no world had a port to try");
}

/// A booked unit that stands where no sea lies between it and its target (it walked ashore beside
/// the ship, onto its target) has ended its crossing: the booking goes without a word (task 915:
/// it was told as a passenger astray).
#[test]
fn a_booked_unit_whose_crossing_is_over_leaves_its_ship_without_a_fault() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let player = case.player;
        let Some(&tile) = walkable(&w, &case.units, case.land)
            .iter()
            .find(|&&p| p != case.land)
        else {
            continue;
        };
        // Their target is the square they stand on.
        let (_, group) = book(&mut w, &case, case.land, tile);
        let told = check(&mut w, player, Check::Passengers);
        assert!(
            !told
                .iter()
                .any(|e| matches!(e, Event::PassengerLeft { .. })),
            "{name}: {told:?}"
        );
        for serial in group {
            assert_eq!(
                w.player_tasks(player).roles.boarding_of(serial),
                None,
                "{name}: the booking is over"
            );
        }
        tried += 1;
    }
    assert!(tried > 0, "no world had a coast to try");
}

/// A booked unit that still holds a walk to another square (given before it was booked) is sent to
/// its boarding tile, and is no passenger astray (task 915: it was passed over as walking, its old
/// walk ended, and the look over the passengers dropped it).
#[test]
fn a_booked_unit_walking_elsewhere_is_sent_to_its_boarding_tile() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let player = case.player;
        let squares = walkable(&w, &case.units, case.land);
        let (Some(&tile), Some(&elsewhere)) = (squares.first(), squares.last()) else {
            continue;
        };
        if tile == elsewhere {
            continue;
        }
        let (_, group) = book(&mut w, &case, case.sea, tile);
        let unit = case.units[0];
        // A walk it holds on: no moves are left this turn.
        w.scenario_set_moves_left(unit, HalfInt::ZERO);
        w.apply(Command::GoTo {
            units: vec![unit],
            to: elsewhere,
        });
        let goal = |w: &Table| match w.unit_order(unit) {
            Some(Order::GoTo(path)) => path.last().copied(),
            _ => None,
        };
        assert_eq!(goal(&w), Some(elsewhere), "{name}: the old walk");
        check(&mut w, player, Check::Boarding);
        assert_eq!(goal(&w), Some(tile), "{name}: sent to its boarding tile");
        let told = check(&mut w, player, Check::Passengers);
        assert!(
            !told
                .iter()
                .any(|e| matches!(e, Event::PassengerLeft { unit, .. } if *unit == group[0])),
            "{name}: {told:?}"
        );
        tried += 1;
    }
    assert!(tried > 0, "no world had a coast to try");
}

/// A booked unit that stands on its boarding tile and still holds a walk elsewhere has the walk
/// ended: it would walk on at the end of the turn, off its tile, and the look over the passengers
/// would drop it (task 937: the ship moves each turn, the tile with it, and the unit's old walk
/// to its muster point dragged it along the shore).
#[test]
fn a_booked_unit_on_its_tile_holding_a_walk_elsewhere_waits_there() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let player = case.player;
        let Some(&elsewhere) = walkable(&w, &case.units, case.land).last() else {
            continue;
        };
        // The units stand on the tile they are booked to board at.
        let (_, group) = book(&mut w, &case, case.sea, case.land);
        let unit = case.units[0];
        w.scenario_set_moves_left(unit, HalfInt::ZERO);
        w.apply(Command::GoTo {
            units: vec![unit],
            to: elsewhere,
        });
        assert!(w.unit_has_order(unit), "{name}: the old walk");
        check(&mut w, player, Check::Boarding);
        assert!(!w.unit_has_order(unit), "{name}: the walk is ended");
        assert_eq!(w.units().unit_position(unit), Some(case.land), "{name}");
        let told = check(&mut w, player, Check::Passengers);
        assert!(
            !told
                .iter()
                .any(|e| matches!(e, Event::PassengerLeft { unit, .. } if *unit == group[0])),
            "{name}: {told:?}"
        );
        tried += 1;
    }
    assert!(tried > 0, "no world had a coast to try");
}

/// A booked unit given another target leaves its ship with its sea tag: the place was for the old
/// target (task 915: a scout whose target was dropped stayed booked with no tag, and the sweep of
/// the passengers told it as a fault).
#[test]
fn a_booked_unit_given_another_target_leaves_its_ship() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let player = case.player;
        let Some(&tile) = walkable(&w, &case.units, case.land).first() else {
            continue;
        };
        let (_, group) = book(&mut w, &case, case.sea, tile);
        let serial = group[0];
        assert!(
            w.player_tasks(player).roles.boarding_of(serial).is_some(),
            "{name}"
        );
        change(
            &mut w,
            player,
            Change::SetTarget {
                serial,
                role: Role::Reinforce,
                to: None,
            },
        );
        {
            let roles = &w.player_tasks(player).roles;
            assert_eq!(roles.boarding_of(serial), None, "{name}");
            assert_eq!(roles.with_of(serial), None, "{name}");
        }
        let told = check(&mut w, player, Check::Passengers);
        assert!(
            !told
                .iter()
                .any(|e| matches!(e, Event::PassengerLeft { unit, .. } if *unit == serial)),
            "{name}: {told:?}"
        );
        tried += 1;
    }
    assert!(tried > 0, "no world had a coast to try");
}

/// A ship that ends a turn in a port on its way still holds its order on: the voyage sends it again
/// with its units, which stand in the city and are no passengers there (task 915: the order took
/// the ship on alone, and the units left in the port were dropped from its list).
#[test]
fn a_ship_with_an_order_in_a_port_on_its_way_takes_its_units_along() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let player = case.player;
        let Some(&tile) = walkable(&w, &case.units, case.land).first() else {
            continue;
        };
        w.scenario_found_city(player, case.land, "Port", None, 1);
        w.apply(Command::GoTo {
            units: vec![case.ship],
            to: case.land,
        });
        if w.units().unit_position(case.ship) != Some(case.land) {
            continue;
        }
        let far = {
            let view = PlayerView::new(&w, player);
            walkable(&w, &case.units, case.land).into_iter().find(|&p| {
                view.distance(p, case.land).is_some_and(|d| d > 2)
                    && drop_for(&view, case.ship, p).is_some_and(|d| d != case.land)
            })
        };
        let Some(far) = far else {
            continue;
        };
        book(&mut w, &case, far, tile);
        let drop = drop_for(&PlayerView::new(&w, player), case.ship, far).expect("a drop");
        // The ship stopped here on its way: it holds its order to the drop, units in the port.
        let ship = w.units().serial_of(case.ship);
        change(&mut w, player, Change::Depart { ship, to: drop });
        w.scenario_set_moves_left(case.ship, HalfInt::ZERO);
        w.apply(Command::GoTo {
            units: vec![case.ship],
            to: drop,
        });
        if !w.unit_has_order(case.ship) || w.units().unit_position(case.ship) != Some(case.land) {
            panic!("{name}: the ship holds its order in the port");
        }
        pass_turn(&mut w, player, 2);
        check(&mut w, player, Check::Voyages);
        w.end_player_turn(player);
        let ship_at = w.units().unit_position(case.ship);
        assert_ne!(ship_at, Some(case.land), "{name}: the ship sailed");
        for &u in &case.units {
            assert_eq!(
                w.units().unit_position(u),
                ship_at,
                "{name}: left in the port"
            );
        }
        tried += 1;
    }
    assert!(tried > 0, "no world had a port to try");
}

/// A ship in a port sent to its pickup takes along the units of its group that stand with it in the
/// port: there they are in the city, no passengers (task 915: the ship sailed alone, and the unit
/// left behind, passed over by the walk to boarding as aboard, was dropped from its list).
#[test]
fn a_ship_leaving_a_port_for_its_pickup_takes_the_units_beside_it() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let player = case.player;
        let Some(&tile) = walkable(&w, &case.units, case.land).first() else {
            continue;
        };
        w.scenario_found_city(player, case.land, "Port", None, 1);
        w.apply(Command::GoTo {
            units: vec![case.ship],
            to: case.land,
        });
        if w.units().unit_position(case.ship) != Some(case.land) {
            continue;
        }
        // One unit waits in the port with the ship, the other on the boarding tile.
        let in_port = case.units[0];
        let ashore = create(&mut w, player, tile, 104 /* high_men_spearmen */);
        let case = Coast {
            units: vec![in_port, ashore],
            ..case
        };
        book(&mut w, &case, case.sea, tile);
        check(&mut w, player, Check::Voyages);
        let ship_at = w.units().unit_position(case.ship);
        assert_ne!(ship_at, Some(case.land), "{name}: the ship sailed");
        assert_eq!(
            w.units().unit_position(in_port),
            ship_at,
            "{name}: left in the port"
        );
        tried += 1;
    }
    assert!(tried > 0, "no world had a port to try");
}

/// A booked unit aboard another ship than its own walks ashore to its boarding tile, and is no
/// passenger astray (task 915: it was passed over as aboard, and dropped every turn).
#[test]
fn a_booked_unit_aboard_another_ship_walks_to_its_boarding_tile() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let player = case.player;
        // Another ship beside the boarding tile, and a unit of the group aboard it.
        let Some(&other) = around(&w, case.land)
            .iter()
            .find(|&&p| p != case.sea && ocean(&w, p) && empty(&w, p))
        else {
            continue;
        };
        let carrier = create(&mut w, player, other, 36 /* galley */);
        let unit = case.units[0];
        w.apply(Command::GoTo {
            units: vec![unit],
            to: other,
        });
        if w.economy().carrier_of(unit) != Some(carrier) {
            continue;
        }
        let (_, group) = book(&mut w, &case, case.sea, case.land);
        check(&mut w, player, Check::Boarding);
        let goal = match w.unit_order(unit) {
            Some(Order::GoTo(path)) => path.last().copied(),
            _ => w.units().unit_position(unit),
        };
        assert_eq!(goal, Some(case.land), "{name}: sent ashore to its tile");
        let told = check(&mut w, player, Check::Passengers);
        assert!(
            !told
                .iter()
                .any(|e| matches!(e, Event::PassengerLeft { unit, .. } if *unit == group[0])),
            "{name}: {told:?}"
        );
        tried += 1;
    }
    assert!(tried > 0, "no world had a coast to try");
}

/// A ship shared by two groups bound for different places sails for the destination its plan was
/// made for, not the one of the group's first unit (task 933: the plan checked a landing for the
/// lead group's port, and the voyage sailed for the other group's inland target, with none).
#[test]
fn a_shared_ship_sails_for_the_destination_it_was_planned_for() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let player = case.player;
        let squares = walkable(&w, &case.units, case.land);
        let (Some(&tile), Some(&planned), Some(&other)) =
            (squares.first(), squares.get(1), squares.last())
        else {
            continue;
        };
        if planned == other {
            continue;
        }
        let ship = w.units().serial_of(case.ship);
        let plan = Change::PlanShip {
            ship,
            planned: 2,
            capacity: 2,
            to: case.sea,
            dest: Some(planned),
        };
        change(&mut w, player, plan);
        // The first unit (the lower serial) rides along, bound elsewhere; the second leads.
        let group: Vec<Serial> = case.units.iter().map(|&u| w.units().serial_of(u)).collect();
        for (&serial, to) in group.iter().zip([other, planned]) {
            let to = Some(to);
            change(
                &mut w,
                player,
                Change::Claim {
                    serial,
                    role: Role::Reinforce,
                    to,
                },
            );
            let crossing = Some(Crossing::Sea);
            change(&mut w, player, Change::SetCrossing { serial, crossing });
            change(&mut w, player, Change::BoardAt { serial, ship, tile });
        }
        let trips = read(&w, player);
        assert_eq!(trips.len(), 1, "{name}");
        assert_eq!(trips[0].dest, planned, "{name}: the planned destination");
        tried += 1;
    }
    assert!(tried > 0, "no world had a coast to try");
}

/// An inland target with a lake beside it is reached from a coast on the ship's waters: the drop
/// is a sea square the ship can sail to, not the lake (task 934: the drop was none, and a loaded
/// ship waited at sea).
#[test]
fn an_inland_target_beside_a_lake_is_dropped_at_a_coast_the_ship_reaches() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let player = case.player;
        // A target deep in a block of land made four squares from the coast, a lake beside it.
        let block = |w: &World, p: Position| {
            let mut squares = around(w, p);
            squares.extend(squares.clone().into_iter().flat_map(|q| around(w, q)));
            squares.sort_by_key(|q| (q.y, q.x));
            squares.dedup();
            squares
        };
        let ring: Vec<Position> = (-4i32..=4)
            .flat_map(|dy| (-4i32..=4).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| dx.abs().max(dy.abs()) == 4)
            .filter_map(|(dx, dy)| {
                let (x, y) = (case.land.x as i32 + dx, case.land.y as i32 + dy);
                let height = w.map().expect("a map").height() as i32;
                let width = w.map().expect("a map").width() as i32;
                (0..height).contains(&y).then(|| Position {
                    x: x.rem_euclid(width) as _,
                    y: y as _,
                    plane: case.land.plane,
                })
            })
            .collect();
        let Some(dest) = ring.into_iter().find(|&p| {
            block(&w, p)
                .iter()
                .all(|&q| empty(&w, q) && q != case.sea && w.economy().lair_at(q).is_none())
        }) else {
            continue;
        };
        for q in block(&w, dest) {
            w.scenario_set_terrain(q, TerrainId(4 /* grassland */));
        }
        let lake = around(&w, dest)[0];
        w.scenario_set_terrain(lake, TerrainId(8 /* ocean */));
        assert!(ocean(&w, lake), "{name}: the lake");
        let view = PlayerView::new(&w, player);
        let drop = drop_for(&view, case.ship, dest);
        let Some(drop) = drop else {
            panic!("{name}: no drop for {dest:?} beside the lake {lake:?}");
        };
        assert_ne!(drop, lake, "{name}");
        assert!(
            w.units().unit_position(case.ship) == Some(drop)
                || w.find_path(&[case.ship], drop).is_some(),
            "{name}: the ship reaches {drop:?}"
        );
        tried += 1;
    }
    assert!(tried > 0, "no world had room for the block");
}

/// A loaded ship with no landing it can reach for its destination brings its units back ashore
/// where they boarded, and the voyage ends (task 935: it waited at sea with them for good).
#[test]
fn a_loaded_ship_with_no_landing_puts_its_units_back_ashore() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let player = case.player;
        // A destination on the other plane: no sea of the ship's lies beside it.
        let Some(far) = w
            .units()
            .all_units()
            .into_iter()
            .filter_map(|u| w.units().unit_position(u))
            .find(|p| p.plane != case.land.plane && !ocean(&w, *p))
        else {
            continue;
        };
        w.apply(Command::GoTo {
            units: case.units.clone(),
            to: case.sea,
        });
        if case
            .units
            .iter()
            .any(|&u| w.economy().carrier_of(u) != Some(case.ship))
        {
            continue;
        }
        let (ship, group) = book(&mut w, &case, far, case.land);
        assert_eq!(
            drop_for(&PlayerView::new(&w, player), case.ship, far),
            None,
            "{name}: no landing"
        );
        // A new turn: the units have their moves again.
        for &u in &case.units {
            w.scenario_set_moves_left(u, HalfInt::from_int(1));
        }
        check(&mut w, player, Check::Voyages);
        for &u in &case.units {
            assert_eq!(w.economy().carrier_of(u), None, "{name}: put ashore");
        }
        let roles = &w.player_tasks(player).roles;
        for &serial in &group {
            assert_eq!(roles.boarding_of(serial), None, "{name}: the booking ends");
        }
        assert_eq!(
            roles.role_of(ship),
            Some(Role::AwaitingOrders),
            "{name}: the ship is free"
        );
        tried += 1;
    }
    assert!(tried > 0, "no world had a coast and another plane to try");
}

/// The same from another sea square: the ship sails back to the sea square beside the boarding
/// tile with its units aboard, and they step ashore there (task 935).
#[test]
fn a_loaded_ship_with_no_landing_sails_back_to_where_they_boarded() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let player = case.player;
        let Some(far) = w
            .units()
            .all_units()
            .into_iter()
            .filter_map(|u| w.units().unit_position(u))
            .find(|p| p.plane != case.land.plane && !ocean(&w, *p))
        else {
            continue;
        };
        let Some(&away) = around(&w, case.sea)
            .iter()
            .find(|&&p| ocean(&w, p) && empty(&w, p) && p != case.land)
        else {
            continue;
        };
        // The units aboard, the ship one square off the pickup.
        w.apply(Command::GoTo {
            units: case.units.clone(),
            to: case.sea,
        });
        w.apply(Command::GoTo {
            units: vec![case.ship],
            to: away,
        });
        if w.units().unit_position(case.ship) != Some(away)
            || case
                .units
                .iter()
                .any(|&u| w.economy().carrier_of(u) != Some(case.ship))
        {
            continue;
        }
        book(&mut w, &case, far, case.land);
        for _ in 0..3 {
            for &u in case.units.iter().chain([&case.ship]) {
                w.scenario_set_moves_left(u, HalfInt::from_int(2));
            }
            check(&mut w, player, Check::Voyages);
        }
        assert_eq!(
            w.units().unit_position(case.ship),
            Some(case.sea),
            "{name}: the ship is back"
        );
        for &u in &case.units {
            assert_eq!(w.economy().carrier_of(u), None, "{name}: put ashore");
        }
        tried += 1;
    }
    assert!(tried > 0, "no world had a coast and another plane to try");
}

#[test]
fn a_walk_of_a_voyage_the_game_refuses_is_told_with_its_units_and_destination() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        // Units across the water stand on their boarding tile: the ship's square is no walk away.
        let Some(far) = over_the_sea(&w, &case) else {
            continue;
        };
        let units = (0..case.units.len())
            .map(|_| {
                create(&mut w, case.player, far, 104 /* high_men_spearmen */)
            })
            .collect();
        let case = Coast { units, ..case };
        book(&mut w, &case, case.land, far);
        let events = check(&mut w, case.player, Check::Voyages);
        assert!(
            events.iter().any(|e| matches!(
                e,
                Event::HelperOrderFailed { order, .. }
                    if **order == Command::GoTo { units: case.units.clone(), to: case.sea }
            )),
            "{name}: {events:?}"
        );
        tried += 1;
    }
    assert!(tried > 0, "no world had land over the sea");
}

/// The ship of the case holds a bridge role for `post`.
fn post_at(w: &mut Table, case: &Coast, post: Option<Position>) -> Serial {
    let serial = w.units().serial_of(case.ship);
    let role = Role::Bridge;
    change(
        w,
        case.player,
        Change::Claim {
            serial,
            role,
            to: post,
        },
    );
    serial
}

#[test]
fn a_ship_with_a_bridge_role_is_parked_on_its_square_and_taken_off_when_the_role_is_gone() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        let serial = post_at(&mut w, &case, Some(case.sea));
        check(&mut w, case.player, Check::Bridges);
        assert!(w.economy().is_bridge(case.ship), "{name}");
        // Another look changes nothing.
        assert_eq!(
            check(&mut w, case.player, Check::Bridges),
            Vec::new(),
            "{name}"
        );
        assert!(w.economy().is_bridge(case.ship), "{name}");
        change(&mut w, case.player, Change::ReleaseAny { serial });
        check(&mut w, case.player, Check::Bridges);
        assert!(!w.economy().is_bridge(case.ship), "{name}");
        // A bridge role with no square is given back.
        let serial = post_at(&mut w, &case, None);
        check(&mut w, case.player, Check::Bridges);
        assert!(
            !w.player_tasks(case.player).roles.is(serial, Role::Bridge),
            "{name}"
        );
        assert!(!w.economy().is_bridge(case.ship), "{name}");
        tried += 1;
    }
    assert!(tried > 0, "no world had a coast to try");
}

/// One look over the bridges where one ship sails and the other is refused: the command is not
/// refused for it (the game would drop it from the record, though a ship moved, task 919). The
/// refusal is told with the order that was refused.
#[test]
fn a_helper_order_refused_beside_one_that_moved_refuses_nothing_of_the_command() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        if w.economy().city_at(case.land).is_some() {
            continue;
        }
        let post = {
            let view = PlayerView::new(&w, case.player);
            seas_two_off(&view, case.sea)
                .into_iter()
                .find(|&p| w.find_path(&[case.ship], p).is_some())
        };
        let Some(post) = post else {
            continue;
        };
        // The case's ship is posted on land, which no ship reaches; a second one out to sea.
        post_at(&mut w, &case, Some(case.land));
        let sailor = create(&mut w, case.player, case.sea, 36 /* galley */);
        let serial = w.units().serial_of(sailor);
        change(
            &mut w,
            case.player,
            Change::Claim {
                serial,
                role: Role::Bridge,
                to: Some(post),
            },
        );
        let events = check(&mut w, case.player, Check::Bridges);
        assert_ne!(
            w.units().unit_position(sailor),
            Some(case.sea),
            "{name}: the second ship sailed"
        );
        assert!(
            !events.iter().any(|e| matches!(e, Event::Rejected(_))),
            "{name}: {events:?}"
        );
        assert!(
            events.iter().any(|e| matches!(
                e,
                Event::HelperOrderFailed { order, why: Some(_), .. }
                    if **order == Command::GoTo { units: vec![case.ship], to: case.land }
            )),
            "{name}: {events:?}"
        );
        tried += 1;
    }
    assert!(tried > 0, "no world had a coast to try");
}

/// The squares of open sea two steps from `from`.
fn seas_two_off(view: &PlayerView, from: Position) -> Vec<Position> {
    (-2i32..=2)
        .flat_map(|dy| (-2i32..=2).map(move |dx| (dx, dy)))
        .filter_map(|(dx, dy)| view.shift(from, dx, dy))
        .filter(|&p| view.distance(from, p) == Some(2))
        .filter(|&p| view.terrain_class(p) == Some(TerrainClass::Ocean))
        .collect()
}

#[test]
fn a_bridge_ship_away_from_its_square_sails_there_and_a_square_it_cannot_reach_is_told() {
    let mut sailed = 0;
    let mut refused = 0;
    for (name, mut w) in worlds() {
        let Some(case) = coast(&mut w) else {
            continue;
        };
        // A square on land with no city: no ship sails there.
        let serial = post_at(&mut w, &case, Some(case.land));
        if w.economy().city_at(case.land).is_none() {
            let events = check(&mut w, case.player, Check::Bridges);
            assert!(
                events.iter().any(|e| matches!(
                    e,
                    Event::HelperOrderFailed { order, .. }
                    if **order == Command::GoTo { units: vec![case.ship], to: case.land }
                )),
                "{name}: {events:?}"
            );
            refused += 1;
        }
        change(&mut w, case.player, Change::ReleaseAny { serial });
        // A square of open sea two steps off that the ship can reach.
        let post = {
            let view = PlayerView::new(&w, case.player);
            seas_two_off(&view, case.sea)
                .into_iter()
                .find(|&p| w.find_path(&[case.ship], p).is_some())
        };
        let Some(post) = post else {
            continue;
        };
        post_at(&mut w, &case, Some(post));
        for turn in 2..10 {
            check(&mut w, case.player, Check::Bridges);
            if w.economy().is_bridge(case.ship) {
                break;
            }
            pass_turn(&mut w, case.player, turn);
        }
        assert_eq!(w.units().unit_position(case.ship), Some(post), "{name}");
        assert!(w.economy().is_bridge(case.ship), "{name}");
        sailed += 1;
    }
    assert!(sailed > 0, "no world had open sea to sail to");
    assert!(refused > 0, "no world had a square out of reach");
}
