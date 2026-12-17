//! Class 9, the city: what a player sees of one. A city grows and starves, builds and buys, sells
//! a building and renames itself. Where its figures come from, the auto-builder's choice, a neutral
//! city's start and the gates. The numbers come from the shipped content and the game's own
//! tallies (`city_economy`); the rules the outcomes are checked against are written here from
//! the content, not read back from the code that keeps them.

use f4x_core::city::autobuild::{choose, AutoBuild, BuildPlan, CityFacts, Focus, Mix};
use f4x_core::city::economy::{Item, Line, Resource};
use f4x_core::city::gate::{ASTRAL_GATE, EARTH_GATE, GATE};
use f4x_core::city::production::{ProductionError, ProductionItem};
use f4x_core::map::{Plane, Position};
use f4x_core::player::race_player::race_player_id;
use f4x_core::player::PlayerId;
use f4x_core::rules::effects::Effect;
use f4x_core::rules::{BuildingId, RaceId, SpellId, Stat, UnitId};
use f4x_core::unit::movement::MoveError;
use f4x_core::world::save::Snapshot;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event, Rejection, World};

use crate::support::{content, worlds};
use f4x_def::half_int::HalfInt;
use f4x_def::map::TerrainClass;
use f4x_def::rules::UnitKind;

/// The wizards of a game.
fn wizards(w: &World) -> Vec<PlayerId> {
    w.player_ids()
        .into_iter()
        .filter(|&p| !w.is_neutral_player(p) && w.wizard(p).is_some())
        .collect()
}

/// The cities of a wizard.
fn cities_of(w: &World, p: PlayerId) -> Vec<hecs::Entity> {
    w.economy().cities_of(p).into_iter().map(|c| c.0).collect()
}

fn gold(w: &World, p: PlayerId) -> HalfInt {
    w.player(p).expect("a player").treasury().gold
}

fn refusal(events: &[Event]) -> Option<Rejection> {
    events.iter().find_map(|e| match e {
        Event::Rejected(r) => Some(*r),
        _ => None,
    })
}

// ---- what a city may build ----

/// Whether `item` may be built in `city`, from the content: the race, the buildings it needs, the shore, the land,
/// the citizens a settler takes with it.
fn may_build(w: &World, city: hecs::Entity, item: ProductionItem) -> Result<(), ProductionError> {
    let rules = &w.content().rules;
    let eco = w.economy();
    let race = eco.city_race(city).expect("a race");
    let have = |b: &BuildingId| eco.has_building(city, *b);
    match item {
        ProductionItem::TradeGoods | ProductionItem::Housing => Ok(()),
        ProductionItem::Building(b) => {
            let def = rules.buildings.get(b);
            if have(&b) {
                Err(ProductionError::AlreadyBuilt)
            } else if !def.races.contains(&race) {
                Err(ProductionError::WrongRace)
            } else if def.coastal && !eco.city_is_coastal(city) {
                Err(ProductionError::NotCoastal)
            } else if !land_has(w, city, &def.terrain) || (def.river && !river_near(w, city)) {
                Err(ProductionError::WrongTerrain)
            } else if !def.requires.iter().all(have) {
                Err(ProductionError::MissingBuilding)
            } else {
                Ok(())
            }
        }
        ProductionItem::Unit(u) => {
            let def = rules.units.get(u);
            let may = match def.kind {
                UnitKind::Normal => rules.races.get(race).units.contains(&u),
                UnitKind::Construct | UnitKind::Ship => {
                    def.race.is_none() || rules.races.get(race).units.contains(&u)
                }
                UnitKind::Hero | UnitKind::Summoned | UnitKind::Undead => false,
            };
            if !may {
                Err(ProductionError::WrongRace)
            } else if def.movement == f4x_def::rules::MovementType::Sailing
                && !eco.city_is_coastal(city)
            {
                Err(ProductionError::NotCoastal)
            } else if eco.costs_a_citizen(u) && w.city_population(city).figures < 2 {
                Err(ProductionError::TooSmall)
            } else if !def.requires.iter().all(have) {
                Err(ProductionError::MissingBuilding)
            } else {
                Ok(())
            }
        }
    }
}

/// Whether a square of the city's area, not corrupted, is of one of `classes` (none: any land).
fn land_has(w: &World, city: hecs::Entity, classes: &[TerrainClass]) -> bool {
    let map = w.map().expect("a map");
    let at = w.city_position(city).expect("a city");
    classes.is_empty()
        || w.economy().city_area(at).into_iter().any(|(p, _)| {
            let grid = map.plane(p.plane);
            let (x, y) = (p.x as i32, p.y as i32);
            !grid.is_corrupted(x, y)
                && grid
                    .get(x, y)
                    .and_then(|t| w.content().terrains.get(t))
                    .is_some_and(|d| classes.contains(&d.class))
        })
}

fn river_near(w: &World, city: hecs::Entity) -> bool {
    let map = w.map().expect("a map");
    let at = w.city_position(city).expect("a city");
    w.economy().city_area(at).into_iter().any(|(p, _)| {
        let grid = map.plane(p.plane);
        let (x, y) = (p.x as i32, p.y as i32);
        !grid.is_corrupted(x, y) && grid.has_river(x, y)
    })
}

fn every_item(w: &World) -> Vec<ProductionItem> {
    let rules = &w.content().rules;
    let mut items = vec![ProductionItem::TradeGoods, ProductionItem::Housing];
    items.extend(
        rules
            .buildings
            .iter()
            .map(|(_, d)| ProductionItem::Building(BuildingId::new(d.num))),
    );
    items.extend(
        rules
            .units
            .defs()
            .iter()
            .map(|d| ProductionItem::Unit(UnitId::new(d.num))),
    );
    items
}

#[test]
fn a_city_takes_what_the_content_lets_it_build_and_refuses_the_rest_with_the_reason() {
    let mut accepted = 0;
    let mut reasons = std::collections::BTreeSet::new();
    for (name, mut w) in worlds() {
        let items = every_item(&w);
        for p in wizards(&w) {
            for city in cities_of(&w, p) {
                for &item in &items {
                    let before = w.economy().city_production(city);
                    let events = w.apply(Command::SetProduction { city, item });
                    match (may_build(&w, city, item), refusal(&events)) {
                        (Ok(()), None) => {
                            accepted += 1;
                            assert_eq!(
                                w.economy().city_production(city).item,
                                Some(item),
                                "{name}: {item:?}"
                            );
                        }
                        (Err(why), Some(Rejection::Production(got))) => {
                            reasons.insert(format!("{why:?}"));
                            assert_eq!(got, why, "{name}: {item:?}");
                            assert_eq!(w.economy().city_production(city), before, "{name}");
                        }
                        (want, got) => panic!("{name}: {item:?}: wanted {want:?}, got {got:?}"),
                    }
                }
            }
        }
    }
    assert!(accepted > 100, "only {accepted} items were accepted");
    // The kinds of refusal the shipped content gives a fresh city.
    for kind in ["AlreadyBuilt", "WrongRace", "MissingBuilding"] {
        assert!(
            reasons.contains(kind),
            "{kind} was never given: {reasons:?}"
        );
    }
}

/// Make every square of the city's area grassland (a class no building asks for), or one of them
/// `class`.
fn reland(w: &mut World, city: hecs::Entity, class: Option<TerrainClass>) {
    let at = w.city_position(city).expect("a city");
    let area: Vec<_> = w
        .economy()
        .city_area(at)
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    let terrain = |w: &World, c| {
        w.content()
            .terrains
            .first_of_class(c, at.plane)
            .expect("the class on the city's plane")
    };
    let grass = terrain(w, TerrainClass::Grassland);
    for &p in &area {
        assert!(w.cheat_set_terrain(p, grass));
    }
    if let Some(c) = class {
        // The last square: not the city's own.
        let p = *area.last().expect("an area");
        assert_ne!(p, at);
        assert!(w.cheat_set_terrain(p, terrain(w, c)));
    }
}

