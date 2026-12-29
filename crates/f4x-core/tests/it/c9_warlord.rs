//! Class 9: Warlord's building rules.

use f4x_core::city::economy::{CityEconomy, Item};
use f4x_core::city::production::{ProductionError, ProductionItem};
use f4x_core::map::{Plane, Position};
use f4x_core::player::offer::{mercenary_chance, Offer};
use f4x_core::player::PlayerId;
use f4x_core::rules::effects::Effect;
use f4x_core::rules::{BuildingId, SpellId, Stat};
use f4x_core::wizard::magic::{base_casting_skill, Retort};
use f4x_core::world::save::Snapshot;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event, World};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::{Ability, BuildingDef, Discount, ModOp, Resource, RoomBonus, UnitGift};
use f4x_def::rules::{Realm, RetortDef, SpellNeed};

use crate::support::mod_worlds;

const SITE_STEP: usize = 7;

fn games() -> Vec<(String, Table, PlayerId, hecs::Entity)> {
    mod_worlds("warlord")
        .into_iter()
        .map(|(name, w)| {
            let p = w.wizards()[0];
            let city = w.economy().cities_of(p)[0].0;
            (name, w, p, city)
        })
        .collect()
}

/// The same games with the option that opens the spells of the retorts.
fn games_with_retort_spells() -> Vec<(String, Table, PlayerId, hecs::Entity)> {
    let mut all = games();
    for (name, w, ..) in &mut all {
        let options = &w.content().settings.score_options;
        let opening = options.iter().find(|o| o.rules.optional_spells);
        let num = opening.unwrap_or_else(|| panic!("{name}: no option")).num;
        w.scenario_change_settings(|s| s.score_options = s.score_options.with(num));
    }
    all
}

fn buildings(w: &World, keep: impl Fn(&BuildingDef) -> bool) -> Vec<BuildingId> {
    let all = w.content().rules.buildings.iter();
    all.filter(|(_, d)| keep(d)).map(|(b, _)| b).collect()
}

fn building(w: &World, alias: &str) -> BuildingId {
    buildings(w, |d| d.id == alias)[0]
}

fn tree(w: &World) -> SpellId {
    let spells = w.content().rules.spells.iter();
    let mut found = spells.filter(|(_, d)| d.id == "tree_of_knowledge");
    found.next().expect("the tree's spell").0
}

#[test]
fn a_gated_building_starts_only_once_the_wizard_keeps_the_building_tree() {
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let race = w.economy().city_race(city).expect("a race");
        let gated = buildings(&w, |d| {
            d.needs_building_tree
                && d.buildable_by(race)
                && d.terrain.is_empty()
                && !d.coastal
                && !d.river
        });
        for &b in &gated {
            for need in w.content().rules.buildings.get(b).requires.clone() {
                w.cheat_add_building(city, need);
            }
            assert_eq!(
                w.economy().can_build(city, ProductionItem::Building(b)),
                Err(ProductionError::TreeClosed),
                "{name}: {b:?}"
            );
        }
        let tree = tree(&w);
        w.scenario_add_global(p, tree);
        for &b in &gated {
            assert_eq!(
                w.economy().can_build(city, ProductionItem::Building(b)),
                Ok(()),
                "{name}: {b:?} with the tree"
            );
            checked += 1;
        }
    }
    assert!(checked > 0, "no race of the games has a gated building");
}

#[test]
fn a_building_costs_less_for_the_race_and_the_retorts_it_names() {
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let race = w.economy().city_race(city).expect("a race");
        let cheap = buildings(&w, |d| !d.discounts.is_empty());
        for b in cheap {
            let def = w.content().rules.buildings.get(b).clone();
            let retorts: Vec<_> = def
                .discounts
                .iter()
                .filter_map(|d| match *d {
                    Discount::Retort(r, _) => Some(r),
                    Discount::Race(..) => None,
                })
                .collect();
            for on in [false, true] {
                for &r in &retorts {
                    w.cheat_set_retort(p, r, on);
                }
                let cut: u32 = def
                    .discounts
                    .iter()
                    .map(|d| match *d {
                        Discount::Race(r, percent) if r == race => percent,
                        Discount::Retort(r, percent) if w.wizard(p).is_some_and(|m| m.has(r)) => {
                            percent
                        }
                        _ => 0,
                    })
                    .sum();
                assert_eq!(
                    w.economy().item_cost(city, ProductionItem::Building(b)),
                    def.cost * (100 - cut) / 100,
                    "{name}: {} with retorts {on}",
                    def.id
                );
                checked += usize::from(cut > 0);
            }
        }
    }
    assert!(checked > 0, "no discount applied");
}

#[test]
fn a_garrison_hall_counts_each_garrison_unit_twice() {
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let at = w.city_position(city).expect("a city");
        let hall = buildings(&w, |d| d.garrison_hall.is_some())[0];
        let unit = w
            .units()
            .units_at(at)
            .first()
            .and_then(|&u| w.units().unit_def(u).map(|d| d.num))
            .expect("a garrison");
        let unit = w.content().rules.units.id_numbered(unit).expect("its row");
        while w.units().units_at(at).len() < w.economy().max_battle_side() {
            w.spawn_unit(p, at, unit);
        }
        let most = w.economy().max_city_size();
        w.cheat_set_citizens(city, most);
        let top = w.content().rules.config.tax_unrest_percent.len() - 1;
        w.apply(Command::SetTaxRate {
            player: p,
            rate: top as u8,
        });
        let per = w.content().rules.config.city.police_per_rebel.max(1);
        let police = w.units().units_at(at).len() as i32;
        let before = w.economy().city_economy(city).expect("an economy").rebels;
        w.cheat_add_building(city, hall);
        let after = w.economy().city_economy(city).expect("an economy").rebels;
        let more = police * 2 / per - police / per;
        assert_eq!(
            after,
            before.saturating_sub(more as u32),
            "{name}: {police} units"
        );
        checked += usize::from(before > 0);
    }
    assert!(checked > 0, "no city had rebels left to calm");
}

#[test]
fn the_towers_add_casting_skill() {
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let wizard = w.wizard(p).expect("a wizard");
        let bonus = wizard.stat(rules, Stat::CastingSkill, 0);
        let points = wizard.skill_points();
        let adds = |b: BuildingId, stat: Stat| -> i32 {
            rules
                .buildings
                .get(b)
                .effects
                .iter()
                .filter_map(|r| match r.effect {
                    Effect::Modify { stat: s, value, .. } if s == stat => Some(value.floor()),
                    _ => None,
                })
                .sum()
        };
        let (monument, amplifier) = (building(&w, "monument"), building(&w, "amplifying_tower"));
        assert_eq!(w.overland_building_skill(p), 0, "{name}");
        w.cheat_add_building(city, monument);
        w.cheat_add_building(city, amplifier);
        let pool = adds(monument, Stat::CombatSkillPool);
        let overland = adds(amplifier, Stat::OverlandSkill);
        assert!(pool > 0 && overland > 0, "the towers give nothing");
        assert_eq!(
            w.combat_casting_skill(p),
            base_casting_skill(points + pool, bonus),
            "{name}"
        );
        assert_eq!(w.overland_building_skill(p), overland, "{name}");
    }
}

fn gain(w: &mut World, city: hecs::Entity, b: BuildingId) -> (CityEconomy, CityEconomy) {
    let before = w.economy().city_economy(city).expect("an economy");
    w.cheat_add_building(city, b);
    let after = w.economy().city_economy(city).expect("an economy");
    w.scenario_set_building(city, b, false);
    (before, after)
}

#[test]
fn a_building_gives_by_what_its_city_has() {
    let (mut checked, mut fed) = (0, 0);
    for (name, mut w, p, city) in games() {
        // The human's city, with nothing given or taken by the level of difficulty.
        w.set_human(Some(p));
        w.scenario_change_settings(|g| g.human = Default::default());
        w.apply_wizard_settings();
        let most = w.economy().max_city_size();
        w.cheat_set_citizens(city, most);
        let hall = building(&w, "builders_hall");
        w.scenario_set_building(city, hall, false);
        let (before, after) = gain(&mut w, city, hall);
        assert!(
            after.production - before.production
                >= HalfInt::from_int(after.workers.div_ceil(2) as i32),
            "{name}: {} workers",
            after.workers
        );
        let baray = building(&w, "baray");
        let (before, after) = gain(&mut w, city, baray);
        assert!(after.gold >= before.gold, "{name}");
        let tree = building(&w, "tree_of_life");
        let (before, after) = gain(&mut w, city, tree);
        assert_eq!(after.max_size, before.max_size, "{name}: food is not room");
        assert!(
            after.food - before.food >= HalfInt::from_raw(before.max_size as i32),
            "{name}: {before:?} {after:?}"
        );
        w.cheat_add_building(city, tree);
        let basis = w.economy().food_basis(city).expect("a basis");
        for farmers in 0..=most {
            let economy = w
                .economy()
                .city_economy_with(city, farmers)
                .expect("an economy");
            assert_eq!(
                w.economy().food_at(&basis, economy.farmers),
                economy.food,
                "{name}: {farmers} farmers"
            );
            fed += 1;
        }
        checked += 1;
    }
    assert!(checked > 0 && fed > 0);
}

