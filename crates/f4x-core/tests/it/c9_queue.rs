//! Class 9, the build queue of a city: the list the player gives it, how the city works down it,
//! what takes entries off it, and what becomes of the production gathered. Which items there are
//! and what they cost comes from the shipped content.

use f4x_core::city::autobuild::{BuildPlan, Mix};
use f4x_core::city::production::{ProductionError, ProductionItem};
use f4x_core::player::PlayerId;
use f4x_core::world::save::Snapshot;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event, Rejection, World};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::{BuildingId, UnitId};

use crate::support::{content, worlds};

/// A city of the first wizard of each world the test runs over, with its name.
fn cities() -> Vec<(String, Table, PlayerId, hecs::Entity)> {
    worlds()
        .into_iter()
        .step_by(2)
        .map(|(name, w)| {
            let (p, city) = w
                .player_ids()
                .into_iter()
                .filter(|&p| !w.is_neutral_player(p) && w.wizard(p).is_some())
                .find_map(|p| Some((p, w.economy().cities_of(p).first()?.0)))
                .expect("a wizard with a city");
            (name, w, p, city)
        })
        .collect()
}

/// The cheapest units the city can build that take no citizen, the cheapest first.
fn units(w: &World, city: hecs::Entity) -> Vec<ProductionItem> {
    let eco = w.economy();
    let mut units: Vec<UnitId> = w
        .content()
        .rules
        .units
        .defs()
        .iter()
        .map(|d| UnitId::new(d.num))
        .filter(|&u| {
            !eco.costs_a_citizen(u) && eco.can_build(city, ProductionItem::Unit(u)).is_ok()
        })
        .collect();
    units.sort_by_key(|&u| (w.content().rules.units.get(u).cost, u.num()));
    units.into_iter().map(ProductionItem::Unit).collect()
}

/// Two buildings the city lacks: one it can build now, and one that needs it first.
fn chain(w: &World, city: hecs::Entity) -> (BuildingId, BuildingId) {
    let eco = w.economy();
    let building = ProductionItem::Building;
    w.content()
        .rules
        .buildings
        .iter()
        .find_map(|(_, d)| {
            let upper = BuildingId::new(d.num);
            let base = *d.requires.first()?;
            let fits = eco.can_build(city, building(base)).is_ok()
                && eco.can_build(city, building(upper)) == Err(ProductionError::MissingBuilding)
                && eco
                    .can_build_after(city, building(upper), &[building(base)])
                    .is_ok();
            fits.then_some((base, upper))
        })
        .expect("a building that needs one the city can build")
}

fn queue(w: &mut Table, city: hecs::Entity, items: &[ProductionItem]) -> Option<Rejection> {
    w.apply(Command::SetBuildQueue {
        city,
        items: items.to_vec(),
    })
    .into_iter()
    .find_map(|e| match e {
        Event::Rejected(r) => Some(r),
        _ => None,
    })
}

fn refused(error: ProductionError) -> Option<Rejection> {
    Some(Rejection::Production(error))
}

fn progress(w: &World, city: hecs::Entity) -> HalfInt {
    w.economy().city_production(city).progress
}

fn cost(w: &World, city: hecs::Entity, item: ProductionItem) -> HalfInt {
    HalfInt::from_int(w.economy().item_cost(city, item) as i32)
}

fn dropped(events: &[Event]) -> Vec<ProductionItem> {
    events
        .iter()
        .filter_map(|e| match e {
            Event::QueueDropped { item, .. } => Some(*item),
            _ => None,
        })
        .collect()
}

#[test]
fn a_list_is_taken_only_if_each_item_can_follow_those_before_it() {
    for (name, mut w, _, city) in cities() {
        let (base, upper) = chain(&w, city);
        let (base, upper) = (
            ProductionItem::Building(base),
            ProductionItem::Building(upper),
        );
        let unit = units(&w, city)[0];
        let good = [base, unit, upper, unit, ProductionItem::TradeGoods];
        assert_eq!(queue(&mut w, city, &good), None, "{name}");
        assert_eq!(w.economy().build_list(city), good, "{name}");
        assert_eq!(w.economy().city_production(city).item, Some(base));
        for (items, error) in [
            (vec![upper, base], ProductionError::MissingBuilding),
            (vec![base, base], ProductionError::AlreadyBuilt),
            (
                vec![ProductionItem::Housing, unit],
                ProductionError::EndlessNotLast,
            ),
            (
                vec![unit, ProductionItem::TradeGoods, ProductionItem::Housing],
                ProductionError::EndlessNotLast,
            ),
        ] {
            assert_eq!(
                queue(&mut w, city, &items),
                refused(error),
                "{name}: {items:?}"
            );
            assert_eq!(w.economy().build_list(city), good, "{name}: {items:?}");
        }
        assert_eq!(queue(&mut w, city, &[]), None, "{name}");
        assert!(w.economy().build_list(city).is_empty(), "{name}");
    }
}