#[test]
fn a_building_that_asks_for_land_starts_only_where_the_area_holds_it_and_stays_when_the_land_changes(
) {
    let mut checked = 0;
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let p = wizards(&w)[0];
        let city = cities_of(&w, p)[0];
        let race = w.economy().city_race(city).expect("a race");
        let picky: Vec<(BuildingId, Vec<TerrainClass>)> = w
            .content()
            .rules
            .buildings
            .iter()
            .filter(|(_, d)| !d.terrain.is_empty() && d.buildable_by(race))
            .map(|(b, d)| (b, d.terrain.clone()))
            .collect();
        for (b, classes) in picky {
            let item = ProductionItem::Building(b);
            reland(&mut w, city, None);
            assert_eq!(
                w.economy().can_build(city, item),
                Err(ProductionError::WrongTerrain),
                "{name}: {b:?} on grassland"
            );
            for &class in &classes {
                reland(&mut w, city, Some(class));
                assert_ne!(
                    w.economy().can_build(city, item),
                    Err(ProductionError::WrongTerrain),
                    "{name}: {b:?} with one square of {class:?}"
                );
            }
            // One the city starts stays when the land goes, and the city may keep it in its list.
            if w.economy().can_build(city, item).is_err() {
                continue;
            }
            assert!(refusal(&w.apply(Command::SetProduction { city, item })).is_none());
            reland(&mut w, city, None);
            assert!(
                refusal(&w.apply(Command::SetBuildQueue {
                    city,
                    items: vec![item],
                }))
                .is_none(),
                "{name}: {b:?} held"
            );
            w.end_player_turn(p);
            let now = w.economy().city_production(city).item;
            assert!(
                now == Some(item) || w.economy().has_building(city, b),
                "{name}: {b:?} was dropped for {now:?}"
            );
            checked += 1;
        }
    }
    assert!(checked >= 1, "no building that asks for land was started");
}

// ---- building ----

/// The cheapest building the city may build (its cost, from the content).
fn cheapest_building(w: &World, city: hecs::Entity) -> (BuildingId, u32) {
    w.content()
        .rules
        .buildings
        .iter()
        .map(|(_, d)| (BuildingId::new(d.num), d.cost))
        .filter(|&(b, _)| may_build(w, city, ProductionItem::Building(b)).is_ok())
        .min_by_key(|&(_, cost)| cost)
        .expect("a building the city may build")
}

#[test]
fn an_item_is_finished_the_turn_the_production_covers_its_cost() {
    let mut completed = 0;
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let p = wizards(&w)[0];
        let city = cities_of(&w, p)[0];
        let (building, cost) = cheapest_building(&w, city);
        w.apply(Command::SetProduction {
            city,
            item: ProductionItem::Building(building),
        });
        let cost = HalfInt::from_int(cost as i32);
        let mut turns = 0;
        loop {
            turns += 1;
            assert!(turns < 400, "{name}: the building was never finished");
            let eco = w.economy();
            let gathered = eco.city_production(city).progress;
            let made = eco.city_economy(city).expect("an economy").production;
            let events = w.end_player_turn(p);
            let done = events.iter().any(|e| {
                matches!(e, Event::ProductionCompleted { city: c, item }
                    if *c == city && *item == ProductionItem::Building(building))
            });
            // Done exactly when what was gathered and what the city made cover the cost.
            assert_eq!(
                done,
                gathered + made >= cost,
                "{name}, turn {turns}: {gathered:?} and {made:?} against {cost:?}"
            );
            if done {
                assert!(w.economy().has_building(city, building), "{name}");
                assert_eq!(w.economy().city_production(city).progress, HalfInt::ZERO);
                completed += 1;
                break;
            }
            assert_eq!(
                w.economy().city_production(city).progress,
                gathered + made,
                "{name}, turn {turns}: the production was not added up"
            );
        }
    }
    assert!(completed >= 2);
}

#[test]
fn a_unit_appears_in_the_city_when_it_is_finished_and_a_settler_takes_a_citizen() {
    let mut finished = 0;
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let p = wizards(&w)[0];
        let city = cities_of(&w, p)[0];
        let at = w.economy().cities_of(p)[0].1;
        let units: Vec<UnitId> = w
            .content()
            .rules
            .units
            .defs()
            .iter()
            .map(|d| UnitId::new(d.num))
            .filter(|&u| may_build(&w, city, ProductionItem::Unit(u)).is_ok())
            .collect();
        assert!(!units.is_empty(), "{name}: the city builds no unit");
        // The cheapest unit that costs no citizen, and the cheapest that does.
        for want_citizen in [false, true] {
            let pick = units
                .iter()
                .copied()
                .filter(|&u| w.economy().costs_a_citizen(u) == want_citizen)
                .min_by_key(|&u| w.content().rules.units.get(u).cost);
            let Some(unit) = pick else { continue };
            let size = w.city_population(city).figures.max(2);
            w.scenario_set_citizens(city, size);
            w.apply(Command::SetProduction {
                city,
                item: ProductionItem::Unit(unit),
            });
            let here = w.units().units_at(at).len();
            let mut turns = 0;
            let grown;
            loop {
                turns += 1;
                assert!(turns < 400, "{name}: {unit:?} was never finished");
                let events = w.end_player_turn(p);
                if events
                    .iter()
                    .any(|e| matches!(e, Event::ProductionCompleted { city: c, .. } if *c == city))
                {
                    grown = w.city_population(city).figures;
                    break;
                }
            }
            assert_eq!(w.units().units_at(at).len(), here + 1, "{name}: {unit:?}");
            let made = *w.units().units_at(at).last().expect("a unit");
            assert_eq!(w.units().unit_owner(made), Some(p), "{name}");
            assert_eq!(w.units().unit_def(made).map(|d| d.num), Some(unit.num()));
            if want_citizen {
                assert!(grown <= size, "{name}: a settler did not take a citizen");
            }
            finished += 1;
        }
    }
    assert!(finished >= 2);
}

// ---- buying ----

/// What finishing the item costs, from the rule of the original: four times what is left from scratch,
/// three times when less than half of it is done, else two.
fn price(remaining: HalfInt, gathered: HalfInt) -> HalfInt {
    if gathered == HalfInt::ZERO {
        remaining * 4
    } else if gathered * 2 < remaining {
        remaining * 3
    } else {
        remaining * 2
    }
}

#[test]
fn buying_costs_what_the_rule_says_at_each_stage_and_finishes_the_item_at_the_turn_end() {
    let mut bought = 0;
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let p = wizards(&w)[0];
        let city = cities_of(&w, p)[0];
        // The dearest building, so that it takes several turns and passes each stage.
        let (building, cost) = w
            .content()
            .rules
            .buildings
            .iter()
            .map(|(_, d)| (BuildingId::new(d.num), d.cost))
            .filter(|&(b, _)| may_build(&w, city, ProductionItem::Building(b)).is_ok())
            .max_by_key(|&(_, c)| c)
            .expect("a building");
        w.apply(Command::SetProduction {
            city,
            item: ProductionItem::Building(building),
        });
        let cost = HalfInt::from_int(cost as i32);
        for turn in 0..6 {
            let gathered = w.economy().city_production(city).progress;
            let remaining = (cost - gathered).max(HalfInt::ZERO);
            let wanted = price(remaining, gathered);
            // With too little gold nothing is bought and nothing changes.
            w.treasury_mut(p).expect("a treasury").gold = wanted - HalfInt::HALF;
            let before = (gold(&w, p), w.economy().city_production(city));
            let refused = refusal(&w.apply(Command::BuyProduction { city }));
            assert_eq!(
                refused,
                Some(Rejection::Production(ProductionError::NotEnoughGold)),
                "{name}, turn {turn}"
            );
            assert_eq!(
                (gold(&w, p), w.economy().city_production(city)),
                before,
                "{name}"
            );
            // With enough, the price is taken and the rest of the cost is made up.
            w.treasury_mut(p).expect("a treasury").gold = wanted + HalfInt::from_int(5);
            let events = w.apply(Command::BuyProduction { city });
            assert_eq!(refusal(&events), None, "{name}, turn {turn}");
            assert_eq!(
                gold(&w, p),
                HalfInt::from_int(5),
                "{name}, turn {turn}: {wanted:?} was not what it cost"
            );
            assert!(events.iter().any(|e| matches!(
                e,
                Event::ProductionBought { city: c, cost: paid, .. }
                    if *c == city && *paid == wanted.floor() as u32
            )));
            // Another purchase has nothing left to finish.
            assert_eq!(
                refusal(&w.apply(Command::BuyProduction { city })),
                Some(Rejection::Production(ProductionError::NothingToBuy)),
                "{name}"
            );
            let done = w
                .end_player_turn(p)
                .iter()
                .any(|e| matches!(e, Event::ProductionCompleted { city: c, .. } if *c == city));
            assert!(done, "{name}: the building bought was not finished");
            bought += 1;
            // The next stage: start the same kind of item again, a turn further on.
            w.scenario_set_building(city, building, false);
            w.apply(Command::SetProduction {
                city,
                item: ProductionItem::Building(building),
            });
            for _ in 0..turn {
                w.end_player_turn(p);
            }
        }
    }
    assert!(bought >= 12);
    // Nothing can be bought of what costs nothing.
    let (_, mut w) = worlds().remove(0);
    let p = wizards(&w)[0];
    let city = cities_of(&w, p)[0];
    for item in [ProductionItem::TradeGoods, ProductionItem::Housing] {
        w.apply(Command::SetProduction { city, item });
        assert_eq!(
            refusal(&w.apply(Command::BuyProduction { city })),
            Some(Rejection::Production(ProductionError::NothingToBuy)),
            "{item:?}"
        );
    }
}