#[test]
fn a_unit_with_stealth_shows_only_to_its_owner() {
    let mut checked = 0;
    for (name, mut w, owner, city) in games() {
        let other = PlayerId(owner.0 + 1);
        let at = w.city_position(city).expect("a place");
        let Some(unit) = w.units().units_at(at).into_iter().next() else {
            continue;
        };
        assert!(w.economy().unit_visible_to(unit, other), "{name}");
        let num = w.units().unit_def(unit).expect("a unit").num;
        let mut content = w.content().copy_to_change();
        let mut abilities = content.rules.abilities.defs().iter();
        let stealth = abilities
            .find(|a| a.id == "stealth")
            .expect("the ability")
            .num;
        content
            .rules
            .units
            .by_num_mut(num)
            .expect("the unit")
            .abilities
            .push(Ability::new(stealth));
        content.loaded = None;
        w.set_content(content);
        assert!(!w.economy().unit_visible_to(unit, other), "{name}");
        assert!(w.economy().unit_visible_to(unit, owner), "{name}");
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn a_unit_that_needs_land_or_citizens_waits_for_them() {
    let (mut small, mut landless, mut made) = (0, 0, 0);
    for (name, mut w, _, _) in games() {
        w.add_race_players();
        let content = w.content().clone();
        let rules = &content.rules;
        let (width, height) = w.map().map(|m| (m.width(), m.height())).expect("a map");
        let picky: Vec<_> = rules
            .units
            .iter()
            .filter(|(_, d)| d.min_citizens > 0 || !d.terrain.is_empty() || d.or_river)
            .collect();
        for &(u, def) in &picky {
            let race = def.race.expect("such a unit is one race's");
            let mut sites = (0..height)
                .flat_map(|y| (0..width).map(move |x| (x, y)))
                .flat_map(|(x, y)| Plane::all().map(move |plane| Position { plane, x, y }))
                .filter(|&at| w.can_found_city(at).is_ok())
                .step_by(SITE_STEP)
                .collect::<Vec<_>>()
                .into_iter();
            let (mut had, mut lacked) = (false, false);
            while !(had && lacked) {
                let Some(at) = sites.next() else { break };
                if w.can_found_city(at).is_err() {
                    continue;
                }
                let (world, rng) = w.world_and_rng();
                let city = world.found_neutral_city(at, race, rng);
                for &b in &def.requires {
                    w.cheat_add_building(city, b);
                }
                let can = |w: &World| w.economy().can_build(city, ProductionItem::Unit(u));
                w.cheat_set_citizens(city, def.min_citizens.saturating_sub(1).max(1));
                if def.min_citizens > 1 {
                    assert_eq!(
                        can(&w),
                        Err(ProductionError::TooSmall),
                        "{name}: {}",
                        def.id
                    );
                    small += 1;
                }
                w.cheat_set_citizens(city, def.min_citizens.max(2));
                let suits = (def.or_river && w.economy().city_has_river(city))
                    || (!def.terrain.is_empty()
                        && w.economy().city_has_terrain(city, &def.terrain));
                if suits {
                    assert_ne!(
                        can(&w),
                        Err(ProductionError::WrongTerrain),
                        "{name}: {}",
                        def.id
                    );
                    had = true;
                    made += 1;
                } else {
                    assert_eq!(
                        can(&w),
                        Err(ProductionError::WrongTerrain),
                        "{name}: {}",
                        def.id
                    );
                    lacked = true;
                    landless += 1;
                }
            }
        }
    }
    assert!(
        small > 0 && landless > 0 && made > 0,
        "{small} {landless} {made}"
    );
}

#[test]
fn a_race_with_a_room_bonus_has_that_share_more_room_and_at_least_its_least() {
    let mut checked = 0;
    for (name, mut w, _, city) in games() {
        let Some(race) = w.economy().city_race(city) else {
            continue;
        };
        let Some(num) = w
            .content()
            .rules
            .races
            .iter()
            .find(|(id, _)| *id == race)
            .map(|(_, d)| d.num)
        else {
            continue;
        };
        let size = |w: &World| w.economy().city_economy(city).expect("an economy").max_size;
        let set = |w: &mut World, bonus: Option<RoomBonus>| {
            let mut content = w.content().copy_to_change();
            content
                .rules
                .races
                .by_num_mut(num)
                .expect("the race")
                .room_bonus = bonus;
            content.loaded = None;
            w.set_content(content);
        };
        set(&mut w, None);
        let plain = size(&w);
        set(
            &mut w,
            Some(RoomBonus {
                percent: 50,
                least: 0,
            }),
        );
        let half = size(&w);
        set(
            &mut w,
            Some(RoomBonus {
                percent: 100,
                least: 0,
            }),
        );
        let (more, twice) = (half - plain, size(&w) - plain);
        assert!(more > 0 && twice > more, "{name}: {plain}, {half}, {twice}");
        // Citizens are whole, and a city has a most.
        assert!(
            twice.abs_diff(2 * more) <= 1 || plain + twice == w.economy().max_city_size(),
            "{name}: {more} more, then {twice}"
        );
        set(
            &mut w,
            Some(RoomBonus {
                percent: 0,
                least: 2,
            }),
        );
        assert_eq!(
            size(&w),
            (plain + 2).min(w.economy().max_city_size()),
            "{name}"
        );
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn a_unit_trained_where_a_building_gives_gifts_has_them_for_good() {
    let (mut checked, mut cast, mut shooters, mut granted) = (0, 0, 0, 0);
    let (mut picked, mut shared) = (0, 0);
    for (name, mut w, _, _) in games() {
        w.add_race_players();
        let content = w.content().clone();
        let rules = &content.rules;
        let (width, height) = w.map().map(|m| (m.width(), m.height())).expect("a map");
        let sites: Vec<Position> = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| Plane::all().map(move |plane| Position { plane, x, y }))
            .filter(|&at| w.can_found_city(at).is_ok())
            .step_by(SITE_STEP)
            .collect();
        let mut sites = sites.into_iter();
        for (race, _) in rules.races.iter() {
            let Some(at) = sites.next() else { break };
            let (world, rng) = w.world_and_rng();
            let city = world.found_neutral_city(at, race, rng);
            for (b, def) in rules
                .buildings
                .iter()
                .filter(|(_, d)| !d.trained.is_empty())
            {
                w.cheat_add_building(city, b);
                for (u, unit_def) in rules.units.iter().filter(|(_, d)| d.race == Some(race)) {
                    for &needed in &unit_def.requires {
                        w.cheat_add_building(city, needed);
                    }
                    w.cheat_set_citizens(city, unit_def.min_citizens.max(3));
                    let item = ProductionItem::Unit(u);
                    if w.economy().can_build(city, item).is_err() {
                        continue;
                    }
                    w.apply(Command::SetBuildQueue {
                        city,
                        items: vec![item],
                    });
                    let before = w.units().units_at(at);
                    let cost = w.economy().item_cost(city, item);
                    w.apply_production(city, HalfInt::from_int(cost as i32 + 5))
                        .expect("finished");
                    let made = w
                        .units()
                        .units_at(at)
                        .into_iter()
                        .find(|e| !before.contains(e))
                        .expect("a new unit");
                    let own = |s: Stat| unit_def.stats.get(&s).map_or(0, |v| v.floor());
                    for gift in &def.trained {
                        // A gift for some units only, or for all but some, is that gift for them.
                        let id = f4x_def::rules::Id::new(unit_def.num);
                        let gift = match gift {
                            UnitGift::Only { units, gift } if units.contains(&id) => {
                                picked += 1;
                                gift.as_ref()
                            }
                            UnitGift::Except { units, gift } if !units.contains(&id) => {
                                gift.as_ref()
                            }
                            other => other,
                        };
                        match *gift {
                            UnitGift::Grant(a) => {
                                let a = Ability::new(a.num());
                                assert!(
                                    w.units().unit_abilities(made).contains(&a),
                                    "{name}: {}",
                                    unit_def.id
                                );
                                granted += 1;
                            }
                            UnitGift::Modify {
                                stat,
                                op: ModOp::Add,
                                value,
                                needs,
                            } => {
                                let wanted = if needs.is_some_and(|n| own(n) <= 0) {
                                    own(stat)
                                } else {
                                    own(stat) + value.floor()
                                };
                                assert!(
                                    w.units().unit_stat(made, stat) >= wanted,
                                    "{name}: {} {stat:?} {wanted}",
                                    unit_def.id
                                );
                                shooters += usize::from(needs.is_some());
                            }
                            UnitGift::Share {
                                stat,
                                percent,
                                least,
                            } => {
                                let more =
                                    (own(stat) * percent / 100).max(least.unwrap_or(i32::MIN));
                                assert_eq!(
                                    w.units().unit_stat(made, stat),
                                    own(stat) + more,
                                    "{name}: {} {stat:?}",
                                    unit_def.id
                                );
                                shared += 1;
                            }
                            UnitGift::Modify {
                                stat: Stat::Charges,
                                op: ModOp::Percent,
                                value,
                                ..
                            } => {
                                if let Some(own_cast) = unit_def.cast {
                                    let got = w.units().unit_cast(made).expect("a cast");
                                    assert_eq!(got.spell, own_cast.spell, "{name}");
                                    let more = own_cast.charges * value.floor() as u32 / 100;
                                    assert_eq!(
                                        got.charges,
                                        own_cast.charges + more,
                                        "{name}: {}",
                                        unit_def.id
                                    );
                                    cast += 1;
                                }
                            }
                            _ => {}
                        }
                    }
                }
                checked += 1;
            }
        }
    }
    assert!(
        checked > 0 && cast > 0 && shooters > 0 && granted > 0 && picked > 0 && shared > 0,
        "{checked} {cast} {shooters} {granted} {picked} {shared}"
    );
}

#[test]
fn a_spell_that_gives_by_the_ores_gives_the_units_trained_under_it_what_the_veins_make() {
    let (mut with_ore, mut without) = (0, 0);
    for (name, mut w, wizard, _) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let gifts: Vec<_> = rules
            .spells
            .iter()
            .flat_map(|(s, d)| {
                d.trained.iter().filter_map(move |g| match g {
                    UnitGift::ByOre {
                        stat, per, divide, ..
                    } => Some((s, *stat, per.clone(), *divide)),
                    _ => None,
                })
            })
            .collect();
        let (width, height) = w.map().map(|m| (m.width(), m.height())).expect("a map");
        let sites: Vec<Position> = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| Plane::all().map(move |plane| Position { plane, x, y }))
            .filter(|&at| w.can_found_city(at).is_ok())
            .step_by(SITE_STEP)
            .collect();
        let race = rules.races.iter().next().expect("a race").0;
        for (spell, stat) in gifts.iter().map(|g| (g.0, g.1)) {
            let same = || gifts.iter().filter(|g| g.0 == spell && g.1 == stat);
            for &at in &sites {
                if w.can_found_city(at).is_err() {
                    continue;
                }
                let city = w.scenario_found_city(wizard, at, "Test", Some(race), 3);
                let veins: i32 = {
                    let map = w.map().expect("a map");
                    let area = w.economy().city_area(at);
                    same()
                        .map(|(_, _, per, divide)| {
                            (area.iter())
                                .filter_map(|(p, shared)| {
                                    let m = map.plane(p.plane).mineral(p.x as i32, p.y as i32)?;
                                    Some((m, if *shared { 1 } else { 2 }))
                                })
                                .map(|(m, halves)| {
                                    per.iter()
                                        .filter(|(f, _)| *f == m)
                                        .map(|(_, n)| n * halves)
                                        .sum::<i32>()
                                })
                                .sum::<i32>()
                                / divide
                        })
                        .sum()
                };
                w.scenario_add_global(wizard, spell);
                let free = rules.units.iter().map(|(u, _)| u).find(|&u| {
                    let d = rules.units.get(u);
                    d.race == Some(race)
                        && d.requires.is_empty()
                        && !w.economy().costs_a_citizen(u)
                        && w.economy().can_build(city, ProductionItem::Unit(u)).is_ok()
                });
                let Some(u) = free else { continue };
                w.apply(Command::SetBuildQueue {
                    city,
                    items: vec![ProductionItem::Unit(u)],
                });
                let before = w.units().units_at(at);
                let cost = w.economy().item_cost(city, ProductionItem::Unit(u));
                w.apply_production(city, HalfInt::from_int(cost as i32 + 5))
                    .expect("finished");
                let made = w
                    .units()
                    .units_at(at)
                    .into_iter()
                    .find(|e| !before.contains(e))
                    .expect("a new unit");
                let own = rules.units.get(u).stats.get(&stat).map_or(0, |v| v.floor());
                assert_eq!(
                    w.units().unit_stat(made, stat),
                    own + veins,
                    "{name}: {at:?}"
                );
                if veins > 0 {
                    with_ore += 1;
                } else {
                    without += 1;
                }
                if with_ore > 0 && without > 0 {
                    break;
                }
            }
        }
    }
    assert!(with_ore > 0 && without > 0, "{with_ore} {without}");
}

#[test]
fn a_spell_that_adds_charges_gives_a_unit_that_casts_a_spell_of_its_own_more() {
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let at = w.city_position(city).expect("a position");
        let adding: Vec<_> = rules
            .spells
            .iter()
            .filter(|(_, d)| d.target == f4x_def::rules::SpellTarget::OwnUnit)
            .flat_map(|(s, d)| {
                d.effects.iter().filter_map(move |e| match e.effect {
                    Effect::Modify {
                        stat: Stat::Charges,
                        op: ModOp::Add,
                        value,
                        ..
                    } => Some((s, value.floor())),
                    _ => None,
                })
            })
            .collect();
        for (spell, more) in adding {
            for (u, def) in rules.units.iter().filter(|(_, d)| d.cast.is_some()) {
                let unit = w.spawn_unit(p, at, u);
                let own = def.cast.expect("a cast").charges as i32;
                w.scenario_enchant_unit(unit, spell, p);
                assert_eq!(
                    w.units().unit_cast(unit).map(|c| c.charges as i32),
                    Some(own + more),
                    "{name}: {}",
                    def.id
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 0);
}

fn expected_unit_percent(
    w: &World,
    p: PlayerId,
    city: hecs::Entity,
    unit: &f4x_def::rules::UnitDef,
) -> i32 {
    use f4x_def::rules::UnitCut;
    let config = &w.content().rules.config.city;
    let race = w.economy().city_race(city);
    let mut cut = w.economy().city_economy(city).expect("an economy").unit_cut;
    for c in &unit.cuts {
        cut += match *c {
            UnitCut::Race(r, percent) if race == Some(r) => percent,
            UnitCut::Building(b, percent) if w.economy().city_has_building(city, b) => percent,
            _ => 0,
        };
    }
    if unit.is_settler() {
        cut -= config.settler_cut_per_city_percent * w.economy().cities_of(p).len() as i32;
    }
    let ai = if w.human() == Some(p) {
        0
    } else {
        i32::from(w.settings().ai.unit_cost_cut_percent)
    };
    cut += ai;
    let floor = if ai > 0 {
        config.unit_cost_floor_ai_percent
    } else {
        config.unit_cost_floor_percent
    };
    let mut percent = (100 - cut).max(floor);
    let ores = |row: &f4x_def::rules::OreLeft| {
        row.ores
            .iter()
            .all(|&f| w.economy().city_ore_veins(city, f) > 0)
    };
    if let Some(row) = unit.ore_left.iter().find(|r| ores(r)) {
        percent = percent * row.percent / 100;
    }
    percent.max(config.unit_cost_least_percent)
}

#[test]
fn a_unit_costs_what_the_cuts_of_its_city_and_its_own_make_it() {
    let mut compared = 0;
    for (name, mut w, p, city) in games() {
        let units: Vec<_> = w
            .content()
            .rules
            .units
            .iter()
            .map(|(_, d)| d.clone())
            .collect();
        let buildings: Vec<BuildingId> = units
            .iter()
            .flat_map(|u| u.cuts.iter())
            .filter_map(|c| match *c {
                f4x_def::rules::UnitCut::Building(b, _) => Some(b),
                f4x_def::rules::UnitCut::Race(..) => None,
            })
            .collect();
        for built in [false, true] {
            for &b in &buildings {
                w.scenario_set_building(city, b, built);
            }
            for u in &units {
                let id = f4x_def::rules::Id::new(u.num);
                let got = w.economy().item_cost(city, ProductionItem::Unit(id));
                let percent = expected_unit_percent(&w, p, city, u);
                assert_eq!(
                    got,
                    u.cost * percent as u32 / 100,
                    "{name}: {} (buildings {built})",
                    u.id
                );
                compared += usize::from(!u.cuts.is_empty() || !u.ore_left.is_empty());
            }
        }
    }
    assert!(compared > 0, "no unit has a cut");
}

#[test]
fn a_cut_that_is_positive_makes_a_unit_cheaper_and_a_negative_one_dearer() {
    let mut checked = 0;
    for (name, mut w, _, city) in games() {
        let units: Vec<_> = w
            .content()
            .rules
            .units
            .iter()
            .map(|(_, d)| d.clone())
            .collect();
        for u in &units {
            for c in &u.cuts {
                let f4x_def::rules::UnitCut::Building(b, percent) = *c else {
                    continue;
                };
                w.scenario_set_building(city, b, false);
                let without = w.economy().unit_cost_percent(city, u);
                w.scenario_set_building(city, b, true);
                let with = w.economy().unit_cost_percent(city, u);
                w.scenario_set_building(city, b, false);
                assert!(
                    (percent > 0 && with <= without) || (percent < 0 && with >= without),
                    "{name}: {} with building {}: {without} then {with}",
                    u.id,
                    b.num()
                );
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "no unit has a cut for a building");
}

#[test]
fn a_building_that_cuts_the_cost_of_units_changes_the_cut_of_its_city() {
    let mut checked = 0;
    for (name, mut w, _, city) in games() {
        let cutting: Vec<BuildingId> = buildings(&w, |d| {
            d.effects.iter().any(|e| {
                matches!(
                    e.effect,
                    Effect::Modify {
                        stat: Stat::UnitCostPercent,
                        ..
                    }
                )
            })
        });
        for b in cutting {
            w.scenario_set_building(city, b, false);
            let before = w.economy().city_economy(city).expect("an economy").unit_cut;
            w.scenario_set_building(city, b, true);
            let after = w.economy().city_economy(city).expect("an economy").unit_cut;
            w.scenario_set_building(city, b, false);
            assert_ne!(after, before, "{name}: building {} cuts nothing", b.num());
            checked += 1;
        }
    }
    assert!(checked > 0, "no building cuts the cost of units");
}

#[test]
fn a_race_that_avoids_taxes_pays_them_in_full_only_for_a_wizard_of_its_own_race() {
    let (mut strict, mut tried) = (0, 0);
    for (name, mut w, wizard, _) in games() {
        let races: Vec<_> = w
            .content()
            .rules
            .races
            .iter()
            .filter(|(_, r)| r.tax_cut_percent > 0)
            .map(|(id, _)| id)
            .collect();
        let other = w
            .content()
            .rules
            .races
            .iter()
            .map(|(id, _)| id)
            .find(|id| !races.contains(id));
        let (width, height) = w.map().map(|m| (m.width(), m.height())).expect("a map");
        for race in races {
            let site = (0..height)
                .flat_map(|y| (0..width).map(move |x| (x, y)))
                .flat_map(|(x, y)| Plane::all().map(move |plane| Position { plane, x, y }))
                .find(|&at| w.can_found_city(at).is_ok())
                .expect("a site");
            let city = w.scenario_found_city(wizard, site, "Test", Some(race), 6);
            w.scenario_set_capital_race(wizard, Some(race));
            let home = w.economy().city_economy(city).expect("an economy").gold;
            w.scenario_set_capital_race(wizard, other);
            let away = w.economy().city_economy(city).expect("an economy").gold;
            assert!(
                away <= home,
                "{name}: race {}: {away:?} at {home:?}",
                race.num()
            );
            strict += usize::from(away < home);
            tried += 1;
        }
    }
    assert!(tried > 0, "no race avoids taxes");
    assert!(strict > 0, "the cut took nothing off");
}

#[test]
fn the_player_of_a_race_that_avoids_taxes_pays_them_in_full_and_a_foreign_wizard_does_not() {
    use f4x_core::city::economy::{Item, Resource};
    let (mut tried, mut cut) = (0, 0);
    for (name, mut w, wizard, _) in games() {
        let races: Vec<_> = w
            .content()
            .rules
            .races
            .iter()
            .filter(|(_, r)| r.tax_cut_percent > 0)
            .map(|(id, _)| id)
            .collect();
        let site = |w: &World| {
            let (width, height) = w.map().map(|m| (m.width(), m.height())).expect("a map");
            (0..height)
                .flat_map(|y| (0..width).map(move |x| (x, y)))
                .flat_map(|(x, y)| Plane::all().map(move |plane| Position { plane, x, y }))
                .find(|&at| w.can_found_city(at).is_ok())
                .expect("a site")
        };
        let taxes_line = |w: &World, city| {
            w.economy()
                .city_breakdown(city, Resource::Gold)
                .expect("a breakdown")
                .lines
                .iter()
                .filter(|l| l.item == Item::Dwarves)
                .map(|l| l.amount)
                .sum::<HalfInt>()
        };
        for race in races {
            let own = f4x_core::player::race_player::race_player_id(race);
            let at = site(&w);
            let theirs = w.scenario_found_city(own, at, "Test", Some(race), 6);
            assert!(
                taxes_line(&w, theirs) >= HalfInt::ZERO,
                "{name}: race player"
            );
            let at = site(&w);
            let foreign = w.scenario_found_city(wizard, at, "Test", Some(race), 6);
            w.scenario_set_capital_race(wizard, None);
            cut += usize::from(taxes_line(&w, foreign) < HalfInt::ZERO);
            tried += 1;
        }
    }
    assert!(tried > 0, "no race avoids taxes");
    assert!(cut > 0, "a foreign wizard's city lost no taxes");
}

#[test]
fn a_new_game_has_a_neutral_player_for_each_race_that_is_on_and_for_no_other() {
    use f4x_core::player::PlayerId;
    for mod_name in ["caster_of_magic", "warlord"] {
        for (name, w) in mod_worlds(mod_name) {
            let on: Vec<_> = w.content().rules.races.iter().map(|(id, _)| id).collect();
            let mut have: Vec<_> = (0..=u8::MAX)
                .filter_map(|n| w.race_of_player(PlayerId(n)))
                .collect();
            have.sort_by_key(|r| r.num());
            assert_eq!(have, on, "{name}");
        }
    }
}

#[test]
fn a_generic_unit_has_the_changes_of_the_race_of_the_city_that_builds_it() {
    let (mut units, mut gifts_seen) = (0, 0);
    for (name, mut w, wizard, home) in games() {
        w.add_race_players();
        let content = w.content().clone();
        let rules = &content.rules;
        let (width, height) = w.map().map(|m| (m.width(), m.height())).expect("a map");
        let mut sites = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| Plane::all().map(move |plane| Position { plane, x, y }))
            .filter(|&at| w.can_found_city(at).is_ok())
            .step_by(SITE_STEP)
            .collect::<Vec<_>>()
            .into_iter();
        let mut trained = Vec::new();
        let (foe_at, foe_kind) = (w.city_position(home).expect("a place"), {
            let mut kinds = rules.units.iter();
            let found = kinds.find(|(_, d)| d.kind.is_normal() && d.is_fighter());
            found.expect("a fighter").0
        });
        let foe = make_unit(&mut w, wizard, foe_at, foe_kind);
        for (race, race_def) in rules.races.iter() {
            if race_def.generic_gifts.is_empty() {
                continue;
            }
            let Some(at) = sites.next() else { break };
            let (world, rng) = w.world_and_rng();
            let city = world.found_neutral_city(at, race, rng);
            w.cheat_set_citizens(city, 3);
            // Only what the race gives: a neutral city has buildings by its size, and some train units.
            for b in buildings(&w, |_| true) {
                w.scenario_set_building(city, b, false);
            }
            // A city that starves trains weak units.
            let fed = w.economy().city_economy(city).expect("an economy");
            if fed.food < HalfInt::from_int(2 * fed.figures as i32) {
                w.cheat_set_citizens(city, 1);
            }
            for (u, def) in rules.units.iter().filter(|(_, d)| d.race.is_none()) {
                let item = ProductionItem::Unit(u);
                if !def.is_fighter() || def.is_settler() {
                    continue;
                }
                for &needed in &def.requires {
                    w.cheat_add_building(city, needed);
                }
                if w.economy().can_build(city, item).is_err() {
                    continue;
                }
                w.apply(Command::SetBuildQueue {
                    city,
                    items: vec![item],
                });
                let before = w.units().units_at(at);
                let cost = w.economy().item_cost(city, item);
                w.apply_production(city, HalfInt::from_int(cost as i32 + 5))
                    .expect("finished");
                let made = w
                    .units()
                    .units_at(at)
                    .into_iter()
                    .find(|e| !before.contains(e))
                    .expect("a new unit");
                units += 1;
                if rules.config.city.generic_units_take_race {
                    let of = w.units().unit_race(made);
                    assert_eq!(of, Some(race), "{name} {} {}", race_def.id, def.id);
                    let facts = w.battle_facts(&[made], &[foe]).expect("facts");
                    let fights =
                        facts.attackers.units[0].build(f4x_battle::Side::Attacker, &content);
                    assert_eq!(
                        fights.race(),
                        Some(race),
                        "{name} {} {}",
                        race_def.id,
                        def.id
                    );
                    trained.push((w.units().serial_of(made), race));
                }
                let meant: Vec<_> = race_def
                    .generic_gifts
                    .iter()
                    .filter(|g| {
                        let id = f4x_def::rules::Id::new(def.num);
                        (g.only.is_empty() || g.only.contains(&id))
                            && !g.except.contains(&id)
                            && (g.kinds.is_empty() || g.kinds.contains(&def.kind))
                            && g.needs.is_none_or(|n| def.stat(n) > 0.0)
                    })
                    .map(|g| &g.gift)
                    .collect();
                gifts_seen += meant.len();
                let abilities = w.units().unit_abilities(made);
                for g in &meant {
                    match g {
                        UnitGift::Grant(a) => assert!(
                            abilities.contains(&Ability::new(a.num())),
                            "{name} {} {}",
                            race_def.id,
                            def.id
                        ),
                        UnitGift::Revoke(a) => assert!(
                            !abilities.contains(&Ability::new(a.num())),
                            "{name} {} {}",
                            race_def.id,
                            def.id
                        ),
                        UnitGift::Cast { spell, charges } => {
                            let cast = w.units().unit_cast(made).expect("it casts");
                            assert_eq!(cast.spell.num(), spell.num());
                            assert_eq!(cast.charges as i32, *charges, "{name} {}", def.id);
                        }
                        _ => {}
                    }
                }
                for stat in [
                    Stat::Melee,
                    Stat::Ranged,
                    Stat::Ammo,
                    Stat::Defense,
                    Stat::Resistance,
                    Stat::MaxHp,
                    Stat::Figures,
                    Stat::ToHit,
                    Stat::ToBlock,
                ] {
                    let own = def.stats.get(&stat).map_or(0, |v| v.floor());
                    let changes: Vec<(ModOp, i32)> = meant
                        .iter()
                        .filter_map(|g| match g {
                            UnitGift::Modify {
                                stat: s, op, value, ..
                            } if *s == stat => Some((*op, value.floor())),
                            UnitGift::Share {
                                stat: s,
                                percent,
                                least,
                            } if *s == stat => Some((
                                ModOp::Add,
                                (own * percent / 100).max(least.unwrap_or(i32::MIN)),
                            )),
                            UnitGift::Cast { charges, .. } if stat == Stat::Charges => {
                                Some((ModOp::Add, *charges))
                            }
                            _ => None,
                        })
                        .collect();
                    let now = w.units().unit_stat(made, stat);
                    let at = format!("{name} {} {} {stat:?}", race_def.id, def.id);
                    if let Some(&(_, set)) = changes.iter().rev().find(|&&(op, _)| op == ModOp::Set)
                    {
                        assert_eq!(now, set, "{at}");
                    } else if changes.iter().all(|&(op, _)| op == ModOp::Add) {
                        let sum: i32 = changes.iter().map(|&(_, v)| v).sum();
                        let least = stat.floor().unwrap_or(i32::MIN);
                        assert_eq!(now, (own + sum).max(least), "{at}");
                    } else if own > 0 {
                        let net: i32 = changes.iter().map(|&(_, v)| v.signum()).sum();
                        assert_eq!(now.cmp(&own), net.cmp(&0), "{at}");
                    }
                }
            }
        }
        assert!(!trained.is_empty(), "{name}: no unit took a race");
        let saved = w.snapshot().to_text().expect("it saves");
        let back = Snapshot::from_text(&saved)
            .and_then(|s| s.restore(w.content().clone()))
            .expect("the save loads");
        for (serial, race) in trained {
            let unit = back.units().entity_of_serial(serial).expect("the unit");
            assert_eq!(back.units().unit_race(unit), Some(race), "{name}");
        }
    }
    assert!(units > 0 && gifts_seen > 0, "{units} {gifts_seen}");
}

#[test]
fn a_unit_starts_at_the_level_its_city_trains_it_to() {
    use f4x_def::rules::effects::Effect;
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let race = w.economy().city_race(city).expect("a race");
        let unit = rules
            .units
            .iter()
            .find(|(u, d)| {
                d.race.is_some()
                    && d.level_path.is_some()
                    && !d.is_settler()
                    && w.economy()
                        .can_build(city, ProductionItem::Unit(*u))
                        .is_ok()
            })
            .map(|(u, _)| u)
            .expect("a unit with a level path");
        let mut trains: Vec<(BuildingId, u32)> = rules
            .buildings
            .iter()
            .filter(|(_, d)| d.buildable_by(race))
            .filter_map(|(b, d)| {
                d.effects.iter().find_map(|r| match r.effect {
                    Effect::Modify {
                        stat: Stat::StartingXp,
                        value,
                        ..
                    } => Some((b, value.floor() as u32)),
                    _ => None,
                })
            })
            .collect();
        trains.sort_by_key(|&(_, xp)| xp);
        assert!(!trains.is_empty(), "{name}");
        let mut level = 0;
        for (b, xp) in trains {
            for need in rules.buildings.get(b).requires.clone() {
                w.cheat_add_building(city, need);
            }
            w.cheat_add_building(city, b);
            assert_eq!(w.economy().city_starting_xp(city), xp, "{name} {b:?}");
            let item = ProductionItem::Unit(unit);
            w.apply(Command::SetBuildQueue {
                city,
                items: vec![item],
            });
            let at = w.city_position(city).expect("a position");
            let before = w.units().units_at(at);
            let cost = w.economy().item_cost(city, item);
            w.apply_production(city, HalfInt::from_int(cost as i32 + 5))
                .expect("finished");
            let made = w
                .units()
                .units_at(at)
                .into_iter()
                .find(|e| !before.contains(e))
                .expect("a new unit");
            assert_eq!(w.units().unit_experience(made), xp, "{name} {b:?}");
            let now = w.units().unit_xp_level(made);
            assert!(now > level, "{name} {b:?}: level {now} after {level}");
            level = now;
            checked += 1;
        }
        let _ = p;
    }
    assert!(checked > 0);
}

#[test]
fn a_battle_at_a_city_starts_from_the_buildings_that_defend_it() {
    let (mut seen, mut walls) = (0, 0);
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let at = w.city_position(city).expect("a position");
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let kind = rules
            .units
            .iter()
            .find(|(_, d)| d.is_fighter() && !d.is_settler() && d.race.is_some())
            .map(|(u, _)| u)
            .expect("a unit");
        let beside = (-1i32..=1)
            .flat_map(|dy| (-1i32..=1).map(move |dx| (dx, dy)))
            .filter(|&d| d != (0, 0))
            .map(|(dx, dy)| Position {
                x: (at.x as i32 + dx) as _,
                y: (at.y as i32 + dy) as _,
                ..at
            })
            .find(|&to| {
                w.units().units_at(to).is_empty()
                    && w.economy().city_at(to).is_none()
                    && w.apply(Command::CreateUnit {
                        owner: other,
                        pos: to,
                        unit: kind,
                    })
                    .iter()
                    .all(|e| !matches!(e, f4x_core::world::Event::Rejected(_)))
            })
            .expect("a free square");
        let attacker = w.units().units_at(beside)[0];
        let defender = w.units().units_at(at)[0];
        for (b, def) in rules.buildings.iter() {
            let spells: Vec<_> = def
                .siege_spells
                .iter()
                .copied()
                .filter(|&s| {
                    rules.spells.try_get(s).is_some_and(|d| {
                        d.hook_args(f4x_def::rules::hook_name::BATTLEFIELD)
                            .is_some()
                    })
                })
                .collect();
            let makes_wall = def.siege_spells.iter().any(|&s| {
                rules
                    .spells
                    .try_get(s)
                    .is_some_and(|d| d.hook_args(f4x_def::rules::hook_name::WALL).is_some())
            });
            if spells.is_empty()
                && def.cover.is_empty()
                && def.ground.is_empty()
                && def.siege_curses.is_none()
                && def.defenders_cast.is_none()
                && !makes_wall
            {
                continue;
            }
            for need in def.requires.clone() {
                w.cheat_add_building(city, need);
            }
            w.cheat_add_building(city, b);
            let facts = w.battle_facts(&[attacker], &[defender]).expect("facts");
            let city_facts = facts.ground.city.expect("a city");
            if def.defenders_cast.is_some() {
                assert_eq!(city_facts.defenders_cast, def.defenders_cast, "{name}");
            }
            if let Some(curses) = &def.siege_curses {
                assert!(city_facts.curses.contains(curses), "{name} {}", def.id);
            }
            for s in &spells {
                assert!(
                    city_facts.siege_fields.iter().any(|f| f.num() == s.num()),
                    "{name} {}",
                    def.id
                );
            }
            for c in &def.cover {
                assert!(city_facts.cover.contains(c), "{name} {}", def.id);
            }
            for g in &def.ground {
                assert!(city_facts.ground.contains(g), "{name} {}", def.id);
            }
            if makes_wall {
                assert!(city_facts.wall_of_fire, "{name} {}", def.id);
                walls += 1;
            }
            seen += 1;
        }
    }
    assert!(seen > 0 && walls > 0);
}

fn retort_set(
    w: &World,
    ids: &[&str],
) -> std::collections::BTreeSet<f4x_core::wizard::magic::Retort> {
    let all = w.content().rules.retorts.iter();
    all.filter(|(_, d)| ids.contains(&d.id.as_str()))
        .map(|(r, _)| r)
        .collect()
}

#[test]
fn a_retort_cuts_the_cost_of_a_spell_by_where_it_is_cast() {
    use f4x_core::wizard::retort::cost_cuts;
    for (name, w, _, _) in games() {
        let rules = &w.content().rules;
        let cut = |set: &_, spell: &f4x_def::rules::SpellDef, battle| -> i32 {
            cost_cuts(rules, set, &Default::default(), spell, battle)
                .iter()
                .sum()
        };
        let channeler = retort_set(&w, &["channeler"]);
        assert_eq!(channeler.len(), 1, "{name}");
        let mut in_battle = 0;
        for (_, def) in rules.spells.iter() {
            assert_eq!(cut(&channeler, def, false), 0, "{name}: {}", def.id);
            in_battle += cut(&channeler, def, true);
        }
        assert!(in_battle > 0, "{name}: the Channeler's combat cut");
        let runemaster = retort_set(&w, &["runemaster"]);
        let (mut arcane_map, mut arcane_battle, mut other_map, mut other_battle) = (0, 0, 0, 0);
        for (_, def) in rules.spells.iter() {
            let (map, battle) = (cut(&runemaster, def, false), cut(&runemaster, def, true));
            if def.realm == f4x_def::rules::Realm::Arcane {
                arcane_map = arcane_map.max(map);
                arcane_battle = arcane_battle.max(battle);
            } else {
                other_map = other_map.max(map);
                other_battle = other_battle.max(battle);
            }
        }
        assert!(arcane_battle > 0 && arcane_map > arcane_battle, "{name}");
        assert!(other_map > 0 && other_battle == 0, "{name}");
    }
}

#[test]
fn a_retort_that_calms_every_city_takes_that_much_unrest_off_each() {
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let calming: Vec<_> = rules
            .retorts
            .iter()
            .filter(|(_, d)| {
                d.effects.iter().any(|r| {
                    matches!(
                        r.effect,
                        Effect::Modify {
                            stat: Stat::CityUnrest,
                            ..
                        }
                    )
                })
            })
            .map(|(r, _)| r)
            .collect();
        assert!(!calming.is_empty(), "{name}: no retort calms the cities");
        for retort in calming {
            let unrest = |w: &Table| {
                f4x_def::rules::stats::compute(
                    Stat::CityUnrest,
                    0,
                    &w.economy().city_modifiers(city),
                )
            };
            w.cheat_set_retort(p, retort, false);
            let without = unrest(&w);
            w.cheat_set_retort(p, retort, true);
            let with = unrest(&w);
            assert!(with < without, "{name}: {}", rules.retorts.get(retort).id);
            w.cheat_set_retort(p, retort, false);
        }
    }
}

#[test]
fn a_unit_the_wizard_trains_has_what_the_wizards_retorts_give_it() {
    let mut tested = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let at = w.city_position(city).expect("a city on the map");
        w.cheat_set_citizens(city, 3);
        for (retort, row) in rules.retorts.iter().filter(|(_, d)| !d.trained.is_empty()) {
            for (u, def) in rules.units.iter().filter(|(_, d)| d.is_fighter()) {
                let item = ProductionItem::Unit(u);
                let id = f4x_def::rules::Id::new(def.num);
                let meant: Vec<_> = row
                    .trained
                    .iter()
                    .filter(|g| {
                        (g.only.is_empty() || g.only.contains(&id))
                            && !g.except.contains(&id)
                            && (g.kinds.is_empty() || g.kinds.contains(&def.kind))
                            && g.needs.is_none_or(|n| def.stat(n) > 0.0)
                            && g.with
                                .is_none_or(|a| def.abilities.contains(&Ability::new(a.num())))
                    })
                    .map(|g| &g.gift)
                    .collect();
                if meant.is_empty() || def.is_settler() {
                    continue;
                }
                for &needed in &def.requires {
                    w.cheat_add_building(city, needed);
                }
                if w.economy().can_build(city, item).is_err() {
                    continue;
                }
                let mut made = Vec::new();
                for has in [false, true] {
                    w.cheat_set_retort(p, retort, has);
                    w.apply(Command::SetBuildQueue {
                        city,
                        items: vec![item],
                    });
                    let before = w.units().units_at(at);
                    let cost = w.economy().item_cost(city, item);
                    w.apply_production(city, HalfInt::from_int(cost as i32 + 5))
                        .expect("finished");
                    made.push(
                        w.units()
                            .units_at(at)
                            .into_iter()
                            .find(|e| !before.contains(e))
                            .expect("a new unit"),
                    );
                }
                w.cheat_set_retort(p, retort, false);
                tested += 1;
                let (plain, trained) = (made[0], made[1]);
                for g in meant {
                    match g {
                        UnitGift::Grant(a) => {
                            let ability = Ability::new(a.num());
                            assert!(
                                w.units().unit_abilities(trained).contains(&ability),
                                "{name} {}",
                                def.id
                            );
                        }
                        UnitGift::Modify {
                            stat,
                            op: ModOp::Add,
                            value,
                            ..
                        } => assert_eq!(
                            w.units().unit_stat(trained, *stat),
                            w.units().unit_stat(plain, *stat) + value.floor(),
                            "{name} {} {stat:?}",
                            def.id
                        ),
                        _ => {}
                    }
                }
            }
        }
    }
    assert!(tested > 0, "no unit has a gift of a retort");
}

#[test]
fn a_spell_of_a_retort_is_researched_by_the_wizards_with_that_retort_and_by_no_one_else() {
    use f4x_core::rules::BOOK_REALMS;
    use f4x_core::wizard::WizardBuild;
    let mut seen = 0;
    for (name, mut w, p, _) in games_with_retort_spells() {
        let rules_content = w.shared_content();
        let content = w.content().clone();
        let rules = &content.rules;
        for (spell, def) in rules.spells.iter().filter(|(_, d)| !d.retorts.is_empty()) {
            for (retort, row) in rules.retorts.iter() {
                let books = rules.config.wizard.creation_picks - row.cost;
                let build = WizardBuild {
                    books: [
                        (BOOK_REALMS[0], books.div_ceil(2)),
                        (BOOK_REALMS[1], books / 2),
                    ]
                    .into_iter()
                    .collect(),
                    retorts: [retort].into_iter().collect(),
                    ..WizardBuild::default()
                };
                if w.check_wizard_build(&build).is_err() {
                    continue;
                }
                w.create_wizard(p, &build).expect("a wizard");
                // What must be known first is given; the retort alone is under test.
                for need in &def.needs {
                    if let f4x_core::rules::SpellNeed::Known(other) = need {
                        w.scenario_learn(p, *other);
                    }
                }
                if let Some(mut wizard) = w.wizard_mut(p) {
                    wizard.open_with_books(&rules_content);
                }
                let wizard = w.wizard(p).expect("a wizard");
                let may = wizard.researchable().contains(&spell) || wizard.known().contains(&spell);
                assert_eq!(
                    may,
                    def.retorts.contains(&retort)
                        && !def.by_pact
                        && (!def.primary_only
                            || Some(def.realm)
                                == f4x_def::rules::primary_realm(|r| u32::from(
                                    build.books.get(&r).copied().unwrap_or(0)
                                ))),
                    "{name}: {} {}",
                    def.id,
                    row.id
                );
                seen += usize::from(may);
            }
        }
    }
    assert!(seen > 0, "no wizard may research a spell of its retort");
}

fn site_apart(w: &World, fortress: Position, dx: u32, dy: u32) -> Option<Position> {
    let map = w.map()?;
    let at = Position {
        plane: fortress.plane,
        x: (fortress.x + dx) % map.width(),
        y: fortress.y + dy,
    };
    (at.y < map.height() && w.can_found_city(at).is_ok()).then_some(at)
}

#[test]
fn a_city_far_from_the_fortress_loses_a_share_of_what_it_makes_up_to_the_cap() {
    let mut tried = 0;
    for (name, mut w, p, fortress_city) in games() {
        let rule = w
            .content()
            .rules
            .config
            .city
            .distance_penalty
            .expect("a penalty by distance");
        let fortress = w.city_position(fortress_city).expect("a place");
        assert_eq!(w.economy().remote_penalty(fortress_city), 0, "{name}");
        let (width, height) = w.map().map(|m| (m.width(), m.height())).expect("a map");
        let mut last = 0;
        for dx in 1..width.min(height) {
            let Some(at) = site_apart(&w, fortress, dx, 0) else {
                continue;
            };
            let far = w.scenario_found_city(p, at, "Far", None, 6);
            let percent = w.economy().remote_penalty(far);
            let wrap = dx.min(width - dx) as i32;
            assert_eq!(percent, wrap.min(rule.cap), "{name}: {dx} squares");
            assert!(
                percent >= last || wrap < last,
                "{name}: it falls with distance"
            );
            last = percent;
            tried += 1;
            if percent == rule.cap {
                break;
            }
        }
    }
    assert!(tried > 0, "no site apart from the fortress");
}

#[test]
fn a_city_pays_the_penalty_of_its_distance_on_what_it_makes() {
    let mut paid = 0;
    for (name, mut w, p, fortress_city) in games() {
        let rule = w
            .content()
            .rules
            .config
            .city
            .distance_penalty
            .expect("a penalty");
        let fortress = w.city_position(fortress_city).expect("a place");
        let (width, height) = w.map().map(|m| (m.width(), m.height())).expect("a map");
        let Some(at) = (rule.cap as u32..width)
            .flat_map(|dx| (0..height).map(move |dy| (dx, dy)))
            .find_map(|(dx, dy)| site_apart(&w, fortress, dx, dy))
        else {
            continue;
        };
        let far = w.scenario_found_city(p, at, "Far", None, 8);
        let percent = w.economy().remote_penalty(far);
        assert!(percent > 0, "{name}");
        for resource in [Resource::Gold, Resource::Production, Resource::Power] {
            let b = w
                .economy()
                .city_breakdown(far, resource)
                .expect("a breakdown");
            let rest: HalfInt = b
                .lines
                .iter()
                .filter(|l| l.item != Item::Remote && l.item != Item::Adjustment)
                .map(|l| l.amount)
                .sum();
            let took = b.lines.iter().find(|l| l.item == Item::Remote);
            let want = rest.scaled(i64::from(percent), 100);
            match took {
                Some(l) => {
                    assert_eq!(l.amount, HalfInt::ZERO - want, "{name}: {resource:?}");
                    paid += 1;
                }
                None => assert_eq!(want, HalfInt::ZERO, "{name}: {resource:?}"),
            }
        }
    }
    assert!(paid > 0, "the penalty took nothing off");
}

#[test]
fn the_cities_of_a_banished_wizard_pay_the_penalty_of_banishment() {
    let mut banished = 0;
    for (name, mut w, p, fortress_city) in games() {
        let rule = w
            .content()
            .rules
            .config
            .city
            .distance_penalty
            .expect("a penalty");
        let Some(&taker) = w.wizards().iter().find(|&&q| q != p) else {
            continue;
        };
        let (width, height) = w.map().map(|m| (m.width(), m.height())).expect("a map");
        let fortress = w.city_position(fortress_city).expect("a place");
        let Some(at) = (1..width)
            .flat_map(|dx| (0..height).map(move |dy| (dx, dy)))
            .find_map(|(dx, dy)| site_apart(&w, fortress, dx, dy))
        else {
            continue;
        };
        let town = w.scenario_found_city(p, at, "Town", None, 6);
        let need = w.content().rules.config.wizard.resign_below_skill;
        w.scenario_set_casting_skill(p, need);
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(1000);
        w.capture_city(fortress_city, taker);
        if w.economy().city_owner(town) == Some(p) && w.wizard(p).is_some_and(|m| m.is_banished()) {
            assert_eq!(w.economy().remote_penalty(town), rule.banished, "{name}");
            banished += 1;
        }
    }
    assert!(banished > 0, "no wizard was banished with a city left");
}

#[test]
fn a_wizard_who_keeps_power_link_loses_no_power_by_distance_but_the_rest_still() {
    let mut linked = 0;
    for (name, mut w, p, fortress_city) in games() {
        let rule = w
            .content()
            .rules
            .config
            .city
            .distance_penalty
            .expect("a penalty");
        let fortress = w.city_position(fortress_city).expect("a place");
        let height = w.map().map(|m| m.height()).expect("a map");
        let width = w.map().map(|m| m.width()).expect("a map");
        let Some(at) = (rule.cap as u32..width)
            .flat_map(|dx| (0..height).map(move |dy| (dx, dy)))
            .find_map(|(dx, dy)| site_apart(&w, fortress, dx, dy))
        else {
            continue;
        };
        let far = w.scenario_found_city(p, at, "Far", None, 8);
        let spell = w
            .content()
            .rules
            .spells
            .iter()
            .find(|(_, d)| d.id == "power_link")
            .expect("the spell")
            .0;
        w.scenario_add_global(p, spell);
        let e = w.economy();
        assert_eq!(e.remote_penalty_on(far, Resource::Power), 0, "{name}");
        assert!(e.remote_penalty_on(far, Resource::Gold) > 0, "{name}");
        linked += 1;
    }
    assert!(linked > 0, "no far site");
}

fn reforms(w: &World) -> Vec<(SpellId, f4x_def::rules::SpellDef)> {
    w.content()
        .rules
        .spells
        .iter()
        .filter(|(_, d)| d.reform)
        .map(|(s, d)| (s, d.clone()))
        .collect()
}

