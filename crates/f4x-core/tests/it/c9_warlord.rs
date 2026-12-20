//! Class 9, Warlord's building rules (`mods/warlord`): the building tree's gate, the discounts,
//! the garrison hall and the casting skill buildings give. The numbers are read from the mod.

use f4x_core::city::economy::{CityEconomy, Item};
use f4x_core::city::production::{ProductionError, ProductionItem};
use f4x_core::map::{Plane, Position};
use f4x_core::player::PlayerId;
use f4x_core::rules::effects::Effect;
use f4x_core::rules::{BuildingId, SpellId, Stat};
use f4x_core::wizard::magic::base_casting_skill;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, World};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::{Ability, BuildingDef, Discount, ModOp, Resource, RoomBonus, UnitGift};

use crate::support::mod_worlds;

/// Of the sites a city could stand on, every how many-th is tried for the land a unit needs.
const SITE_STEP: usize = 7;

/// The worlds of the tests, playing Warlord, each with its first wizard and that one's city.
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
        let rules = w.content().rules.clone();
        let wizard = w.wizard(p).expect("a wizard");
        let bonus = wizard.stat(&rules, Stat::CastingSkill, 0);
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

/// What `b` adds to each yield of the city, at its current farmers.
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
    for (name, mut w, _, city) in games() {
        let most = w.economy().max_city_size();
        w.cheat_set_citizens(city, most);
        let hall = building(&w, "builders_hall");
        w.scenario_set_building(city, hall, false);
        let (before, after) = gain(&mut w, city, hall);
        // Production carries the land's percent, so the hall adds at least its own half a worker.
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
        // A computer wizard's difficulty bonus may raise it further.
        assert!(
            after.food - before.food >= HalfInt::from_int(before.max_size as i32),
            "{name}: {before:?} {after:?}"
        );
        // The farm search knows the food the buildings give.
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
        // Its kind of unit gets Stealth.
        let num = w.units().unit_def(unit).expect("a unit").num;
        let mut content = w.content().clone();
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
        // The mod's races have no neutral player in a game made without it.
        w.add_race_players();
        let rules = w.content().rules.clone();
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
            // A city of the race on one site after another, until one has the land and one not.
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
            let mut content = w.content().clone();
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
        // A share that is more than the least, and a least that is more than the share.
        set(
            &mut w,
            Some(RoomBonus {
                percent: 50,
                least: 0,
            }),
        );
        assert_eq!(
            size(&w),
            (plain + plain * 50 / 100).min(w.economy().max_city_size()),
            "{name}"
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
    for (name, mut w, _, _) in games() {
        w.add_race_players();
        let rules = w.content().rules.clone();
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
                                // Weapons from the city's ores may add to it too.
                                assert!(
                                    w.units().unit_stat(made, stat) >= wanted,
                                    "{name}: {} {stat:?} {wanted}",
                                    unit_def.id
                                );
                                shooters += usize::from(needs.is_some());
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
        checked > 0 && cast > 0 && shooters > 0 && granted > 0,
        "{checked} {cast} {shooters} {granted}"
    );
}

#[test]
fn a_spell_that_gives_by_the_ores_gives_the_units_trained_under_it_what_the_veins_make() {
    let (mut with_ore, mut without) = (0, 0);
    for (name, mut w, wizard, _) in games() {
        let rules = w.content().rules.clone();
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
        for (spell, stat, per, divide) in gifts {
            for &at in &sites {
                if w.can_found_city(at).is_err() {
                    continue;
                }
                let city = w.scenario_found_city(wizard, at, "Test", Some(race), 3);
                let veins: i32 = {
                    let map = w.map().expect("a map");
                    w.economy()
                        .city_area(at)
                        .iter()
                        .filter_map(|(p, _)| map.plane(p.plane).mineral(p.x as i32, p.y as i32))
                        .map(|m| {
                            per.iter()
                                .filter(|(f, _)| *f == m)
                                .map(|(_, n)| n)
                                .sum::<i32>()
                        })
                        .sum::<i32>()
                        / divide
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
        let rules = w.content().rules.clone();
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

/// What the rules say a unit costs in a city, in percent of its full cost, worked out from the
/// content: the city's own cut, the unit's cuts, the settlers' cut for each city and the computer's
/// cut, held to the floor, then the ores a unit's cost is left by.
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
    for (name, mut w, _, _) in games() {
        w.add_race_players();
        let rules = w.content().rules.clone();
        let (width, height) = w.map().map(|m| (m.width(), m.height())).expect("a map");
        let mut sites = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .flat_map(|(x, y)| Plane::all().map(move |plane| Position { plane, x, y }))
            .filter(|&at| w.can_found_city(at).is_ok())
            .step_by(SITE_STEP)
            .collect::<Vec<_>>()
            .into_iter();
        for (race, race_def) in rules.races.iter() {
            if race_def.generic_gifts.is_empty() {
                continue;
            }
            let Some(at) = sites.next() else { break };
            let (world, rng) = w.world_and_rng();
            let city = world.found_neutral_city(at, race, rng);
            w.cheat_set_citizens(city, 3);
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
                    Stat::BlockPercent,
                ] {
                    let own = def.stats.get(&stat).map_or(0, |v| v.floor());
                    let changes: Vec<(ModOp, i32)> = meant
                        .iter()
                        .filter_map(|g| match g {
                            UnitGift::Modify {
                                stat: s, op, value, ..
                            } if *s == stat => Some((*op, value.floor())),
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
                        assert_eq!(now, (own + sum).max(0), "{at}");
                    } else if own > 0 {
                        let net: i32 = changes.iter().map(|&(_, v)| v.signum()).sum();
                        assert_eq!(now.cmp(&own), net.cmp(&0), "{at}");
                    }
                }
            }
        }
    }
    assert!(units > 0 && gifts_seen > 0, "{units} {gifts_seen}");
}

#[test]
fn a_unit_starts_at_the_level_its_city_trains_it_to() {
    use f4x_def::rules::effects::Effect;
    let mut checked = 0;
    for (name, mut w, p, city) in games() {
        let rules = w.content().rules.clone();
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
        let rules = w.content().rules.clone();
        let at = w.city_position(city).expect("a position");
        let other = w.wizards().into_iter().find(|&q| q != p).expect("a rival");
        let kind = rules
            .units
            .iter()
            .find(|(_, d)| d.is_fighter() && !d.is_settler() && d.race.is_some())
            .map(|(u, _)| u)
            .expect("a unit");
        // The rival's unit on a free square beside the city, mine inside it.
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
            if spells.is_empty() && def.cover.is_empty() && def.ground.is_empty() && !makes_wall {
                continue;
            }
            for need in def.requires.clone() {
                w.cheat_add_building(city, need);
            }
            w.cheat_add_building(city, b);
            let facts = w.battle_facts(&[attacker], &[defender]).expect("facts");
            let city_facts = facts.ground.city.expect("a city");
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

/// The retorts of the game by their id.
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
        // The Channeler: a cut for what is cast in a battle only.
        let channeler = retort_set(&w, &["channeler"]);
        assert_eq!(channeler.len(), 1, "{name}");
        let mut in_battle = 0;
        for (_, def) in rules.spells.iter() {
            assert_eq!(cut(&channeler, def, false), 0, "{name}: {}", def.id);
            in_battle += cut(&channeler, def, true);
        }
        assert!(in_battle > 0, "{name}: the Channeler's combat cut");
        // The Runemaster: its Arcane spells cost less overland than in a battle, and some
        // other spell is cut overland only.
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
        let rules = w.content().rules.clone();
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
        let rules = w.content().rules.clone();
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
fn a_hero_that_joins_a_wizard_of_higher_offers_comes_a_level_up_at_the_same_price() {
    for (name, mut w, p, _) in games() {
        let rules = w.content().rules.clone();
        let (retort, levels) = rules
            .retorts
            .iter()
            .find_map(|(r, d)| {
                d.effects.iter().find_map(|e| match e.effect {
                    Effect::Modify {
                        stat: Stat::OfferLevels,
                        value,
                        ..
                    } => Some((r, value.floor() as usize)),
                    _ => None,
                })
            })
            .expect("a retort that raises the levels of those who offer");
        w.cheat_set_retort(p, retort, false);
        let price = w.units().hero_hire_price(p, 0).expect("a price");
        w.cheat_set_retort(p, retort, true);
        assert_eq!(w.units().hero_hire_price(p, 0), Some(price), "{name}");
        w.treasury_mut(p).expect("a treasury").gold = HalfInt::from_int(price);
        let hero = w.hire_hero(p, 0).expect("hired");
        assert_eq!(w.units().unit_xp_level(hero), levels, "{name}");
    }
}

#[test]
fn a_spell_of_a_retort_is_researched_by_the_wizards_with_that_retort_and_by_no_one_else() {
    use f4x_core::rules::BOOK_REALMS;
    use f4x_core::wizard::WizardBuild;
    let mut seen = 0;
    for (name, mut w, p, _) in games() {
        let rules = w.content().rules.clone();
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
                let wizard = w.wizard(p).expect("a wizard");
                let may = wizard.researchable().contains(&spell) || wizard.known().contains(&spell);
                assert_eq!(
                    may,
                    def.retorts.contains(&retort)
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

/// A site a city can be founded on at `from_x` squares east of `fortress` and as many rows
/// south as `dy` (on its plane), for the nearest `from_x` at or beyond the given.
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
        // The nearest ring of sites that makes each distance, found by walking away along a row.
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
        // Each resource's lines show what the distance took: that share of what the rest made.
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
        // A wizard that can pay for the Spell of Return stays banished instead of falling.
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

/// The reforms of the mod: spells that are researched and never cast.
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
            // Not a wizard's to research without its retort.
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
            w.scenario_set_building(city, b, true);
            if learned.insert(reform) {
                assert_eq!(from(&w), 0, "{name}: {id} before the reform");
                w.scenario_learn(p, reform);
            }
            assert!(from(&w) > 0, "{name}: {id} after the reform");
            w.scenario_set_building(city, b, false);
            assert_eq!(from(&w), 0, "{name}: {id} gone");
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
                    // What a hero meets whatever its realm.
                    .filter(|e| {
                        matches!(e.condition, f4x_def::rules::effects::Condition::KindIs(_))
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
            // What the reform does to the units of a realm, by the unit's realm.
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