// ---- selling ----

/// What a sale brings, from the content: a third of the cost, walls half of that, never under one.
fn sale(cost: u32, walls: bool) -> i32 {
    let third = cost / 3;
    (if walls { third / 2 } else { third }).max(1) as i32
}

#[test]
fn a_building_sells_for_a_third_of_its_cost_once_a_turn_and_not_while_another_needs_it() {
    let mut sold = 0;
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let p = wizards(&w)[0];
        let city = cities_of(&w, p)[0];
        let rules = w.content().rules.clone();
        // A pair of buildings of the content, one needing the other, both of this city's race.
        let race = w.economy().city_race(city).expect("a race");
        let pair = rules.buildings.iter().find_map(|(_, d)| {
            let needs = *d.requires.first()?;
            (d.races.contains(&race) && rules.buildings.get(needs).races.contains(&race))
                .then_some((needs, BuildingId::new(d.num)))
        });
        let (base, upper) = pair.expect("a building that needs another");
        for b in [base, upper] {
            w.scenario_set_building(city, b, true);
        }
        // The one that is needed is not for sale.
        let before = gold(&w, p);
        assert_eq!(
            refusal(&w.apply(Command::SellBuilding {
                city,
                building: base
            })),
            Some(Rejection::Production(ProductionError::MissingBuilding)),
            "{name}"
        );
        assert_eq!(gold(&w, p), before);
        assert!(w.economy().has_building(city, base));
        // The one that needs it is: its price is a third of its cost.
        let def = rules.buildings.get(upper);
        let price = sale(def.cost, def.num == 32 /* city_walls */);
        assert_eq!(
            refusal(&w.apply(Command::SellBuilding {
                city,
                building: upper
            })),
            None
        );
        assert_eq!(gold(&w, p), before + HalfInt::from_int(price), "{name}");
        assert!(!w.economy().has_building(city, upper));
        sold += 1;
        // Only one a turn: the base is free of what needed it, and still not for sale today.
        assert_eq!(
            refusal(&w.apply(Command::SellBuilding {
                city,
                building: base
            })),
            Some(Rejection::Production(ProductionError::AlreadySold)),
            "{name}"
        );
        // The next turn of the wizard opens the sale again.
        w.start_round(2);
        w.start_player_turn(p, 2);
        let def = rules.buildings.get(base);
        let price = sale(def.cost, def.num == 32 /* city_walls */);
        let before = gold(&w, p);
        assert_eq!(
            refusal(&w.apply(Command::SellBuilding {
                city,
                building: base
            })),
            None
        );
        assert_eq!(gold(&w, p), before + HalfInt::from_int(price), "{name}");
        sold += 1;
    }
    assert!(sold >= 4);
}

// ---- growth ----

/// The people of a city after a turn, from the definition: tens of a hundred make a citizen up to the cap,
/// and a city never goes below one citizen.
fn after_growth(figures: u32, tens: u32, delta: i32, cap: u32) -> (u32, u32) {
    let total = (i64::from(figures) * 100 + i64::from(tens) + i64::from(delta))
        .clamp(100, i64::from(cap) * 100 + 99);
    ((total / 100) as u32, (total % 100) as u32)
}

/// The worlds, each with the size to put its cities at: one citizen, half the cap and the cap.
fn sizes() -> Vec<(String, Table, u32)> {
    let mut out = Vec::new();
    for fraction in [0, 1, 2] {
        for (name, w) in worlds().into_iter().step_by(2) {
            let cap = w.economy().max_city_size();
            out.push((
                format!("{name}, size {fraction}"),
                w,
                [1, cap / 2, cap][fraction],
            ));
        }
    }
    out
}

#[test]
fn a_city_grows_or_shrinks_by_what_its_economy_says_and_stays_within_one_and_the_cap() {
    let mut grew = 0;
    let mut shrank = 0;
    for (name, mut w, size) in sizes() {
        let cap = w.economy().max_city_size();
        let p = wizards(&w)[0];
        for city in cities_of(&w, p) {
            w.scenario_set_citizens(city, size.min(cap));
        }
        for turn in 1..=12 {
            let before: Vec<_> = cities_of(&w, p)
                .into_iter()
                .map(|c| {
                    let pop = w.city_population(c);
                    let delta = w.economy().city_economy(c).map_or(0, |e| e.growth_tens);
                    (c, pop.figures, pop.tens, delta)
                })
                .collect();
            let events = w.start_player_turn(p, turn + 1);
            for (city, figures, tens, delta) in before {
                let now = w.city_population(city);
                let want = after_growth(figures, tens, delta, cap);
                assert_eq!(
                    (now.figures, now.tens),
                    want,
                    "{name}, turn {turn}: {figures} citizens and {tens} tens, {delta} tens a turn"
                );
                let said_grew = events
                    .iter()
                    .any(|e| matches!(e, Event::CityGrew { city: c, .. } if *c == city));
                let said_shrank = events
                    .iter()
                    .any(|e| matches!(e, Event::CityShrank { city: c, .. } if *c == city));
                assert_eq!(said_grew, now.figures > figures, "{name}: CityGrew");
                assert_eq!(said_shrank, now.figures < figures, "{name}: CityShrank");
                grew += usize::from(now.figures > figures);
                shrank += usize::from(now.figures < figures);
            }
            w.end_player_turn(p);
        }
    }
    assert!(
        grew > 0 && shrank > 0,
        "{grew} cities grew, {shrank} shrank"
    );
}

// ---- farmers and names ----

/// The game saves and loads: the loader refuses a city with more farmers than citizens.
fn saves_and_loads(w: &Table, name: &str) {
    let text = w.snapshot().to_text().expect("a save");
    let back = Snapshot::from_text(&text).and_then(|s| s.restore(content()));
    assert!(back.is_ok(), "{name}: {:?}", back.err());
}

#[test]
fn a_change_of_citizens_up_or_down_readjusts_the_farmers() {
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let p = wizards(&w)[0];
        for city in cities_of(&w, p) {
            let largest = u32::from(w.settings().rules.max_city_size);
            // From the fewest and from all farming, to fewer citizens and to more.
            for farm_all in [false, true] {
                for (from, to) in [(largest, 1), (largest, largest / 2), (1, largest)] {
                    assert!(w.cheat_set_citizens(city, from));
                    w.apply(Command::SetFarmers {
                        city,
                        farmers: if farm_all { u32::MAX } else { 0 },
                    });
                    let before = w.city_farmers(city);
                    assert!(w.cheat_set_citizens(city, to));
                    let min = w.economy().city_min_farmers(city);
                    assert_eq!(
                        w.city_farmers(city),
                        before.clamp(min, to),
                        "{name}: {before} farmers, {from} citizens to {to}"
                    );
                    saves_and_loads(&w, &name);
                }
            }
        }
    }
}