#[test]
fn a_reform_is_known_by_research_and_cannot_be_cast() {
    for (name, mut w, p, _) in games() {
        let found = reforms(&w);
        assert!(!found.is_empty(), "{name}: the mod has reforms");
        for (spell, def) in found {
            assert!(
                def.contexts.is_empty() && def.cost == 0,
                "{name}: {}",
                def.id
            );
            assert!(!def.retorts.is_empty(), "{name}: {}", def.id);
            w.scenario_learn(p, spell);
            let err = w.start_cast(p, spell, None).expect_err(&def.id);
            assert_eq!(
                err,
                f4x_core::wizard::magic::MagicError::NotOverland,
                "{name}: {}",
                def.id
            );
        }
    }
}

#[test]
fn a_reform_changes_what_the_wizard_pays_once_it_is_known() {
    for (name, mut w, p, _) in games() {
        let rules = std::sync::Arc::clone(&w.shared_content());
        let rules = &rules.rules;
        let cutting = |d: &f4x_def::rules::SpellDef| {
            d.effects.iter().any(|e| {
                matches!(
                    e.effect,
                    Effect::Modify {
                        stat: Stat::SpellCostPercent,
                        ..
                    }
                )
            })
        };
        for (spell, reform) in reforms(&w).into_iter().filter(|(_, d)| cutting(d)) {
            let cuts = |w: &Table, def: &f4x_def::rules::SpellDef| -> i32 {
                w.wizard(p)
                    .expect("a wizard")
                    .cost_reduction(rules, def, false)
            };
            let realm_spells: Vec<_> = rules
                .spells
                .iter()
                .filter(|(_, d)| !d.reform && d.realm == reform.realm && d.cost > 0)
                .map(|(_, d)| d.clone())
                .collect();
            let other: Vec<_> = rules
                .spells
                .iter()
                .filter(|(_, d)| !d.reform && d.realm != reform.realm && d.cost > 0)
                .map(|(_, d)| d.clone())
                .collect();
            assert!(
                !realm_spells.is_empty() && !other.is_empty(),
                "{name}: {}",
                reform.id
            );
            let before: Vec<i32> = realm_spells.iter().map(|d| cuts(&w, d)).collect();
            let before_other: Vec<i32> = other.iter().map(|d| cuts(&w, d)).collect();
            w.scenario_learn(p, spell);
            for (d, was) in realm_spells.iter().zip(before) {
                assert!(cuts(&w, d) > was, "{name}: {} cuts {}", reform.id, d.id);
            }
            for (d, was) in other.iter().zip(before_other) {
                assert_eq!(cuts(&w, d), was, "{name}: {} leaves {}", reform.id, d.id);
            }
        }
    }
}

#[test]
fn a_building_gives_more_to_the_city_of_a_wizard_who_knows_its_reform() {
    use f4x_def::rules::stats::Source;
    for (name, mut w, p, city) in games() {
        let rules = std::sync::Arc::clone(&w.shared_content());
        let mut tried = Vec::new();
        for (b, def) in rules.rules.buildings.iter() {
            for re in &def.reformed {
                tried.push((b, re.reform, def.id.clone()));
            }
        }
        assert!(!tried.is_empty(), "{name}: a building with a reform");
        let mut learned = std::collections::BTreeSet::new();
        for (b, reform, id) in tried {
            let from = |w: &Table| -> usize {
                w.economy()
                    .city_modifiers(city)
                    .iter()
                    .filter(|m| m.source == Source::Spell(reform))
                    .count()
            };
            // Other buildings of the city may answer the same reform.
            w.scenario_set_building(city, b, false);
            if learned.insert(reform) {
                assert_eq!(from(&w), 0, "{name}: {id} before the reform");
                w.scenario_learn(p, reform);
            }
            let without = from(&w);
            w.scenario_set_building(city, b, true);
            assert!(from(&w) > without, "{name}: {id} after the reform");
            w.scenario_set_building(city, b, false);
            assert_eq!(from(&w), without, "{name}: {id} gone");
        }
    }
}

#[test]
fn the_heroes_of_a_wizard_who_knows_a_reform_aimed_at_them_change_with_it() {
    for (name, mut w, p, _) in games() {
        let rules = std::sync::Arc::clone(&w.shared_content());
        let aimed: Vec<_> = rules
            .rules
            .spells
            .iter()
            .filter(|(_, d)| d.reform)
            .flat_map(|(s, d)| {
                d.effects
                    .iter()
                    .filter(|e| e.target == f4x_def::rules::effects::TargetSel::AllOwnUnits)
                    .filter(|e| {
                        e.condition
                            == f4x_def::rules::effects::Condition::KindIs(
                                f4x_def::rules::UnitKind::Hero,
                            )
                    })
                    .filter_map(move |e| match e.effect {
                        Effect::Modify { stat, value, .. } => Some((s, stat, value.floor())),
                        _ => None,
                    })
            })
            .collect();
        assert!(!aimed.is_empty(), "{name}: a reform for the units");
        w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(100_000);
        let hero = w.hire_hero(p, 0).expect("hired");
        for (spell, stat, change) in aimed {
            let before = w.units().unit_stat(hero, stat);
            w.scenario_learn(p, spell);
            assert_eq!(
                w.units().unit_stat(hero, stat),
                before + change,
                "{name}: {}",
                rules.rules.spells.get(spell).id
            );
        }
    }
}

#[test]
fn a_mastery_strengthens_the_wizards_creatures_of_its_realm_and_no_others() {
    use f4x_def::rules::effects::{Condition, TargetSel};
    for (name, mut w, p, city) in games() {
        let rules = std::sync::Arc::clone(&w.shared_content());
        let at = w.city_position(city).expect("a city");
        let mut tried = 0;
        for (spell, def) in rules.rules.spells.iter().filter(|(_, d)| d.reform) {
            let mut changes = Vec::new();
            for rule in def
                .effects
                .iter()
                .filter(|e| e.target == TargetSel::AllOwnUnits)
            {
                if let (Condition::RealmIs(realm), Effect::Modify { stat, value, .. }) =
                    (&rule.condition, &rule.effect)
                {
                    changes.push((*realm, *stat, value.floor()));
                }
            }
            let Some(&(realm, _, _)) = changes.first() else {
                continue;
            };
            let of = |in_realm: bool| {
                rules
                    .rules
                    .units
                    .iter()
                    .find(|(_, u)| (u.realm == Some(realm)) == in_realm)
                    .map(|(id, _)| id)
                    .expect("a unit")
            };
            let inside = w.spawn_unit(p, at, of(true));
            let outside = w.spawn_unit(p, at, of(false));
            let stats = |w: &Table, unit| -> Vec<i32> {
                changes
                    .iter()
                    .map(|&(_, s, _)| w.units().unit_stat(unit, s))
                    .collect()
            };
            let (before_in, before_out) = (stats(&w, inside), stats(&w, outside));
            w.scenario_learn(p, spell);
            let moved: Vec<i32> = before_in
                .iter()
                .zip(&changes)
                .map(|(b, c)| b + c.2)
                .collect();
            assert_eq!(stats(&w, inside), moved, "{name}: {}", def.id);
            assert_eq!(stats(&w, outside), before_out, "{name}: {}", def.id);
            tried += 1;
        }
        assert!(tried > 0, "{name}: a reform for the creatures of a realm");
    }
}

#[test]
fn a_reform_makes_the_wizards_enchantments_of_a_realm_harder_to_dispel() {
    use f4x_def::rules::effects::Condition;
    for (name, mut w, p, _) in games() {
        let rules = std::sync::Arc::clone(&w.shared_content());
        let mut tried = 0;
        for (spell, def) in rules.rules.spells.iter().filter(|(_, d)| d.reform) {
            for rule in &def.effects {
                let (
                    Condition::RealmIs(realm),
                    Effect::Modify {
                        stat: Stat::DispelResistPercent,
                        value,
                        ..
                    },
                ) = (&rule.condition, &rule.effect)
                else {
                    continue;
                };
                let resist = |w: &Table, r| {
                    w.wizard(p)
                        .expect("a wizard")
                        .dispel_resist_percent(&rules.rules, Some(r))
                };
                let other = f4x_core::rules::BOOK_REALMS
                    .iter()
                    .copied()
                    .find(|r| r != realm)
                    .expect("another realm");
                let (a, b) = (resist(&w, *realm), resist(&w, other));
                w.scenario_learn(p, spell);
                assert_eq!(
                    resist(&w, *realm),
                    a + value.floor() as u32,
                    "{name}: {}",
                    def.id
                );
                assert_eq!(resist(&w, other), b, "{name}: {}", def.id);
                tried += 1;
            }
        }
        assert!(tried > 0, "{name}: a reform that resists dispels");
    }
}

#[test]
fn a_wizard_who_knows_a_sealing_reform_keeps_its_sealable_unit_enchantments_for_good() {
    use f4x_core::rules::exec::Target;
    use f4x_core::spell::instance::SpellTarget as On;
    for (name, mut w, p, city) in games() {
        let rules = std::sync::Arc::clone(&w.shared_content());
        let at = w.city_position(city).expect("a city");
        let unit_def = rules
            .rules
            .units
            .iter()
            .find(|(_, u)| u.kind.is_normal())
            .map(|(id, _)| id)
            .expect("a unit");
        let sealing = reforms(&w).into_iter().find(|(_, d)| {
            d.effects.iter().any(|e| {
                matches!(
                    e.effect,
                    Effect::Modify {
                        stat: Stat::SealsEnchantments,
                        ..
                    }
                )
            })
        });
        let (reform, _) = sealing.expect("a reform that seals");
        let sealable: Vec<(SpellId, String)> = rules
            .rules
            .spells
            .iter()
            .filter(|(_, d)| d.sealable)
            .map(|(s, d)| (s, d.id.clone()))
            .collect();
        assert!(!sealable.is_empty(), "{name}: a sealable spell");
        let before: Vec<hecs::Entity> = sealable
            .iter()
            .map(|&(spell, _)| {
                let unit = w.spawn_unit(p, at, unit_def);
                w.attach_enchantment(Target::Unit(unit), spell, p);
                unit
            })
            .collect();
        w.scenario_learn(p, reform);
        let upkeep = w.mana_upkeep(p);
        for (&unit, (_, id)) in before.iter().zip(&sealable) {
            let held = w.spells().on(On::Unit(unit));
            assert_eq!(held.len(), 1, "{name}: {id}");
            assert!(!w.spells().is_sealed(held[0]), "{name}: {id}");
            assert_eq!(w.spells().dispellable_on(On::Unit(unit)).len(), 1);
        }
        for (spell, id) in &sealable {
            let unit = w.spawn_unit(p, at, unit_def);
            w.attach_enchantment(Target::Unit(unit), *spell, p);
            let held = w.spells().on(On::Unit(unit));
            assert_eq!(held.len(), 1, "{name}: {id}");
            assert!(w.spells().is_sealed(held[0]), "{name}: {id}");
            assert!(
                w.spells().dispellable_on(On::Unit(unit)).is_empty(),
                "{name}: {id}"
            );
            assert_eq!(w.mana_upkeep(p), upkeep, "{name}: {id}");
        }
    }
}

#[test]
fn a_spell_that_is_not_sealable_stays_as_it_was_for_a_wizard_who_seals() {
    use f4x_core::rules::exec::Target;
    use f4x_core::spell::instance::SpellTarget as On;
    for (name, mut w, p, city) in games() {
        let rules = std::sync::Arc::clone(&w.shared_content());
        let at = w.city_position(city).expect("a city");
        let unit_def = rules
            .rules
            .units
            .iter()
            .find(|(_, u)| u.kind.is_normal())
            .map(|(id, _)| id)
            .expect("a unit");
        let (reform, _) = reforms(&w)
            .into_iter()
            .find(|(_, d)| {
                d.effects.iter().any(|e| {
                    matches!(
                        e.effect,
                        Effect::Modify {
                            stat: Stat::SealsEnchantments,
                            ..
                        }
                    )
                })
            })
            .expect("a reform that seals");
        w.scenario_learn(p, reform);
        let plain = rules
            .rules
            .spells
            .iter()
            .find(|(_, d)| {
                !d.sealable
                    && !d.reform
                    && d.target == f4x_def::rules::SpellTarget::OwnUnit
                    && d.duration == f4x_def::rules::Duration::Permanent
            })
            .map(|(s, _)| s)
            .expect("a unit enchantment that is not sealable");
        let unit = w.spawn_unit(p, at, unit_def);
        w.attach_enchantment(Target::Unit(unit), plain, p);
        assert_eq!(w.spells().dispellable_on(On::Unit(unit)).len(), 1, "{name}");
    }
}

#[test]
fn a_global_enchantment_that_multiplies_the_dispel_resistance_does_it_for_its_caster_alone() {
    use f4x_core::rules::exec::Target;
    for (name, mut w, p, _) in games() {
        let rules = std::sync::Arc::clone(&w.shared_content());
        let others: Vec<_> = w.wizards().into_iter().filter(|&o| o != p).collect();
        let held = rules
            .rules
            .spells
            .iter()
            .find(|(_, d)| d.duration == f4x_def::rules::Duration::Permanent && d.cost > 0)
            .map(|(s, _)| s)
            .expect("a lasting spell");
        let mut tried = 0;
        for (spell, def) in rules.rules.spells.iter().filter(|(_, d)| {
            d.target == f4x_def::rules::SpellTarget::None
                && !d.reform
                && d.effects.iter().any(|e| {
                    e.when == f4x_core::rules::effects::Trigger::Passive
                        && matches!(
                            e.effect,
                            Effect::Modify {
                                stat: Stat::DispelMultiplier,
                                ..
                            }
                        )
                })
        }) {
            let Some(Effect::Modify { value, .. }) =
                def.effects.iter().map(|e| e.effect.clone()).find(|e| {
                    matches!(
                        e,
                        Effect::Modify {
                            stat: Stat::DispelMultiplier,
                            ..
                        }
                    )
                })
            else {
                unreachable!("found by its stat")
            };
            let mine = |w: &Table| w.dispel_percent(None, Some(p));
            let theirs = |w: &Table| -> Vec<u32> {
                others
                    .iter()
                    .map(|&o| w.dispel_percent(None, Some(o)))
                    .collect()
            };
            let (a, b) = (mine(&w), theirs(&w));
            let difficulty = w.dispel_difficulty(held, Some(p));
            w.attach_enchantment(Target::Player(p), spell, p);
            let base = 100
                + w.wizard(p)
                    .expect("a wizard")
                    .dispel_resist_percent(&rules.rules, None);
            assert_eq!(
                mine(&w),
                a + value.floor() as u32 * base,
                "{name}: {}",
                def.id
            );
            assert!(w.dispel_difficulty(held, Some(p)) > difficulty, "{name}");
            assert_eq!(theirs(&w), b, "{name}: {}", def.id);
            tried += 1;
        }
        assert!(
            tried > 0,
            "{name}: a global enchantment that multiplies the resistance"
        );
    }
}

/// A lasting spell that is on, by what it is cast on.
fn lasting_spell(w: &World, target: f4x_def::rules::SpellTarget) -> SpellId {
    let rules = &w.content().rules;
    let mut spells = rules.spells.iter();
    let found = spells.find(|(_, d)| {
        d.duration == f4x_def::rules::Duration::Permanent
            && d.target == target
            && !d.reform
            && d.cost > 0
            && d.dispel_percent.is_none()
    });
    found.expect("a lasting spell").0
}

#[test]
fn a_kept_enchantment_that_adds_dispel_resistance_does_so_for_the_spells_it_names() {
    use f4x_core::rules::exec::Target;
    use f4x_def::rules::effects::{Condition, SpellTag};
    use f4x_def::rules::SpellTarget as On;
    for mod_name in ["caster_of_magic_2", "warlord"] {
        let (mut of_cities, mut of_all) = (0, 0);
        for (name, mut w) in mod_worlds(mod_name) {
            let p = w.wizards()[0];
            let content = w.shared_content();
            let held = [On::OwnCity, On::EnemyCity, On::OwnUnit].map(|on| lasting_spell(&w, on));
            for (spell, def) in content.rules.spells.iter().filter(|(_, d)| d.is_global()) {
                for rule in &def.effects {
                    let Effect::Modify {
                        stat: Stat::DispelResistPercent,
                        value,
                        ..
                    } = rule.effect
                    else {
                        continue;
                    };
                    let resist = |w: &World| held.map(|s| w.dispel_percent_of(s, Some(p)));
                    let before = resist(&w);
                    w.attach_enchantment(Target::Player(p), spell, p);
                    let added = value.floor() as u32;
                    let on_city = rule.condition == Condition::SpellIs(SpellTag::OnCity);
                    let wanted = [added, added, if on_city { 0 } else { added }];
                    let now = resist(&w);
                    for i in 0..held.len() {
                        assert_eq!(now[i], before[i] + wanted[i], "{name}: {} {i}", def.id);
                    }
                    if on_city {
                        of_cities += 1;
                    } else {
                        of_all += 1;
                    }
                }
            }
        }
        assert!(of_cities > 0 && of_all > 0, "{mod_name}");
    }
}

#[test]
fn the_global_enchantments_kept_wear_the_dispel_resistance_of_global_enchantments() {
    use f4x_core::rules::exec::Target;
    use f4x_def::rules::SpellTarget as On;
    for (name, mut w, p, _) in games() {
        let content = w.shared_content();
        let spells = &content.rules.spells;
        let (global, on_city) = (lasting_spell(&w, On::None), lasting_spell(&w, On::OwnCity));
        let wearing: Vec<(SpellId, u32)> = spells
            .iter()
            .filter(|(_, d)| d.is_global() && d.wears_globals > 0)
            .filter(|(_, d)| {
                !d.effects.iter().any(|e| {
                    matches!(
                        e.effect,
                        Effect::Modify {
                            stat: Stat::DispelResistPercent | Stat::DispelMultiplier,
                            ..
                        }
                    )
                })
            })
            .map(|(s, d)| (s, d.wears_globals))
            .collect();
        assert!(
            !wearing.is_empty(),
            "{name}: a global that wears the others"
        );
        let rivals: Vec<_> = w.wizards().into_iter().filter(|&q| q != p).collect();
        let resist = |w: &World| {
            (
                w.dispel_percent_of(global, Some(p)),
                w.dispel_percent_of(on_city, Some(p)),
            )
        };
        let (fresh, city) = resist(&w);
        for &(spell, _) in &wearing {
            w.attach_enchantment(Target::Player(p), spell, p);
        }
        let own: u32 = wearing.iter().map(|&(_, n)| n).sum();
        assert_eq!(
            resist(&w),
            (fresh.saturating_sub(own).max(1), city),
            "{name}"
        );
        for &(spell, _) in wearing.iter().take(1) {
            for &q in &rivals {
                w.attach_enchantment(Target::Player(q), spell, q);
            }
        }
        // Every rival keeps the same one: shared out among them, it counts once.
        let more = own + wearing[0].1;
        assert_eq!(
            resist(&w),
            (fresh.saturating_sub(more).max(1), city),
            "{name}"
        );
    }
}

#[test]
fn a_spell_may_resist_a_dispel_with_more_than_its_price() {
    for (name, w, p, _) in games() {
        let content = w.shared_content();
        let mut tried = 0;
        for (spell, def) in content.rules.spells.iter() {
            let Some(percent) = def.dispel_percent else {
                continue;
            };
            let extra = w.dispel_percent(Some(def.realm), Some(p)) - 100;
            assert_eq!(
                w.dispel_difficulty(spell, Some(p)),
                def.overland_price(&content.rules.config) * (percent + extra) / 100,
                "{name}: {}",
                def.id
            );
            tried += 1;
        }
        assert!(tried > 0, "{name}");
    }
}

#[test]
fn the_city_curses_of_a_banished_wizard_resist_a_dispel_less() {
    use f4x_def::rules::SpellTarget as On;
    let mut banished = 0;
    for (name, mut w, p, fortress_city) in games() {
        let changes = &w.content().rules.config.spell_effects.changes;
        let left = changes.banished_curse_percent.expect("a share left");
        let Some(&taker) = w.wizards().iter().find(|&&q| q != p) else {
            continue;
        };
        let (width, height) = w.map().map(|m| (m.width(), m.height())).expect("a map");
        let fortress = w.city_position(fortress_city).expect("a place");
        let Some(at) = (1..width)
            .flat_map(|dx| (0..height).map(move |dy| (dx, dy)))
            .find_map(|(dx, dy)| site_apart(&w, fortress, dx, dy))
        else {
            continue;
        };
        w.scenario_found_city(p, at, "Town", None, 6);
        let held = [On::EnemyCity, On::OwnCity].map(|on| lasting_spell(&w, on));
        let resist = |w: &World| held.map(|s| w.dispel_percent_of(s, Some(p)));
        let before = resist(&w);
        let need = w.content().rules.config.wizard.resign_below_skill;
        w.scenario_set_casting_skill(p, need);
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(1000);
        w.capture_city(fortress_city, taker);
        if w.wizard(p).is_some_and(|m| m.is_banished()) {
            assert_eq!(resist(&w), [before[0] * left / 100, before[1]], "{name}");
            banished += 1;
        }
    }
    assert!(banished > 0, "no wizard was banished");
}

fn battle_stat(unit: &f4x_battle::unit::BattleUnit, stat: Stat) -> i32 {
    match stat {
        Stat::ToHit => unit.own_to_hit,
        Stat::ToBlock => unit.own_to_block,
        Stat::Resistance => unit.own_resistance,
        Stat::Melee => unit.own_melee,
        Stat::Ranged => unit.own_ranged,
        Stat::Defense => unit.own_defense,
        other => panic!("a stat the test does not read: {other:?}"),
    }
}

pub(crate) fn two_squares_beside(
    w: &mut Table,
    city: hecs::Entity,
    kind: f4x_core::rules::UnitId,
    other: PlayerId,
) -> (Position, Position) {
    let at = w.city_position(city).expect("a position");
    let around = |from: Position| -> Vec<Position> {
        (-1i32..=1)
            .flat_map(|dy| (-1i32..=1).map(move |dx| (dx, dy)))
            .filter(|&d| d != (0, 0))
            .map(|(dx, dy)| Position {
                x: (from.x as i32 + dx) as _,
                y: (from.y as i32 + dy) as _,
                ..from
            })
            .collect()
    };
    for near in around(at) {
        for to in around(near) {
            w.cheat_remove_lair(to);
        }
    }
    let free = |w: &mut Table, to: Position| {
        w.units().units_at(to).is_empty()
            && w.economy().city_at(to).is_none()
            && w.economy().terrain_class_at(to) != Some(f4x_core::map::terrain::TerrainClass::Ocean)
            && w.apply(Command::CreateUnit {
                owner: other,
                pos: to,
                unit: kind,
            })
            .iter()
            .all(|e| !matches!(e, f4x_core::world::Event::Rejected(_)))
    };
    for first in around(at) {
        if !free(w, first) {
            continue;
        }
        let spot = w.units().units_at(first)[0];
        w.scenario_remove_unit(spot);
        for second in around(first) {
            if second != at && free(w, second) {
                let spot = w.units().units_at(second)[0];
                w.scenario_remove_unit(spot);
                return (first, second);
            }
        }
    }
    panic!("two free squares beside the city");
}

fn make_unit(
    w: &mut Table,
    owner: PlayerId,
    pos: Position,
    unit: f4x_core::rules::UnitId,
) -> hecs::Entity {
    let before = w.units().units_at(pos);
    w.apply(Command::CreateUnit { owner, pos, unit });
    w.units()
        .units_at(pos)
        .into_iter()
        .find(|u| !before.contains(u))
        .expect("the new unit")
}

fn reformed_stats(
    w: &Table,
    attackers: &[hecs::Entity],
    defenders: &[hecs::Entity],
    reform: &f4x_def::rules::SpellDef,
) -> Vec<(f4x_battle::Side, Vec<i32>)> {
    let facts = w.battle_facts(attackers, defenders).expect("facts");
    let built = f4x_battle::battle::Battle::from_facts(&facts);
    built
        .fighters
        .iter()
        .enumerate()
        .map(|(i, &(side, _))| {
            let stats = reform
                .effects
                .iter()
                .map(|e| match e.effect {
                    Effect::Modify { stat, .. } => battle_stat(&built.battle.units[i], stat),
                    _ => 0,
                })
                .collect();
            (side, stats)
        })
        .collect()
}

fn rule_values(reform: &f4x_def::rules::SpellDef) -> Vec<i32> {
    reform
        .effects
        .iter()
        .map(|e| match e.effect {
            Effect::Modify { value, .. } => value.floor(),
            _ => 0,
        })
        .collect()
}

fn gained(
    before: &[(f4x_battle::Side, Vec<i32>)],
    after: &[(f4x_battle::Side, Vec<i32>)],
) -> Vec<(f4x_battle::Side, Vec<i32>)> {
    before
        .iter()
        .zip(after)
        .map(|((side, b), (_, a))| (*side, a.iter().zip(b).map(|(a, b)| a - b).collect()))
        .collect()
}

