//! Class 6: where the outcome depends on a setting, run the action under each value of its range and
//! check the outcome follows. The range and the defaults are read from the settings, never copied.

use crate::support::worlds;
use f4x_core::city::FoundCityError;
use f4x_core::map::{Plane, Position};
use f4x_core::world::Command;
use f4x_def::half_int::HalfInt;

/// `min_city_distance`: a square that could hold a city under the loosest value holds one exactly
/// when it is at least the setting away from every city, and is "too close" otherwise.
#[test]
fn the_least_distance_between_cities_follows_its_setting() {
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let cities: Vec<Position> = w.economy().cities().into_iter().map(|c| c.2).collect();
        assert!(!cities.is_empty(), "{name}: no city");
        let (width, height) = {
            let m = w.map().expect("a map");
            (m.width(), m.height())
        };
        let range = f4x_def::settings::MIN_CITY_DISTANCE_RANGE;
        // The squares, with their distance to the nearest city.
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
                        // (A square with a city on it can also be too close to another: either
                        // reason is true.)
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
                    // Water, a node, a lair: the ground says no whatever the setting.
                    Err(_) => {}
                }
            }
        }
        assert!(tested > 100, "{name}: only {tested} squares were allowed");
        // And the setting does change something: the loosest value allows squares the strictest
        // does not.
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