/// A settler takes a citizen with it (task 841: the farmers stayed, and the save did not load).
#[test]
fn a_city_where_all_farm_loses_a_farmer_with_its_settler() {
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let p = wizards(&w)[0];
        let city = cities_of(&w, p)[0];
        w.scenario_set_citizens(city, 3);
        let settler = w
            .content()
            .rules
            .units
            .defs()
            .iter()
            .map(|d| UnitId::new(d.num))
            .filter(|&u| w.economy().costs_a_citizen(u))
            .find(|&u| may_build(&w, city, ProductionItem::Unit(u)).is_ok())
            .expect("a settler the city builds");
        w.apply(Command::SetProduction {
            city,
            item: ProductionItem::Unit(settler),
        });
        let mut turns = 0;
        loop {
            turns += 1;
            assert!(turns < 400, "{name}: {settler:?} was never finished");
            w.apply(Command::SetFarmers {
                city,
                farmers: u32::MAX,
            });
            let people = w.city_population(city).figures;
            assert_eq!(w.city_farmers(city), people, "{name}: all farm");
            let events = w.end_player_turn(p);
            if events
                .iter()
                .any(|e| matches!(e, Event::ProductionCompleted { city: c, .. } if *c == city))
            {
                assert_eq!(w.city_population(city).figures, people - 1, "{name}");
                assert_eq!(w.city_farmers(city), people - 1, "{name}");
                break;
            }
        }
        saves_and_loads(&w, &name);
    }
}

#[test]
fn farmers_are_kept_between_what_the_city_needs_and_its_people() {
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let p = wizards(&w)[0];
        for city in cities_of(&w, p) {
            let people = w.city_population(city).figures;
            let min = w.economy().city_min_farmers(city);
            assert!(min <= people, "{name}: more farmers needed than people");
            let farmers = |w: &World| w.city_farmers(city);
            for want in [0, min, people, people + 5, u32::MAX] {
                w.apply(Command::SetFarmers {
                    city,
                    farmers: want,
                });
                assert_eq!(
                    farmers(&w),
                    want.clamp(min, people),
                    "{name}: asked for {want}"
                );
            }
            // More farmers feed more: the food never falls as one more citizen goes to the fields.
            let mut last = None;
            for f in min..=people {
                let food = w
                    .economy()
                    .city_economy_with(city, f)
                    .expect("an economy")
                    .food;
                if let Some(l) = last {
                    assert!(
                        food >= l,
                        "{name}: {f} farmers make less food than {}",
                        f - 1
                    );
                }
                last = Some(food);
            }
        }
    }
}

#[test]
fn a_city_is_renamed_trimmed_and_cut_and_an_empty_name_changes_nothing() {
    use f4x_core::city::NAME_LEN;
    let (_, mut w) = worlds().remove(0);
    let p = wizards(&w)[0];
    let city = cities_of(&w, p)[0];
    let name_of = |w: &World| w.city_name(city).expect("a name");
    let was = name_of(&w);
    for (given, wanted) in [
        ("  Newtown  ".to_string(), "Newtown".to_string()),
        ("x".repeat(NAME_LEN + 8), "x".repeat(NAME_LEN)),
        (
            "äöü".repeat(NAME_LEN),
            "äöü".repeat(NAME_LEN).chars().take(NAME_LEN).collect(),
        ),
    ] {
        w.apply(Command::RenameCity { city, name: given });
        assert_eq!(name_of(&w), wanted);
    }
    let now = name_of(&w);
    for empty in ["", "   "] {
        w.apply(Command::RenameCity {
            city,
            name: empty.into(),
        });
        assert_eq!(name_of(&w), now, "{empty:?}");
    }
    assert_ne!(was, now);
}

/// The one shape of a city's area, which the game and the AI both ask for.
#[test]
fn a_city_works_the_squares_of_its_area_round_the_edge_of_the_map_and_no_corner() {
    use f4x_core::city::economy::{area_offsets, works, AREA_RADIUS};
    use f4x_core::map::{Plane, Position};
    let (width, y) = (60, 10);
    let at = |x: i32, y: i32| Position {
        plane: Plane::Arcanus,
        x: x.rem_euclid(width) as u32,
        y: y as u32,
    };
    let city = at(0, y);
    let reach = AREA_RADIUS + 1;
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let listed = area_offsets().any(|o| o == (dx, dy));
            assert_eq!(
                works(width as u32, city, at(dx, y + dy)),
                listed,
                "{dx},{dy}"
            );
        }
    }
    let corner = at(AREA_RADIUS, y + AREA_RADIUS);
    assert!(!works(width as u32, city, corner), "a corner");
}

#[test]
fn a_square_of_a_city_area_is_shared_when_another_city_works_it_too() {
    // Task 902: city_area looks at the nearby cities only; the answer is the same as asking
    // every city of the world.
    let mut shared = 0;
    for (name, w) in worlds() {
        let width = w.map().expect("a map").width();
        let all = w.economy().city_positions();
        for &at in &all {
            for (p, flag) in w.economy().city_area(at) {
                let others = all
                    .iter()
                    .any(|&o| o != at && f4x_core::city::economy::works(width, o, p));
                assert_eq!(flag, others, "{name}: {p:?} of the city on {at:?}");
                shared += usize::from(flag);
            }
        }
    }
    assert!(shared > 0, "no test world has a shared square");
}

// ---- where a city's figures come from ------------------------------------------------------------

/// The resources a city makes, with the figure of each that the city's economy shows.
fn figures(w: &World, city: hecs::Entity) -> Vec<(Resource, HalfInt, HalfInt)> {
    let eco = w.economy().city_economy(city).expect("a city");
    vec![
        (
            Resource::Food,
            eco.food,
            HalfInt::from_int(eco.figures as i32),
        ),
        (Resource::Production, eco.production, HalfInt::ZERO),
        (Resource::Gold, eco.gold, eco.gold_upkeep),
        (Resource::Power, eco.mana, HalfInt::ZERO),
        (
            Resource::Research,
            HalfInt::from_int(eco.research),
            HalfInt::ZERO,
        ),
    ]
}

/// Check the breakdowns of every city of `w`: each sums to the city's figure, names what is taken
/// off it, has one line per source and none of nothing. A city of a player with no difficulty
/// bonus has no line the sources leave unexplained. Returns the lines of `watch`.
fn check_breakdowns(name: &str, w: &World, watch: Option<hecs::Entity>) -> Vec<(Resource, Line)> {
    let mut seen = Vec::new();
    let all: Vec<_> = w.economy().cities().into_iter().map(|c| c.0).collect();
    for city in all {
        let owner = w.economy().city_owner(city).expect("an owner");
        let computer = w.is_wizard(owner) && w.human() != Some(owner);
        for (resource, total, upkeep) in figures(w, city) {
            let b = w
                .economy()
                .city_breakdown(city, resource)
                .expect("a breakdown");
            assert_eq!(b.resource, resource, "{name}");
            assert_eq!((b.total, b.upkeep), (total, upkeep), "{name}: {resource:?}");
            let sum: HalfInt = b.lines.iter().map(|l| l.amount).sum();
            assert_eq!(sum, total, "{name}: {resource:?} {:?}", b.lines);
            for (i, l) in b.lines.iter().enumerate() {
                assert_ne!(l.amount, HalfInt::ZERO, "{name}: {resource:?} {l:?}");
                assert!(
                    b.lines[i + 1..].iter().all(|o| o.item != l.item),
                    "{name}: {resource:?} {:?} twice",
                    l.item
                );
                if let Item::Building(building) = l.item {
                    assert!(
                        w.city_buildings(city).contains(&building),
                        "{name}: a line for {building:?}, not built"
                    );
                }
            }
            if !computer {
                assert!(
                    b.lines.iter().all(|l| l.item != Item::Adjustment),
                    "{name}: {resource:?} of {owner:?} unexplained: {:?}",
                    b.lines
                );
            }
            if Some(city) == watch {
                seen.extend(b.lines.iter().map(|&l| (resource, l)));
            }
        }
        for resource in [Resource::Mana, Resource::Skill] {
            assert!(
                w.economy().city_breakdown(city, resource).is_none(),
                "{name}: a city makes no {resource:?}"
            );
        }
    }
    seen
}