#[test]
fn a_reform_for_the_defending_units_of_the_home_race_helps_them_outside_its_cities_only() {
    use f4x_def::rules::effects::Condition;
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let rules = std::sync::Arc::clone(&w.shared_content());
        let rules = &rules.rules;
        let home = w
            .wizard(p)
            .expect("a wizard")
            .capital_race()
            .expect("a home race");
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let fighter = |own: bool| {
            rules
                .units
                .iter()
                .find(|(_, d)| {
                    d.is_fighter()
                        && !d.is_settler()
                        && d.movement == f4x_core::rules::MovementType::Walking
                        && d.race.is_some()
                        && (d.race == Some(home)) == own
                })
                .map(|(u, _)| u)
                .expect("a unit")
        };
        let (mine, alien) = (fighter(true), fighter(false));
        let (here, there) = two_squares_beside(&mut w, city, alien, other);
        let (reform, def) = reforms(&w)
            .into_iter()
            .find(|(_, d)| {
                d.effects.iter().any(|e| {
                    matches!(&e.condition, Condition::All(all) if all.contains(&Condition::OfHomeRace))
                })
            })
            .expect("a reform for the units of the home race");
        let home_unit = make_unit(&mut w, p, here, mine);
        let alien_unit = make_unit(&mut w, p, here, alien);
        let attacker = make_unit(&mut w, other, there, alien);
        let stack = [home_unit, alien_unit];
        let before = reformed_stats(&w, &[attacker], &stack, &def);
        w.scenario_learn(p, reform);
        let change = gained(&before, &reformed_stats(&w, &[attacker], &stack, &def));
        let zero = vec![0; def.effects.len()];
        let mut helped = 0;
        for (i, (_, by)) in change.iter().enumerate() {
            if *by == rule_values(&def) {
                helped += 1;
            } else {
                assert_eq!(by, &zero, "{name}: {} unit {i}", def.id);
            }
        }
        assert_eq!(helped, 1, "{name}: {}: one unit of the home race", def.id);
        let at = w.city_position(city).expect("a position");
        let inside = make_unit(&mut w, p, at, mine);
        let foe = make_unit(&mut w, other, here, alien);
        let known = reformed_stats(&w, &[foe], &[inside], &def);
        let mut fresh = games()
            .into_iter()
            .find(|(n, _, _, _)| *n == name)
            .expect("the same game");
        let (_, w2, p2, city2) = (&mut fresh.0, &mut fresh.1, fresh.2, fresh.3);
        let at2 = w2.city_position(city2).expect("a position");
        let other2 = w2
            .wizards()
            .into_iter()
            .find(|&q| q != p2)
            .expect("a rival");
        let (here2, _) = two_squares_beside(w2, city2, alien, other2);
        let foe2 = make_unit(w2, other2, here2, alien);
        let inside2 = make_unit(w2, p2, at2, mine);
        let unknown = reformed_stats(w2, &[foe2], &[inside2], &def);
        assert_eq!(
            known, unknown,
            "{name}: {} in the city of its home race",
            def.id
        );
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn a_reform_for_the_attacker_weakens_the_defenders_of_a_city_of_a_race_it_holds_only() {
    use f4x_battle::Side;
    use f4x_def::rules::effects::{CombatRole, Condition, TargetSel};
    let mut checked = 0;
    for (name, mut w, p, pcity) in games() {
        let rules = std::sync::Arc::clone(&w.shared_content());
        let rules = &rules.rules;
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let (ocity, _) = w.economy().cities_of(other)[0];
        let opos = w.city_position(ocity).expect("a position");
        let city_race = w.economy().city_race(ocity).expect("a race");
        let held = w.economy().city_race(pcity).expect("a race");
        let kind = rules
            .units
            .iter()
            .find(|(_, d)| {
                d.is_fighter()
                    && !d.is_settler()
                    && d.movement == f4x_core::rules::MovementType::Walking
                    && d.race.is_some()
            })
            .map(|(u, _)| u)
            .expect("a unit");
        let (reform, def) = reforms(&w)
            .into_iter()
            .find(|(_, d)| {
                d.effects.iter().any(|e| {
                    e.target == TargetSel::AllEnemyUnits
                        && matches!(&e.condition, Condition::All(all)
                            if all.contains(&Condition::Fights(CombatRole::Attacker)))
                })
            })
            .expect("a reform that weakens the defenders");
        let (beside, open) = two_squares_beside(&mut w, ocity, kind, p);
        let attacker = make_unit(&mut w, p, beside, kind);
        make_unit(&mut w, other, opos, kind);
        let lone = make_unit(&mut w, other, open, kind);
        let defenders = w.units().units_at(opos);
        let at_city = |w: &Table| reformed_stats(w, &[attacker], &defenders, &def);
        let in_open = |w: &Table| reformed_stats(w, &[attacker], &[lone], &def);
        let (plain, plain_open) = (at_city(&w), in_open(&w));
        w.scenario_learn(p, reform);
        let stranger = rules
            .races
            .iter()
            .map(|(r, _)| r)
            .find(|&r| r != city_race && r != held);
        if let Some(stranger) = stranger.filter(|_| held != city_race) {
            w.scenario_set_capital_race(p, Some(stranger));
            assert_eq!(
                at_city(&w),
                plain,
                "{name}: {} a city of a foreign race",
                def.id
            );
        }
        w.scenario_set_capital_race(p, Some(city_race));
        let weakened = gained(&plain, &at_city(&w));
        let by = rule_values(&def);
        let mut cut = 0;
        for ((side, change), (_, base)) in weakened.iter().zip(&plain) {
            if *side == Side::Attacker {
                assert!(change.iter().all(|&c| c == 0), "{name}: {}", def.id);
                continue;
            }
            let wanted: Vec<i32> = base
                .iter()
                .zip(&by)
                .map(|(&b, &v)| (b + v).max(0) - b)
                .collect();
            assert_eq!(change, &wanted, "{name}: {}", def.id);
            cut += 1;
        }
        assert!(cut > 0, "{name}: a defender");
        assert!(
            weakened
                .iter()
                .any(|(side, c)| *side == Side::Defender && c.iter().any(|&x| x != 0)),
            "{name}: {} changed nothing",
            def.id
        );
        assert_eq!(in_open(&w), plain_open, "{name}: {} in the open", def.id);
        checked += 1;
    }
    assert!(checked > 0);
}

fn outlander_of(w: &World) -> f4x_core::wizard::magic::Retort {
    w.content()
        .rules
        .config
        .wizard
        .outlander
        .expect("Warlord has an Outlander")
}

fn one_book() -> Vec<(f4x_core::rules::Realm, u8)> {
    vec![(f4x_core::rules::BOOK_REALMS[0], 1)]
}

#[test]
fn an_outlander_has_no_book_and_knows_only_what_its_retort_gives() {
    for (name, mut w, p, _) in games() {
        let outlander = outlander_of(&w);
        let rules = std::sync::Arc::clone(&w.shared_content());
        assert_eq!(w.make_outlander(p, &[], &[]), Ok(true), "{name}");
        let wizard = w.wizard(p).expect("a wizard");
        assert!(wizard.retorts().contains(&outlander), "{name}");
        assert_eq!(wizard.total_books(), 0, "{name}");
        assert_eq!(wizard.skill_points(), 0, "{name}");
        let library = &rules.settings.spell_library;
        assert!(
            library.retort_known.contains_key(&outlander),
            "{name}: the Outlander starts with a spell"
        );
        let given: std::collections::BTreeSet<SpellId> = library
            .retort_known
            .iter()
            .filter(|(r, _)| wizard.retorts().contains(r))
            .flat_map(|(_, spells)| spells.iter().copied())
            .collect();
        assert_eq!(wizard.known(), given, "{name}");
        let opened: Vec<SpellId> = rules
            .rules
            .retorts
            .get(outlander)
            .opens_with_books
            .iter()
            .flat_map(|o| o.spells.iter().copied())
            .collect();
        for spell in wizard.researchable() {
            let def = rules.rules.spells.get(spell);
            assert!(
                def.retorts.iter().any(|r| wizard.retorts().contains(r)),
                "{name}: {}",
                def.id
            );
            assert!(!opened.contains(&spell), "{name}: {}", def.id);
        }
        assert!(
            !wizard.researchable().is_empty(),
            "{name}: technologies to research"
        );
    }
}

#[test]
fn a_book_opens_the_arcane_spells_an_outlander_lacks_and_no_other() {
    for (name, mut w, p, _) in games() {
        let outlander = outlander_of(&w);
        let rules = std::sync::Arc::clone(&w.shared_content());
        let opened: Vec<SpellId> = rules
            .rules
            .retorts
            .get(outlander)
            .opens_with_books
            .iter()
            .flat_map(|o| o.spells.iter().copied())
            .collect();
        assert!(!opened.is_empty(), "{name}");
        w.init_wizard(p, &one_book(), &[], None).expect("a wizard");
        let plain = w.wizard(p).expect("a wizard");
        let arcane: Vec<SpellId> = plain
            .researchable()
            .into_iter()
            .chain(plain.known())
            .filter(|&s| rules.rules.spells.get(s).realm == f4x_core::rules::Realm::Arcane)
            .collect();
        assert!(
            arcane.len() > opened.len(),
            "{name}: more arcane spells than the opened ones"
        );
        w.init_wizard(p, &one_book(), &[outlander], None)
            .expect("a wizard");
        let wizard = w.wizard(p).expect("a wizard");
        let mine: std::collections::BTreeSet<SpellId> = wizard
            .researchable()
            .into_iter()
            .chain(wizard.known())
            .collect();
        for &s in &arcane {
            let def = rules.rules.spells.get(s);
            let open = opened.contains(&s)
                && !(rules.settings.spell_library.heroes_off && def.needs_heroes);
            let given = rules
                .settings
                .spell_library
                .retort_known
                .get(&outlander)
                .is_some_and(|g| g.contains(&s));
            if !def.retorts.contains(&outlander) && !given {
                assert_eq!(mine.contains(&s), open, "{name}: {}", def.id);
            }
        }
    }
}

#[test]
fn an_outlander_casts_the_spell_its_library_starts_with_for_nothing_and_pays_for_the_rest() {
    for (name, mut w, p, _) in games() {
        let outlander = outlander_of(&w);
        let rules = std::sync::Arc::clone(&w.shared_content());
        let free: Vec<SpellId> = rules
            .rules
            .retorts
            .get(outlander)
            .effects
            .iter()
            .filter_map(|e| match &e.condition {
                f4x_def::rules::effects::Condition::Spell(s) => Some(*s),
                _ => None,
            })
            .collect();
        assert!(
            !free.is_empty(),
            "{name}: the Outlander has a spell it casts for nothing"
        );
        let costs = |w: &Table| -> Vec<(SpellId, i32)> {
            rules
                .rules
                .spells
                .iter()
                .filter(|(_, d)| d.cost > 0 && !d.reform)
                .map(|(s, _)| (s, w.casting_cost(p, s, false)))
                .collect()
        };
        w.init_wizard(p, &one_book(), &[], None).expect("a wizard");
        let plain = costs(&w);
        w.init_wizard(p, &one_book(), &[outlander], None)
            .expect("a wizard");
        let mine = costs(&w);
        assert!(plain.len() > free.len(), "{name}");
        for ((s, was), (_, is)) in plain.iter().zip(&mine) {
            let id = &rules.rules.spells.get(*s).id;
            if free.contains(s) {
                assert!(*was > 0, "{name}: {id} costs a plain wizard");
                assert_eq!(*is, 0, "{name}: {id} for the Outlander");
            } else {
                assert_eq!(is, was, "{name}: {id}");
            }
        }
    }
}

#[test]
fn an_outlanders_casting_skill_grows_at_half_the_rate_and_only_once_it_has_a_book() {
    use f4x_core::wizard::magic::PowerShares;
    for (name, mut w, p, _) in games() {
        let outlander = outlander_of(&w);
        let rules = std::sync::Arc::clone(&w.shared_content());
        let shares = PowerShares {
            skill: 20,
            ..PowerShares::default()
        };
        let gain = |w: &mut Table, books: &[(f4x_core::rules::Realm, u8)], retorts: &[_]| {
            w.init_wizard(p, books, retorts, None).expect("a wizard");
            let before = w.wizard(p).expect("a wizard").skill_points();
            w.wizard_mut(p)
                .expect("a wizard")
                .take_power(&rules.rules, &shares, 0, 1);
            w.wizard(p).expect("a wizard").skill_points() - before
        };
        let plain = gain(&mut w, &one_book(), &[]);
        let half = gain(&mut w, &one_book(), &[outlander]);
        let none = gain(&mut w, &[], &[outlander]);
        assert!(plain > 0, "{name}");
        assert_eq!(half, plain / 2, "{name}");
        assert_eq!(none, 0, "{name}: no book, no skill");
    }
}

#[test]
fn the_spell_of_mastery_is_open_to_an_outlander_with_enough_books_only() {
    for (name, mut w, p, _) in games() {
        let outlander = outlander_of(&w);
        let needed = w.content().rules.retorts.get(outlander).mastery_books;
        assert!(needed > 1, "{name}: the Outlander needs books for it");
        let realms = f4x_core::rules::BOOK_REALMS;
        let books = |n: u8| -> Vec<(f4x_core::rules::Realm, u8)> {
            (0..n)
                .map(|i| (realms[usize::from(i) % realms.len()], 1))
                .collect()
        };
        w.init_wizard(p, &books(needed), &[], None)
            .expect("a wizard");
        let open_to_plain = w.mastery_open_to(p);
        w.init_wizard(p, &books(needed - 1), &[outlander], None)
            .expect("a wizard");
        assert!(!w.mastery_open_to(p), "{name}: one book short");
        w.init_wizard(p, &books(needed), &[outlander], None)
            .expect("a wizard");
        assert_eq!(
            w.mastery_open_to(p),
            open_to_plain,
            "{name}: with enough books"
        );
    }
}

#[test]
fn a_technology_is_a_reform_of_the_outlander_alone_and_a_wizard_of_none_has_it_open() {
    for (name, mut w, p, _) in games() {
        let outlander = outlander_of(&w);
        let rules = std::sync::Arc::clone(&w.shared_content());
        let techs: Vec<SpellId> = rules
            .rules
            .spells
            .iter()
            .filter(|(_, d)| d.reform && d.retorts == [outlander])
            .map(|(s, _)| s)
            .collect();
        assert!(!techs.is_empty(), "{name}: the Outlander has technologies");
        assert_eq!(w.make_outlander(p, &[], &[]), Ok(true));
        let wizard = w.wizard(p).expect("a wizard");
        for &t in &techs {
            let def = rules.rules.spells.get(t);
            assert_eq!(
                wizard.researchable().contains(&t) || wizard.known().contains(&t),
                def.needs.is_empty(),
                "{name}: {}",
                def.id
            );
        }
        assert!(
            techs
                .iter()
                .any(|&t| rules.rules.spells.get(t).needs.is_empty()),
            "{name}: a technology to begin with"
        );
        w.init_wizard(p, &one_book(), &[], None).expect("a wizard");
        let wizard = w.wizard(p).expect("a wizard");
        assert!(wizard.researchable().into_iter().all(|s| !rules
            .rules
            .spells
            .get(s)
            .retorts
            .contains(&outlander)));
    }
}

#[test]
fn the_technologies_are_researched_each_after_those_it_needs_until_all_are_known() {
    for (name, mut w, p, _) in games() {
        let outlander = outlander_of(&w);
        let rules = std::sync::Arc::clone(&w.shared_content());
        let techs: Vec<SpellId> = rules
            .rules
            .spells
            .iter()
            .filter(|(_, d)| d.reform && d.retorts == [outlander])
            .map(|(s, _)| s)
            .collect();
        let books: Vec<_> = f4x_core::rules::BOOK_REALMS
            .iter()
            .map(|&r| (r, 2))
            .collect();
        w.init_wizard(p, &books, &[outlander], None)
            .expect("a wizard");
        loop {
            let open: Vec<SpellId> = w
                .wizard(p)
                .expect("a wizard")
                .researchable()
                .into_iter()
                .filter(|t| techs.contains(t))
                .collect();
            if open.is_empty() {
                break;
            }
            for t in open {
                let known = w.wizard(p).expect("a wizard").known();
                for need in &rules.rules.spells.get(t).needs {
                    if let f4x_def::rules::SpellNeed::Known(n) = need {
                        assert!(
                            known.contains(n),
                            "{name}: {}",
                            rules.rules.spells.get(t).id
                        );
                    }
                }
                w.scenario_learn(p, t);
            }
            w.refill_research(p);
        }
        let known = w.wizard(p).expect("a wizard").known();
        for t in techs {
            assert!(
                known.contains(&t),
                "{name}: {} is never offered",
                rules.rules.spells.get(t).id
            );
        }
    }
}

#[test]
fn a_reform_that_cuts_the_price_of_units_cheapens_every_unit_the_cities_train() {
    let mut seen = 0;
    for (name, mut w, p, city) in games() {
        let rules = std::sync::Arc::clone(&w.shared_content());
        let cutting = rules.rules.spells.iter().filter(|(_, d)| {
            d.reform
                && d.effects.iter().any(|e| {
                    matches!(
                        e.effect,
                        Effect::Modify {
                            stat: Stat::UnitCostPercent,
                            ..
                        }
                    )
                })
        });
        for (spell, def) in cutting {
            let before = w.economy().city_economy(city).expect("a city").unit_cut;
            w.scenario_learn(p, spell);
            let after = w.economy().city_economy(city).expect("a city").unit_cut;
            let cut: i32 = def
                .effects
                .iter()
                .filter_map(|e| match e.effect {
                    Effect::Modify {
                        stat: Stat::UnitCostPercent,
                        value,
                        ..
                    } => Some(-value.floor()),
                    _ => None,
                })
                .sum();
            assert!(cut > 0, "{name}: {}", def.id);
            assert_eq!(after - before, cut, "{name}: {}", def.id);
            seen += 1;
        }
    }
    assert!(seen > 0, "no reform cuts the price of units");
}

#[test]
fn an_outlander_with_no_skill_and_no_mana_casts_the_spell_it_casts_for_nothing() {
    for (name, mut w, p, _) in games() {
        let tree = tree(&w);
        assert_eq!(w.make_outlander(p, &[], &[]), Ok(true), "{name}");
        assert_eq!(
            w.wizard(p)
                .expect("a wizard")
                .casting_skill(&w.content().rules),
            0
        );
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::ZERO;
        assert!(w.wizard(p).expect("a wizard").knows(tree), "{name}");
        assert_eq!(w.casting_cost(p, tree, false), 0, "{name}");
        let started = w.start_cast(p, tree, None);
        assert!(started.is_ok(), "{name}: {started:?}");
        let kept = w.wizard(p).expect("a wizard").has_global(tree)
            || w.wizard(p).expect("a wizard").casting().is_some();
        assert!(kept, "{name}: the cast is under way or done");
    }
}

#[test]
fn a_technology_that_needs_books_waits_for_them() {
    use f4x_def::rules::SpellNeed;
    for (name, mut w, p, _) in games() {
        let outlander = outlander_of(&w);
        let rules = std::sync::Arc::clone(&w.shared_content());
        let booked: Vec<SpellId> = rules
            .rules
            .spells
            .iter()
            .filter(|(_, d)| {
                d.retorts == [outlander]
                    && d.needs
                        .iter()
                        .any(|n| matches!(n, SpellNeed::Books(_) | SpellNeed::BooksIn(..)))
            })
            .map(|(s, _)| s)
            .collect();
        assert!(!booked.is_empty(), "{name}");
        assert_eq!(w.make_outlander(p, &[], &[]), Ok(true));
        loop {
            let open: Vec<SpellId> = w
                .wizard(p)
                .expect("a wizard")
                .researchable()
                .into_iter()
                .filter(|&t| rules.rules.spells.get(t).retorts == [outlander])
                .collect();
            if open.is_empty() {
                break;
            }
            for t in open {
                w.scenario_learn(p, t);
            }
            w.refill_research(p);
        }
        let wizard = w.wizard(p).expect("a wizard");
        for t in booked {
            assert!(
                !wizard.known().contains(&t),
                "{name}: {}",
                rules.rules.spells.get(t).id
            );
        }
    }
}

#[test]
fn a_spell_that_only_holds_its_number_is_switched_off_and_still_found_by_it() {
    for (name, w, _, _) in games() {
        let spells = &w.content().rules.spells;
        for (_, def) in spells.iter() {
            assert!(
                def.reform || !def.contexts.is_empty() || !def.effects.is_empty(),
                "{name}: {} is on and does nothing",
                def.id
            );
        }
        let off: Vec<u16> = spells.off_nums().collect();
        assert!(!off.is_empty(), "{name}: placeholders that hold numbers");
        for num in off {
            assert!(spells.by_num(num).is_some(), "{name}: {num}");
            assert!(!spells.is_on(num), "{name}: {num}");
        }
    }
}

#[test]
fn the_rows_of_every_table_that_only_hold_a_number_are_off_and_found_by_it() {
    for (name, w, _, _) in games() {
        let r = &w.content().rules;
        macro_rules! parked {
            ($table:ident) => {{
                let off: Vec<u16> = r.$table.off_nums().collect();
                assert!(!off.is_empty(), "{name}: {}", stringify!($table));
                for num in off {
                    assert!(r.$table.by_num(num).is_some(), "{name}: {num}");
                    assert!(!r.$table.is_on(num), "{name}: {num}");
                }
            }};
        }
        parked!(units);
        parked!(buildings);
        parked!(items);
        parked!(item_powers);
    }
}

#[test]
fn a_terrain_that_adds_trade_adds_it_once_for_each_square_of_the_city_area_that_has_it() {
    for (name, mut w, p, _) in games() {
        let (city, at) = w.economy().cities_of(p)[0];
        let adders: Vec<_> = w
            .content()
            .terrains
            .defs()
            .iter()
            .filter(|d| d.trade_percent > 0)
            .map(|d| (d.num, d.trade_percent))
            .collect();
        assert!(!adders.is_empty(), "{name}: no terrain adds trade");
        let squares: Vec<Position> = w
            .economy()
            .city_area(at)
            .into_iter()
            .map(|(s, _)| s)
            .filter(|s| *s != at)
            .collect();
        let trade = |w: &Table| w.economy().site_trade_percent(city, at, None, 10_000);
        for (num, percent) in adders {
            let id = w.content().terrains.id_numbered(num).unwrap();
            let before = trade(&w);
            let mut put = Vec::new();
            for &s in squares.iter().take(2) {
                let old = w
                    .map()
                    .and_then(|m| m.plane(s.plane).get(s.x as i32, s.y as i32))
                    .ok_or(format!("{name}: {s:?}"))
                    .unwrap();
                put.push((s, old));
                w.scenario_set_terrain(s, id);
            }
            assert_eq!(
                trade(&w) - before,
                percent * put.len() as i32,
                "{name}: terrain {num}"
            );
            for (s, old) in put {
                w.scenario_set_terrain(s, old);
            }
            assert_eq!(trade(&w), before, "{name}: terrain {num} put back");
        }
    }
}

#[test]
fn sea_where_a_river_runs_in_gives_what_a_river_mouth_gives_and_a_lake_what_a_river_does() {
    use f4x_core::map::terrain::TerrainClass;
    let mut mouths = 0;
    for (name, w, _, _) in games() {
        let map = w.map().expect("a map");
        let mouth = w.content().rules.config.city.river_mouth_food;
        let river_food = HalfInt::from_int(2);
        let eco = w.economy();
        for plane in [Plane::Arcanus, Plane::Myrror] {
            let grid = map.plane(plane);
            let class = |x: i32, y: i32| {
                grid.get(x, y)
                    .and_then(|t| w.content().terrains.get(t))
                    .map(|d| d.class)
            };
            for y in 1..map.height() as i32 - 1 {
                for x in 0..map.width() as i32 {
                    let x = x.rem_euclid(map.width() as i32);
                    if class(x, y) != Some(TerrainClass::Ocean) {
                        continue;
                    }
                    let (mut land, mut river_in) = (0, false);
                    for (dx, dy) in [
                        (-1, -1),
                        (0, -1),
                        (1, -1),
                        (-1, 0),
                        (1, 0),
                        (-1, 1),
                        (0, 1),
                        (1, 1),
                    ] {
                        let nx = (x + dx).rem_euclid(map.width() as i32);
                        if class(nx, y + dy).is_some_and(|c| c != TerrainClass::Ocean) {
                            if (dx == 0 || dy == 0) && grid.has_river(nx, y + dy) {
                                river_in = true;
                            } else {
                                land += 1;
                            }
                        }
                    }
                    let food = eco.square_food(grid, x, y);
                    if river_in && grid.is_lake(x, y) {
                        assert!(food >= river_food, "{name}: lake {x},{y}");
                    } else if river_in && land <= 3 {
                        mouths += 1;
                        assert!(food >= mouth, "{name}: mouth {x},{y} gives {food:?}");
                    }
                }
            }
        }
    }
    assert!(mouths > 0, "no river mouth in the generated worlds");
}

#[test]
fn a_volcano_gives_production_to_the_cities_of_its_owner_and_the_other_amount_to_the_rest() {
    use f4x_core::map::terrain::TerrainClass;
    use f4x_core::rules::exec::Target;
    for (name, mut w, p, city) in games() {
        let Some(rule) = w.content().rules.config.city.volcano_production else {
            continue;
        };
        let other = w.wizards()[1];
        let at = w.economy().cities_of(p)[0].1;
        let squares: Vec<Position> = w
            .economy()
            .city_area(at)
            .into_iter()
            .filter(|&(s, shared)| {
                let map = w.map().expect("a map");
                !shared
                    && s != at
                    && !map.plane(s.plane).has_river(s.x as i32, s.y as i32)
                    && w.economy().feature_entity_at(s).is_none()
                    && w.units().units_at(s).is_empty()
                    && w.economy()
                        .terrain_class_at(s)
                        .is_some_and(|c| c != TerrainClass::Ocean && !c.is_node())
            })
            .map(|(s, _)| s)
            .take(2)
            .collect();
        assert_eq!(squares.len(), 2, "{name}: two bare squares");
        let grass = w
            .content()
            .terrains
            .first_of_class(TerrainClass::Grassland, at.plane)
            .expect("grassland");
        for (&s, owner) in squares.iter().zip([p, other]) {
            w.scenario_set_terrain(s, grass);
            let spell = SpellId::new(97 /* raise_volcano */);
            w.cheat_learn_spell(owner, spell);
            w.treasury_mut(owner).expect("a treasury").mana = HalfInt::from_int(100_000);
            w.scenario_casting_with(owner, spell, 0, 0);
            w.apply(Command::ResolveCast {
                player: owner,
                target: Target::Tile(s),
            });
            assert_eq!(w.economy().volcano_at(s), Some(owner), "{name}: {s:?}");
        }
        let ctx = w.economy().square_ctx(city).expect("a context");
        let grid = w.map().expect("a map").plane(at.plane);
        let production = |s: Position| {
            w.economy()
                .square_yield(grid, s.x as i32, s.y as i32, false, ctx)
                .production
        };
        assert_eq!(production(squares[0]), rule.owner, "{name}: its own");
        assert_eq!(production(squares[1]), rule.other, "{name}: another's");
    }
}

#[test]
fn the_minerals_in_the_area_of_a_start_count_for_what_each_is_worth() {
    for (name, w, p, _) in games() {
        let (_, at) = w.economy().cities_of(p)[0];
        let features = &w.content().features;
        let grid = w.map().expect("a map").plane(at.plane);
        let area: Vec<Position> = w
            .economy()
            .city_area(at)
            .into_iter()
            .map(|(s, _)| s)
            .collect();
        let by_hand: u32 = area
            .iter()
            .filter_map(|s| grid.mineral(s.x as i32, s.y as i32))
            .map(|f| features.get(f).start_value)
            .sum();
        assert_eq!(w.economy().site_ore_value(at), by_hand, "{name}");
    }
}

#[test]
fn the_survey_of_a_square_reads_what_the_city_on_it_gets() {
    for (name, w, p, city) in games() {
        let at = w.economy().cities_of(p)[0].1;
        let grid = w.map().expect("a map").plane(at.plane);
        let ctx = w.economy().square_ctx(city).expect("a context");
        for (s, shared) in w.economy().city_area(at) {
            let own = w
                .economy()
                .square_yield(grid, s.x as i32, s.y as i32, shared, ctx);
            let site = w.economy().site_square(p, s);
            if shared {
                continue;
            }
            assert_eq!(site.production, own.production, "{name}: {s:?}");
            assert_eq!(site.terrain_food, own.terrain_food, "{name}: {s:?}");
        }
    }
}

#[test]
fn the_mercenary_camp_is_a_mark_that_no_race_builds_and_its_units_come_only_as_mercenaries() {
    for (name, w, _, _) in games() {
        let r = &w.content().rules;
        let camp = building(&w, "mercenary_camp");
        assert!(r.buildings.is_on(camp.num()), "{name}: the camp is on");
        assert!(
            r.buildings.get(camp).races.is_empty(),
            "{name}: built by none"
        );
        let needing: Vec<_> = r
            .units
            .defs()
            .iter()
            .filter(|u| u.requires.contains(&camp))
            .collect();
        assert!(!needing.is_empty(), "{name}: units that need the camp");
        let pool = f4x_core::player::offer::mercenary_pool(r, true, true);
        for u in &needing {
            assert!(u.never_built, "{name}: {} is never built", u.id);
        }
        let refugees: Vec<_> = needing.iter().filter(|u| u.is_settler()).collect();
        assert!(!refugees.is_empty(), "{name}: Refugees");
        for u in refugees {
            assert!(
                pool.iter().any(|p| p.num == u.num),
                "{name}: {} is on offer",
                u.id
            );
        }
        for u in pool {
            assert!(!u.is_settler() || u.never_built, "{name}: {}", u.id);
        }
    }
}

#[test]
fn a_spell_of_units_alone_is_open_to_no_wizard() {
    for (name, w, _, _) in games() {
        let c = w.content();
        let mut found = 0;
        for (_, def) in c
            .rules
            .spells
            .iter()
            .filter(|(id, _)| c.rules.spells.is_on(id.num()))
        {
            if !def.of_units {
                continue;
            }
            found += 1;
            assert!(!c.settings.spell_library.is_open(def), "{name}: {}", def.id);
        }
        assert!(found > 0, "{name}: a spell of units alone");
    }
}

#[test]
fn shadow_strike_adds_a_thrown_attack_of_one_and_a_third_of_the_melee() {
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let at = w.city_position(city).expect("a position");
        let spell = rules
            .spells
            .iter()
            .find(|(_, d)| {
                d.hook_args("unit_effect")
                    .is_some_and(|a| a.iter().any(|x| x == "shadow_strike"))
            })
            .map(|(s, _)| s)
            .expect("the spell");
        for (u, def) in rules.units.iter().filter(|(_, d)| {
            d.kind == f4x_def::rules::UnitKind::Normal && d.stats.contains_key(&Stat::Melee)
        }) {
            let unit = w.spawn_unit(p, at, u);
            let melee = w.units().unit_stat(unit, Stat::Melee);
            let before = w.units().unit_stat(unit, Stat::Thrown);
            w.scenario_enchant_unit(unit, spell, p);
            assert_eq!(
                w.units().unit_stat(unit, Stat::Thrown),
                before + 1 + melee / 3,
                "{name}: {}",
                def.id
            );
            checked += 1;
        }
    }
    assert!(checked > 0);
}

#[test]
fn discipline_gives_more_for_each_level_the_unit_has_reached() {
    for (name, w, _, _) in games() {
        let rules = &w.content().rules;
        let (spell, def) = rules
            .spells
            .iter()
            .find(|(_, d)| {
                d.effects.iter().any(|e| {
                    matches!(
                        e.condition,
                        f4x_def::rules::effects::Condition::LevelAtLeast(_)
                    )
                })
            })
            .expect("a spell with bonuses by level");
        let levels = rules
            .level_paths
            .defs()
            .iter()
            .map(|p| p.level_count())
            .max()
            .unwrap_or(0);
        let mut last = 0;
        for level in 0..levels {
            let now = def.unit_modifiers(spell, level, None).len();
            assert!(
                now >= last,
                "{name}: level {level} gives less than the one before"
            );
            last = now;
        }
        assert!(last > 0, "{name}: the higher levels give something");
        assert!(
            def.unit_modifiers(spell, 0, None).is_empty(),
            "{name}: the first level gives nothing"
        );
    }
}

