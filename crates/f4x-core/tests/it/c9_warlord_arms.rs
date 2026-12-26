//! Class 9: how units come by arms and changes under the settings of Warlord.

use f4x_core::map::Position;
use f4x_core::player::PlayerId;
use f4x_core::rules::exec::Target;
use f4x_core::rules::{Ability, BuildingId, SpellId, Stat, UnitId, UnitKind};
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, World};
use f4x_def::half_int::HalfInt;
use f4x_def::map::FeatureId;
use f4x_def::rules::{BuildingDef, BuildingTag, UnitDef, UnitGift};

use crate::support::mod_worlds;

struct Site {
    name: String,
    w: Table,
    p: PlayerId,
    city: hecs::Entity,
    at: Position,
}

fn sites() -> Vec<Site> {
    mod_worlds("warlord")
        .into_iter()
        .map(|(name, w)| {
            let p = w.wizards()[0];
            let (city, at) = w.economy().cities_of(p)[0];
            Site {
                name,
                w,
                p,
                city,
                at,
            }
        })
        .collect()
}

fn unit_kind(w: &World, keep: impl Fn(&UnitDef) -> bool) -> UnitId {
    let mut all = w.content().rules.units.iter();
    let found = all.find(|(_, d)| d.is_fighter() && !d.is_settler() && keep(d));
    found.expect("a unit of the kind").0
}

fn buildings(w: &World, keep: impl Fn(&BuildingDef) -> bool) -> Vec<BuildingId> {
    let all = w.content().rules.buildings.iter();
    all.filter(|(_, d)| keep(d)).map(|(b, _)| b).collect()
}

/// Puts the ore beside the city, and takes every other from the land around.
fn only_ore(w: &mut World, at: Position, ore: Option<FeatureId>) {
    let size = w.map().expect("a map").plane(at.plane).size();
    let far = 4;
    for x in 0..=2 * far {
        for y in 0..=2 * far {
            let square = Position {
                x: (at.x + size.width + x - far) % size.width,
                y: (at.y + y).saturating_sub(far).min(size.height - 1),
                ..at
            };
            if square != at {
                w.cheat_set_feature(square, None);
            }
        }
    }
    let beside = Position {
        x: (at.x + 1) % size.width,
        ..at
    };
    if ore.is_some() {
        assert!(w.cheat_set_feature(beside, ore));
    }
}

fn finest_ore(w: &World) -> (FeatureId, u8) {
    let ores = w.content().features.iter().map(|(id, f)| (id, f.weapons));
    ores.max_by_key(|&(_, q)| q).expect("an ore")
}