#[test]
fn a_citys_figures_are_the_sum_of_their_sources_and_only_a_difficulty_bonus_is_left_unexplained() {
    for (name, mut w) in worlds() {
        let p = wizards(&w)[0];
        // The first wizard is the human: no difficulty bonus.
        w.set_human(Some(p));
        w.apply_wizard_settings();
        check_breakdowns(&name, &w, None);
        // With every building, each that adds to a figure has its line, and a city making trade
        // goods has a line for the gold they bring.
        let city = cities_of(&w, p)[0];
        let ids: Vec<BuildingId> = w
            .content()
            .rules
            .buildings
            .defs()
            .iter()
            .map(|d| BuildingId::new(d.num))
            .collect();
        for b in ids {
            w.scenario_set_building(city, b, true);
        }
        w.apply(Command::SetProduction {
            city,
            item: ProductionItem::TradeGoods,
        });
        let lines = check_breakdowns(&name, &w, Some(city));
        for resource in [Resource::Production, Resource::Gold, Resource::Research] {
            assert!(
                lines
                    .iter()
                    .any(|(r, l)| *r == resource && matches!(l.item, Item::Building(_))),
                "{name}: no building adds to {resource:?}: {lines:?}"
            );
        }
        let made = w.economy().city_economy(city).expect("a city").production;
        if made > HalfInt::ZERO {
            assert!(
                lines
                    .iter()
                    .any(|(r, l)| *r == Resource::Gold && l.item == Item::TradeGoods),
                "{name}: {lines:?}"
            );
        }
    }
}

// ---- the auto-builder's choice ---------------------------------------------------------------------

/// What a building's rows change `stat` by.
fn building_changes(w: &World, b: BuildingId, stat: Stat) -> Vec<HalfInt> {
    w.content()
        .rules
        .buildings
        .get(b)
        .effects
        .iter()
        .filter_map(|e| match e.effect {
            Effect::Modify { stat: s, value, .. } if s == stat => Some(value),
            _ => None,
        })
        .collect()
}

/// Every plan the dialog and the AI can set: each mix, focus and settler choice.
fn plans() -> Vec<BuildPlan> {
    let mut out = Vec::new();
    for mix in [Mix::Both, Mix::Units, Mix::Buildings] {
        for primary in Focus::choosable().chain([Focus::Balanced]) {
            for settlers in [false, true] {
                out.push(BuildPlan {
                    mix,
                    primary,
                    settlers,
                    eager_settlers: settlers,
                    ..BuildPlan::default()
                });
            }
        }
    }
    out
}

/// The facts of every wizard's city in every world: one entry per city.
fn city_facts() -> Vec<(String, Table, Vec<CityFacts>)> {
    let out: Vec<_> = worlds()
        .into_iter()
        .map(|(name, w)| {
            let facts: Vec<CityFacts> = wizards(&w)
                .into_iter()
                .flat_map(|p| cities_of(&w, p).into_iter().map(move |c| (c, p)))
                .filter_map(|(c, p)| w.autobuild_facts(c, p))
                .collect();
            (name, w, facts)
        })
        .collect();
    assert!(out.iter().any(|(_, _, f)| !f.is_empty()), "no city builds");
    out
}

fn pick(w: &World, plan: BuildPlan, f: &CityFacts) -> ProductionItem {
    choose(w.content(), &AutoBuild::new(plan), f, &mut |n| n.min(1))
}

#[test]
fn the_auto_builder_picks_only_what_the_city_may_build_and_its_plan_allows() {
    for (name, w, all) in city_facts() {
        for base in all {
            let most = w.economy().max_city_size();
            for f in [
                base.clone(),
                CityFacts {
                    defenders: 0,
                    figures: most,
                    ..base.clone()
                },
                CityFacts {
                    rebels: base.figures,
                    ..base.clone()
                },
                CityFacts {
                    net_gold: HalfInt::from_int(-100),
                    ..base.clone()
                },
                CityFacts {
                    buildable: Vec::new(),
                    possible: Vec::new(),
                    ..base.clone()
                },
                CityFacts {
                    units: Vec::new(),
                    ..base.clone()
                },
            ] {
                for plan in plans() {
                    match pick(&w, plan, &f) {
                        ProductionItem::Building(b) => {
                            assert!(f.buildable.contains(&b), "{name}: {b:?} {plan:?}");
                            assert_ne!(plan.mix, Mix::Units, "{name}: {b:?}");
                        }
                        ProductionItem::Unit(u) => {
                            assert!(f.units.contains(&u), "{name}: {u:?} {plan:?}");
                            assert_ne!(plan.mix, Mix::Buildings, "{name}: {u:?}");
                        }
                        ProductionItem::Housing | ProductionItem::TradeGoods => {}
                    }
                }
            }
        }
    }
}

#[test]
fn the_auto_builder_fills_the_garrison_then_calms_unrest_then_minds_the_gold_then_settles() {
    for (name, w, all) in city_facts() {
        for base in all {
            let rules = &w.content().rules;
            let unit = |item| match item {
                ProductionItem::Unit(u) => Some(rules.units.get(u)),
                _ => None,
            };
            let plan = BuildPlan::default();
            let buildings = BuildPlan {
                mix: Mix::Buildings,
                ..plan
            };
            let rich = HalfInt::from_int(1000);
            // An empty garrison in a city big enough to need one: a fighter, unless units are off.
            let most = w.economy().max_city_size();
            let bare = CityFacts {
                defenders: 0,
                figures: most,
                net_gold: rich,
                ..base.clone()
            };
            if base.units.iter().any(|&u| rules.units.get(u).is_fighter()) {
                let first = unit(pick(&w, plan, &bare));
                assert!(first.is_some_and(|d| d.is_fighter()), "{name}: {first:?}");
                assert!(unit(pick(&w, buildings, &bare)).is_none(), "{name}");
            }
            // A full garrison and rebels: a building that calms them, when one is open.
            let manned = CityFacts {
                defenders: most,
                net_gold: rich,
                ..base.clone()
            };
            let calms = |b: BuildingId| {
                building_changes(&w, b, Stat::CityUnrest)
                    .iter()
                    .any(|&v| v < HalfInt::ZERO)
            };
            // Every building that calms is open (the choice asks only the facts), and the plan
            // is after gold, which none of them serves first.
            let mut open = base.buildable.clone();
            for d in rules.buildings.defs() {
                let b = BuildingId::new(d.num);
                if calms(b) && !open.contains(&b) {
                    open.push(b);
                }
            }
            let unrest = CityFacts {
                rebels: 1,
                buildable: open,
                ..manned.clone()
            };
            let for_gold = BuildPlan {
                primary: Focus::Gold,
                ..buildings
            };
            assert!(unrest.buildable.iter().any(|&b| calms(b)), "{name}");
            let got = pick(&w, for_gold, &unrest);
            assert!(
                matches!(got, ProductionItem::Building(b) if calms(b)),
                "{name}: {got:?}"
            );
            // Short of gold: a building that adds gold, or trade goods.
            let pays = |b: BuildingId| {
                building_changes(&w, b, Stat::CityGold)
                    .iter()
                    .any(|&v| v > HalfInt::ZERO)
            };
            let poor = CityFacts {
                net_gold: HalfInt::ZERO,
                ..manned.clone()
            };
            let got = pick(&w, plan, &poor);
            assert!(
                matches!(got, ProductionItem::TradeGoods)
                    || matches!(got, ProductionItem::Building(b) if pays(b)),
                "{name}: {got:?}"
            );
            let broke = CityFacts {
                net_gold: HalfInt::from_int(-100),
                ..manned.clone()
            };
            assert_eq!(pick(&w, plan, &broke), ProductionItem::TradeGoods, "{name}");
            // Settlers where there are open sites and none on the way, under a plan that wants them.
            let settling = BuildPlan {
                settlers: true,
                eager_settlers: true,
                min_settler_pop: 1,
                ..plan
            };
            let room = CityFacts {
                open_sites: 1,
                settlers_near: 0,
                ..manned.clone()
            };
            if base.units.iter().any(|&u| rules.units.get(u).is_settler()) {
                let got = unit(pick(&w, settling, &room));
                assert!(got.is_some_and(|d| d.is_settler()), "{name}: {got:?}");
                let crowded = CityFacts {
                    settlers_near: 1,
                    ..room.clone()
                };
                let got = unit(pick(&w, settling, &crowded));
                assert!(!got.is_some_and(|d| d.is_settler()), "{name}: {got:?}");
                let got = unit(pick(&w, plan, &room));
                assert!(
                    !got.is_some_and(|d| d.is_settler()),
                    "{name}: no settlers asked"
                );
            }
        }
    }
}