#[test]
fn what_a_wizard_has_for_every_city_reaches_its_own_or_the_others() {
    use f4x_def::rules::effects::TargetSel;
    for (name, mut w, p, city) in games() {
        let rules = std::sync::Arc::clone(&w.shared_content());
        let mut own = 0;
        let mut theirs = 0;
        for (spell, def) in rules.rules.spells.iter() {
            let aimed = |t: TargetSel| def.effects.iter().filter(|r| r.target == t).count();
            let (mine, others) = (
                aimed(TargetSel::AllOwnCities),
                aimed(TargetSel::AllEnemyCities),
            );
            if mine + others == 0 || !rules.rules.spells.is_on(spell.num()) {
                continue;
            }
            let from = |w: &World| {
                w.economy()
                    .city_modifiers(city)
                    .iter()
                    .filter(|m| m.source == f4x_core::rules::Source::Spell(spell))
                    .count()
            };
            assert_eq!(from(&w), 0, "{name}: {}", def.id);
            if def.reform {
                w.scenario_learn(p, spell);
            } else {
                w.scenario_add_global(p, spell);
            }
            // A rule with a condition reaches only the cities it holds for.
            let always = def
                .effects
                .iter()
                .filter(|r| r.target == TargetSel::AllOwnCities)
                .filter(|r| r.condition == f4x_def::rules::effects::Condition::Always)
                .count();
            assert!(
                (always..=mine).contains(&from(&w)),
                "{name}: {} on the wizard's city",
                def.id
            );
            own += mine;
            theirs += others;
        }
        assert!(own > 0 && theirs > 0, "{name}: {own} {theirs}");
    }
}

#[test]
fn a_reform_with_gifts_gives_them_to_the_units_trained_under_it_and_no_others() {
    use f4x_def::rules::UnitKind;
    let mut tried = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let at = w.city_position(city).expect("a city");
        let race = w.economy().city_race(city).expect("a race");
        let gifts: Vec<_> = rules
            .spells
            .iter()
            .filter(|(_, d)| d.reform)
            .flat_map(|(s, d)| d.trained.iter().map(move |g| (s, g)))
            .collect();
        // Once learned a reform stays: one of its gifts is all a world can show before and after.
        let mut learned = std::collections::BTreeSet::new();
        for (spell, gift) in gifts {
            if learned.contains(&spell) {
                continue;
            }
            let mut inner = gift;
            let mut conditions = Vec::new();
            while let UnitGift::When { condition, gift } = inner {
                conditions.push(condition);
                inner = gift;
            }
            let UnitGift::Grant(a) = *inner else {
                continue;
            };
            let a = Ability::new(a.num());
            let Some(u) = rules.units.iter().map(|(u, _)| u).find(|&u| {
                let d = rules.units.get(u);
                d.race == Some(race)
                    && d.kind == UnitKind::Normal
                    && !d.abilities.contains(&a)
                    && conditions.iter().all(|c| {
                        let facts = f4x_def::rules::facts::Facts {
                            abilities: d.abilities.clone(),
                            kind: Some(d.kind),
                            ..Default::default()
                        };
                        f4x_def::rules::facts::eval(c, &facts)
                    })
                    && !w.economy().costs_a_citizen(u)
            }) else {
                continue;
            };
            for &needed in &rules.units.get(u).requires {
                w.cheat_add_building(city, needed);
            }
            let item = ProductionItem::Unit(u);
            let train = |w: &mut Table| {
                w.apply(Command::SetBuildQueue {
                    city,
                    items: vec![item],
                });
                let before = w.units().units_at(at);
                let cost = w.economy().item_cost(city, item);
                w.apply_production(city, HalfInt::from_int(cost as i32 + 5))
                    .expect("finished");
                w.units()
                    .units_at(at)
                    .into_iter()
                    .find(|e| !before.contains(e))
                    .expect("a new unit")
            };
            if w.economy().can_build(city, item).is_err() {
                continue;
            }
            let plain = train(&mut w);
            w.scenario_learn(p, spell);
            learned.insert(spell);
            let gifted = train(&mut w);
            assert!(
                !w.units().unit_abilities(plain).contains(&a),
                "{name}: {} {a:?}",
                rules.spells.get(spell).id
            );
            assert!(
                w.units().unit_abilities(gifted).contains(&a),
                "{name}: {} {a:?}",
                rules.spells.get(spell).id
            );
            tried += 1;
        }
    }
    assert!(tried > 0);
}

#[test]
fn a_city_emptied_of_illusions_keeps_what_others_laid_on_it() {
    use f4x_core::rules::SpellTarget;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let of = |target: SpellTarget| {
            rules
                .spells
                .iter()
                .find(|(_, d)| {
                    d.target == target && d.duration == f4x_def::rules::Duration::Permanent
                })
                .map(|(s, _)| s)
                .expect("a city enchantment")
        };
        let (mine, theirs) = (of(SpellTarget::OwnCity), of(SpellTarget::EnemyCity));
        let foe = w
            .player_ids()
            .into_iter()
            .find(|&o| o != p && o != f4x_core::player::MONSTERS)
            .expect("another wizard");
        w.scenario_enchant_city(city, mine, p);
        w.scenario_enchant_city(city, theirs, foe);
        // A dispel far stronger than the enchantment, so that only whose it is decides.
        let mut rng = f4x_core::world::rng::GameRng::new(1);
        assert_eq!(
            w.scenario_disillusion(city, foe, u32::MAX / 2, &mut rng),
            1,
            "{name}"
        );
        let left: Vec<_> = w.spells().city_enchantments(city);
        assert!(left.iter().all(|&(s, _)| s != mine), "{name}");
        assert!(left.iter().any(|&(s, _)| s == theirs), "{name}");
    }
}

#[test]
fn a_city_enchantment_shapes_the_units_trained_under_it() {
    let mut tried = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let at = w.city_position(city).expect("a city");
        let race = w.economy().city_race(city).expect("a race");
        let Some((spell, quality)) = rules.spells.iter().find_map(|(s, d)| {
            d.trained.iter().find_map(|g| match g {
                UnitGift::Weapons(q) => Some((s, *q)),
                _ => None,
            })
        }) else {
            continue;
        };
        let Some(u) = rules.units.iter().map(|(u, _)| u).find(|&u| {
            let d = rules.units.get(u);
            d.race == Some(race)
                && d.requires.is_empty()
                && !w.economy().costs_a_citizen(u)
                && w.economy().can_build(city, ProductionItem::Unit(u)).is_ok()
        }) else {
            continue;
        };
        w.scenario_enchant_city(city, spell, p);
        w.apply(Command::SetBuildQueue {
            city,
            items: vec![ProductionItem::Unit(u)],
        });
        let before = w.units().units_at(at);
        let cost = w.economy().item_cost(city, ProductionItem::Unit(u));
        w.apply_production(city, HalfInt::from_int(cost as i32 + 5))
            .expect("finished");
        let made = w
            .units()
            .units_at(at)
            .into_iter()
            .find(|e| !before.contains(e))
            .expect("a new unit");
        let had = w.units().unit_weapon_quality(made);
        assert!(had >= quality, "{name}: {had}");
        tried += 1;
    }
    assert!(tried > 0);
}

#[test]
fn an_enchantment_that_counts_what_a_city_has_gives_more_with_it() {
    use f4x_def::rules::CityCount;
    let mut tried = 0;
    for (name, mut w, p, city) in games() {
        let rules = std::sync::Arc::clone(&w.shared_content());
        for (spell, def) in rules.rules.spells.iter() {
            // One bonus for a building, which the city then has or has not.
            let Some((building, stat, times)) = def.scaled.iter().find_map(|s| match s.per {
                CityCount::Building(b) => Some((b, s.stat, s.times.unwrap_or(1))),
                _ => None,
            }) else {
                continue;
            };
            if !rules.rules.spells.is_on(spell.num()) {
                continue;
            }
            let from = |w: &Table| -> i32 {
                w.economy()
                    .city_modifiers(city)
                    .iter()
                    .filter(|m| m.source == f4x_core::rules::Source::Spell(spell))
                    .filter(|m| m.stat == stat)
                    .filter(|m| m.op == f4x_def::rules::ModOp::Add)
                    .map(|m| m.value.floor())
                    .sum()
            };
            w.scenario_set_building(city, building, false);
            w.scenario_enchant_city(city, spell, p);
            let without = from(&w);
            w.scenario_set_building(city, building, true);
            assert_eq!(from(&w) - without, times, "{name}: {}", def.id);
            w.scenario_set_building(city, building, false);
            tried += 1;
        }
    }
    assert!(tried > 0);
}

#[test]
fn enemies_next_to_a_city_cut_what_it_makes() {
    for (name, mut w, _, city) in games() {
        let squares = w.content().rules.config.city.siege_squares;
        assert!(
            squares.is_some(),
            "{name}: Warlord's cities can be besieged"
        );
        let at = w.city_position(city).expect("a city");
        let near = (at.y.saturating_sub(1)..=at.y + 1)
            .flat_map(|y| [at.x.saturating_sub(1), at.x + 1].map(|x| Position { x, y, ..at }))
            .find(|&s| s != at && w.units().units_at(s).is_empty())
            .expect("a free square by the city");
        let unit = w
            .units()
            .units_at(at)
            .first()
            .and_then(|&u| w.units().unit_def(u).map(|d| d.num))
            .expect("a garrison");
        let unit = w.content().rules.units.id_numbered(unit).expect("its row");
        let free = w.economy().city_economy(city).expect("an economy");
        let sites: Vec<_> = (w.content().features.weighted(
            f4x_core::feature::def::FeatureKind::Encounter,
            w.economy().terrain_class_at(near).expect("a terrain"),
            near.plane,
            0,
        ))
        .into_iter()
        .map(|(f, _)| f)
        .collect();
        if sites
            .iter()
            .any(|&f| w.cheat_add_lair(near, f, false).is_ok())
        {
            let beside = w.economy().city_economy(city).expect("an economy");
            assert_eq!(beside.food, free.food, "{name}: a lair is no siege");
            w.cheat_remove_lair(near);
        }
        w.spawn_unit(f4x_core::player::MONSTERS, near, unit);
        let held = w.economy().city_economy(city).expect("an economy");
        assert!(held.gold < free.gold, "{name}: gold");
    }
}

#[test]
fn a_spell_that_brings_its_own_hero_brings_it_again_only_once_it_has_fallen() {
    for (name, mut w, p, _) in games() {
        let rules = &w.content().rules;
        let (spell, unit) = rules
            .spells
            .iter()
            .filter(|(_, d)| d.only_one)
            .find_map(|(s, d)| {
                d.effects.iter().find_map(|r| match r.effect {
                    Effect::Summon { unit, .. } if rules.units.get(unit).hero.is_some() => {
                        Some((s, unit))
                    }
                    _ => None,
                })
            })
            .expect("a spell with a hero of its own");
        let num = unit.num();
        let serving = |w: &Table| {
            let units = w.units();
            units
                .hero_units(p)
                .into_iter()
                .find(|&u| units.unit_def(u).is_some_and(|d| d.num == num))
        };
        // Its maker: without the retort the hero comes strayed.
        let without = w
            .content()
            .rules
            .hero_templates
            .iter()
            .find_map(|t| Some(t.maker.as_ref()?.strayed.as_ref()?.without))
            .expect("a maker retort");
        let maker = f4x_core::wizard::magic::Retort::new(without.num());
        w.cheat_set_retort(p, maker, true);
        w.cheat_learn_spell(p, spell);
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
        w.scenario_set_casting_skill(p, 500);
        let cast = |w: &mut Table| {
            let events = w.apply(Command::CastSpell {
                player: p,
                spell,
                target: None,
                extra: 0,
            });
            // Overland casting is paid for as the turns end.
            for _ in 0..50 {
                if serving(w).is_some() {
                    return;
                }
                w.end_player_turn(p);
            }
            panic!("{name}: the hero did not come: {events:?}");
        };
        assert_eq!(serving(&w), None, "{name}");
        cast(&mut w);
        assert!(
            w.check_target(p, spell, None).is_err(),
            "{name}: a second one can be called"
        );
        // A hero is one of a kind also when the content does not say so of the spell.
        let shipped = w.content().clone();
        let mut unsaid = shipped.copy_to_change();
        unsaid
            .rules
            .spells
            .by_num_mut(spell.num())
            .expect("the spell")
            .only_one = false;
        unsaid.loaded = None;
        w.set_content(unsaid);
        assert!(
            w.check_target(p, spell, None).is_err(),
            "{name}: the mana would be spent for nothing"
        );
        w.set_content(shipped);
        let hero = serving(&w).expect("the hero");
        assert!(
            w.units().unit_cast(hero).is_some(),
            "{name}: no spell of its wizard's realm"
        );
        w.scenario_set_experience(hero, 40);
        assert!(w.cheat_slay_unit(hero), "{name}");
        assert_eq!(serving(&w), None, "{name}");

        // Resurrection raises it too, and it then counts as called.
        let raising = f4x_core::spell::hero::HeroSummon::Resurrection
            .spell_in(&w.content().rules)
            .expect("a Resurrection spell");
        let kind = w.units().hero_kind(hero).expect("its type");
        assert!(w.units().raisable_heroes(p).contains(&kind), "{name}");
        w.cheat_learn_spell(p, raising);
        let events = w.apply(Command::CastSpell {
            player: p,
            spell: raising,
            target: Some(f4x_core::rules::exec::Target::Hero(kind)),
            extra: 0,
        });
        for _ in 0..50 {
            if serving(&w).is_some() {
                break;
            }
            w.end_player_turn(p);
            if w.wizard(p).and_then(|m| m.casting_paid()).is_some() {
                w.apply(Command::ResolveCast {
                    player: p,
                    target: f4x_core::rules::exec::Target::Hero(kind),
                });
            }
        }
        let back = serving(&w).unwrap_or_else(|| panic!("{name}: not raised: {events:?}"));
        assert_eq!(w.units().hero_xp(back), 40, "{name}");
        assert!(w.check_target(p, spell, None).is_err(), "{name}");
        assert!(w.cheat_slay_unit(back), "{name}");
        cast(&mut w);

        // Each wizard has its own, and both are kept in a save.
        let q = w.wizards()[1];
        w.cheat_set_retort(q, maker, true);
        w.cheat_learn_spell(q, spell);
        w.treasury_mut(q).expect("a treasury").mana = HalfInt::from_int(100_000);
        w.scenario_set_casting_skill(q, 500);
        let theirs = |w: &Table| {
            let units = w.units();
            units
                .hero_units(q)
                .into_iter()
                .any(|u| units.unit_def(u).is_some_and(|d| d.num == num))
        };
        w.apply(Command::CastSpell {
            player: q,
            spell,
            target: None,
            extra: 0,
        });
        for _ in 0..50 {
            if theirs(&w) {
                break;
            }
            w.end_player_turn(q);
        }
        assert!(theirs(&w), "{name}: the second wizard's did not come");
        let saved = w.snapshot().to_text().expect("a save");
        let loaded = Snapshot::from_text(&saved)
            .and_then(|s| s.restore(w.content().clone()))
            .expect("the save loads");
        assert_eq!(
            loaded.snapshot().to_text().expect("a save"),
            saved,
            "{name}"
        );
    }
}

#[test]
fn death_reckoning_wears_down_the_other_side_each_turn() {
    use f4x_battle::battlemagic::field::Field;
    use f4x_def::rules::damage_type::DamageType;
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let reckoning = rules.battle.fields.death_reckoning.expect("its numbers");
        let spell = rules
            .spells
            .iter()
            .find(|(_, d)| Field::of(d) == Some(Field::DeathReckoning))
            .map(|(s, _)| s)
            .expect("the enchantment");
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let kind = rules
            .units
            .iter()
            .find(|(_, d)| d.is_fighter() && !d.is_settler() && d.race.is_some())
            .map(|(u, _)| u)
            .expect("a unit");
        let (first, second) = two_squares_beside(&mut w, city, kind, other);
        let attacker = make_unit(&mut w, p, first, kind);
        let defender = make_unit(&mut w, other, second, kind);
        w.scenario_add_global(p, spell);
        let facts = w.battle_facts(&[attacker], &[defender]).expect("facts");
        let mut built = f4x_battle::battle::Battle::from_facts(&facts);
        let battle = &mut built.battle;
        assert!(
            battle.has_field(f4x_battle::Side::Attacker, Field::DeathReckoning),
            "{name}"
        );
        let target = battle
            .units
            .iter()
            .position(|u| u.side == f4x_battle::Side::Defender)
            .expect("a defender");
        assert!(!battle.units[target].is_immune_to(&[DamageType::Death], rules));
        let before = battle.units[target].damage_kinds;
        battle.turn_effects();
        let after = battle.units[target].damage_kinds;
        let taken = after[1] - before[1];
        assert!(
            (reckoning.least_damage..=reckoning.most_damage).contains(&taken),
            "{name}: {taken}"
        );
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn a_frozen_flier_comes_down_until_it_thaws() {
    use f4x_def::rules::unit_flag::UnitFlag;
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let flier = rules
            .units
            .iter()
            .find(|(_, d)| d.abilities.iter().any(|a| a.num() == 23 /* flying */))
            .map(|(u, _)| u)
            .expect("a flier");
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let (first, second) = two_squares_beside(&mut w, city, flier, other);
        let attacker = make_unit(&mut w, p, first, flier);
        let defender = make_unit(&mut w, other, second, flier);
        let facts = w.battle_facts(&[attacker], &[defender]).expect("facts");
        let mut built = f4x_battle::battle::Battle::from_facts(&facts);
        let unit = &mut built.battle.units[0];
        assert!(unit.flag(UnitFlag::Flies), "{name}");
        unit.freeze(1);
        assert!(!unit.flag(UnitFlag::Flies), "{name}");
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn chaos_embrace_gives_every_chaos_creature_a_doom_gaze() {
    use f4x_def::rules::realm::Realm;
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let Some(embrace) = rules.spells.id_numbered(627 /* chaos_embrace */) else {
            continue;
        };
        let (creature, _) = rules
            .units
            .iter()
            .find(|(_, d)| {
                d.realm == Some(Realm::Chaos)
                    && !d.abilities.iter().any(|a| a.num() == 45 /* doom_gaze */)
            })
            .expect("a chaos creature");
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let (first, second) = two_squares_beside(&mut w, city, creature, other);
        let attacker = make_unit(&mut w, p, first, creature);
        let defender = make_unit(&mut w, other, second, creature);
        let before = w.units().unit_stat(attacker, Stat::Gaze);
        w.scenario_add_global(p, embrace);
        let facts = w.battle_facts(&[attacker], &[defender]).expect("facts");
        let mut built = f4x_battle::battle::Battle::from_facts(&facts);
        let battle = &mut built.battle;
        let (a, d) = battle.melee_fighters(0, 1);
        let mine = a.gaze.expect("the caster's creature gazes");
        let theirs = d.gaze.expect("and so does the rival's");
        assert_eq!(mine.strength, theirs.strength, "{name}");
        assert!(mine.strength > before, "{name}");
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn what_a_global_enchantment_gives_reaches_its_wizards_units_on_the_map_and_no_others() {
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let Some(spell) = rules.spells.id_numbered(620 /* clairvoyance */) else {
            continue;
        };
        let (kind, _) = rules
            .units
            .iter()
            .find(|(_, d)| {
                d.is_fighter()
                    && d.race.is_some()
                    && !d.abilities.iter().any(|a| a.num() == 24 /* forester */)
            })
            .expect("a unit without it");
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let (first, second) = two_squares_beside(&mut w, city, kind, other);
        let mine = make_unit(&mut w, p, first, kind);
        let theirs = make_unit(&mut w, other, second, kind);
        w.scenario_add_global(p, spell);
        let forester = |w: &World, unit| {
            w.units()
                .unit_abilities(unit)
                .iter()
                .any(|a| a.num() == 24 /* forester */)
        };
        assert!(forester(&w, mine), "{name}");
        assert!(!forester(&w, theirs), "{name}");
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn ice_age_slows_the_other_wizards_ships_and_nothing_of_its_own() {
    use f4x_def::rules::MovementType;
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let Some(spell) = rules.spells.id_numbered(303 /* ice_age */) else {
            continue;
        };
        let (ship, _) = rules
            .units
            .iter()
            .find(|(_, d)| d.movement == MovementType::Sailing)
            .expect("a ship");
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let (first, second) = two_squares_beside(&mut w, city, ship, other);
        let mine = make_unit(&mut w, p, first, ship);
        let theirs = make_unit(&mut w, other, second, ship);
        let moves = |w: &World, unit| w.units().unit_max_moves(unit).floor();
        let (own, rival) = (moves(&w, mine), moves(&w, theirs));
        w.scenario_add_global(p, spell);
        assert_eq!(moves(&w, mine), own, "{name}");
        assert!(moves(&w, theirs) < rival, "{name}");
        checked += 1;
    }
    assert!(checked > 0);
}

fn retort_where(w: &World, keep: impl Fn(&RetortDef) -> bool) -> Retort {
    let mut all = w.content().rules.retorts.iter();
    let found = all.find(|(_, d)| keep(d)).expect("such a retort").1;
    Retort::new(found.num)
}

/// The wizard with no retorts and no books.
fn bare(w: &mut World, p: PlayerId) {
    for r in w.wizard(p).expect("a wizard").retorts().clone() {
        w.cheat_set_retort(p, r, false);
    }
    for realm in Realm::ALL {
        w.cheat_set_books(p, realm, 0);
    }
}

#[test]
fn books_make_the_cities_give_more_and_an_administrator_more_still() {
    for (name, mut w, p, city) in games() {
        let rule = w.content().rules.config.city.admin_skill.clone();
        let rule = rule.expect("an administrative skill");
        let admin = retort_where(&w, |d| d.admin_skill.is_some());
        bare(&mut w, p);
        for b in buildings(&w, |_| true) {
            w.scenario_set_building(city, b, true);
        }
        w.scenario_set_citizens(city, 8);
        let books = w.settings().wizards.max_books_per_realm;
        for &(realm, stat) in &rule.gives {
            let made = |w: &World| {
                let e = w.economy().city_economy(city).expect("an economy");
                match stat {
                    Stat::CityGold => e.gold,
                    Stat::CityResearch => HalfInt::from_int(e.research),
                    Stat::CityMana => e.mana,
                    _ => e.production,
                }
            };
            let without = made(&w);
            w.cheat_set_books(p, realm, books);
            let with = made(&w);
            w.cheat_set_retort(p, admin, true);
            let skilled = made(&w);
            assert!(without < with, "{name}: {realm:?} {without:?} {with:?}");
            assert!(with < skilled, "{name}: {realm:?} {with:?} {skilled:?}");
            w.cheat_set_retort(p, admin, false);
            w.cheat_set_books(p, realm, 0);
        }
        let room = |w: &World| w.economy().city_economy(city).expect("an economy").max_size;
        w.cheat_set_books(p, rule.room, books);
        let plain = room(&w);
        w.cheat_set_retort(p, admin, true);
        assert!(room(&w) > plain, "{name}: {plain} citizens");
    }
}

#[test]
fn a_retort_eases_the_penalty_of_distance() {
    for (name, mut w, p, fortress_city) in games() {
        let eases = retort_where(&w, |d| d.admin_skill.is_some());
        bare(&mut w, p);
        let fortress = w.city_position(fortress_city).expect("a place");
        let (width, height) = w.map().map(|m| (m.width(), m.height())).expect("a map");
        let cap = w
            .content()
            .rules
            .config
            .city
            .distance_penalty
            .expect("a penalty");
        let at = (cap.cap as u32..width)
            .flat_map(|dx| (0..height).map(move |dy| (dx, dy)))
            .find_map(|(dx, dy)| site_apart(&w, fortress, dx, dy))
            .expect("a far site");
        let far = w.scenario_found_city(p, at, "Far", None, 8);
        let before = w.economy().remote_penalty(far);
        w.cheat_set_retort(p, eases, true);
        let after = w.economy().remote_penalty(far);
        assert!(after < before && after > 0, "{name}: {before} {after}");
    }
}

#[test]
fn a_patron_is_sure_of_offers_in_their_months() {
    let mut seen = 0;
    for (name, mut w, p, _) in games() {
        let patron = retort_where(&w, |d| d.sure_offers.is_some());
        let sure = w.content().rules.retorts.get(patron).sure_offers.clone();
        let sure = sure.expect("sure offers");
        w.cheat_set_retort(p, patron, true);
        w.set_fame(p, 200);
        let rules = &w.content().rules.config.offer;
        let since = [
            rules.first_turn,
            rules.hero_first_turn,
            rules.item_first_turn,
        ];
        let since = since.into_iter().max().unwrap_or(0);
        for round in since..since + 24 {
            w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(100_000);
            let month = w.content().rules.config.date(round).0 as u8 + 1;
            let offers: Vec<Offer> = w
                .start_player_turn(p, round)
                .into_iter()
                .filter_map(|e| match e {
                    Event::OfferMade { offer, .. } => Some(offer),
                    _ => None,
                })
                .collect();
            let has = |want: fn(&Offer) -> bool| offers.iter().any(want);
            if sure.hero.contains(&month) {
                assert!(has(|o| matches!(o, Offer::Hero { .. })), "{name}: {round}");
                seen += 1;
            }
            if sure.item.contains(&month) {
                assert!(has(|o| matches!(o, Offer::Item { .. })), "{name}: {round}");
            }
            if sure.mercenaries.contains(&month) {
                let came = has(|o| matches!(o, Offer::Mercenaries { .. }));
                assert!(came, "{name}: {round}");
            }
        }
    }
    assert!(seen > 0);
}

#[test]
fn a_patron_pays_no_more_for_a_heros_level() {
    for (name, mut w, p, _) in games() {
        let patron = retort_where(&w, |d| d.hire_level_free);
        bare(&mut w, p);
        let kinds = 0..w.content().rules.hero_templates.len();
        let prices = |w: &World| -> Vec<Option<i32>> {
            let units = w.units();
            let kinds = kinds.clone();
            kinds.map(|k| units.hero_hire_price(p, k)).collect()
        };
        let low = prices(&w);
        let veteran = |w: &mut World, xp: u32| {
            for k in 0..w.content().rules.hero_templates.len() {
                if let Some(hero) = w.units().hero_entity(k) {
                    w.scenario_set_experience(hero, xp);
                }
            }
        };
        veteran(&mut w, 100_000);
        assert_ne!(prices(&w), low, "{name}: a level costs");
        w.cheat_set_retort(p, patron, true);
        let free = prices(&w);
        veteran(&mut w, 0);
        assert_eq!(prices(&w), free, "{name}");
    }
}

#[test]
fn nothing_hands_out_a_retort_that_is_switched_off() {
    for (name, w, ..) in games() {
        let rules = &w.content().rules;
        let off = |r: &Retort| rules.retorts.is_off(r.num());
        assert!(rules.retorts.off_nums().count() > 0, "{name}");
        for (_, def) in rules.wizards.iter() {
            for heroes in [true, false] {
                let given = def.loadout(heroes).1;
                assert!(!given.iter().any(off), "{name}: {}", def.id);
            }
        }
        for (_, def) in rules.spells.iter() {
            assert!(!def.retorts.iter().any(off), "{name}: {}", def.id);
        }
        let scratch = &rules.config.scratch_wizards;
        let options = [&scratch.focused, &scratch.paired]
            .into_iter()
            .flat_map(|s| s.options.iter())
            .flat_map(|o| o.first.into_iter().chain(o.second));
        let listed = scratch.lottery.iter().copied().chain(options);
        for r in listed {
            assert!(!off(&r), "{name}: {r:?} is drawn");
        }
        for &n in &rules.lairs.retort_never {
            assert!(!rules.retorts.is_off(n), "{name}: lair {n}");
        }
        for &(a, b) in rules.lairs.retort_clashes.iter().flatten() {
            assert!(![a, b].iter().any(|&n| rules.retorts.is_off(n)), "{name}");
        }
    }
}

#[test]
fn nothing_is_offered_before_its_first_turn_even_in_a_sure_month() {
    for (name, mut w, p, _) in games() {
        let patron = retort_where(&w, |d| d.sure_offers.is_some());
        w.cheat_set_retort(p, patron, true);
        w.set_fame(p, 200);
        let rules = w.content().rules.config.offer.clone();
        let earliest = [
            rules.first_turn,
            rules.hero_first_turn,
            rules.item_first_turn,
        ];
        let earliest = earliest.into_iter().min().unwrap_or(0);
        for round in 1..earliest {
            w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(100_000);
            let events = w.start_player_turn(p, round);
            let offered = |e: &Event| matches!(e, Event::OfferMade { .. });
            assert!(!events.iter().any(offered), "{name}: {round}");
        }
    }
}

#[test]
fn a_patrons_heroes_wait_at_a_higher_level() {
    let hired = |with: bool| -> Vec<u32> {
        games()
            .into_iter()
            .map(|(name, mut w, p, _)| {
                let patron = retort_where(&w, |d| d.hero_base_levels > 0);
                bare(&mut w, p);
                w.cheat_set_retort(p, patron, with);
                let hero = w.cheat_hire_hero(p, 0, None);
                let hero = hero.unwrap_or_else(|e| panic!("{name}: {e}"));
                w.units().hero_xp(hero)
            })
            .collect()
    };
    let (plain, higher) = (hired(false), hired(true));
    assert!(
        plain.iter().zip(&higher).all(|(a, b)| a < b),
        "{plain:?} {higher:?}"
    );
}

#[test]
fn an_administrator_gets_more_casting_skill_from_the_cities() {
    for (name, mut w, p, city) in games() {
        let admin = retort_where(&w, |d| {
            d.admin_skill.as_ref().is_some_and(|a| a.casting.is_some())
        });
        let realm = w.content().rules.retorts.get(admin).admin_skill.clone();
        let realm = realm.and_then(|a| a.casting).expect("a realm");
        bare(&mut w, p);
        for b in buildings(&w, |_| true) {
            w.scenario_set_building(city, b, true);
        }
        let books = w.settings().wizards.max_books_per_realm;
        w.cheat_set_books(p, realm, books);
        let plain = w.combat_casting_skill(p);
        w.cheat_set_retort(p, admin, true);
        let skilled = w.combat_casting_skill(p);
        assert!(skilled > plain, "{name}: {plain} {skilled}");
    }
}

#[test]
fn a_retort_found_during_the_game_opens_its_spells_where_the_option_is_on() {
    for (on, games) in [(false, games()), (true, games_with_retort_spells())] {
        let mut seen = 0;
        for (name, mut w, p, _) in games {
            let of_retorts: Vec<_> = (w.content().rules.spells.iter())
                .filter(|(_, d)| d.optional && d.needs.is_empty() && !d.primary_only)
                .map(|(id, d)| (id, d.retorts[0]))
                .collect();
            for (spell, retort) in of_retorts {
                bare(&mut w, p);
                w.cheat_forget_spell(p, spell);
                w.cheat_set_retort(p, retort, true);
                w.refill_research(p);
                let opened = w.wizard(p).is_some_and(|w| w.can_research(spell));
                assert_eq!(opened, on, "{name}: {spell:?}");
                seen += 1;
            }
        }
        assert!(seen > 0, "no spell of a retort");
    }
}

#[test]
fn a_spell_that_comes_with_what_it_needs_is_known_without_research() {
    for (name, mut w, p, _) in games_with_retort_spells() {
        let ready: Vec<(SpellId, Vec<Retort>, Vec<SpellId>)> = {
            let spells = &w.content().rules.spells;
            spells
                .iter()
                .filter(|(_, d)| d.known_when_ready)
                .map(|(id, d)| {
                    let needs = d.needs.iter().filter_map(|n| match n {
                        SpellNeed::Known(s) => Some(*s),
                        _ => None,
                    });
                    (id, d.retorts.clone(), needs.collect())
                })
                .collect()
        };
        assert!(!ready.is_empty(), "{name}");
        for (spell, retorts, needs) in ready {
            bare(&mut w, p);
            w.cheat_forget_spell(p, spell);
            w.cheat_set_retort(p, retorts[0], true);
            for &n in &needs {
                w.cheat_learn_spell(p, n);
            }
            w.refill_research(p);
            let wizard = w.wizard(p).expect("a wizard");
            assert!(wizard.knows(spell), "{name}: {spell:?}");
        }
    }
}

/// The offers of a turn for a wizard with this much gold.
fn offers_with(w: &mut Table, p: PlayerId, round: u32, gold: i32) -> Vec<Offer> {
    w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(gold);
    w.start_player_turn(p, round)
        .into_iter()
        .filter_map(|e| match e {
            Event::OfferMade { offer, .. } => Some(offer),
            _ => None,
        })
        .collect()
}

#[test]
fn nobody_is_offered_what_is_dearer_than_the_purse() {
    let mut companies = 0;
    for (name, mut w, p, _) in games() {
        let patron = retort_where(&w, |d| d.sure_offers.is_some());
        w.cheat_set_retort(p, patron, true);
        w.set_fame(p, 200);
        for round in 25..145 {
            let gold = 40 + (round as i32 % 7) * 60;
            for offer in offers_with(&mut w, p, round, gold) {
                assert!(offer.price() <= gold, "{name}: {gold} {offer:?}");
                if let Offer::Mercenaries { count, .. } = offer {
                    assert!(count > 0, "{name}");
                    companies += 1;
                }
            }
        }
    }
    assert!(companies > 0);
}

#[test]
fn a_hero_who_cannot_be_paid_waits_a_level_higher() {
    for (name, mut w, p, _) in games() {
        let patron = retort_where(&w, |d| d.sure_offers.is_some());
        w.cheat_set_retort(p, patron, true);
        w.set_fame(p, 200);
        let january = 25;
        let month = w.content().rules.config.date(january).0;
        assert_eq!(month, 0, "{name}");
        let before = w.wizard(p).expect("a wizard").hero_gains();
        let offers = offers_with(&mut w, p, january, 0);
        // What costs nothing (refugees) is offered to anyone.
        assert!(offers.iter().all(|o| o.price() == 0), "{name}: {offers:?}");
        assert_ne!(
            w.wizard(p).expect("a wizard").hero_gains(),
            before,
            "{name}"
        );
    }
}

#[test]
fn the_computers_bonus_never_takes_mercenaries_over_their_cap() {
    for (name, w, ..) in games() {
        let rules = &w.content().rules.config.offer;
        let cap = rules.mercenary_chance.max.expect("a cap");
        for fame in 0..300 {
            for percent in [100, 200, 400] {
                let chance = mercenary_chance(rules, fame, percent, true);
                assert!(chance <= cap, "{name}: {fame} {percent}");
                assert!(chance >= mercenary_chance(rules, fame, percent, false));
            }
        }
    }
}

/// The spell of the Warlord table that `has` picks out, of each game.
fn the_spell(
    rules: &f4x_core::rules::Rules,
    has: impl Fn(&f4x_def::rules::SpellDef) -> bool,
) -> f4x_core::rules::SpellId {
    rules
        .spells
        .iter()
        .find(|(_, d)| has(d))
        .map(|(s, _)| s)
        .expect("such a spell")
}

#[test]
fn a_mission_gives_its_caster_power_and_weakens_the_citys_defenders_against_them() {
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let spell = the_spell(rules, |d| d.mission.is_some());
        let mission = rules.spells.get(spell).mission.expect("a mission");
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let before = w.economy().mission_power(other);
        w.scenario_enchant_city(city, spell, other);
        assert_eq!(
            w.economy().mission_power(other),
            before + mission.power,
            "{name}"
        );
        assert_eq!(w.economy().mission_power(p), 0, "{name}");
    }
}

#[test]
fn the_power_of_missions_is_power_of_religion_in_the_fortress_city() {
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let spell = the_spell(rules, |d| d.mission.is_some());
        let power = rules.spells.get(spell).mission.expect("a mission").power;
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let home = w.economy().fortress_city(other).expect("a fortress");
        w.scenario_learn(other, spell);
        let mana = |w: &World| w.economy().city_economy(home).expect("an economy").mana;
        let before = mana(&w);
        w.scenario_enchant_city(city, spell, other);
        let devout = w
            .wizard(other)
            .expect("a wizard")
            .stat(rules, Stat::ReligiousPercent, 100);
        assert_eq!(
            mana(&w) - before,
            HalfInt::from_int(power * devout / 100),
            "{name}: devout {devout}"
        );
    }
}

#[test]
fn a_battle_won_while_time_stands_still_counts_its_casts() {
    let time_stop = SpellId::new(79 /* time_stop */);
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let kind = content
            .rules
            .units
            .iter()
            .find(|(_, d)| d.is_fighter() && !d.is_settler() && d.race.is_some())
            .map(|(u, _)| u)
            .expect("a unit");
        let (foe, own) = siege_of(&mut w, p, city, kind);
        let costs = |w: &World| -> i32 {
            let all = content.rules.spells.iter();
            all.map(|(s, _)| w.casting_cost(p, s, false)).sum()
        };
        let fight = |w: &mut Table, casts| {
            let facts = w.battle_facts(&[foe], &[own]).expect("facts");
            let mut b = f4x_battle::battle::Battle::from_facts(&facts).battle;
            b.casts = casts;
            let outcome = b.outcome(&content.rules);
            let roster = f4x_core::battle::world::Roster {
                sources: vec![foe, own],
                lair: None,
                left_out: Vec::new(),
                benched: Vec::new(),
            };
            let mut rng = f4x_core::world::rng::GameRng::new(1);
            w.apply_battle_outcome(&outcome, roster, &mut rng);
        };
        let before = costs(&w);
        fight(&mut w, 5);
        assert_eq!(costs(&w), before, "{name}: time runs");
        w.scenario_add_global(p, time_stop);
        let before = costs(&w);
        fight(&mut w, 5);
        assert!(costs(&w) > before, "{name}: time stands still");
    }
}

