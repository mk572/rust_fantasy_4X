//! Class 6: outcomes follow each setting's range.

use crate::support::worlds;
use f4x_core::city::FoundCityError;
use f4x_core::map::{Plane, Position};
use f4x_core::world::Command;
use f4x_def::half_int::HalfInt;

#[test]
fn the_least_distance_between_cities_follows_its_setting() {
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let cities: Vec<Position> = w.economy().cities().into_iter().map(|c| c.2).collect();
        assert!(!cities.is_empty(), "{name}: no city");
        let (width, height) = {
            let m = w.map().expect("a map");
            (m.width(), m.height())
        };
        let range = f4x_def::settings::GameSettings::range_of::<u8>("rules.min_city_distance");
        let mut squares = Vec::new();
        for plane in [Plane::Arcanus, Plane::Myrror] {
            let grid = w.map().expect("a map").plane(plane);
            for y in 0..height {
                for x in 0..width {
                    let near = cities
                        .iter()
                        .filter(|c| c.plane == plane)
                        .map(|c| grid.chebyshev((c.x, c.y), (x, y)))
                        .min();
                    if let Some(d) = near {
                        squares.push((Position { x, y, plane }, d));
                    }
                }
            }
        }
        let mut tested = 0;
        for setting in range.clone() {
            w.scenario_change_settings(|s| s.rules.min_city_distance = setting);
            for &(pos, d) in &squares {
                let result = w.can_found_city(pos);
                match result {
                    Err(FoundCityError::TooCloseToCity) => {
                        assert!(
                            d < u32::from(setting),
                            "{name}: {pos:?} at {d} is too close under {setting}"
                        );
                    }
                    Err(FoundCityError::CityAlreadyHere) => assert_eq!(d, 0, "{name}: {pos:?}"),
                    Ok(()) => {
                        tested += 1;
                        assert!(
                            d >= u32::from(setting),
                            "{name}: {pos:?} at {d} may hold a city under {setting}"
                        );
                    }
                    Err(_) => {}
                }
            }
        }
        assert!(tested > 100, "{name}: only {tested} squares were allowed");
        let count = |w: &mut f4x_core::world::World, s: u8| {
            w.scenario_change_settings(|x| x.rules.min_city_distance = s);
            squares
                .iter()
                .filter(|(p, _)| w.can_found_city(*p).is_ok())
                .count()
        };
        let loose = count(&mut w, *range.start());
        let strict = count(&mut w, *range.end());
        assert!(loose > strict, "{name}: {loose} against {strict}");
    }
}

#[test]
fn the_most_units_on_a_square_follows_its_setting() {
    use crate::support::around;
    use f4x_core::rules::UnitId;
    use f4x_core::unit::movement::MoveError;
    use f4x_core::world::testutil::fresh;
    use f4x_core::world::{Event, Rejection};
    let (wizards, seed) = crate::support::WORLDS[0];
    let base = fresh(wizards, seed).expect("a fresh game");
    let wizard = base
        .player_ids()
        .into_iter()
        .find(|&p| base.wizard(p).is_some())
        .expect("a wizard");
    let from = base
        .economy()
        .cities()
        .into_iter()
        .find(|c| c.1.owner == wizard)
        .expect("a city")
        .2;
    let walker = |w: &mut f4x_core::world::testutil::Table, unit: UnitId, to| {
        w.apply(Command::CreateUnit {
            owner: wizard,
            pos: from,
            unit,
        });
        let u = *w.units().all_units().last().expect("the new unit");
        w.apply(Command::MoveStack { units: vec![u], to })
    };
    let moved = |events: &[Event]| events.iter().any(|e| matches!(e, Event::UnitsMoved { .. }));
    let mut found = None;
    'search: for def in base.content().rules.units.defs() {
        let unit = UnitId::new(def.num);
        for to in around(&base, from) {
            let mut probe = fresh(wizards, seed).expect("a fresh game");
            if moved(&walker(&mut probe, unit, to)) {
                found = Some((unit, to));
                break 'search;
            }
        }
    }
    let (unit, to) = found.expect("some unit walks to some neighbour of the city");
    let low = base.settings().rules.max_battle_side;
    let default = base.settings().rules.max_tile;
    for limit in f4x_def::testdir::spread(
        low..=*f4x_def::settings::GameSettings::range_of::<usize>("rules.max_tile").end(),
        &default,
    ) {
        let mut w = fresh(wizards, seed).expect("a fresh game");
        w.scenario_change_settings(|s| s.rules.max_tile = limit);
        let here = w.units().units_at(to).len();
        let mut accepted = 0;
        let mut refusal = None;
        for _ in 0..limit + 3 {
            let events = walker(&mut w, unit, to);
            match events.iter().find_map(|e| match e {
                Event::Rejected(r) => Some(*r),
                _ => None,
            }) {
                None => accepted += 1,
                Some(r) => {
                    refusal = Some(r);
                    break;
                }
            }
        }
        assert_eq!(accepted + here, limit, "limit {limit}");
        assert_eq!(
            refusal,
            Some(Rejection::Move(MoveError::StackFull)),
            "limit {limit}"
        );
    }
}