#[test]
fn a_list_is_cut_to_what_fits_where_it_stands() {
    for (name, w, _, city) in cities() {
        let (base, upper) = chain(&w, city);
        let (base, upper) = (
            ProductionItem::Building(base),
            ProductionItem::Building(upper),
        );
        let unit = units(&w, city)[0];
        let end = ProductionItem::TradeGoods;
        let eco = w.economy();
        let cut = |items: &[ProductionItem]| eco.valid_queue(city, items);
        assert_eq!(cut(&[base, upper, unit]), [base, upper, unit], "{name}");
        assert_eq!(cut(&[unit, upper, unit]), [unit, unit], "{name}");
        assert_eq!(cut(&[upper, base]), [base], "{name}");
        assert_eq!(cut(&[base, base, end, unit]), [base, end], "{name}");
    }
}

#[test]
fn the_production_gathered_stays_with_the_city_when_the_list_changes() {
    for (name, mut w, _, city) in cities() {
        let units = units(&w, city);
        let (base, _) = chain(&w, city);
        let base = ProductionItem::Building(base);
        assert_eq!(queue(&mut w, city, &[base]), None);
        w.apply_production(city, HalfInt::from_int(1));
        let gathered = progress(&w, city);
        assert!(gathered > HalfInt::ZERO, "{name}");
        for items in [
            vec![units[0], base],
            vec![ProductionItem::TradeGoods],
            vec![],
            vec![base],
        ] {
            assert_eq!(queue(&mut w, city, &items), None, "{name}: {items:?}");
            assert_eq!(progress(&w, city), gathered, "{name}: {items:?}");
        }
    }
}

#[test]
fn a_finished_item_starts_the_next_and_the_surplus_follows_the_setting() {
    for keep in [false, true] {
        for (name, mut w, _, city) in cities() {
            w.scenario_change_settings(|s| s.rules.keep_surplus_production = keep);
            let unit = units(&w, city)[0];
            let (base, _) = chain(&w, city);
            let base = ProductionItem::Building(base);
            assert_eq!(queue(&mut w, city, &[unit, base]), None);
            let over = HalfInt::from_int(7);
            let made = cost(&w, city, unit) + over;
            let done = w.apply_production(city, made).expect("finished");
            assert_eq!(done.item, unit, "{name}");
            assert!(done.dropped.is_empty(), "{name}");
            assert_eq!(w.economy().build_list(city), [base], "{name}");
            let left = if keep { over } else { HalfInt::ZERO };
            assert_eq!(progress(&w, city), left, "{name}, keep {keep}");
            // The last item leaves the city with nothing, and what is over with it.
            let made = cost(&w, city, base) - left + over;
            w.apply_production(city, made).expect("finished");
            assert!(w.economy().build_list(city).is_empty(), "{name}");
            assert_eq!(progress(&w, city), left, "{name}, keep {keep}");
        }
    }
}

#[test]
fn a_queued_item_the_city_can_no_longer_build_is_dropped_with_a_message() {
    for (name, mut w, _, city) in cities() {
        let (base, upper) = chain(&w, city);
        let upper = ProductionItem::Building(upper);
        let unit = units(&w, city)[0];
        w.scenario_set_building(city, base, true);
        assert_eq!(queue(&mut w, city, &[unit, upper, unit]), None, "{name}");
        w.scenario_set_building(city, base, false);
        let made = cost(&w, city, unit);
        let done = w.apply_production(city, made).expect("finished");
        assert_eq!(done.dropped, [upper], "{name}");
        assert_eq!(w.economy().build_list(city), [unit], "{name}");
    }
}

#[test]
fn a_current_item_that_became_impossible_gives_way_to_the_queue() {
    for (name, mut w, p, city) in cities() {
        let (base, upper) = chain(&w, city);
        let upper = ProductionItem::Building(upper);
        let unit = units(&w, city)[0];
        for rest in [vec![unit], vec![]] {
            w.scenario_set_building(city, base, true);
            let mut items = vec![upper];
            items.extend(&rest);
            assert_eq!(queue(&mut w, city, &items), None, "{name}");
            w.scenario_set_building(city, base, false);
            let events = w.end_player_turn(p);
            let gave_up = events.iter().any(|e| {
                matches!(e, Event::ProductionImpossible { city: c, item }
                    if *c == city && *item == upper)
            });
            if rest.is_empty() {
                assert!(gave_up, "{name}");
                assert_eq!(
                    w.economy().build_list(city),
                    [ProductionItem::TradeGoods],
                    "{name}"
                );
            } else {
                assert!(!gave_up, "{name}");
                assert_eq!(dropped(&events), [upper], "{name}");
                // The next one is under way, or done within the same turn.
                assert!(!w.economy().build_list(city).contains(&upper), "{name}");
            }
        }
    }
}