#[test]
fn a_siege_takes_what_the_land_adds_to_production_and_not_the_work_of_the_people() {
    let mut checked = 0;
    for (name, mut w, _, city) in games() {
        let at = w.city_position(city).expect("a city");
        let (grass, hills) = {
            use f4x_core::map::terrain::TerrainClass::{Grassland, Hills};
            let terrains = &w.content().terrains;
            let of = |class| terrains.first_of_class(class, at.plane).expect("a terrain");
            (of(Grassland), of(Hills))
        };
        let area = w.economy().city_area(at);
        let kind = w.units().unit_def(w.units().units_at(at)[0]).map(|d| d.num);
        let kind = kind.and_then(|n| w.content().rules.units.id_numbered(n));
        let near = area
            .iter()
            .map(|&(sq, _)| sq)
            .find(|sq| sq.x.abs_diff(at.x) + sq.y.abs_diff(at.y) == 1)
            .expect("a square beside");
        let mut lost = Vec::new();
        for terrain in [grass, hills] {
            for &(sq, _) in &area {
                w.scenario_set_terrain(sq, terrain);
            }
            // A big city, or the share of one square is rounded away.
            let most = w.economy().max_city_size();
            w.cheat_set_citizens(city, most);
            let made = |w: &World| w.economy().city_economy(city).expect("one").production;
            let free = made(&w);
            let foe = w.spawn_unit(f4x_core::player::MONSTERS, near, kind.expect("a kind"));
            lost.push(free - made(&w));
            w.scenario_remove_unit(foe);
        }
        assert_eq!(lost[0], HalfInt::ZERO, "{name}: grass adds nothing");
        assert!(lost[1] > HalfInt::ZERO, "{name}: hills do");
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn a_raised_building_stands_again_until_its_owner_sells_it() {
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let spell = the_spell(rules, |d| d.builds.is_some());
        let building = f4x_core::rules::BuildingId::new(
            rules.spells.get(spell).builds.expect("a building").num(),
        );
        w.scenario_enchant_city(city, spell, p);
        w.scenario_set_building(city, building, false);
        w.end_round();
        assert!(w.city_buildings(city).contains(&building), "{name}: raised");
        w.apply(Command::SellBuilding { city, building });
        w.end_round();
        assert!(!w.city_buildings(city).contains(&building), "{name}: sold");
        assert!(
            w.spells()
                .city_enchantments(city)
                .iter()
                .all(|&(s, _)| s != spell),
            "{name}: the enchantment ends"
        );
    }
}

#[test]
fn a_sentient_creature_learns_by_experience() {
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let spell = the_spell(rules, |d| d.sentient.is_some());
        let creature = rules
            .units
            .iter()
            .find(|(_, d)| d.kind == f4x_core::rules::UnitKind::Summoned && d.level_path.is_none())
            .map(|(u, _)| u)
            .expect("a creature");
        let at = w.city_position(city).expect("a position");
        let unit = make_unit(&mut w, p, at, creature);
        w.scenario_set_experience(unit, u32::MAX);
        assert_eq!(w.units().unit_level(unit), 0, "{name}: no path");
        w.scenario_enchant_unit(unit, spell, p);
        assert!(w.units().unit_level(unit) > 0, "{name}: sentient");
    }
}

#[test]
fn whoever_keeps_clairvoyance_sees_all() {
    use f4x_def::rules::global_effect::GlobalEffect;
    for (name, mut w, p, _) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let spell = the_spell(rules, |d| GlobalEffect::Clairvoyance.is_in(d));
        assert!(!w.sees_all(p), "{name}");
        w.scenario_add_global(p, spell);
        assert!(w.sees_all(p), "{name}");
    }
}

#[test]
fn the_meteors_of_a_kept_spell_all_fall_in_the_turns_it_names() {
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let spell = the_spell(rules, |d| d.meteors.is_some());
        let meteors = rules.spells.get(spell).meteors.expect("meteors");
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let kind = rules
            .units
            .iter()
            .find(|(_, d)| d.is_fighter() && !d.is_settler() && d.race.is_some())
            .map(|(u, _)| u)
            .expect("a unit");
        let (first, second) = two_squares_beside(&mut w, city, kind, other);
        let attacker = make_unit(&mut w, p, first, kind);
        let defender = make_unit(&mut w, other, second, kind);
        w.scenario_add_global(p, spell);
        let facts = w.battle_facts(&[attacker], &[defender]).expect("facts");
        let mut built = f4x_battle::battle::Battle::from_facts(&facts);
        let battle = &mut built.battle;
        for unit in &mut battle.units {
            unit.force(Stat::MaxHp, 1000);
        }
        let mut fallen = 0;
        for turn in 1..=meteors.last_turn + 1 {
            battle.turn = turn;
            fallen += battle
                .turn_effects()
                .iter()
                .filter(|e| matches!(e, f4x_battle::battle::BattleEvent::MeteorStruck { .. }))
                .count() as u32;
        }
        assert_eq!(fallen, meteors.count, "{name}");
    }
}

#[test]
fn a_surge_gives_a_slow_spell_back_before_it_recharges_by_itself() {
    for (name, w, _, _) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let surge = rules.battle.fields.surge_recharge.expect("surge recharge");
        let spell = the_spell(rules, |d| d.meteors.is_some());
        let mut casting =
            f4x_battle::unit::UnitCasting::default().with_cast(Some(f4x_def::rules::UnitCast {
                spell,
                charges: 1,
                recharge: surge.slower_than + 1,
            }));
        casting.abilities[0].left = 0;
        casting.refill_slower_than(surge.slower_than);
        assert_eq!(casting.abilities[0].left, 1, "{name}");
    }
}

#[test]
fn a_burning_spell_of_one_with_the_physics_reform_strikes_its_target_twice() {
    use f4x_battle::battlemagic::caster::SpellAim;
    use f4x_battle::battlemagic::spell::Cast;
    use f4x_battle::battlemagic::spell_type::SpellType;
    use f4x_def::rules::damage_type::DamageType;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let reform = the_spell(rules, |d| d.physical_echo.is_some());
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let kind = rules
            .units
            .iter()
            .find(|(_, d)| d.is_fighter() && !d.is_settler() && d.race.is_some())
            .map(|(u, _)| u)
            .expect("a unit");
        let (first, second) = two_squares_beside(&mut w, city, kind, other);
        let attacker = make_unit(&mut w, p, first, kind);
        let defender = make_unit(&mut w, other, second, kind);
        let facts = w.battle_facts(&[attacker], &[defender]).expect("facts");
        let mut built = f4x_battle::battle::Battle::from_facts(&facts);
        let battle = &mut built.battle;
        for unit in &mut battle.units {
            unit.force(Stat::MaxHp, 1000);
            unit.force(Stat::Defense, 0);
        }
        let target = battle
            .units
            .iter()
            .position(|u| u.side == f4x_battle::Side::Defender)
            .expect("a defender");
        let (spell, def) = rules
            .spells
            .iter()
            .find(|(s, d)| {
                matches!(SpellType::of(*s, d), Some(SpellType::Damage { all: false, types, traits, .. })
                    if types.contains(DamageType::Fire) && !traits.burst && traits.chain == 0)
            })
            .expect("a burning spell");
        let cast = Cast {
            spell,
            def,
            kind: SpellType::of(spell, def).expect("a kind"),
            side: f4x_battle::Side::Attacker,
            player: p,
            aim: SpellAim::Unit(target),
            pool: def.cost as i32,
        };
        let mut plain = battle.clone();
        let once = plain.apply_spell(&cast).len();
        battle.wizards[f4x_battle::Side::Attacker.index()]
            .known
            .push(reform);
        assert_eq!(battle.apply_spell(&cast).len(), 2 * once, "{name}");
    }
}

#[test]
fn an_age_of_ice_turns_the_land_of_others_cities_and_not_of_its_wizards() {
    use f4x_core::map::terrain::TerrainClass;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let spell = the_spell(rules, |d| !d.enemy_scaled.is_empty());
        let at = w.city_position(city).expect("a position");
        let grass = w
            .content()
            .terrains
            .first_of_class(TerrainClass::Grassland, at.plane)
            .expect("grassland");
        let land: Vec<_> = w
            .economy()
            .city_area(at)
            .into_iter()
            .map(|(s, _)| s)
            .collect();
        for &s in &land {
            w.scenario_set_terrain(s, grass);
        }
        let ice = |w: &World| {
            let economy = w.economy();
            land.iter()
                .filter(|&&s| economy.terrain_class_at(s) == Some(TerrainClass::Tundra))
                .count()
        };
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        w.scenario_add_global(other, spell);
        for _ in 0..60 {
            w.end_round();
        }
        assert!(ice(&w) > 0, "{name}");
    }
}

#[test]
fn the_nodes_others_hold_stir_against_a_friend_of_the_wild() {
    for (name, mut w, p, _) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let spell = the_spell(rules, |d| d.wild.is_some());
        w.scenario_add_global(p, spell);
        assert!(w.wild_of(p).is_some(), "{name}");

        let raided = (100..130)
            .flat_map(|round| w.start_round(round))
            .any(|e| matches!(e, f4x_core::world::Event::MonstersRaided { .. }));
        assert!(raided, "{name}");
    }
}

#[test]
fn a_node_with_no_city_of_another_near_it_sends_nobody_out() {
    for (name, mut w, p, _) in games() {
        let content = w.content().clone();
        let spell = the_spell(&content.rules, |d| d.wild.is_some());
        let party = content.rules.config.threat.clocks.node_party;
        let within = party.expect("the setting").city_within;
        w.scenario_add_global(p, spell);
        let nodes: Vec<Position> = w.economy().nodes().into_iter().map(|n| n.pos).collect();
        for round in 100..160 {
            for event in w.start_round(round) {
                let f4x_core::world::Event::MonstersRaided { pos, .. } = event else {
                    continue;
                };
                if !nodes.contains(&pos) {
                    continue;
                }
                let map = w.map().expect("a map");
                let near = w.economy().cities().into_iter().any(|(_, c, at)| {
                    let far = map.plane(at.plane).chebyshev((pos.x, pos.y), (at.x, at.y));
                    c.owner != p && at.plane == pos.plane && far <= within
                });
                assert!(near, "{name}: {pos:?}");
            }
        }
    }
}

#[test]
fn those_aboard_an_engine_ship_are_hidden_from_who_keeps_the_engineering_reform() {
    use f4x_core::rules::MovementType;
    let mut checked = 0;
    for (name, mut w, p, _) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let reform = the_spell(rules, |d| d.hides_passengers.is_some());
        let engine = rules
            .spells
            .get(reform)
            .hides_passengers
            .expect("an engine");
        let gives_engine = the_spell(rules, |d| {
            d.trained
                .iter()
                .any(|g| format!("{g:?}").contains(&format!("Grant({engine:?})")))
        });
        w.scenario_learn(p, gives_engine);
        let (width, height) = w.map().map(|m| (m.width(), m.height())).expect("a map");
        let ships: Vec<_> = rules
            .units
            .iter()
            .filter(|(_, d)| d.movement == MovementType::Sailing && d.race.is_some())
            .collect();
        for (u, def) in ships {
            let site = (0..height)
                .flat_map(|y| (0..width).map(move |x| (x, y)))
                .map(|(x, y)| Position {
                    plane: Plane::Arcanus,
                    x,
                    y,
                })
                .filter(|&at| w.can_found_city(at).is_ok())
                .find(|&at| {
                    w.economy().city_area(at).iter().any(|&(s, _)| {
                        w.economy().terrain_class_at(s)
                            == Some(f4x_core::map::terrain::TerrainClass::Ocean)
                    })
                });
            let Some(at) = site else {
                break;
            };
            let city = w.scenario_found_city(p, at, "Port", def.race, def.min_citizens.max(8));
            for (b, _) in rules.buildings.iter() {
                w.cheat_add_building(city, b);
            }
            let item = ProductionItem::Unit(u);
            if w.economy().can_build(city, item).is_err() {
                continue;
            }
            w.apply(Command::SetBuildQueue {
                city,
                items: vec![item],
            });
            let before = w.units().units_at(at);
            let cost = w.economy().item_cost(city, item);
            if w.apply_production(city, HalfInt::from_int(cost as i32 + 5))
                .is_none()
            {
                continue;
            }
            let Some(ship) = w
                .units()
                .units_at(at)
                .into_iter()
                .find(|e| !before.contains(e))
            else {
                continue;
            };
            if !w.units().unit_abilities(ship).contains(&engine) {
                continue;
            }
            let rider = make_unit(&mut w, p, at, u);
            w.scenario_board(rider, ship);
            assert!(!w.units().unit_is_stealthy(rider), "{name}: not yet known");
            w.scenario_learn(p, reform);
            assert!(w.units().unit_is_stealthy(rider), "{name}: {}", def.id);
            checked += 1;
            break;
        }
    }
    assert!(checked > 0);
}

#[test]
fn a_pact_teaches_the_summoning_of_a_creature_where_the_books_reach_far_enough() {
    use f4x_def::rules::effects::Effect;
    let (mut taught, mut refused) = (0, 0);
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let per = rules
            .spells
            .iter()
            .find_map(|(_, d)| d.pact_tier_books)
            .expect("a pact");
        let at = w.city_position(city).expect("a position");
        for (spell, def) in rules.spells.iter() {
            let Some(unit) = def.effects.iter().find_map(|e| match e.effect {
                Effect::Summon { unit, .. } => Some(unit),
                _ => None,
            }) else {
                continue;
            };
            let Some((kind, _)) = rules.units.iter().find(|(_, d)| d.num == unit.num()) else {
                continue;
            };
            let magic = w.wizard(p).expect("a wizard");
            if magic.known().contains(&spell) {
                continue;
            }
            let needed = def.pact_books.unwrap_or(per * (def.rarity as u32 + 1));
            let reaches = i64::from(magic.books_in(def.realm)) >= i64::from(needed);
            let creature = make_unit(&mut w, p, at, kind);
            w.learn_by_pact(p, creature);
            let knows = w.wizard(p).expect("a wizard").known().contains(&spell);
            assert_eq!(knows, reaches, "{name}: {}", def.id);
            if reaches {
                taught += 1;
            } else {
                refused += 1;
            }
            w.scenario_remove_unit(creature);
        }
    }
    assert!(taught > 0 && refused > 0, "{taught} {refused}");
}

#[test]
fn a_great_spell_of_one_who_masters_the_planet_lets_them_aim_an_earthquake_at_once() {
    use f4x_core::rules::exec::Target;
    use f4x_core::world::Command;
    use f4x_core::world::Event;
    for (name, mut w, p, _) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let mastery = the_spell(rules, |d| d.follow_up.is_some());
        let follow = rules.spells.get(mastery).follow_up.expect("a follow up");
        let aimless = |great: bool| {
            the_spell(rules, |d| {
                d.follow_up.is_none()
                    && d.target == f4x_def::rules::SpellTarget::None
                    && d.duration == f4x_def::rules::Duration::Permanent
                    && d.contexts
                        .contains(&f4x_def::rules::defs::CastContext::Overland)
                    && (d.cost >= follow.cost_at_least) == great
            })
        };
        let other = w.wizards()[1];
        w.declare_war(p, other);
        w.cheat_reveal(p);
        let cast = |w: &mut Table, spell| {
            w.scenario_learn(p, spell);
            w.treasury_mut(p).expect("a treasury").mana =
                f4x_def::half_int::HalfInt::from_int(10_000);
            w.scenario_casting(p, spell, 0);
            let events = w.end_player_turn(p);
            events
                .iter()
                .any(|e| matches!(e, Event::SpellReady { spell, .. } if *spell == follow.spell))
        };
        assert!(!cast(&mut w, mastery), "{name}: not for the mastery itself");
        assert!(!cast(&mut w, aimless(false)), "{name}: a small spell");
        assert!(cast(&mut w, aimless(true)), "{name}: a great one");
        let mana = w.treasury_mut(p).map(|t| t.mana);
        let city = w.economy().cities_of(other)[0].0;
        let events = w.apply(Command::ResolveCast {
            player: p,
            target: Target::City(city),
        });
        let struck = |e: &Event| matches!(e, Event::EarthquakeStruck { .. });
        assert!(events.iter().any(struck), "{name}: {events:?}");
        assert_eq!(
            w.treasury_mut(p).map(|t| t.mana),
            mana,
            "{name}: for nothing"
        );
        let knows = w.wizard(p).expect("a wizard").knows(follow.spell);
        assert!(!knows, "{name}: it is not learned");
    }
}

#[test]
fn a_spell_cast_in_a_battle_while_time_stands_still_makes_the_next_dearer_at_once() {
    use f4x_battle::battlemagic::caster::SpellAim;
    let time_stop = SpellId::new(79 /* time_stop */);
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let (kind, _) = (rules.units.iter())
            .find(|(_, d)| d.is_fighter() && !d.is_settler() && d.race.is_some())
            .expect("a unit");
        let (foe, own) = siege_of(&mut w, p, city, kind);
        for (spell, _) in rules.spells.iter() {
            w.scenario_learn(p, spell);
        }
        for stopped in [false, true] {
            if stopped {
                w.scenario_add_global(p, time_stop);
            }
            let facts = w.battle_facts(&[foe], &[own]).expect("facts");
            let mut b = f4x_battle::battle::Battle::from_facts(&facts).battle;
            let side = b.units[1].side;
            b.active = side;
            let costs = |b: &f4x_battle::battle::Battle| -> Vec<i32> {
                b.magic[side.index()]
                    .spells
                    .iter()
                    .map(|k| k.cost)
                    .collect()
            };
            let before = costs(&b);
            let Some(cast) = b.legal_casts().into_iter().next() else {
                continue;
            };
            let aim: SpellAim = cast.aims[0];
            b.cast(cast.spell, aim, cast.least_mana).expect("a cast");
            let after = costs(&b);
            if !stopped || b.casts == 0 {
                assert_eq!(after, before, "{name}");
                continue;
            }
            assert!(after.iter().sum::<i32>() > before.iter().sum(), "{name}");
            let outcome = b.outcome(rules);
            let roster = f4x_core::battle::world::Roster {
                sources: vec![foe, own],
                lair: None,
                left_out: Vec::new(),
                benched: Vec::new(),
            };
            let mut rng = f4x_core::world::rng::GameRng::new(1);
            let known: Vec<_> = b.magic[side.index()]
                .spells
                .iter()
                .map(|k| k.spell)
                .collect();
            w.apply_battle_outcome(&outcome, roster, &mut rng);
            let later: Vec<i32> = known.iter().map(|&s| w.casting_cost(p, s, true)).collect();
            assert_eq!(after, later, "{name}: as after the battle");
            checked += 1;
        }
    }
    assert!(checked > 0);
}