#[test]
fn the_auto_builder_keeps_both_sides_even_and_ends_its_list_with_housing_or_trade_goods() {
    for (name, w, all) in city_facts() {
        for base in all {
            let most = w.economy().max_city_size();
            let f = CityFacts {
                defenders: most,
                net_gold: HalfInt::from_int(1000),
                ..base.clone()
            };
            let behind = |units: u32, buildings: u32| AutoBuild {
                spent_units: units,
                spent_buildings: buildings,
                ..AutoBuild::new(BuildPlan::default())
            };
            let choice = |auto: AutoBuild| choose(w.content(), &auto, &f, &mut |n| n.min(1));
            let has_building = matches!(
                choice(AutoBuild::new(BuildPlan {
                    mix: Mix::Buildings,
                    ..BuildPlan::default()
                })),
                ProductionItem::Building(_)
            );
            let has_unit = matches!(
                choice(AutoBuild::new(BuildPlan {
                    mix: Mix::Units,
                    ..BuildPlan::default()
                })),
                ProductionItem::Unit(_)
            );
            if has_building && has_unit {
                assert!(
                    matches!(choice(behind(0, 10)), ProductionItem::Unit(_)),
                    "{name}: units behind"
                );
                assert!(
                    matches!(choice(behind(10, 0)), ProductionItem::Building(_)),
                    "{name}: buildings behind"
                );
            }
            // Nothing left to build: housing where the city can grow and the plan cares for
            // population, trade goods otherwise.
            let done = CityFacts {
                buildable: Vec::new(),
                possible: Vec::new(),
                figures: 1,
                max_size: most,
                ..f.clone()
            };
            let only = |primary| BuildPlan {
                mix: Mix::Buildings,
                primary,
                ..BuildPlan::default()
            };
            assert_eq!(
                pick(&w, only(Focus::Population), &done),
                ProductionItem::Housing,
                "{name}"
            );
            assert_eq!(
                pick(&w, only(Focus::Magic), &done),
                ProductionItem::TradeGoods,
                "{name}"
            );
            let full = CityFacts {
                figures: most,
                ..done.clone()
            };
            assert_eq!(
                pick(&w, only(Focus::Population), &full),
                ProductionItem::TradeGoods,
                "{name}: no room to grow"
            );
        }
    }
}

// ---- a neutral city -------------------------------------------------------------------------------

#[test]
fn a_neutral_city_starts_with_what_its_land_holds_buildings_it_has_the_needs_for_and_a_garrison_it_pays(
) {
    for (name, mut w) in worlds() {
        // The biggest cities the settings allow, on the land that feeds the most: every starting
        // building comes into question.
        w.scenario_change_settings(|s| {
            s.world.neutral_city_size_bonus = u8::MAX;
            *s = (*s).normalised();
        });
        let map = w.map().expect("a map");
        let (width, height) = (map.width(), map.height());
        let mut sites: Vec<Position> = Plane::all()
            .flat_map(|plane| {
                (0..height).flat_map(move |y| (0..width).map(move |x| Position { plane, x, y }))
            })
            .collect();
        sites.sort_by_key(|&p| std::cmp::Reverse(w.economy().site_max_size(p)));
        let races: Vec<RaceId> = w.content().rules.races.iter().map(|(r, _)| r).collect();
        let starting: Vec<BuildingId> = w
            .content()
            .rules
            .buildings
            .iter()
            .filter(|(_, d)| d.neutral_from.is_some())
            .map(|(b, _)| b)
            .collect();
        let rounds = 3;
        let mut founded = 0;
        for pos in sites {
            if founded == rounds * races.len() {
                break;
            }
            if w.can_found_city(pos).is_err() {
                continue;
            }
            let race = races[founded % races.len()];
            founded += 1;
            let names: Vec<String> = w.economy().cities().into_iter().map(|c| c.1.name).collect();
            let held = w.economy().site_max_size(pos).max(1);
            let tax = w
                .player_component::<f4x_core::player::Tax>(race_player_id(race))
                .map(|t| t.0);
            let (world, rng) = w.world_and_rng();
            let city = world.found_neutral_city(pos, race, rng);
            let owner = w.economy().city_owner(city).expect("an owner");
            assert_eq!(owner, race_player_id(race), "{name}: {race:?}");
            assert!(w.is_neutral_player(owner), "{name}");
            assert_eq!(w.economy().city_race(city), Some(race), "{name}");
            let own = w.city_name(city).expect("a name");
            assert!(!names.contains(&own), "{name}: {own} twice");
            let eco = w.economy().city_economy(city).expect("a city");
            assert!(
                (1..=held).contains(&eco.figures),
                "{name}: {} people where the land holds {held}",
                eco.figures
            );
            let built = w.city_buildings(city);
            for &b in &built {
                let def = w.content().rules.buildings.get(b);
                assert!(starting.contains(&b), "{name}: {}", def.id);
                assert!(def.buildable_by(race), "{name}: {} of {race:?}", def.id);
                assert!(
                    def.requires.iter().all(|r| built.contains(r)),
                    "{name}: {} without what it needs",
                    def.id
                );
            }
            let garrison = w.units().units_at(pos);
            let race_units = &w.content().rules.races.get(race).units;
            for &u in &garrison {
                let def = w.units().unit_def(u).expect("a unit");
                assert_eq!(w.units().unit_owner(u), Some(owner), "{name}");
                assert!(def.is_fighter(), "{name}: {}", def.id);
                assert!(
                    race_units.contains(&UnitId::new(def.num)),
                    "{name}: {} is not of {race:?}",
                    def.id
                );
            }
            // Founding sets no farmers and no taxes for the race: the city starts with the fewest
            // farmers that feed its people, and the race's own turn sets them and its taxes.
            assert_eq!(
                w.city_farmers(city),
                w.economy().city_min_farmers(city),
                "{name}: the farmers were set for the race"
            );
            assert_eq!(
                w.player_component::<f4x_core::player::Tax>(owner)
                    .map(|t| t.0),
                tax,
                "{name}: the taxes were set for the race"
            );
            if !garrison.is_empty() {
                // With its farmers and taxes set the race feeds and pays its soldiers.
                let budget = w.fed_budget(owner);
                assert!(
                    budget.pays_its_way(),
                    "{name}: a garrison the race cannot keep: {budget:?}"
                );
            }
            // Nor what it builds: it starts on housing, as a city with nothing chosen does.
            assert_eq!(
                w.economy().city_production(city).item,
                Some(ProductionItem::Housing),
                "{name}: a build was chosen for the race"
            );
        }
        assert_eq!(
            founded,
            rounds * races.len(),
            "{name}: no room for every race"
        );
    }
}

// ---- the gates ------------------------------------------------------------------------------------