#[test]
fn settlers_cost_a_citizen_exactly_when_the_setting_says_so() {
    use f4x_core::city::production::{ProductionError, ProductionItem};
    use f4x_core::rules::UnitId;
    use f4x_core::world::{Event, Rejection};
    let refusal = |events: &[Event]| {
        events.iter().find_map(|e| match e {
            Event::Rejected(r) => Some(*r),
            _ => None,
        })
    };
    for &(wizards, seed) in crate::support::WORLDS.iter().step_by(2) {
        let name = format!("{wizards} wizards, seed {seed}");
        let fresh = || f4x_core::world::testutil::fresh(wizards, seed).expect("a fresh game");
        let base = fresh();
        let player = base.wizards()[0];
        let city = base.economy().cities_of(player)[0].0;
        let race = base
            .content()
            .rules
            .races
            .get(base.city_race(city).expect("a race"));
        let settlers = race
            .units
            .iter()
            .copied()
            .find(|&u| base.content().rules.units.get(u).is_settler())
            .map(|u| ProductionItem::Unit(UnitId::from(u)))
            .expect("the race has settlers");
        for cost in [true, false] {
            let mut w = fresh();
            w.scenario_change_settings(|s| s.rules.settlers_cost_citizen = cost);
            w.scenario_set_citizens(city, 1);
            let refused = refusal(&w.apply(Command::SetProduction {
                city,
                item: settlers,
            }));
            let expected = cost.then_some(Rejection::Production(ProductionError::TooSmall));
            assert_eq!(refused, expected, "{name}, cost {cost}");
            let mut figures = Vec::new();
            for item in [settlers, ProductionItem::TradeGoods] {
                let mut w = fresh();
                w.scenario_change_settings(|s| s.rules.settlers_cost_citizen = cost);
                w.scenario_set_citizens(city, 4);
                w.treasury_mut(player).expect("a treasury").gold = HalfInt::from_int(10_000);
                assert_eq!(
                    refusal(&w.apply(Command::SetProduction { city, item })),
                    None
                );
                if item == settlers {
                    assert_eq!(refusal(&w.apply(Command::BuyProduction { city })), None);
                }
                let events = w.end_player_turn(player);
                if item == settlers {
                    assert!(
                        events.iter().any(|e| matches!(
                            e,
                            Event::ProductionCompleted { city: c, .. } if c == &city
                        )),
                        "{name}: the settlers were not finished"
                    );
                }
                figures.push(w.city_population(city).figures);
            }
            assert_eq!(
                figures[0] + u32::from(cost),
                figures[1],
                "{name}, cost {cost}: the figures with settlers and without"
            );
        }
    }
}

#[test]
fn a_ship_carries_as_many_units_as_its_setting() {
    use crate::support::around;
    use f4x_core::map::terrain::TerrainClass;
    use f4x_core::rules::UnitId;
    use f4x_core::unit::movement::MoveError;
    use f4x_core::world::{Event, Rejection};
    use f4x_def::settings::GameSettings;
    let most_aboard = *GameSettings::range_of::<u8>("rules.galley_capacity").end();
    let (wizards, seed) = crate::support::WORLDS[0];
    let name = format!("{wizards} wizards, seed {seed}");
    let fresh = || f4x_core::world::testutil::fresh(wizards, seed).expect("a fresh game");
    let base = fresh();
    let player = base.wizards()[0];
    let ocean = |at| base.economy().terrain_class_at(at) == Some(TerrainClass::Ocean);
    let empty = |at| {
        base.units().units_at(at).is_empty()
            && base.economy().city_at(at).is_none()
            && base.economy().feature_entity_at(at).is_none()
    };
    let (width, height) = {
        let map = base.map().expect("a map");
        (map.width(), map.height())
    };
    let (sea, land) = (0..height)
        .flat_map(|y| {
            (0..width).map(move |x| Position {
                x,
                y,
                plane: Plane::Arcanus,
            })
        })
        .filter(|&p| ocean(p) && empty(p))
        .find_map(|sea| {
            around(&base, sea)
                .into_iter()
                .find(|&p| !ocean(p) && empty(p))
                .map(|land| (sea, land))
        })
        .expect("a shore");
    let shipped = base.settings().rules;
    let (trireme, galley) = (shipped.trireme_capacity, shipped.galley_capacity);
    let targets = base.content().rules.config.targets.clone();
    let mut tried = 0;
    for (ship, least, default) in [
        (targets.trireme_unit, trireme, trireme),
        (targets.galley_unit, galley, galley),
    ] {
        for capacity in f4x_def::testdir::spread(least..=most_aboard, &default) {
            let mut w = fresh();
            w.reveal_map(player);
            w.scenario_change_settings(|s| {
                s.rules.trireme_capacity = capacity.max(trireme);
                s.rules.galley_capacity = capacity.max(galley);
            });
            let create = |w: &mut f4x_core::world::testutil::Table, at, unit: u16| {
                w.apply(Command::CreateUnit {
                    owner: player,
                    pos: at,
                    unit: UnitId::new(unit),
                });
                *w.units().all_units().last().expect("the new unit")
            };
            create(&mut w, sea, ship.num());
            let mut aboard = 0;
            let refusal = loop {
                let u = create(&mut w, land, 104 /* high_men_spearmen */);
                let events = w.apply(Command::MoveStack {
                    units: vec![u],
                    to: sea,
                });
                match events.iter().find_map(|e| match e {
                    Event::Rejected(r) => Some(*r),
                    _ => None,
                }) {
                    Some(r) => break r,
                    None => aboard += 1,
                }
                assert!(
                    aboard <= most_aboard,
                    "{name}: the ship takes more than any setting"
                );
            };
            assert_eq!(aboard, capacity, "{name}: ship {ship} under {capacity}");
            assert!(
                matches!(
                    refusal,
                    Rejection::Move(MoveError::Impassable | MoveError::NoRoom)
                ),
                "{name}: ship {ship}: {refusal:?}"
            );
            tried += 1;
        }
    }
    assert!(tried >= 4);
}