#[test]
fn a_unit_the_tactician_recalls_leaves_the_battle_to_come_back_whole() {
    use f4x_battle::battlemagic::caster::SpellAim;
    use f4x_battle::battlemagic::spell::Cast;
    use f4x_battle::battlemagic::spell_type::SpellType;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let spell = the_spell(rules, |d| {
            d.hook_args("battle_effect")
                .and_then(|a| a.first())
                .is_some_and(|a| a == "tactical_recall")
        });
        let def = rules.spells.get(spell);
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let kind = rules
            .units
            .iter()
            .find(|(_, d)| d.is_fighter() && !d.is_settler() && d.race.is_some())
            .map(|(u, _)| u)
            .expect("a unit");
        let (first, second) = two_squares_beside(&mut w, city, kind, other);
        let attacker = make_unit(&mut w, p, first, kind);
        let defender = make_unit(&mut w, other, second, kind);
        let facts = w.battle_facts(&[attacker], &[defender]).expect("facts");
        let mut built = f4x_battle::battle::Battle::from_facts(&facts);
        let battle = &mut built.battle;
        let target = battle
            .units
            .iter()
            .position(|u| u.side == f4x_battle::Side::Attacker)
            .expect("an attacker");
        battle.apply_spell(&Cast {
            spell,
            def,
            kind: SpellType::of(spell, def).expect("a kind"),
            side: f4x_battle::Side::Attacker,
            player: p,
            aim: SpellAim::Unit(target),
            pool: def.cost as i32,
        });
        assert!(battle.units[target].mends, "{name}");
        assert!(!battle.units[target].is_active(), "{name}");
    }
}

/// The spell calling a unit into a battle that asks this of its wizard or of the place.
fn summons_with(
    rules: &f4x_core::rules::Rules,
    asks: impl Fn(&f4x_def::rules::MakerNeed) -> bool,
) -> SpellId {
    the_spell(rules, |d| {
        d.summon_gifts.iter().flat_map(|g| &g.needs).any(&asks)
    })
}

/// A battle of two wizards beside the city, on land of this class with this ore on it.
fn battle_on(
    w: &mut Table,
    p: PlayerId,
    city: hecs::Entity,
    class: f4x_core::map::terrain::TerrainClass,
    ore: Option<f4x_def::map::FeatureId>,
) -> f4x_battle::battle::Battle {
    let content = w.content().clone();
    let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
    let kind = content
        .rules
        .units
        .iter()
        .find(|(_, d)| d.is_fighter() && !d.is_settler() && d.race.is_some())
        .map(|(u, _)| u)
        .expect("a unit");
    let (first, second) = two_squares_beside(w, city, kind, other);
    let attacker = make_unit(w, p, first, kind);
    let defender = make_unit(w, other, second, kind);
    let land = content.terrains.first_of_class(class, second.plane);
    w.scenario_set_terrain(second, land.expect("land"));
    let _ = w.cheat_set_feature(second, ore);
    let facts = w.battle_facts(&[attacker], &[defender]).expect("facts");
    for unit in [attacker, defender] {
        w.scenario_remove_unit(unit);
    }
    f4x_battle::battle::Battle::from_facts(&facts).battle
}

/// The unit the spell calls to the square.
fn call_to(
    battle: &mut f4x_battle::battle::Battle,
    p: PlayerId,
    spell: SpellId,
    cell: (i32, i32),
) -> usize {
    use f4x_battle::battlemagic::spell_type::SpellType;
    let content = battle.content.arc();
    let def = content.rules.spells.get(spell);
    let id = battle.units.len();
    battle.apply_spell(&f4x_battle::battlemagic::spell::Cast {
        spell,
        def,
        kind: SpellType::of(spell, def).expect("a kind"),
        side: f4x_battle::Side::Attacker,
        player: p,
        aim: f4x_battle::battlemagic::caster::SpellAim::Tile(cell),
        pool: def.cost as i32,
    });
    id
}

#[test]
fn an_elemental_takes_what_the_ground_and_the_ore_under_it_give() {
    use f4x_core::map::terrain::TerrainClass;
    use f4x_def::rules::{BattleGround, MakerGive, MakerNeed};
    let mut grounds = Vec::new();
    let mut ores = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let spell = summons_with(rules, |n| matches!(n, MakerNeed::Ground(_)));
        let gifts = &rules.spells.get(spell).summon_gifts;
        let all_ores = gifts
            .iter()
            .flat_map(|g| &g.needs)
            .filter_map(|n| match *n {
                MakerNeed::SiteOre(o) => Some(Some(o)),
                _ => None,
            })
            .chain([None]);
        let lands = [
            TerrainClass::Grassland,
            TerrainClass::Forest,
            TerrainClass::Hills,
            TerrainClass::Mountains,
            TerrainClass::Swamp,
            TerrainClass::Desert,
            TerrainClass::Tundra,
        ];
        let sites: Vec<_> = lands
            .iter()
            .map(|&l| (l, None))
            .chain(all_ores.map(|o| (TerrainClass::Hills, o)))
            .collect();
        for (land, ore) in sites {
            let battle = battle_on(&mut w, p, city, land, ore);
            assert_eq!(battle.site_ore, ore, "{name}");
            for cell in battle.free_squares() {
                let ground = battle.map.ground(cell, Some(land));
                if grounds.contains(&(land, ground)) && ore.is_none() {
                    continue;
                }
                let mut battle = battle.clone();
                let id = call_to(&mut battle, p, spell, cell);
                let unit = &battle.units[id];
                let base = rules.units.get(unit.unit_id.expect("a kind"));
                let mut stats = 0;
                for gift in gifts {
                    let met = gift.needs.iter().all(|n| match *n {
                        MakerNeed::Ground(g) => g == ground,
                        MakerNeed::SiteOre(o) => ore == Some(o),
                        _ => false,
                    });
                    match gift.give {
                        MakerGive::Ability(a) if !base.abilities.contains(&a) => {
                            assert_eq!(unit.has(a), met, "{name}: {gift:?} on {ground:?}");
                        }
                        MakerGive::Enchant(s) => assert_eq!(
                            unit.enchantments.contains(&s),
                            met,
                            "{name}: {gift:?} on {ground:?}"
                        ),
                        MakerGive::Weapons(q) if met => assert!(unit.weapon_quality >= q),
                        MakerGive::Stat(..) => stats += usize::from(met),
                        _ => {}
                    }
                }
                let given = unit
                    .sheet()
                    .modifiers
                    .iter()
                    .filter(|m| m.source == f4x_def::rules::stats::Source::Spell(spell))
                    .count();
                assert_eq!(given, stats, "{name}: {ground:?}, {ore:?}");
                grounds.push((land, ground));
                ores += usize::from(ore.is_some());
                if ore.is_some() {
                    break;
                }
            }
        }
    }
    let seen = |g: BattleGround| grounds.iter().any(|&(_, x)| x == g);
    for g in [
        BattleGround::Grass,
        BattleGround::Woods,
        BattleGround::Rocks,
        BattleGround::Swamp,
        BattleGround::Sand,
        BattleGround::Ice,
    ] {
        assert!(seen(g), "no battle has {g:?}: {grounds:?}");
    }
    assert!(ores > 0);
}

#[test]
fn roots_hold_the_enemies_beside_them_that_go_on_the_ground() {
    use f4x_battle::battle::BattleCommand;
    use f4x_def::rules::unit_flag::UnitFlag;
    for (name, mut w, p, city) in games() {
        let class = f4x_core::map::terrain::TerrainClass::Grassland;
        let content = w.content().clone();
        let roots = content
            .rules
            .abilities
            .iter()
            .find(|(_, d)| d.flags.contains(&UnitFlag::TanglesFeet))
            .map(|(a, _)| a)
            .expect("an ability that roots");
        let mut battle = battle_on(&mut w, p, city, class, None);
        let active = battle.active;
        let mover = battle.units.iter().position(|u| u.side == active);
        let holder = battle.units.iter().position(|u| u.side != active);
        let (mover, holder) = (mover.expect("a mover"), holder.expect("a holder"));
        let beside = battle
            .reachable(mover)
            .keys()
            .find(|&c| f4x_battle::map::distance(c, battle.units[mover].cell) == 1)
            .expect("a square beside it");
        battle.units[holder].cell = beside;
        let to = battle.reachable(mover).keys().next().expect("a way");
        battle.units[holder].confer(&content.rules, roots);
        assert!(battle.reachable(mover).is_empty(), "{name}: held");
        assert!(
            battle
                .clone()
                .apply(BattleCommand::Move { unit: mover, to })
                .is_err(),
            "{name}: a held unit moved"
        );
        let mut flying = battle.clone();
        flying.units[mover]
            .sheet_mut()
            .flags
            .insert(UnitFlag::Flies);
        assert!(!flying.reachable(mover).is_empty(), "{name}: a flyer");
        battle.units[holder].side = active;
        assert!(!battle.reachable(mover).is_empty(), "{name}: a friend");
    }
}

#[test]
fn a_storm_turns_the_land_it_names_and_leaves_the_rest_and_the_rivers() {
    use f4x_core::map::terrain::TerrainClass;
    use f4x_core::rules::exec::Target;
    let mut turned = 0;
    for (name, mut w, p, city) in games() {
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
        let content = w.content().clone();
        let rules = &content.rules;
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let kind = rules
            .units
            .iter()
            .find(|(_, d)| d.is_fighter() && !d.is_settler() && d.race.is_some())
            .map(|(u, _)| u)
            .expect("a unit");
        let (at, _) = two_squares_beside(&mut w, city, kind, other);
        let storms: Vec<_> = rules
            .spells
            .iter()
            .filter_map(|(s, d)| Some((s, d.turns_land.clone()?)))
            .collect();
        for (spell, turn) in storms {
            w.cheat_learn_spell(p, spell);
            for (land, river) in [
                (TerrainClass::Grassland, false),
                (TerrainClass::Forest, false),
                (TerrainClass::Swamp, false),
                (TerrainClass::Desert, false),
                (TerrainClass::Hills, false),
                (TerrainClass::Mountains, false),
                (TerrainClass::Grassland, true),
            ] {
                let id = content.terrains.first_of_class(land, at.plane);
                w.scenario_set_terrain(at, id.expect("land"));
                w.cheat_set_river(at, river);
                if w.units().units_at(at).is_empty() {
                    make_unit(&mut w, other, at, kind);
                }
                w.scenario_casting_with(p, spell, 0, 0);
                let events = w.apply(Command::ResolveCast {
                    player: p,
                    target: Target::Tile(at),
                });
                let changes = !river && turn.on.contains(&land);
                let want = if changes { turn.becomes } else { land };
                assert_eq!(
                    w.economy().terrain_class_at(at),
                    Some(want),
                    "{name}: {spell:?} on {land:?}, river {river}: {events:?}"
                );
                turned += usize::from(changes);
            }
            w.cheat_set_river(at, false);
        }
    }
    assert!(turned > 0, "no land was turned");
}

#[test]
fn stasis_never_ends_when_its_caster_keeps_the_enchantment_that_makes_it_last() {
    use f4x_core::rules::exec::Target;
    for (name, mut w, p, city) in games() {
        w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
        let content = w.content().clone();
        let rules = &content.rules;
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        // The unit that breaks free soonest.
        let battle = &rules.battle;
        let kind = rules
            .units
            .iter()
            .filter(|(_, d)| d.is_fighter() && !d.is_settler() && d.race.is_some())
            .filter(|(_, d)| d.kind == f4x_core::rules::UnitKind::Normal)
            .max_by_key(|(_, d)| d.stats.get(&Stat::Resistance).copied())
            .map(|(u, _)| u)
            .expect("a unit");
        let (at, _) = two_squares_beside(&mut w, city, kind, other);
        let spell = the_spell(rules, |d| {
            d.lasting_under.is_some() && d.contexts.contains(&f4x_def::rules::CastContext::Overland)
        });
        let keeper = rules.spells.get(spell).lasting_under.expect("a keeper");
        w.cheat_learn_spell(p, spell);
        let ever_freed = |w: &mut Table| {
            let unit = make_unit(w, other, at, kind);
            w.scenario_casting_with(p, spell, 0, 0);
            w.apply(Command::ResolveCast {
                player: p,
                target: Target::Tile(at),
            });
            assert!(w.unit_in_stasis(unit), "{name}: not held");
            let resistance = w
                .units()
                .unit_resistance_against(unit, Some(Realm::Sorcery));
            assert!(
                battle.resistance_failure_chance(resistance, battle.freeing_modifier) < 1.0,
                "{name}: no unit breaks free"
            );
            let freed = (0..200).any(|_| {
                w.start_player_turn(other, 1);
                !w.unit_in_stasis(unit)
            });
            w.scenario_remove_unit(unit);
            freed
        };
        assert!(ever_freed(&mut w), "{name}: without it a unit breaks free");
        w.scenario_add_global(p, keeper);
        assert!(!ever_freed(&mut w), "{name}: with it none does");
    }
}

#[test]
fn drones_called_to_a_battle_gain_from_what_their_wizard_knows() {
    use f4x_battle::battlemagic::caster::SpellAim;
    use f4x_battle::battlemagic::spell::Cast;
    use f4x_battle::battlemagic::spell_type::SpellType;
    use f4x_def::rules::{MakerGive, MakerNeed};
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let spell = summons_with(rules, |n| matches!(n, MakerNeed::Knows(_)));
        let def = rules.spells.get(spell);
        let (reform, ability) = def
            .summon_gifts
            .iter()
            .find_map(|g| match (g.needs.as_slice(), g.give) {
                ([MakerNeed::Knows(s)], MakerGive::Ability(a)) => Some((*s, a)),
                _ => None,
            })
            .expect("a gift of a reform");
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let kind = rules
            .units
            .iter()
            .find(|(_, d)| d.is_fighter() && !d.is_settler() && d.race.is_some())
            .map(|(u, _)| u)
            .expect("a unit");
        let (first, second) = two_squares_beside(&mut w, city, kind, other);
        let attacker = make_unit(&mut w, p, first, kind);
        let defender = make_unit(&mut w, other, second, kind);
        let facts = w.battle_facts(&[attacker], &[defender]).expect("facts");
        let called = |knows: bool| {
            let mut built = f4x_battle::battle::Battle::from_facts(&facts);
            let battle = &mut built.battle;
            if knows {
                battle.wizards[f4x_battle::Side::Attacker.index()]
                    .known
                    .push(reform);
            }
            let cell = (0..)
                .map(|x| (x, 0))
                .find(|&c| battle.unit_at(c).is_none())
                .expect("a free cell");
            let before = battle.units.len();
            battle.apply_spell(&Cast {
                spell,
                def,
                kind: SpellType::of(spell, def).expect("a kind"),
                side: f4x_battle::Side::Attacker,
                player: p,
                aim: SpellAim::Tile(cell),
                pool: def.cost as i32,
            });
            battle.units[before].has(ability)
        };
        assert!(!called(false), "{name}");
        assert!(called(true), "{name}");
    }
}

#[test]
fn drones_are_fitted_out_from_the_fortress_city() {
    use f4x_battle::battlemagic::caster::SpellAim;
    use f4x_battle::battlemagic::spell::Cast;
    use f4x_battle::battlemagic::spell_type::SpellType;
    use f4x_def::rules::MakerNeed;
    for (name, mut w, p, fortress_city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let spell = summons_with(rules, |n| matches!(n, MakerNeed::FortressSpell(_)));
        let def = rules.spells.get(spell);
        // Every building the gifts ask for, raised in the fortress city.
        let buildings: Vec<_> = def
            .summon_gifts
            .iter()
            .flat_map(|g| g.needs.iter())
            .filter_map(|n| match *n {
                MakerNeed::FortressBuilding(b) => Some(b),
                _ => None,
            })
            .collect();
        w.scenario_learn(p, spell);
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let kind = rules
            .units
            .iter()
            .find(|(_, d)| d.is_fighter() && !d.is_settler() && d.race.is_some())
            .map(|(u, _)| u)
            .expect("a unit");
        let (first, second) = two_squares_beside(&mut w, fortress_city, kind, other);
        let attacker = make_unit(&mut w, p, first, kind);
        let defender = make_unit(&mut w, other, second, kind);
        let called = |w: &f4x_core::world::World| {
            let facts = w.battle_facts(&[attacker], &[defender]).expect("facts");
            let mut built = f4x_battle::battle::Battle::from_facts(&facts);
            let battle = &mut built.battle;
            let cell = (0..)
                .map(|x| (x, 0))
                .find(|&c| battle.unit_at(c).is_none())
                .expect("a free cell");
            let before = battle.units.len();
            battle.apply_spell(&Cast {
                spell,
                def,
                kind: SpellType::of(spell, def).expect("a kind"),
                side: f4x_battle::Side::Attacker,
                player: p,
                aim: SpellAim::Tile(cell),
                pool: def.cost as i32,
            });
            battle.now(before).expect("the drone").resistance()
        };
        let pillar = def
            .summon_gifts
            .iter()
            .flat_map(|g| g.needs.iter())
            .find_map(|n| match *n {
                MakerNeed::FortressSpell(s) if rules.spells.get(s).id == "pillar_of_faith" => {
                    Some(s)
                }
                _ => None,
            })
            .expect("a holy enchantment");
        for &b in &buildings {
            w.scenario_set_building(fortress_city, b, true);
        }
        let without = called(&w);
        w.scenario_enchant_city(fortress_city, pillar, p);
        assert!(called(&w) > without, "{name}");
    }
}

#[test]
fn a_champion_summoned_without_the_maker_retort_may_be_a_strayed_hero() {
    use f4x_core::hero::kind::Class;
    for (name, mut w, p, _) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let (kind, strayed) = rules
            .hero_templates
            .iter()
            .enumerate()
            .find_map(|(k, t)| Some((k, t.maker.as_ref()?.strayed.clone()?)))
            .expect("a hero that may stray");
        let maker = f4x_core::wizard::magic::Retort::new(strayed.without.num());
        w.cheat_set_retort(p, maker, false);
        assert_eq!(
            strayed.summoned_as,
            rules.hero_templates[kind].listed_class()
        );
        assert!(w.units().hero_summonable(p, Class::Champion), "{name}");
        let at = w.summon_circles(p)[0];
        let unit = w
            .scenario_spawn_own_hero(p, at, kind)
            .expect("the strayed hero");
        assert!(w.units().unit_cast(unit).is_none(), "{name}");
        // Its sheet says what it is to its wizard.
        let own = rules.hero_templates[kind].maker.as_ref().expect("a maker");
        assert_eq!(
            w.maker_notes(unit),
            strayed.note.into_iter().collect::<Vec<_>>(),
            "{name}"
        );
        w.cheat_set_retort(p, maker, true);
        assert_eq!(
            w.maker_notes(unit),
            own.note.into_iter().collect::<Vec<_>>(),
            "{name}"
        );
        w.cheat_set_retort(p, maker, false);
        for gift in &strayed.gifts {
            if let f4x_def::rules::MakerGive::Enchant(s) = gift.give {
                assert!(
                    w.units()
                        .unit_enchantments(unit)
                        .iter()
                        .any(|&(e, _)| e == s),
                    "{name}"
                );
            }
        }
    }
}

/// Defense, resistance and hit points of the first attacker, on the map and in a battle.
fn on_map_and_in_battle(w: &World, unit: hecs::Entity, foe: hecs::Entity) -> ([i32; 3], [i32; 3]) {
    use f4x_core::rules::Stat;
    let map = [Stat::Defense, Stat::Resistance, Stat::MaxHp].map(|s| w.units().unit_stat(unit, s));
    let facts = w.battle_facts(&[unit], &[foe]).expect("facts");
    let built = f4x_battle::battle::Battle::from_facts(&facts);
    let u = &built.battle.units[0];
    (map, [u.own_defense, u.own_resistance, u.hits])
}

#[test]
fn a_sentient_creature_has_its_levels_on_the_map_as_in_a_battle() {
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let spell = the_spell(rules, |d| d.sentient.is_some());
        let creature = rules
            .units
            .iter()
            .find(|(_, d)| d.kind == f4x_core::rules::UnitKind::Summoned && d.level_path.is_none())
            .map(|(u, _)| u)
            .expect("a creature");
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let (first, second) = two_squares_beside(&mut w, city, creature, other);
        let unit = make_unit(&mut w, p, first, creature);
        let foe = make_unit(&mut w, other, second, creature);
        w.scenario_enchant_unit(unit, spell, p);
        let green = on_map_and_in_battle(&w, unit, foe);
        w.scenario_set_experience(unit, u32::MAX);
        let trained = on_map_and_in_battle(&w, unit, foe);
        assert_eq!(green.0, green.1, "{name}: without experience");
        assert_eq!(trained.0, trained.1, "{name}: with experience");
        assert_ne!(green.0, trained.0, "{name}: the levels count");
    }
}

#[test]
fn a_standing_spell_does_the_same_to_a_unit_on_the_map_and_in_a_battle() {
    use f4x_core::rules::UnitKind;
    use f4x_def::rules::effects::{Condition, Effect, EffectRule, Trigger};
    use f4x_def::rules::{Duration, RaceId, SpellTarget};
    fn of_battles(c: &Condition) -> bool {
        match c {
            Condition::Fights(_)
            | Condition::InBattle
            | Condition::AtCityOfHomeRace
            | Condition::AtCityOfHeldRace => true,
            Condition::Not(c) => of_battles(c),
            Condition::All(all) | Condition::Any(all) => all.iter().any(of_battles),
            _ => false,
        }
    }
    let of_kinds: [fn(&f4x_core::rules::UnitDef, Option<RaceId>) -> bool; 3] = [
        |d, home| d.is_fighter() && d.kind == UnitKind::Normal && d.race == home,
        |d, home| d.is_fighter() && d.kind == UnitKind::Normal && d.race != home,
        |d, _| d.kind == UnitKind::Summoned,
    ];
    let mut moved = 0;
    for of_kind in of_kinds {
        let worlds = ["warlord", "caster_of_magic"].map(mod_worlds);
        for (name, mut w) in worlds.into_iter().flatten() {
            let content = w.content().clone();
            let rules = &content.rules;
            let (p, other) = (w.wizards()[0], w.wizards()[1]);
            let city = w.economy().cities_of(p)[0].0;
            let home = w.wizard(p).expect("a wizard").capital_race();
            let mut kinds = rules.units.iter().filter(|(_, d)| of_kind(d, home));
            let kind = kinds.next().expect("a unit of the kind").0;
            let (first, second) = two_squares_beside(&mut w, city, kind, other);
            let unit = make_unit(&mut w, p, first, kind);
            let foe = make_unit(&mut w, other, second, kind);
            // One upon the other: the order they come in must not matter either.
            for (spell, def) in rules.spells.iter() {
                let global = def.target == SpellTarget::None && def.duration == Duration::Permanent;
                let mut passive = def.effects.iter().filter(|r| r.when == Trigger::Passive);
                let changes = |r: &EffectRule| matches!(r.effect, Effect::Modify { .. });
                if !(def.reform || global)
                    || !passive.clone().any(changes)
                    || passive.any(|r| of_battles(&r.condition))
                {
                    continue;
                }
                let before =
                    [(unit, foe), (foe, unit)].map(|(u, f)| on_map_and_in_battle(&w, u, f));
                if def.reform {
                    w.cheat_learn_spell(p, spell);
                } else {
                    w.scenario_add_global(p, spell);
                }
                let after = [(unit, foe), (foe, unit)].map(|(u, f)| on_map_and_in_battle(&w, u, f));
                for (map, battle) in after {
                    assert_eq!(map, battle, "{name}: {} on {kind:?}", def.id);
                }
                moved += u32::from(before != after);
            }
        }
    }
    assert!(moved > 0, "some spell changes a unit");
}

#[test]
fn a_spell_on_everyone_elses_units_reaches_who_its_rules_say_in_whosever_battle() {
    use f4x_core::rules::{Stat, UnitKind};
    use f4x_def::rules::effects::{Condition, Effect, TargetSel};
    fn asks_for_a_wizard(c: &Condition) -> bool {
        match c {
            Condition::OfWizard => true,
            Condition::All(all) => all.iter().any(asks_for_a_wizard),
            _ => false,
        }
    }
    let mut tried = 0;
    for (name, mut w) in ["warlord", "caster_of_magic"]
        .map(mod_worlds)
        .into_iter()
        .flatten()
    {
        let content = w.content().clone();
        let rules = &content.rules;
        let wizards = w.wizards();
        let &[caster, victim, ..] = wizards.as_slice() else {
            continue;
        };
        let neutral = w.player_ids().into_iter().find(|&p| w.is_neutral_player(p));
        let neutral = neutral.expect("a neutral player");
        let city = w.economy().cities_of(victim)[0].0;
        let mut kinds = rules
            .units
            .iter()
            .filter(|(_, d)| d.is_fighter() && d.kind == UnitKind::Normal && d.race.is_some());
        let kind = kinds.next().expect("a soldier").0;
        let (first, second) = two_squares_beside(&mut w, city, kind, neutral);
        let of_wizard = make_unit(&mut w, victim, first, kind);
        let of_none = make_unit(&mut w, neutral, second, kind);
        for (spell, def) in rules.spells.iter() {
            let Some((lost, only_wizards)) = def.effects.iter().find_map(|r| match r.effect {
                Effect::Modify {
                    stat: Stat::Resistance,
                    value,
                    ..
                } if r.target == TargetSel::AllOtherUnits => {
                    Some((value.floor(), asks_for_a_wizard(&r.condition)))
                }
                _ => None,
            }) else {
                continue;
            };
            let resistances = |w: &World| {
                [(of_wizard, of_none), (of_none, of_wizard)].map(|(u, foe)| {
                    let (map, battle) = on_map_and_in_battle(w, u, foe);
                    (map[1], battle[1])
                })
            };
            let before = resistances(&w);
            // The caster has no part in the battle, and a second one who keeps it changes nothing more.
            for keeper in wizards.iter().copied().filter(|&p| p != victim) {
                w.scenario_add_global(keeper, spell);
                let after = resistances(&w);
                let less = [true, !only_wizards].map(|hit| if hit { lost } else { 0 });
                for i in 0..2 {
                    let due = (before[i].0 + less[i], before[i].1 + less[i]);
                    assert_eq!(
                        after[i],
                        (due.0.max(0), due.1.max(0)),
                        "{name}: {} of {caster:?}, unit {i}",
                        def.id
                    );
                }
                tried += 1;
            }
        }
    }
    assert!(tried > 0, "no spell of the mods reaches everyone else");
}

#[test]
fn a_supposed_building_gives_what_it_gives_once_built() {
    use f4x_core::city::economy::Supposed;
    let mut told = 0;
    for (name, mut w) in mod_worlds("warlord")
        .into_iter()
        .chain(mod_worlds("caster_of_magic"))
    {
        let p = w.wizards()[0];
        let city = w.economy().cities_of(p)[0].0;
        for b in buildings(&w, |_| true) {
            let idle = Supposed::Producing(city, None);
            let before = w.city_economy_supposing(city, idle);
            let supposed = w.city_economy_supposing(city, Supposed::Building(city, b));
            let alias = w.content().rules.buildings.get(b).id.clone();
            w.cheat_add_building(city, b);
            assert_eq!(
                supposed,
                w.city_economy_supposing(city, idle),
                "{name}: with {alias}"
            );
            told += u32::from(before != supposed);
        }
    }
    assert!(told > 0, "no building changes what a city makes");
}

/// A battle at the wizard's city: a rival's unit beside it and a unit of this kind inside.
fn siege_of(
    w: &mut Table,
    p: PlayerId,
    city: hecs::Entity,
    kind: f4x_core::rules::UnitId,
) -> (hecs::Entity, hecs::Entity) {
    let at = w.city_position(city).expect("a position");
    let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
    let mut place = |owner, pos| {
        let before = w.units().units_at(pos);
        let unit = kind;
        w.apply(Command::CreateUnit { owner, pos, unit });
        let now = w.units().units_at(pos);
        now.into_iter().find(|u| !before.contains(u))
    };
    let beside = [
        (-1, 0),
        (1, 0),
        (0, -1),
        (0, 1),
        (-1, -1),
        (1, 1),
        (-1, 1),
        (1, -1),
    ];
    let foe = beside.into_iter().find_map(|(dx, dy)| {
        let to = Position {
            x: (at.x as i32 + dx) as _,
            y: (at.y as i32 + dy) as _,
            ..at
        };
        place(other, to)
    });
    let own = place(p, at).expect("room in the city");
    (foe.expect("a free square"), own)
}