#[test]
fn selling_what_the_current_item_needs_goes_on_to_the_queue() {
    for (name, mut w, _, city) in cities() {
        let (base, upper) = chain(&w, city);
        let upper = ProductionItem::Building(upper);
        let unit = units(&w, city)[0];
        for rest in [vec![unit], vec![]] {
            w.scenario_set_building(city, base, true);
            // A new turn, in which the city may sell again.
            w.start_round(2);
            let owner = w.economy().city_owner(city).expect("an owner");
            w.start_player_turn(owner, 2);
            let mut items = vec![upper];
            items.extend(&rest);
            assert_eq!(queue(&mut w, city, &items), None, "{name}");
            let events = w.apply(Command::SellBuilding {
                city,
                building: base,
            });
            assert!(
                !events.iter().any(|e| matches!(e, Event::Rejected(_))),
                "{name}: {events:?}"
            );
            let want = rest.first().copied().unwrap_or(ProductionItem::Housing);
            assert_eq!(w.economy().build_list(city), [want], "{name}");
        }
    }
}

#[test]
fn setting_one_item_keeps_the_queue_except_what_cannot_wait_behind_it() {
    for (name, mut w, _, city) in cities() {
        let (base, _) = chain(&w, city);
        let base = ProductionItem::Building(base);
        let units = units(&w, city);
        let (one, other) = (units[0], units[units.len() - 1]);
        assert_eq!(queue(&mut w, city, &[one, base, one]), None);
        let set = |w: &mut Table, item| {
            w.apply(Command::SetProduction { city, item });
            w.economy().build_list(city)
        };
        assert_eq!(set(&mut w, other), [other, base, one], "{name}");
        assert_eq!(set(&mut w, base), [base, one], "{name}");
        assert_eq!(
            set(&mut w, ProductionItem::Housing),
            [ProductionItem::Housing],
            "{name}"
        );
    }
}

#[test]
fn a_city_that_changes_hands_loses_its_queue() {
    for (name, mut w, p, city) in cities() {
        let unit = units(&w, city)[0];
        assert_eq!(queue(&mut w, city, &[unit, unit]), None);
        let winner = w
            .player_ids()
            .into_iter()
            .find(|&o| o != p && !w.is_neutral_player(o) && w.wizard(o).is_some())
            .expect("a rival");
        w.capture_city(city, winner);
        assert_eq!(w.economy().city_owner(city), Some(winner), "{name}");
        assert!(w.economy().city_queue(city).is_empty(), "{name}");
    }
}

#[test]
fn a_queue_survives_a_save_and_a_load() {
    for (name, mut w, p, city) in cities() {
        let (base, upper) = chain(&w, city);
        let unit = units(&w, city)[0];
        let items = [
            ProductionItem::Building(base),
            unit,
            ProductionItem::Building(upper),
            ProductionItem::Housing,
        ];
        assert_eq!(queue(&mut w, city, &items), None, "{name}");
        let at = w.economy().cities_of(p)[0].1;
        let text = w.snapshot().to_text().expect("a save");
        let back = Snapshot::from_text(&text)
            .and_then(|s| s.restore(content()))
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let again = back.economy().city_at(at).expect("the city");
        assert_eq!(back.economy().build_list(again), items, "{name}");
    }
}

#[test]
fn the_auto_builder_waits_for_the_queue_to_run_out() {
    for (name, mut w, _, city) in cities() {
        let unit = units(&w, city)[0];
        assert_eq!(queue(&mut w, city, &[unit, unit]), None);
        w.apply(Command::SetAutoBuild {
            city,
            plan: Some(BuildPlan {
                mix: Mix::Buildings,
                ..BuildPlan::default()
            }),
        });
        assert_eq!(w.economy().build_list(city), [unit, unit], "{name}");
        let made = cost(&w, city, unit);
        w.apply_production(city, made).expect("finished");
        assert_eq!(w.economy().build_list(city), [unit], "{name}");
        let made = cost(&w, city, unit);
        w.apply_production(city, made).expect("finished");
        let list = w.economy().build_list(city);
        assert_eq!(list.len(), 1, "{name}: the plan chooses: {list:?}");
        assert_ne!(list[0], unit, "{name}: a plan of buildings");
    }
}

#[test]
fn a_plan_or_the_vizier_taking_over_an_idle_city_keeps_what_it_gathered() {
    for vizier in [false, true] {
        for (name, mut w, p, city) in cities() {
            let (base, _) = chain(&w, city);
            assert_eq!(queue(&mut w, city, &[ProductionItem::Building(base)]), None);
            w.apply_production(city, HalfInt::from_int(1));
            let gathered = progress(&w, city);
            // Nothing, as the Vizier takes it over; Trade Goods too for a plan.
            let idle = if vizier {
                vec![]
            } else {
                vec![ProductionItem::TradeGoods]
            };
            assert_eq!(queue(&mut w, city, &idle), None);
            if vizier {
                w.apply(Command::SetGrandVizier {
                    player: p,
                    on: true,
                });
            } else {
                w.apply(Command::SetAutoBuild {
                    city,
                    plan: Some(BuildPlan::default()),
                });
            }
            let now = w.economy().city_production(city).item;
            assert!(
                now.is_some_and(|i| !i.is_endless()),
                "{name}, vizier {vizier}: nothing was chosen: {now:?}"
            );
            assert_eq!(progress(&w, city), gathered, "{name}, vizier {vizier}");
        }
    }
}