/// `max_tile`: a square takes units walking onto it up to the setting and refuses the next one with the
/// stack-full reason, under each value of the range.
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
    // A unit that walks, and a neighbouring square it can walk to: found by trying.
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
    let default = f4x_def::settings::DEFAULT_MAX_TILE;
    for limit in f4x_def::testdir::spread(low..=f4x_def::settings::MAX_TILE_LIMIT, &default) {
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

/// `half_upkeep`: with the setting off every unit pays the upkeep of its row; with it on a basic
/// troop of the setting's list pays nothing when its serial number is odd, and every other unit
/// still pays in full.
#[test]
fn half_upkeep_frees_every_second_basic_troop_and_no_other_unit() {
    use f4x_core::rules::{UnitId, UnitKind};
    let (name, mut w) = worlds().remove(0);
    let player = w.wizards()[0];
    let at = w.economy().cities_of(player)[0].1;
    let listed = w.content().settings.half_upkeep.units.clone();
    let in_list = |id: &str| listed.iter().any(|u| id.ends_with(&format!("_{u}")));
    let rules = &w.content().rules;
    let basic = rules.units.get(UnitId::new(104 /* high_men_spearmen */));
    assert!(
        in_list(&basic.id),
        "{}: not a basic troop of the setting",
        basic.id
    );
    let other = rules
        .units
        .defs()
        .iter()
        .find(|d| d.kind == UnitKind::Normal && !in_list(&d.id) && d.upkeep.gold > HalfInt::ZERO)
        .map(|d| UnitId::new(d.num))
        .expect("a normal unit the setting does not list");
    let mut made = Vec::new();
    for unit in [UnitId::new(104 /* high_men_spearmen */), other] {
        for _ in 0..4 {
            w.apply(Command::CreateUnit {
                owner: player,
                pos: at,
                unit,
            });
            let u = *w.units().all_units().last().expect("the new unit");
            made.push((u, unit == other));
        }
    }
    let upkeep = |w: &f4x_core::world::testutil::Table, u| {
        (w.units().unit_food(u), w.units().unit_gold_upkeep(u))
    };
    w.scenario_change_settings(|s| s.rules.half_upkeep = false);
    let full: Vec<_> = made.iter().map(|&(u, _)| upkeep(&w, u)).collect();
    for (&(u, _), &(food, gold)) in made.iter().zip(&full) {
        let row = w.units().unit_def(u).expect("a unit").upkeep;
        assert_eq!((food, gold), (row.food, gold), "{name}: {u:?} pays its row");
        assert!(
            gold > HalfInt::ZERO,
            "{name}: {u:?} costs nothing to begin with"
        );
    }
    w.scenario_change_settings(|s| s.rules.half_upkeep = true);
    let mut free = 0;
    for (&(u, unlisted), &paid) in made.iter().zip(&full) {
        let odd = !w.units().serial_of(u).0.is_multiple_of(2);
        let expected = if odd && !unlisted {
            (HalfInt::ZERO, HalfInt::ZERO)
        } else {
            paid
        };
        assert_eq!(
            upkeep(&w, u),
            expected,
            "{name}: {u:?}, unlisted {unlisted}"
        );
        free += usize::from(expected.1 == HalfInt::ZERO);
    }
    assert_eq!(free, 2, "{name}: two of four troops in a row are free");
}

/// `settlers_cost_citizen`: Settlers are refused to a city of one citizen and take a citizen when
/// they are finished exactly when the setting is on.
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
            // Of one citizen.
            let mut w = fresh();
            w.scenario_change_settings(|s| s.rules.settlers_cost_citizen = cost);
            w.scenario_set_citizens(city, 1);
            let refused = refusal(&w.apply(Command::SetProduction {
                city,
                item: settlers,
            }));
            let expected = cost.then_some(Rejection::Production(ProductionError::TooSmall));
            assert_eq!(refused, expected, "{name}, cost {cost}");
            // Of four: settlers bought and finished, against a twin making Trade Goods.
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

/// `trireme_capacity`, `galley_capacity`: a ship at sea takes land units stepping aboard up to the
/// setting and refuses the next, under each value of its range.
#[test]
fn a_ship_carries_as_many_units_as_its_setting() {
    use crate::support::around;
    use f4x_core::map::terrain::TerrainClass;
    use f4x_core::rules::UnitId;
    use f4x_core::unit::movement::MoveError;
    use f4x_core::world::{Event, Rejection};
    use f4x_def::settings::{GALLEY_CAPACITY, MAX_SHIP_CAPACITY, TRIREME_CAPACITY};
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
    // An empty sea square with an empty shore beside it.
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
    let targets = base.content().rules.config.targets.clone();
    let mut tried = 0;
    for (ship, least, default) in [
        (targets.trireme_unit, TRIREME_CAPACITY, TRIREME_CAPACITY),
        (targets.galley_unit, GALLEY_CAPACITY, GALLEY_CAPACITY),
    ] {
        for capacity in f4x_def::testdir::spread(least..=MAX_SHIP_CAPACITY, &default) {
            let mut w = fresh();
            w.reveal_map(player);
            w.scenario_change_settings(|s| {
                s.rules.trireme_capacity = capacity.max(TRIREME_CAPACITY);
                s.rules.galley_capacity = capacity.max(GALLEY_CAPACITY);
            });
            let create = |w: &mut f4x_core::world::testutil::Table, at, unit: u16| {
                w.apply(Command::CreateUnit {
                    owner: player,
                    pos: at,
                    unit: UnitId::new(unit),
                });
                *w.units().all_units().last().expect("the new unit")
            };
            create(&mut w, sea, ship);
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
                    aboard <= MAX_SHIP_CAPACITY,
                    "{name}: the ship takes more than any setting"
                );
            };
            assert_eq!(aboard, capacity, "{name}: ship {ship} under {capacity}");
            // A full ship is told as impassable, the reason of a sea with no ship; "no room" is only
            // told for land units sailing out in a ship's stack (reported 11 December 2026).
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

/// `farmer_food`, `worker_production`: the farmers' and the workers' line of a city's breakdown is
/// their number times the setting, for a race with no value of its own, and the city's food and
/// production follow it; a race with its own value keeps it whatever the setting.
#[test]
fn farmers_and_workers_yield_what_the_settings_say_unless_their_race_says_otherwise() {
    use f4x_core::city::economy::{Item, Resource};
    let values: Vec<HalfInt> = (0..=f4x_def::settings::FARMER_WORKER_MOST.raw())
        .map(HalfInt::from_raw)
        .collect();
    let line = |w: &f4x_core::world::testutil::Table, city, resource, item| {
        w.economy()
            .city_breakdown(city, resource)
            .expect("a breakdown")
            .lines
            .iter()
            .filter(|l| l.item == item)
            .map(|l| l.amount)
            .fold(HalfInt::ZERO, |a, b| a + b)
    };
    let mut own = [0, 0];
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let rules = w.settings().rules;
        let defaults = [rules.farmer_food, rules.worker_production];
        let cities: Vec<hecs::Entity> = w.economy().cities().into_iter().map(|c| c.0).collect();
        for city in cities {
            let race = w
                .content()
                .rules
                .races
                .get(w.city_race(city).expect("a race"))
                .clone();
            let eco = w.economy().city_economy(city).expect("an economy");
            let (farmers, workers) = (eco.farmers as i32, eco.workers as i32);
            for (setting, resource, item, count, race_own) in [
                (
                    true,
                    Resource::Food,
                    Item::Farmers,
                    farmers,
                    race.farmer_food,
                ),
                (
                    false,
                    Resource::Production,
                    Item::Workers,
                    workers,
                    race.worker_production,
                ),
            ] {
                let mut seen = Vec::new();
                for &v in
                    &f4x_def::testdir::spread(values.clone(), &defaults[usize::from(!setting)])
                {
                    w.scenario_change_settings(|s| {
                        if setting {
                            s.rules.farmer_food = v;
                        } else {
                            s.rules.worker_production = v;
                        }
                    });
                    let rate = race_own.unwrap_or(v);
                    assert_eq!(
                        line(&w, city, resource, item),
                        rate * count,
                        "{name}: {} under {v:?}",
                        race.id
                    );
                    let eco = w.economy().city_economy(city).expect("an economy");
                    seen.push(if setting { eco.food } else { eco.production });
                }
                if race_own.is_some() {
                    own[usize::from(!setting)] += 1;
                    assert!(seen.windows(2).all(|p| p[0] == p[1]), "{name}: {}", race.id);
                } else if count > 0 {
                    // (Food beyond what the land feeds is halved: a half step may add nothing.)
                    assert!(
                        seen.windows(2).all(|p| p[0] <= p[1]) && seen[0] < seen[seen.len() - 1],
                        "{name}: {} {seen:?}",
                        race.id
                    );
                }
            }
        }
    }
    assert!(
        own.iter().all(|&n| n > 0),
        "no city of a race with its own value: {own:?}"
    );
}