#[test]
fn sanctified_clergy_go_to_battle_as_creatures_of_life_with_mana_by_their_resistance() {
    use f4x_def::rules::unit_effect::UnitEffect;
    use f4x_def::rules::unit_flag::UnitFlag;
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let (ability, each) = rules
            .config
            .spell_effects
            .sanctified_clergy
            .expect("the clergy cast");
        let sanctify = rules
            .spells
            .iter()
            .find(|(_, d)| UnitEffect::Sanctify.is_in(d))
            .expect("the spell")
            .0;
        let clergy = |d: &f4x_def::rules::UnitDef| {
            d.kind == f4x_def::rules::UnitKind::Normal
                && d.flags.contains(UnitFlag::Purifies)
                && !d.stats.contains_key(&Stat::CasterMana)
                && !d.abilities.contains(&ability)
        };
        let mut kinds = rules.units.iter().filter(|(_, d)| clergy(d));
        let (kind, def) = kinds.next().expect("a cleric");
        let (foe, own) = siege_of(&mut w, p, city, kind);
        let of = |w: &World| {
            let facts = w.battle_facts(&[foe], &[own]).expect("facts");
            let b = f4x_battle::battle::Battle::from_facts(&facts).battle;
            let unit = b
                .units
                .iter()
                .find(|u| u.side == f4x_battle::Side::Defender);
            unit.expect("the cleric").clone()
        };
        let before = of(&w);
        assert_eq!((before.mana, before.realm), (0, None), "{name}");
        w.scenario_enchant_unit(own, sanctify, p);
        let after = of(&w);
        let resistance = def.stats[&Stat::Resistance].floor();
        assert_eq!(after.mana, each * resistance, "{name}: {}", def.id);
        assert_eq!(after.realm, Some(Realm::Life), "{name}: {}", def.id);
        let layman = |d: &f4x_def::rules::UnitDef| {
            d.kind == f4x_def::rules::UnitKind::Normal
                && d.race.is_some()
                && d.is_fighter()
                && !d.is_settler()
                && !d.flags.contains(UnitFlag::Purifies)
                && !d.stats.contains_key(&Stat::CasterMana)
        };
        let mut kinds = rules.units.iter().filter(|(_, d)| layman(d));
        let (kind, def) = kinds.next().expect("a layman");
        let at = w.city_position(city).expect("a position");
        let layman = make_unit(&mut w, p, at, kind);
        w.scenario_enchant_unit(layman, sanctify, p);
        let facts = w.battle_facts(&[foe], &[layman]).expect("facts");
        let b = f4x_battle::battle::Battle::from_facts(&facts).battle;
        let mut units = b.units.iter();
        let unit = units.find(|u| u.side == f4x_battle::Side::Defender);
        let unit = unit.expect("the layman");
        assert_eq!(unit.realm, Some(Realm::Life), "{name}: {}", def.id);
        assert_eq!(unit.mana, 0, "{name}: {} casts nothing", def.id);
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn an_undead_healer_casts_what_the_healing_spell_says_the_undead_cast() {
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let rules = &content.rules;
        let other = |d: &f4x_def::rules::UnitDef| {
            let cast = d
                .cast
                .filter(|_| d.kind == f4x_def::rules::UnitKind::Normal)?;
            Some((cast.spell, rules.spells.get(cast.spell).undead_cast?))
        };
        let mut healers = rules.units.iter();
        let (kind, (spell, undead)) = healers
            .find_map(|(u, d)| Some((u, other(d)?)))
            .expect("a unit whose spell the undead do not cast");
        let (_, unit) = siege_of(&mut w, p, city, kind);
        let now = w.units().unit_cast(unit).expect("it casts");
        assert_eq!(now.spell, spell, "{name}");
        let lust = rules
            .spells
            .iter()
            .find(|(_, d)| f4x_def::rules::unit_effect::UnitEffect::BloodLust.is_in(d))
            .expect("a spell that makes undead")
            .0;
        w.attach_enchantment(f4x_core::rules::exec::Target::Unit(unit), lust, p);
        assert!(w.units().unit_counts_as_undead(unit), "{name}");
        let cast = w.units().unit_cast(unit).expect("it still casts");
        assert_eq!((cast.spell, cast.charges), (undead, now.charges), "{name}");
        checked += 1;
    }
    assert!(checked > 0);
}

/// Every open square of the land: no river, no site, no city.
fn open_land(w: &World) -> Vec<Position> {
    let map = w.map().expect("a map");
    let (width, height) = (map.width(), map.height());
    f4x_core::map::Plane::all()
        .flat_map(|plane| {
            (0..height).flat_map(move |y| (0..width).map(move |x| Position { plane, x, y }))
        })
        .filter(|at| {
            let class = w.economy().terrain_class_at(*at);
            class.is_some_and(|c| c != f4x_core::map::terrain::TerrainClass::Ocean && !c.is_node())
                && w.economy().feature_entity_at(*at).is_none()
                && w.economy().city_at(*at).is_none()
                && !map.plane(at.plane).has_river(at.x as i32, at.y as i32)
        })
        .collect()
}

#[test]
fn the_land_changes_by_itself_as_the_settings_say_and_in_no_other_way() {
    use f4x_def::rules::LandResult;
    const ROUNDS: u32 = 40;
    let (name, w, ..) = games().remove(0);
    let content = w.content().clone();
    let config = &content.rules.config;
    assert!(!config.land_changes.is_empty(), "the mod's land changes");
    for climate in 0..config.climate_level_count() as u8 {
        for change in config.land_changes.iter().filter(|c| !c.volcano) {
            for &class in &change.on {
                let (_, mut w, ..) = games().remove(0);
                w.scenario_change_settings(|s| s.world.climate = climate);
                let land = open_land(&w);
                for &at in &land {
                    let id = content.terrains.first_of_class(class, at.plane);
                    w.scenario_set_terrain(at, id.expect("the land"));
                    if change.corrupted {
                        w.scenario_corrupt(at);
                    }
                }
                w.end_round();
                let changed = |w: &World| {
                    let e = w.economy();
                    let of = |&&at: &&Position| match change.becomes {
                        LandResult::Land(to) => e.terrain_class_at(at) == Some(to),
                        _ => e.volcano_at(at).is_some(),
                    };
                    land.iter().filter(of).count()
                };
                let live = change.climates.is_empty() || change.climates.contains(&climate);
                let at = format!("{name}, climate {climate}: {change:?}");
                for _ in 1..ROUNDS {
                    w.end_round();
                }
                assert_eq!(changed(&w) > 0, live, "{at}");
            }
        }
    }
}

#[test]
fn corrupted_land_stays_corrupted_until_it_is_cleaned() {
    let (_, mut w, ..) = games().remove(0);
    let fades = w
        .content()
        .rules
        .config
        .spell_effects
        .corruption_fade_percent;
    let land = open_land(&w);
    for &at in &land {
        w.scenario_corrupt(at);
    }
    for _ in 0..20 {
        w.end_round();
    }
    let left = land.iter().filter(|&&at| w.is_corrupted(at)).count();
    assert_eq!(left < land.len(), fades > 0);
}

#[test]
fn a_blessing_works_the_land_of_its_city_alone() {
    let mut checked = 0;
    for (nth, (name, w, p, city)) in games().into_iter().enumerate().take(2) {
        let content = w.content().clone();
        let spells = content.rules.spells.iter();
        let mut of_city = spells.filter(|(_, d)| {
            d.target == f4x_def::rules::SpellTarget::OwnCity && !d.land_work.is_empty()
        });
        let (spell, def) = of_city.next().expect("a blessing that works the land");
        let home = w.city_position(city).expect("a position");
        let area: Vec<Position> = w
            .economy()
            .city_area(home)
            .into_iter()
            .map(|a| a.0)
            .collect();
        for work in &def.land_work {
            let (Some(&from), Some(to)) = (work.on.first(), work.becomes) else {
                continue;
            };
            let (_, mut w, ..) = games().remove(nth);
            let land = open_land(&w);
            for &at in &land {
                let id = content.terrains.first_of_class(from, at.plane);
                w.scenario_set_terrain(at, id.expect("the land"));
            }
            w.scenario_enchant_city(city, spell, p);
            for _ in 0..60 {
                w.end_round();
            }
            let now = |at: &Position| w.economy().terrain_class_at(*at);
            let (inside, outside): (Vec<_>, Vec<_>) =
                land.iter().partition(|&at| area.contains(at));
            if inside.is_empty() {
                continue;
            }
            assert!(
                inside.iter().any(|at| now(at) != Some(from)),
                "{name}: {to:?}"
            );
            assert!(
                outside.iter().all(|at| now(at) == Some(from)),
                "{name}: {to:?}"
            );
            checked += 1;
        }
    }
    assert!(checked > 0);
}

#[test]
fn droughts_come_and_go_by_themselves_in_their_climate_alone() {
    let mut seen = 0;
    for (nth, (name, w, _, city)) in games().into_iter().enumerate().take(2) {
        let content = w.content().clone();
        let config = &content.rules.config;
        for curse in &config.climate_curses {
            for climate in 0..config.climate_level_count() as u8 {
                let (_, mut w, ..) = games().remove(nth);
                w.scenario_change_settings(|s| s.world.climate = climate);
                for at in open_land(&w) {
                    let id = content.terrains.first_of_class(curse.land, at.plane);
                    w.scenario_set_terrain(at, id.expect("the land"));
                }
                let (mut turns, mut saved) = ([false; 2], false);
                for turn in 1..curse.from_turn + 200 {
                    w.set_round(turn);
                    w.end_round();
                    let held = w.economy().city_has_enchantment(city, curse.spell);
                    assert!(!held || turn >= curse.from_turn, "{name}: too early");
                    turns[usize::from(held)] |= turn >= curse.from_turn;
                    if held && !saved {
                        saved = true;
                        let again = w.snapshot().restore(content.clone()).expect("it loads");
                        let curses = |w: &World| -> usize {
                            let cities = w.economy().cities();
                            let held = |c| w.economy().city_has_enchantment(c, curse.spell);
                            cities.into_iter().filter(|c| held(c.0)).count()
                        };
                        assert_eq!(curses(&again), curses(&w), "{name}: saved");
                    }
                }
                let dry = curse.climates.contains(&climate);
                assert_eq!(turns[1], dry, "{name}, climate {climate}: a drought");
                assert!(turns[0], "{name}, climate {climate}: a time without one");
                seen += u32::from(dry);
            }
        }
    }
    assert!(seen > 0, "a curse of the climate");
}

/// What every spell costs the wizard on the map and in a battle.
fn prices(w: &World, p: PlayerId) -> Vec<(SpellId, bool, i32)> {
    let spells = w.content().rules.spells.iter();
    spells
        .filter(|(_, d)| !d.fixed_cost)
        .flat_map(|(id, _)| [false, true].map(|b| (id, b, w.casting_cost(p, id, b))))
        .collect()
}

/// Every price moved as the rows of the cause say, `steps` telling how far each row is.
fn prices_moved(
    name: &str,
    w: &World,
    p: PlayerId,
    before: &[(SpellId, bool, i32)],
    steps: impl Fn(&f4x_def::rules::PriceCause) -> i32,
) -> usize {
    let rules = &w.content().rules;
    let mut moved = 0;
    for &(spell, in_battle, was) in before {
        let def = rules.spells.get(spell);
        let rows = rules.config.spell_prices.iter();
        let want = rows
            .filter(|r| r.holds_for(spell, def, in_battle))
            .fold(was, |cost, r| r.of(cost, steps(&r.cause)));
        let is = w.casting_cost(p, spell, in_battle);
        assert_eq!(is, want, "{name}: {} in battle: {in_battle}", def.id);
        moved += usize::from(is != was);
    }
    moved
}

#[test]
fn the_enchantments_that_change_prices_do_so_for_their_keepers_and_the_others_as_the_rules_say() {
    use f4x_def::rules::{KeptBy, PriceCause};
    let content = crate::support::with_mod("warlord");
    let kept: std::collections::BTreeSet<SpellId> = (content.rules.config.spell_prices.iter())
        .filter_map(|r| match r.cause {
            PriceCause::Kept(s, _) => Some(s),
            _ => None,
        })
        .collect();
    assert!(!kept.is_empty());
    for global in kept {
        for (name, mut w, _, _) in games() {
            let wizards = w.wizards();
            let before: Vec<_> = wizards.iter().map(|&q| (q, prices(&w, q))).collect();
            let mut moved = 0;
            for (n, &keeper) in wizards.iter().enumerate() {
                w.scenario_add_global(keeper, global);
                for (q, before) in &before {
                    let keeps = wizards[..=n].contains(q);
                    let copies = n as i32 + 1;
                    moved += prices_moved(&name, &w, *q, before, |cause| match cause {
                        PriceCause::Kept(s, by) if *s == global => match by {
                            KeptBy::Anyone => copies,
                            KeptBy::Payer => copies * i32::from(keeps),
                            KeptBy::Others => copies * i32::from(!keeps),
                        },
                        _ => 0,
                    });
                }
            }
            assert!(moved > 0, "{name}: no price moved");
        }
    }
}

#[test]
fn an_event_makes_the_spells_cheaper_that_its_rows_name() {
    use f4x_def::rules::PriceCause;
    let content = crate::support::with_mod("warlord");
    for row in &content.rules.config.spell_prices {
        let PriceCause::Event(event) = row.cause else {
            continue;
        };
        for (name, mut w, p, _) in games() {
            let before = prices(&w, p);
            w.scenario_start_event(event);
            let moved = prices_moved(&name, &w, p, &before, |cause| {
                i32::from(*cause == PriceCause::Event(event))
            });
            assert!(moved > 0, "{name}: no price moved");
        }
    }
}

#[test]
fn a_world_with_much_land_and_many_wizards_moves_the_prices() {
    use f4x_def::rules::PriceCause;
    let content = crate::support::with_mod("warlord");
    let rows = &content.rules.config.spell_prices;
    let Some((marks, over)) = rows.iter().find_map(|r| match &r.cause {
        PriceCause::World {
            land_from,
            opponents_over,
        } => Some((land_from.clone(), *opponents_over)),
        _ => None,
    }) else {
        panic!("the rules have no such row");
    };
    for (name, mut w, p, _) in games() {
        w.scenario_change_settings(|s| {
            s.basic.land_percent = marks[0] - 1;
            s.basic.opponents = over as u8;
        });
        let before = prices(&w, p);
        for (land, crowd) in [(0, 2), (1, 1), (marks.len(), 1), (marks.len(), 3)] {
            w.scenario_change_settings(|s| {
                s.basic.land_percent = if land == 0 {
                    marks[0] - 1
                } else {
                    marks[land - 1]
                };
                s.basic.opponents = (over + crowd) as u8;
            });
            let moved = prices_moved(&name, &w, p, &before, |cause| match cause {
                PriceCause::World { .. } => (1 + land as i32) * crowd as i32,
                _ => 0,
            });
            assert!(moved > 0, "{name}: no price moved");
        }
    }
}

#[test]
fn each_spell_cast_since_time_stopped_makes_the_next_dearer() {
    use f4x_def::rules::PriceCause;
    let time_stop = SpellId::new(79 /* time_stop */);
    for (name, mut w, p, _) in games() {
        let before = prices(&w, p);
        for casts in 1..4 {
            w.scenario_learn(p, time_stop);
            w.scenario_casting(p, time_stop, 0);
            w.end_player_turn(p);
            assert_eq!(w.time_stopper(), Some(p), "{name}");
            let moved = prices_moved(&name, &w, p, &before, |cause| {
                casts * i32::from(*cause == PriceCause::TimeStopCasts)
            });
            assert!(moved > 0, "{name}: no price moved");
        }
    }
}

#[test]
fn a_storm_on_the_map_strikes_again_for_what_its_wizard_keeps_and_knows() {
    use f4x_core::rules::exec::Target;
    use f4x_def::rules::effects::{Effect, TargetSel};
    const CASTS: u32 = 40;
    let content = crate::support::with_mod("warlord");
    let rules = &content.rules;
    let keeps = the_spell(rules, |d| d.second_strike.is_some());
    let again = rules.spells.get(keeps).second_strike.clone().expect("one");
    let knows = the_spell(rules, |d| d.physical_echo.is_some());
    let falls = |d: &f4x_def::rules::SpellDef| {
        d.effects.iter().any(|e| {
            e.target == TargetSel::UnitsOnChosenSquare && matches!(e.effect, Effect::Damage { .. })
        })
    };
    let storms: Vec<SpellId> = (rules.spells.iter())
        .filter(|(_, d)| falls(d))
        .map(|(s, _)| s)
        .collect();
    assert!(storms.iter().any(|s| again.spells.contains(s)));
    let mut kinds: Vec<(i32, f4x_def::rules::UnitId)> = rules
        .units
        .iter()
        .filter(|(_, d)| d.is_fighter() && !d.is_settler() && d.race.is_some())
        .map(|(u, d)| {
            let of = |stat| d.stats.get(&stat).copied().unwrap_or_default().floor();
            (of(Stat::MaxHp) * of(Stat::Figures), u)
        })
        .collect();
    kinds.sort_by_key(|&(hits, u)| (std::cmp::Reverse(hits), u));
    for storm in storms {
        for (name, mut w, p, city) in games() {
            let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
            let (at, _) = two_squares_beside(&mut w, city, kinds[0].1, other);
            // The hits that a number of casts take, each on a fresh unit.
            let hits = |w: &mut Table, kind| {
                let mut hits = 0;
                for _ in 0..CASTS {
                    let unit = make_unit(w, other, at, kind);
                    let whole = w.units().unit_hits(unit).1;
                    w.scenario_casting_with(p, storm, 0, 0);
                    w.apply(Command::ResolveCast {
                        player: p,
                        target: Target::Tile(at),
                    });
                    if w.units().units_at(at).contains(&unit) {
                        hits += whole - w.units().unit_hits(unit).0;
                        w.scenario_remove_unit(unit);
                    } else {
                        hits += whole;
                    }
                }
                hits
            };
            w.cheat_learn_spell(p, storm);
            // A unit the storm hurts and seldom kills, or a second strike would not show.
            let (kind, once) = kinds
                .iter()
                .map(|&(whole, kind)| (whole, kind, hits(&mut w, kind)))
                .find(|&(whole, _, once)| once > 0 && once * 2 < CASTS * whole.max(0) as u32)
                .map(|(_, kind, once)| (kind, once))
                .unwrap_or_else(|| panic!("{name}: {storm:?} hurts no unit"));
            w.scenario_add_global(p, keeps);
            if again.spells.contains(&storm) {
                assert!(hits(&mut w, kind) > once, "{name}: {storm:?} kept");
            }
            w.scenario_learn(p, knows);
            assert!(hits(&mut w, kind) > once, "{name}: {storm:?} known");
        }
    }
}

#[test]
fn the_keeper_of_time_stop_loses_skill_each_turn_up_to_the_most() {
    let time_stop = SpellId::new(79 /* time_stop */);
    for (name, mut w, p, _) in games() {
        let changes = &w.content().rules.config.spell_effects.changes;
        let (each, most) = changes.time_stop_skill_loss.expect("the setting");
        w.scenario_add_global(p, time_stop);
        assert_eq!(w.time_stopper(), Some(p), "{name}");
        let mut lost = w.time_stop_skill_lost(p);
        assert_eq!(lost, 0, "{name}");
        let own = |w: &World| {
            let wizard = w.wizard(p).expect("a wizard");
            wizard.casting_skill(&w.content().rules)
                + w.overland_building_skill(p)
                + w.difficulty_skill(p)
                - w.overland_skill_lost(p)
        };
        for turn in 1..=most / each + 2 {
            w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(9000);
            w.end_player_turn(p);
            assert_eq!(w.time_stopper(), Some(p), "{name}: turn {turn}");
            let percent = (turn * each).min(most);
            assert_eq!(w.time_stop_skill_lost(p), own(&w) * percent / 100, "{name}");
            lost = lost.max(w.time_stop_skill_lost(p));
        }
        assert!(lost > 0 && lost < own(&w), "{name}: some skill is left");
        let other = w.wizards()[1];
        assert_eq!(w.time_stop_skill_lost(other), 0, "{name}");
    }
}

#[test]
fn hit_points_shared_among_figures_are_the_same_on_the_map_and_in_a_battle() {
    use f4x_core::rules::Stat;
    use f4x_def::rules::effects::Effect;
    for (name, mut w, p, city) in games() {
        let content = w.content().clone();
        let gives = |d: &f4x_def::rules::SpellDef| {
            d.effects.iter().find_map(|r| match r.effect {
                Effect::Modify {
                    stat: Stat::UnitHits,
                    value,
                    ..
                } => Some(value.floor()),
                _ => None,
            })
        };
        let overland = |d: &f4x_def::rules::SpellDef| {
            (d.contexts).contains(&f4x_def::rules::CastContext::Overland)
        };
        let spell = the_spell(&content.rules, |d| gives(d).is_some() && overland(d));
        let hits = gives(content.rules.spells.get(spell)).expect("hit points");
        let mut fighters = content
            .rules
            .units
            .iter()
            .filter(|(_, d)| d.is_fighter() && d.kind == f4x_core::rules::UnitKind::Normal);
        let kind = fighters.next().expect("a fighter").0;
        let other = w.wizards()[1];
        let (first, second) = two_squares_beside(&mut w, city, kind, other);
        let unit = make_unit(&mut w, p, first, kind);
        let foe = make_unit(&mut w, other, second, kind);
        let (before, _) = on_map_and_in_battle(&w, unit, foe);
        let figures = w.units().unit_stat(unit, Stat::Figures);
        w.scenario_enchant_unit(unit, spell, p);
        let (map, battle) = on_map_and_in_battle(&w, unit, foe);
        assert_eq!(map, battle, "{name}");
        assert_eq!(map[2], before[2] + (hits / figures).max(1), "{name}");
    }
}

#[test]
fn incarnation_brings_the_one_unique_hero_the_mod_leaves_on() {
    use f4x_def::rules::HeroClass;
    for m in ["caster_of_magic", "caster_of_magic_2", "warlord"] {
        let content = crate::support::with_mod(m);
        let rules = &content.rules;
        let unique: Vec<usize> = (0..rules.hero_templates.len())
            .filter(|&k| rules.hero_templates[k].class == HeroClass::Unique)
            .collect();
        assert_eq!(unique.len(), 1, "{m}: {unique:?}");
        assert_eq!(f4x_core::spell::hero::torin(rules), Some(unique[0]), "{m}");
        assert!(
            rules
                .units
                .try_get(rules.hero_templates[unique[0]].unit)
                .is_some(),
            "{m}"
        );
    }
}

/// Both wizards raise volcanoes all over the world; only those of the other one turn to forest.
#[test]
fn roots_of_genesis_spares_its_keepers_volcanoes_and_takes_those_of_others() {
    use f4x_core::map::terrain::TerrainClass;
    const ROUNDS: usize = 200;
    const ENOUGH: usize = 5;
    let (name, mut w, p, _) = games().remove(0);
    let other = w.wizards()[1];
    w.scenario_add_global(p, SpellId::new(626 /* roots_of_genesis */));
    for keeper in [p, other] {
        w.scenario_add_global(keeper, SpellId::new(119 /* armageddon */));
    }
    let (mut taken, mut most_own) = (0, 0);
    for _ in 0..ROUNDS {
        let mut owners: std::collections::HashMap<Position, PlayerId> =
            w.economy().volcanoes().into_iter().collect();
        let events = w.end_round();
        owners.extend(events.iter().filter_map(|e| match e {
            Event::VolcanoRaised { player, pos } => Some((*pos, *player)),
            _ => None,
        }));
        most_own = most_own.max(owners.values().filter(|&&o| o == p).count());
        for e in &events {
            let Event::TerrainChanged { pos } = e else {
                continue;
            };
            let forest = w.economy().terrain_class_at(*pos) == Some(TerrainClass::Forest);
            if let Some(&owner) = owners.get(pos).filter(|_| forest) {
                assert_ne!(owner, p, "{name}: {pos:?} was the keeper's own volcano");
                assert_eq!(w.economy().volcano_at(*pos), None, "{name}: {pos:?}");
                taken += 1;
            }
        }
        if taken >= ENOUGH {
            break;
        }
    }
    assert!(
        taken >= ENOUGH,
        "{name}: only {taken} volcanoes turned to forest"
    );
    assert!(most_own > 0, "{name}: the keeper had no volcano to spare");
}

#[test]
fn denouncement_tells_its_own_numbers_against_the_wizard_it_names() {
    use f4x_core::diplomacy::DiplomacyEvent;
    use f4x_core::rules::exec::Target;
    let spell = SpellId::new(357 /* denoucement */);
    for (name, mut w, p, _) in games_with_retort_spells() {
        let victim = w.wizards()[1];
        w.make_contact(p, victim);
        w.make_contact(victim, p);
        let def = w.content().rules.spells.get(spell).clone();
        assert!(def.relation_penalty.is_some() && def.reputation_penalty.is_some());
        w.cheat_learn_spell(p, spell);
        w.scenario_casting_with(p, spell, 0, 0);
        let target = Target::Player(victim);
        let events = w.apply(Command::ResolveCast { player: p, target });
        let told = events.iter().find_map(|e| match e {
            Event::Diplomacy(DiplomacyEvent::Subverted {
                caster,
                target,
                penalty,
                reputation,
            }) => Some((*caster, *target, *penalty, *reputation)),
            _ => None,
        });
        let own = (p, victim, def.relation_penalty, def.reputation_penalty);
        assert_eq!(told, Some(own), "{name}: {events:?}");
    }
}

#[test]
fn a_spell_a_retort_always_offers_is_among_the_choices_until_it_is_known() {
    for (name, mut w, p, _) in games() {
        let outlander = outlander_of(&w);
        let rules = std::sync::Arc::clone(&w.shared_content());
        let offers: Vec<(Retort, Vec<SpellId>)> = (rules.rules.retorts.iter())
            .filter(|(_, d)| !d.always_offered.is_empty())
            .map(|(r, d)| (r, d.always_offered.clone()))
            .collect();
        assert!(!offers.is_empty(), "{name}: a retort that offers a spell");
        for (retort, spells) in offers {
            for (books, retorts) in [
                (one_book(), vec![retort]),
                (Vec::new(), vec![retort, outlander]),
            ] {
                w.init_wizard(p, &books, &retorts, None).expect("a wizard");
                w.world.refill_research(p, &mut w.rng);
                let offered = w.wizard(p).expect("a wizard").candidates();
                for &spell in &spells {
                    let times = offered.iter().filter(|&&s| s == spell).count();
                    assert_eq!(times, 1, "{name}: {retorts:?} is offered {offered:?}");
                }
            }
            w.init_wizard(p, &one_book(), &[], None).expect("a wizard");
            assert!(w.wizard(p).is_some(), "{name}");
        }
    }
}

/// The manual: a Warlord's units "exceed their normal veterancy limit by one level".
#[test]
fn a_retort_that_raises_the_level_raises_it_beyond_what_experience_gives() {
    for (name, mut w, p, city) in games() {
        let rules = std::sync::Arc::clone(&w.shared_content());
        let plus = |d: &RetortDef| {
            (d.effects.iter()).any(|r| {
                matches!(
                    r.effect,
                    Effect::Modify {
                        stat: Stat::UnitLevels,
                        ..
                    }
                )
            })
        };
        let (retort, _) = (rules.rules.retorts.iter())
            .find(|(_, d)| plus(d))
            .expect("a retort that raises levels");
        let (kind, most) = (rules.rules.units.iter())
            .find_map(|(u, d)| {
                let path = rules.rules.level_paths.get(d.level_path?);
                (!path.bonus.is_empty()).then(|| (u, path.levels.clone()))
            })
            .expect("a unit with levels");
        let at = w.city_position(city).expect("a place");
        let unit = w.spawn_unit(p, at, kind);
        let top = most.iter().map(|l| l.xp).max().expect("a level");
        w.scenario_set_experience(unit, top);
        w.init_wizard(p, &one_book(), &[], None).expect("a wizard");
        assert_eq!(w.units().unit_level(unit), most.len() - 1, "{name}");
        w.init_wizard(p, &one_book(), &[retort], None)
            .expect("a wizard");
        assert_eq!(w.units().unit_level(unit), most.len(), "{name}");
    }
}

#[test]
fn a_creature_that_never_roams_guards_lairs_but_leaves_none() {
    use f4x_core::feature::lair::{candidates, roamers};
    let mut kept = 0;
    for (name, w, ..) in games() {
        let content = w.content();
        for realm in f4x_core::rules::Realm::ALL {
            let guards = candidates(content, realm);
            let free = roamers(content, realm);
            for guard in &guards {
                let stays = content.rules.units.get(guard.0).guard.never_roams;
                assert_eq!(free.contains(guard), !stays, "{name}: {guard:?}");
                kept += usize::from(stays);
            }
        }
    }
    assert!(kept > 0, "no creature stays in its lair");
}
