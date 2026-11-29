//! Class 9, what the ship handling reads (`unit/voyage.rs`): the voyages recorded in the army
//! ledger, the choice of the boarding tile and the square a ship drops its load on.

use crate::support::{around, worlds};
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::{Plane, Position};
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::rules::UnitId;
use f4x_core::unit::task::{Change, Role};
use f4x_core::unit::voyage::{drop_for, plan_group, shore_of, voyages, Pickup};
use f4x_core::world::serial::Serial;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, World};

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
        near.into_iter()
            .find(|&p| !ocean(w, p))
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