/// A spell of the content with the gate hook of `kind`.
fn gate_spell(w: &World, kind: &str) -> SpellId {
    w.content()
        .rules
        .spells
        .defs()
        .iter()
        .find(|d| d.hook_args(GATE).is_some_and(|a| a == [kind]))
        .map(|d| SpellId::new(d.num))
        .unwrap_or_else(|| panic!("no {kind} gate in the content"))
}

/// A soldier of the city's race made in the city, with nothing that lets it cross planes itself.
fn soldier_in(w: &mut Table, owner: PlayerId, city: hecs::Entity) -> hecs::Entity {
    let pos = w.city_position(city).expect("a square");
    let race = w.economy().city_race(city).expect("a race");
    let unit = w.content().rules.races.get(race).units[0];
    w.apply(Command::CreateUnit { owner, pos, unit })
        .iter()
        .find_map(|e| match e {
            Event::UnitCreated { unit, .. } => Some(*unit),
            _ => None,
        })
        .expect("room for a soldier")
}

fn gate_refusal(events: &[Event]) -> Option<MoveError> {
    events.iter().find_map(|e| match e {
        Event::Rejected(Rejection::Move(m)) => Some(*m),
        _ => None,
    })
}

#[test]
fn an_earth_gate_takes_a_stack_to_another_gated_city_of_its_wizard_for_one_move() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let ids = wizards(&w);
        let (p, rival) = (ids[0], ids[1]);
        let home = cities_of(&w, p)[0];
        let Some(town) = crate::support::another_city(&mut w, p, 4) else {
            continue;
        };
        tried += 1;
        let to = w.city_position(town).expect("a square");
        let gate = gate_spell(&w, EARTH_GATE);
        let soldier = soldier_in(&mut w, p, home);
        let go = |w: &mut Table| {
            gate_refusal(&w.apply(Command::EarthGate {
                units: vec![soldier],
                to,
            }))
        };
        // A gate at one end only is no way through.
        w.scenario_enchant_city(home, gate, p);
        assert_eq!(go(&mut w), Some(MoveError::NoGate), "{name}");
        w.scenario_enchant_city(town, gate, p);
        let from = w.city_position(home).expect("a square");
        assert_eq!(
            gate_refusal(&w.apply(Command::EarthGate {
                units: vec![soldier],
                to: from,
            })),
            Some(MoveError::NoGate),
            "{name}: to where it stands"
        );
        let moves = w.units().unit_moves_left(soldier);
        assert!(moves > HalfInt::ZERO, "{name}: a fresh unit moves");
        assert_eq!(go(&mut w), None, "{name}");
        assert_eq!(w.units().unit_position(soldier), Some(to), "{name}");
        assert_eq!(
            w.units().unit_moves_left(soldier),
            (moves - HalfInt::from_int(1)).max(HalfInt::ZERO),
            "{name}: one move"
        );
        // Back again only while it has a move left.
        if w.units().unit_moves_left(soldier) == HalfInt::ZERO {
            assert_eq!(
                gate_refusal(&w.apply(Command::EarthGate {
                    units: vec![soldier],
                    to: from,
                })),
                Some(MoveError::NoMovesLeft),
                "{name}"
            );
        }
        // A gate belongs to its caster and works in the caster's own cities: the rival who takes
        // two gated towns has no use of the gates, nor of its own gate in a city it does not hold.
        let Some(third) = crate::support::another_city(&mut w, p, 4) else {
            continue;
        };
        w.scenario_enchant_city(third, gate, p);
        w.cheat_remove_unit(soldier);
        w.capture_city(town, rival);
        w.capture_city(third, rival);
        // Taking a city ends the loser's spells on it; the gates of another caster are put back
        // by hand to see that they still do nothing for the city's owner.
        for city in [town, third] {
            w.scenario_enchant_city(city, gate, p);
        }
        let theirs = soldier_in(&mut w, rival, town);
        let to_third = w.city_position(third).expect("a square");
        let through = |w: &mut Table, to| {
            gate_refusal(&w.apply(Command::EarthGate {
                units: vec![theirs],
                to,
            }))
        };
        assert_eq!(
            through(&mut w, to_third),
            Some(MoveError::NoGate),
            "{name}: the caster's gates"
        );
        for city in [town, home] {
            w.scenario_enchant_city(city, gate, rival);
        }
        assert_eq!(
            through(&mut w, from),
            Some(MoveError::NoGate),
            "{name}: a gate in another's city"
        );
        w.scenario_enchant_city(third, gate, rival);
        assert_eq!(through(&mut w, to_third), None, "{name}: its own gates");
    }
    assert!(tried > 0, "no world had room for a second city");
}

/// The first wizard's home city with a soldier in it and the square across on the other plane laid
/// with grassland; none where a city or a feature stands across.
fn astral_setup(w: &mut Table) -> Option<(PlayerId, hecs::Entity, hecs::Entity, Position)> {
    let p = wizards(w)[0];
    let home = cities_of(w, p)[0];
    let from = w.city_position(home)?;
    let across = Position {
        plane: match from.plane {
            Plane::Arcanus => Plane::Myrror,
            Plane::Myrror => Plane::Arcanus,
        },
        ..from
    };
    if w.economy().city_at(across).is_some() || w.economy().feature_id_at(across).is_some() {
        return None;
    }
    let grass = w
        .content()
        .terrains
        .first_of_class(TerrainClass::Grassland, across.plane)
        .expect("grassland");
    w.scenario_set_terrain(across, grass);
    let soldier = soldier_in(w, p, home);
    Some((p, home, soldier, across))
}

#[test]
fn an_astral_gate_lets_a_stack_change_plane_in_its_city_unless_a_city_stands_across() {
    let mut tried = 0;
    for ((name, mut w), (_, mut closed)) in worlds().into_iter().zip(worlds()) {
        let Some((p, home, soldier, across)) = astral_setup(&mut w) else {
            continue;
        };
        tried += 1;
        let shift = |w: &mut Table, soldier| {
            gate_refusal(&w.apply(Command::ShiftPlane {
                units: vec![soldier],
            }))
        };
        assert_eq!(
            shift(&mut w, soldier),
            Some(MoveError::CannotShiftPlane),
            "{name}"
        );
        let gate = gate_spell(&w, ASTRAL_GATE);
        w.scenario_enchant_city(home, gate, p);
        assert_eq!(shift(&mut w, soldier), None, "{name}");
        assert_eq!(w.units().unit_position(soldier), Some(across), "{name}");
        // A city across the gate closes it, even one of the wizard's own.
        let (p, home, soldier, across) = astral_setup(&mut closed).expect("the same world");
        closed.scenario_enchant_city(home, gate, p);
        let founded = closed.apply(Command::FoundCity {
            owner: p,
            pos: across,
            name: "Across".to_owned(),
            race: None,
            population: 1,
        });
        assert_eq!(refusal(&founded), None, "{name}");
        assert_eq!(
            shift(&mut closed, soldier),
            Some(MoveError::CannotShiftPlane),
            "{name}: a city across"
        );
    }
    assert!(tried > 0, "no world had open land across a home city");
}