#[test]
fn a_building_that_arms_its_garrison_gives_it_what_the_smiths_give_new_units() {
    let mut checked = 0;
    for Site {
        name,
        mut w,
        p,
        city,
        at,
    } in sites()
    {
        let (ore, quality) = finest_ore(&w);
        only_ore(&mut w, at, Some(ore));
        let kind = unit_kind(&w, |d| d.kind == UnitKind::Normal && d.race.is_some());
        let hired = w.spawn_unit(p, at, kind);
        let beast = unit_kind(&w, |d| d.kind == UnitKind::Summoned);
        let beast = w.spawn_unit(p, at, beast);
        let smith = buildings(&w, |d| d.tags.contains(&BuildingTag::Weapons))[0];
        let armory = buildings(&w, |d| d.arms_garrison)[0];
        w.scenario_set_building(city, armory, true);
        w.scenario_set_building(city, smith, false);
        w.start_player_turn(p, 2);
        assert_eq!(w.units().unit_weapon_quality(hired), 0, "{name}: no smith");
        w.scenario_set_building(city, smith, true);
        w.scenario_set_building(city, armory, false);
        w.start_player_turn(p, 2);
        assert_eq!(w.units().unit_weapon_quality(hired), 0, "{name}: no armory");
        w.scenario_set_building(city, armory, true);
        w.start_player_turn(p, 2);
        assert_eq!(w.units().unit_weapon_quality(hired), quality, "{name}");
        assert_eq!(w.units().unit_weapon_quality(beast), 0, "{name}: a beast");
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn a_smith_better_by_one_makes_the_next_arms_and_armor_beyond_the_finest() {
    for Site {
        name,
        mut w,
        p,
        city,
        at,
    } in sites()
    {
        let smith = buildings(&w, |d| d.tags.contains(&BuildingTag::Weapons))[0];
        let armory = buildings(&w, |d| d.arms_garrison)[0];
        let better = buildings(&w, |d| d.trained.contains(&UnitGift::BetterWeapons(1)))[0];
        for b in [smith, armory, better] {
            w.scenario_set_building(city, b, true);
        }
        let kind = unit_kind(&w, |d| d.kind == UnitKind::Normal && d.race.is_some());
        only_ore(&mut w, at, None);
        let plain = w.spawn_unit(p, at, kind);
        w.start_player_turn(p, 2);
        assert_eq!(
            w.units().unit_weapon_quality(plain),
            2,
            "{name}: magic and one"
        );
        let beyond = w.content().rules.battle.armor_beyond_weapons;
        let beyond = Ability::new(beyond.expect("the setting").num());
        assert!(!w.units().unit_has_ability(plain, beyond), "{name}");
        let (ore, quality) = finest_ore(&w);
        only_ore(&mut w, at, Some(ore));
        w.start_player_turn(p, 2);
        assert_eq!(w.units().unit_weapon_quality(plain), quality, "{name}");
        assert!(w.units().unit_has_ability(plain, beyond), "{name}");
    }
}

#[test]
fn a_building_that_trains_its_garrison_gives_its_gifts_once() {
    for Site {
        name,
        mut w,
        p,
        city,
        at,
    } in sites()
    {
        let school = buildings(&w, |d| d.trains_garrison)[0];
        let content = w.content().clone();
        let kinds = content.rules.units.iter().filter(|(_, d)| {
            d.kind == UnitKind::Normal && d.is_fighter() && d.stat(Stat::Ranged) > 0.0
        });
        let units: Vec<hecs::Entity> = kinds.map(|(k, _)| w.spawn_unit(p, at, k)).collect();
        let all = |w: &World| -> Vec<_> {
            let view = w.units();
            let stats =
                |u| [Stat::Ranged, Stat::Thrown, Stat::Poison].map(|s| view.unit_stat(u, s));
            let sheet = |&u: &hecs::Entity| (view.unit_abilities(u).len(), stats(u));
            units.iter().map(sheet).collect()
        };
        let bare = all(&w);
        w.start_player_turn(p, 2);
        assert_eq!(all(&w), bare, "{name}: no school yet");
        w.scenario_set_building(city, school, true);
        w.start_player_turn(p, 2);
        let taught = all(&w);
        assert_ne!(taught, bare, "{name}: nobody learned");
        w.start_player_turn(p, 2);
        assert_eq!(all(&w), taught, "{name}: taught twice");
    }
}

#[test]
fn an_ability_with_moves_on_the_map_leaves_the_battle_as_it_is() {
    for Site {
        name, mut w, p, at, ..
    } in sites()
    {
        let content = w.content().clone();
        let mut abilities = content.rules.abilities.iter();
        let (id, def) = abilities
            .find(|(_, d)| d.map_moves > HalfInt::ZERO)
            .expect("an ability");
        let kind = unit_kind(&w, |d| d.kind == UnitKind::Normal && d.race.is_some());
        let unit = w.spawn_unit(p, at, kind);
        let (map, field) = (w.units().unit_max_moves(unit), w.units().unit_moves(unit));
        w.grant_temp_ability(Target::Unit(unit), Ability::new(id.num()));
        assert_eq!(
            w.units().unit_max_moves(unit),
            map + def.map_moves,
            "{name}"
        );
        assert_eq!(w.units().unit_moves(unit), field, "{name}");
    }
}

#[test]
fn channels_give_every_change_under_the_enchantment_the_settings_name() {
    let mut full = 0;
    for Site {
        name, mut w, p, at, ..
    } in sites()
    {
        let content = w.content().clone();
        let rules = &content.rules.config.abilities.mutation;
        let keeps = rules.every_change_under.expect("the setting");
        let markers = [rules.armor_marker, rules.wings_marker, rules.breath_marker];
        let had = |w: &World, u| {
            let has =
                |m: &f4x_def::rules::Id<_>| w.units().unit_has_ability(u, Ability::new(m.num()));
            markers.iter().filter(|m| has(m)).count()
        };
        let kind = unit_kind(&w, |d| d.kind == UnitKind::Normal && d.race.is_some());
        let channels = SpellId::new(92 /* chaos_channels */);
        let one = w.spawn_unit(p, at, kind);
        let all = w.spawn_unit(p, at, kind);
        for (unit, keeping, changes) in [(one, false, 1), (all, true, markers.len())] {
            if keeping {
                w.scenario_add_global(p, keeps);
            }
            w.cheat_learn_spell(p, channels);
            w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
            w.scenario_casting_with(p, channels, 0, 0);
            let target = Target::Unit(unit);
            let before = w.units().unit_stat(unit, Stat::Defense);
            w.apply(Command::ResolveCast { player: p, target });
            assert_eq!(had(&w, unit), changes, "{name}: keeping {keeping}");
            let gained = w.units().unit_stat(unit, Stat::Defense) - before;
            assert!(gained <= rules.armor_defense, "{name}: armor twice");
        }
        full += 1;
    }
    assert!(full > 0);
}

#[test]
fn a_reform_that_rearms_hands_out_what_the_buildings_retrain_with_shared_minerals() {
    for Site {
        name,
        mut w,
        p,
        city,
        at,
    } in sites()
    {
        let content = w.content().clone();
        let rules = &content.rules;
        let spells = |keep: &dyn Fn(&f4x_def::rules::SpellDef) -> bool| -> Vec<SpellId> {
            let all = rules.spells.iter().filter(|(_, d)| keep(d));
            all.map(|(s, _)| s).collect()
        };
        let rearms = spells(&|d| d.each_turn.contains(&UnitGift::Rearm))[0];
        let kind = unit_kind(&w, |d| d.kind == UnitKind::Normal && d.race.is_some());
        let unit = w.spawn_unit(p, at, kind);
        let teachers = buildings(&w, |d| {
            let grants = |g: &UnitGift| matches!(g, UnitGift::Grant(_));
            d.retrains.iter().any(grants)
        });
        let mut gifts = Vec::new();
        for &b in &teachers {
            w.scenario_set_building(city, b, true);
            for g in &rules.buildings.get(b).retrains {
                if let UnitGift::Grant(a) = g {
                    gifts.push(Ability::new(a.num()));
                }
            }
        }
        assert!(!gifts.is_empty(), "nothing is retrained");
        w.scenario_learn(p, rearms);
        w.start_player_turn(p, 2);
        let has = |w: &World, a: &Ability| w.units().unit_has_ability(unit, *a);
        assert!(!gifts.iter().any(|a| has(&w, a)), "{name}: not shared yet");
        for s in spells(&|d| {
            d.reform && (d.effects.iter()).any(|r| format!("{r:?}").contains("SharesMinerals"))
        }) {
            w.scenario_learn(p, s);
        }
        w.start_player_turn(p, 2);
        for a in &gifts {
            assert!(has(&w, a), "{name}: {a:?}");
        }
    }
}

#[test]
fn a_volcano_near_a_city_of_its_caster_has_a_second_chance_of_a_mineral() {
    let tries = 300;
    let mut found = [0; 2];
    let mut wanted = [0; 2];
    for Site {
        name, mut w, p, at, ..
    } in sites()
    {
        let content = w.content().clone();
        let effects = &content.rules.config.spell_effects;
        let draw = effects.changes.volcano_near_city.as_ref();
        let draw = draw.expect("the setting");
        let first = effects.mineral_percent as i32;
        let shares: u32 = draw.ores.iter().map(|o| o.1).sum();
        let second = (shares * 100 / draw.out_of) as i32;
        let level = content
            .terrains
            .first_of_class(f4x_def::map::TerrainClass::Grassland, at.plane);
        let level = level.expect("a grassland");
        let far = |w: &World, q: Position| {
            let grid = w.map().expect("a map").plane(at.plane);
            let near = |c: Position| {
                c.plane == q.plane && grid.chebyshev((c.x, c.y), (q.x, q.y)) <= draw.squares
            };
            !w.economy().cities_of(p).iter().any(|&(_, c)| near(c))
        };
        let size = w.map().expect("a map").plane(at.plane).size();
        let squares: Vec<Position> = (0..size.height)
            .flat_map(|y| (0..size.width).map(move |x| Position { x, y, ..at }))
            .collect();
        for (i, near) in [(0, true), (1, false)] {
            let mut target = None;
            for &q in &squares {
                if far(&w, q) != near && q != at && target.is_none() {
                    let grid = w.map().expect("a map").plane(at.plane);
                    let old = grid.get(q.x as i32, q.y as i32).expect("a terrain");
                    w.cheat_set_terrain(q, level);
                    if w.check_raise_volcano(q).is_ok() {
                        target = Some(q);
                    } else {
                        w.cheat_set_terrain(q, old);
                    }
                }
            }
            let q = target.unwrap_or_else(|| panic!("{name}: no square"));
            let raise = SpellId::new(97 /* raise_volcano */);
            w.cheat_learn_spell(p, raise);
            for _ in 0..tries {
                w.cheat_set_feature(q, None);
                w.cheat_set_terrain(q, level);
                w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
                w.scenario_casting_with(p, raise, 0, 0);
                let target = Target::Tile(q);
                w.apply(Command::ResolveCast { player: p, target });
                assert_eq!(w.economy().volcano_at(q), Some(p), "{name}: no volcano");
                let grid = w.map().expect("a map").plane(at.plane);
                found[i] += i32::from(grid.mineral(q.x as i32, q.y as i32).is_some());
            }
            let chance = if near {
                first + (100 - first) * second / 100
            } else {
                first
            };
            wanted[i] += tries * chance / 100;
        }
    }
    for i in 0..2 {
        let slack = 4 * f64::from(wanted[i]).sqrt() as i32 + 2;
        assert!(
            (found[i] - wanted[i]).abs() <= slack,
            "{found:?} {wanted:?}"
        );
    }
}

#[test]
fn a_warp_does_all_its_harms_under_the_enchantment_the_settings_name() {
    let warp = SpellId::new(88 /* warp_creature */);
    let mut harms = Vec::new();
    for Site {
        name, mut w, p, at, ..
    } in sites()
    {
        let content = w.content().clone();
        let mutation = &content.rules.config.abilities.mutation;
        let keeps = mutation.every_change_under.expect("the setting");
        let other = w.wizards()[1];
        let kind = unit_kind(&w, |d| d.kind == UnitKind::Normal && d.race.is_some());
        let mine = w.spawn_unit(p, at, kind);
        let theirs = w.spawn_unit(other, at, kind);
        for keeping in [false, true] {
            if keeping {
                w.scenario_add_global(p, keeps);
            }
            let facts = w.battle_facts(&[mine], &[theirs]).expect("facts");
            let mut battle = f4x_battle::battle::Battle::from_facts(&facts).battle;
            let of_other = |u: &f4x_battle::unit::BattleUnit| u.side == f4x_battle::Side::Defender;
            let target = battle.units.iter().position(of_other).expect("a foe");
            let def = content.rules.spells.get(warp);
            battle.warp_creature(warp, def, target, p, None);
            harms.push((name.clone(), keeping, battle.units[target].warped.len()));
        }
    }
    assert!(!harms.is_empty());
    for (name, keeping, count) in harms {
        assert_eq!(count, if keeping { 3 } else { 1 }, "{name}: {keeping}");
    }
}

#[test]
fn a_ground_gift_also_comes_with_an_ability_or_under_an_enchantment() {
    let mut checked = 0;
    for Site {
        name, mut w, p, at, ..
    } in sites()
    {
        let content = w.content().clone();
        let rules = &content.rules;
        let anywhere = |g: &f4x_def::rules::GroundGift| g.under.is_some() && !g.with.is_empty();
        let (ability, gift) = rules
            .abilities
            .iter()
            .find_map(|(a, d)| Some((a, d.on_ground.clone().filter(|g| anywhere(g))?)))
            .expect("a gift for any ground");
        let kind = unit_kind(&w, |d| d.kind == UnitKind::Normal && d.race.is_some());
        let other = w.wizards()[1];
        let foe = w.spawn_unit(other, at, kind);
        let bearer = w.spawn_unit(p, at, kind);
        let ability = Ability::new(ability.num());
        w.grant_temp_ability(Target::Unit(bearer), ability);
        let given = |w: &World, unit| {
            let facts = w.battle_facts(&[unit], &[foe]).expect("facts");
            let battle = f4x_battle::battle::Battle::from_facts(&facts).battle;
            let mut own = battle.units.iter();
            let unit = own.find(|u| u.side == f4x_battle::Side::Attacker);
            let unit = unit.expect("the unit");
            let has = |r: &f4x_def::rules::effects::EffectRule| match r.effect {
                f4x_def::rules::effects::Effect::GrantAbility(a) => unit.has(Ability::new(a.num())),
                _ => true,
            };
            gift.effects.iter().filter(|r| has(r)).count()
        };
        let all = gift.effects.len();
        assert!(given(&w, bearer) < all, "{name}: on dry land");
        let ghost = w.spawn_unit(p, at, kind);
        w.grant_temp_ability(Target::Unit(ghost), ability);
        w.grant_temp_ability(Target::Unit(ghost), Ability::new(gift.with[0].num()));
        assert_eq!(given(&w, ghost), all, "{name}: with the ability");
        w.scenario_add_global(p, gift.under.expect("an enchantment"));
        assert_eq!(given(&w, bearer), all, "{name}: under the enchantment");
        checked += 1;
    }
    assert!(checked > 0);
}

#[test]
fn a_building_calms_what_unrest_is_left_for_a_wizard_of_the_citys_race() {
    let mut calmed = 0;
    for Site {
        name,
        mut w,
        p,
        city,
        ..
    } in sites()
    {
        let tree = buildings(&w, |d| d.home_unrest_percent.is_some())[0];
        let stays = w.content().rules.buildings.get(tree).home_unrest_percent;
        let stays = stays.expect("the setting") as u32;
        w.scenario_set_citizens(city, 20);
        let highest = w.content().rules.config.tax_unrest_percent.len() - 1;
        w.apply(Command::SetTaxRate {
            player: p,
            rate: highest as u8,
        });
        let race = w.city_race(city).expect("a race");
        for home in [true, false] {
            let other = w.content().rules.races.iter().map(|(r, _)| r);
            let other = other.into_iter().find(|&r| r != race).expect("a race");
            w.scenario_set_capital_race(p, Some(if home { race } else { other }));
            w.scenario_set_building(city, tree, false);
            let before = w.economy().city_economy(city).expect("an economy").rebels;
            w.scenario_set_building(city, tree, true);
            let after = w.economy().city_economy(city).expect("an economy").rebels;
            if home && before < 20 {
                assert_eq!(after, before * stays / 100, "{name}: {before} rebels");
                calmed += before;
            } else if !home {
                assert_eq!(after, before, "{name}: a stranger's city");
            }
        }
    }
    assert!(calmed > 0, "no city was restless");
}