/// The farmers' and the workers' line of a city's breakdown is their number times their race's own
/// value (halflings grow more food, dwarves and klackons make more) or, for a race with none, the
/// fixed base (`rules::FARMER_FOOD`, `rules::WORKER_PRODUCTION`).
#[test]
fn farmers_and_workers_yield_their_races_value_or_the_base() {
    let line = |w: &Table, city, resource, item| {
        w.economy()
            .city_breakdown(city, resource)
            .expect("a breakdown")
            .lines
            .iter()
            .filter(|l: &&Line| l.item == item)
            .map(|l| l.amount)
            .fold(HalfInt::ZERO, |a, b| a + b)
    };
    let (mut own, mut base) = (0, 0);
    for (name, w) in worlds() {
        let cities: Vec<hecs::Entity> = w.economy().cities().into_iter().map(|c| c.0).collect();
        for city in cities {
            let race = w
                .content()
                .rules
                .races
                .get(w.city_race(city).expect("a race"))
                .clone();
            let eco = w.economy().city_economy(city).expect("an economy");
            for (resource, item, count, race_own, fixed) in [
                (
                    Resource::Food,
                    Item::Farmers,
                    eco.farmers as i32,
                    race.farmer_food,
                    f4x_def::rules::FARMER_FOOD,
                ),
                (
                    Resource::Production,
                    Item::Workers,
                    eco.workers as i32,
                    race.worker_production,
                    f4x_def::rules::WORKER_PRODUCTION,
                ),
            ] {
                if count == 0 {
                    continue;
                }
                if race_own.is_some() {
                    own += 1;
                } else {
                    base += 1;
                }
                assert_eq!(
                    line(&w, city, resource, item),
                    race_own.unwrap_or(fixed) * count,
                    "{name}: {} {item:?}",
                    race.id
                );
            }
        }
    }
    assert!(own > 0 && base > 0, "own values {own}, the base {base}");
}

#[test]
fn a_player_sees_the_gates_of_its_own_cities_only_and_the_curses_of_others_on_them() {
    use f4x_core::player::view::PlayerView;
    use f4x_core::spell::instance::SpellTarget as On;
    for (name, mut w) in worlds() {
        let ids = wizards(&w);
        let (p, rival) = (ids[0], ids[1]);
        let home = cities_of(&w, p)[0];
        let at = w.city_position(home).expect("a square");
        let gate = gate_spell(&w, EARTH_GATE);
        // No gate yet, in any form: and no gate on a square without a city.
        assert!(!PlayerView::new(&w, p).has_gate(at, EARTH_GATE), "{name}");
        w.scenario_enchant_city(home, gate, p);
        let view = PlayerView::new(&w, p);
        assert!(view.has_gate(at, EARTH_GATE), "{name}");
        assert!(!view.has_gate(at, ASTRAL_GATE), "{name}: the other kind");
        assert!(!view.has_gate(at, "no such gate"), "{name}");
        let off_city = f4x_core::map::Position { x: at.x + 1, ..at };
        if w.economy().city_at(off_city).is_none() {
            assert!(
                !view.has_gate(off_city, EARTH_GATE),
                "{name}: no city there"
            );
        }
        // The rival's view of the same city: the gate is not theirs.
        assert!(
            !PlayerView::new(&w, rival).has_gate(at, EARTH_GATE),
            "{name}"
        );
        // Curses: what others cast on the city, with who cast each; the owner's own are not.
        let city_spell = |n: usize| {
            w.content()
                .rules
                .spells
                .defs()
                .iter()
                .filter(|d| {
                    d.target == f4x_def::rules::SpellTarget::OwnCity
                        && d.duration == f4x_def::rules::Duration::Permanent
                        && d.hook_args(GATE).is_none()
                })
                .map(|d| SpellId::new(d.num))
                .nth(n)
                .expect("a city spell")
        };
        let (theirs, mine) = (city_spell(0), city_spell(1));
        assert_eq!(PlayerView::new(&w, p).city_curses_by(home), [], "{name}");
        w.scenario_enchant_city(home, theirs, rival);
        w.scenario_enchant_city(home, mine, p);
        assert!(w.spells().has(On::City(home), theirs), "{name}");
        assert_eq!(
            PlayerView::new(&w, p).city_curses_by(home),
            [(theirs, rival)],
            "{name}"
        );
    }
}

#[test]
fn every_focus_is_found_again_by_the_word_the_console_takes_for_it() {
    let all: Vec<Focus> = Focus::choosable().chain([Focus::Balanced]).collect();
    for (i, &focus) in all.iter().enumerate() {
        assert_eq!(Focus::parse(focus.name()), Some(focus), "{focus:?}");
        assert_eq!(
            Focus::parse(&focus.name().to_uppercase()),
            Some(focus),
            "{focus:?}"
        );
        assert!(
            all[..i].iter().all(|f| f.name() != focus.name()),
            "{focus:?} has the name of an earlier focus"
        );
    }
    assert_eq!(Focus::parse("no such focus"), None);
}

#[test]
fn the_exploration_focus_keeps_a_third_of_the_cities_in_engineers_and_other_focuses_a_quarter() {
    let (mut with, mut without) = (0, 0);
    for (name, w, all) in city_facts() {
        let rules = &w.content().rules;
        let engineer = |u: f4x_core::rules::UnitId| {
            rules.units.get(u).stat(f4x_core::rules::Stat::Construction) > 0.0
        };
        let normal: Vec<f4x_core::rules::UnitId> = rules
            .units
            .defs()
            .iter()
            .filter(|d| d.kind == f4x_core::rules::UnitKind::Normal)
            .map(|d| f4x_core::rules::UnitId::new(d.num))
            .collect();
        assert!(normal.iter().any(|&u| engineer(u)), "{name}: no engineer");
        for base in all {
            // Seven cities want three engineers by a third and two by a quarter, and the player
            // has two. Nothing else comes first: a garrison, no rebels, gold, no settlers.
            let f = CityFacts {
                defenders: 99,
                rebels: 0,
                net_gold: HalfInt::from_int(1000),
                engineers: 2,
                cities: 7,
                units: normal.clone(),
                ..base.clone()
            };
            for (primary, found) in [
                (Focus::Exploration, &mut with),
                (Focus::Magic, &mut without),
            ] {
                let plan = BuildPlan {
                    mix: Mix::Units,
                    primary,
                    settlers: false,
                    ..BuildPlan::default()
                };
                for k in 0..60u32 {
                    let item = choose(w.content(), &AutoBuild::new(plan), &f, &mut |n| {
                        (u64::from(k) * u64::from(n) / 60 + 1).min(u64::from(n)) as u32
                    });
                    if matches!(item, ProductionItem::Unit(u) if engineer(u)) {
                        *found += 1;
                    }
                }
            }
        }
    }
    assert!(
        with > 0,
        "the exploration focus never builds the third engineer"
    );
    assert_eq!(without, 0, "a focus that does not explore built one");
}

/// No base building asks for a river, so the test makes one that does of each that asks for no
/// land.
#[test]
fn a_building_that_asks_for_a_river_starts_only_with_one_in_the_area() {
    let mut checked = 0;
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let p = wizards(&w)[0];
        let city = cities_of(&w, p)[0];
        let race = w.economy().city_race(city).expect("a race");
        let at = w.city_position(city).expect("a city");
        let area: Vec<_> = w
            .economy()
            .city_area(at)
            .into_iter()
            .map(|(p, _)| p)
            .collect();
        reland(&mut w, city, None);
        let mut content = w.content().clone();
        let asking: Vec<BuildingId> = content
            .rules
            .buildings
            .iter()
            .filter(|(b, d)| {
                d.terrain.is_empty()
                    && !d.coastal
                    && d.buildable_by(race)
                    && !w.economy().has_building(city, *b)
            })
            .map(|(b, _)| b)
            .collect();
        for &b in &asking {
            content
                .rules
                .buildings
                .by_num_mut(b.num())
                .expect("a building")
                .river = true;
        }
        // A copy of a game's content names the content it was made from; this one is its own.
        content.loaded = None;
        w.set_content(content);
        let mut map = w.map().expect("a map").clone();
        for &s in &area {
            map.plane_mut(s.plane).set_river(s.x, s.y, false);
        }
        w.set_map(map.clone());
        for &b in &asking {
            assert_eq!(
                w.economy().can_build(city, ProductionItem::Building(b)),
                Err(ProductionError::WrongTerrain),
                "{name}: {b:?} with no river"
            );
        }
        // The last square: not the city's own.
        let s = *area.last().expect("an area");
        map.plane_mut(s.plane).set_river(s.x, s.y, true);
        w.set_map(map);
        for &b in &asking {
            assert_ne!(
                w.economy().can_build(city, ProductionItem::Building(b)),
                Err(ProductionError::WrongTerrain),
                "{name}: {b:?} by a river"
            );
            checked += 1;
        }
    }
    assert!(checked > 0, "no city with a building left to start");
}
