//! Class 15: the two ranged attacks of a unit (`docs/design.md`).

use f4x_battle::unit::field_bonus::FieldBonus;
use f4x_battle::{BattleUnit, Side};
use f4x_def::rules::attack_nature::Mode;
use f4x_def::rules::damage_type::DamageType;
use f4x_def::rules::weapon::thrown_attack_of;
use f4x_def::rules::{Stat, UnitDef};
use std::sync::Arc;

fn contents() -> Vec<Arc<f4x_def::content::Content>> {
    let mut out = vec![f4x_def::testdir::shipped_base().clone()];
    for name in [
        "original_1_3",
        "community_patch",
        "caster_of_magic",
        "warlord",
    ] {
        let dirs = [f4x_def::testdir::mods_dir().join(name)];
        let list = f4x_def::modding::ModList::load(&dirs, f4x_def::modding::GAME_VERSION)
            .unwrap_or_else(|e| panic!("{e}"));
        let layers = list.layers(f4x_def::modding::Part::Content);
        let shipped = f4x_def::testdir::shipped_dir();
        let mut all: Vec<&std::path::Path> =
            layers.iter().map(std::path::PathBuf::as_path).collect();
        all.push(&shipped);
        out.push(Arc::new(
            f4x_def::load::load_content_layers(&all).unwrap_or_else(|e| panic!("{e}")),
        ));
    }
    out
}

fn unit(content: &Arc<f4x_def::content::Content>, def: &UnitDef) -> BattleUnit {
    let id = content.rules.units.id_numbered(def.num).expect("a unit");
    let mut u = BattleUnit::from_def(&content.rules, id, Side::Attacker);
    u.bind(content);
    u
}

#[test]
fn a_thrown_or_breath_attack_is_the_thrown_stat_and_a_shot_is_the_ranged_stat() {
    let (mut thrown_units, mut both) = (0, 0);
    for content in contents() {
        let rules = &content.rules;
        for (_, def) in rules.units.iter() {
            let u = unit(&content, def);
            let gives = thrown_attack_of(&def.abilities, rules);
            let thrown = u.thrown_combatant(rules, false, FieldBonus::default());
            if def.stat(Stat::Thrown) > 0.0 {
                thrown_units += 1;
                let attack = gives.unwrap_or_else(|| panic!("{}: Thrown but no ability", def.id));
                let t = thrown.unwrap_or_else(|| panic!("{} makes no thrown attack", def.id));
                assert_eq!(t.strength, def.stat(Stat::Thrown) as i32, "{}", def.id);
                for ty in attack
                    .types
                    .iter()
                    .filter(|t| **t != DamageType::MundaneWeapon)
                {
                    assert!(t.nature.types.contains(*ty), "{}: {ty:?}", def.id);
                }
                if def.stat(Stat::Ranged) > 0.0 {
                    both += 1;
                    assert_eq!(u.own_ranged, def.stat(Stat::Ranged) as i32, "{}", def.id);
                    let shot = u.combatant(
                        Mode::Ranged,
                        u.own_ranged,
                        0,
                        rules,
                        false,
                        FieldBonus::default(),
                    );
                    assert_ne!(shot.strength, 0, "{}", def.id);
                }
            } else if gives.is_none() {
                assert!(thrown.is_none(), "{} throws with nothing to throw", def.id);
            }
            assert_eq!(u.own_thrown, def.stat(Stat::Thrown) as i32, "{}", def.id);
        }
    }
    assert!(thrown_units > 0, "no unit throws or breathes");
    assert!(
        both > 0,
        "no unit has both a shot and a thrown or breath attack"
    );
}

#[test]
fn what_adds_to_the_ranged_attack_adds_to_the_thrown_attack_of_a_unit_that_has_one() {
    use f4x_def::rules::stats::{ModOp, Modifier, Source};
    for content in contents() {
        let rules = &content.rules;
        let Some(def) = rules
            .units
            .iter()
            .map(|(_, d)| d)
            .find(|d| d.stat(Stat::Thrown) > 0.0 && d.stat(Stat::Ranged) <= 0.0)
        else {
            continue;
        };
        let mut u = unit(&content, def);
        let before = u.own_thrown;
        let mut sheet = u.sheet().clone();
        sheet
            .modifiers
            .push(Modifier::new(Stat::Ranged, ModOp::Add, 2, Source::Hero));
        u.set_sheet(sheet);
        u.bind(&content);
        assert_eq!(u.own_thrown, before + 2, "{}", def.id);
    }
}

#[test]
fn the_poison_of_a_unit_is_its_poison_stat_and_the_penalty_of_its_other_special_attacks_its_special_level(
) {
    let (mut poisoners, mut apart) = (0, 0);
    for content in contents() {
        let rules = &content.rules;
        for (_, def) in rules.units.iter() {
            let u = unit(&content, def);
            let sp = u.special_attacks();
            assert_eq!(sp.poison, def.stat(Stat::Poison) as i32, "{}", def.id);
            if sp.poison > 0 {
                poisoners += 1;
                assert_eq!(
                    sp.penalty,
                    def.stat(Stat::SpecialLevel) as i32,
                    "{}",
                    def.id
                );
                apart += usize::from(sp.poison != sp.penalty && sp.penalty > 0);
            }
        }
    }
    assert!(poisoners > 0, "no unit poisons");
    assert!(
        apart > 0,
        "no unit has a poison apart from the level of its other special attacks"
    );
}

fn luck_of(
    content: &f4x_def::content::Content,
    unit: &BattleUnit,
) -> f4x_def::rules::battle_number::LuckyRules {
    if unit.flag(f4x_def::rules::unit_flag::UnitFlag::Lucky) {
        content.rules.battle.lucky
    } else {
        Default::default()
    }
}

#[test]
fn a_units_to_defend_percent_is_its_block_percent_stat_in_every_version() {
    let mut seen = 0;
    for content in contents() {
        for (_, def) in content.rules.units.iter() {
            let u = unit(&content, def);
            let luck = luck_of(&content, &u).to_block;
            assert_eq!(
                u.own_to_block - luck,
                def.stat(Stat::ToBlock) as i32,
                "{}",
                def.id
            );
            seen += usize::from(u.own_to_block > 0);
        }
    }
    assert!(seen > 0, "no unit has a block percent");
}

#[test]
fn a_unit_with_two_thrown_attacks_makes_both_each_with_its_own_strength_and_types() {
    let mut seen = 0;
    for content in contents() {
        let rules = &content.rules;
        for (_, def) in rules.units.iter() {
            let u = unit(&content, def);
            let second = u.thrown_second_combatant(rules, false, FieldBonus::default());
            if def.stat(Stat::ThrownSecond) <= 0.0 {
                assert!(
                    second.is_none(),
                    "{} has a second attack of nothing",
                    def.id
                );
                continue;
            }
            seen += 1;
            let (first, second) = (
                u.thrown_combatant(rules, false, FieldBonus::default())
                    .expect("a first"),
                second.expect("a second"),
            );
            assert_eq!(first.strength, def.stat(Stat::Thrown) as i32, "{}", def.id);
            assert_eq!(
                second.strength,
                def.stat(Stat::ThrownSecond) as i32,
                "{}",
                def.id
            );
            let slot = |n| {
                f4x_def::rules::weapon::thrown_slot(&u.abilities, rules, n)
                    .into_iter()
                    .flat_map(|(_, a)| a.types.clone())
                    .collect::<Vec<_>>()
            };
            let (a, b) = (slot(0), slot(1));
            let only_b = b
                .iter()
                .find(|t| !a.contains(t))
                .expect("a type of its own");
            assert!(second.nature.types.contains(*only_b), "{}", def.id);
            assert!(!first.nature.types.contains(*only_b), "{}", def.id);
        }
    }
    assert!(seen > 0, "no unit has two thrown attacks");
}

#[test]
fn every_percent_of_a_units_to_hit_reaches_its_dice() {
    let mut odd = 0;
    for content in contents() {
        let die = content.rules.battle.combat_die;
        for (_, def) in content.rules.units.iter() {
            let u = unit(&content, def);
            let percent = def.stat(Stat::ToHit) as i32 + luck_of(&content, &u).to_hit;
            assert_eq!(u.own_to_hit, percent, "{}", def.id);
            let blow = u.melee_combatant(&content.rules, false, Default::default());
            let more = blow.to_hit - u.weapon_plus(&content.rules);
            assert_eq!(die.hit_odds(more), die.hit_odds(percent), "{}", def.id);
            odd += usize::from(die.whole_pluses(percent).is_none());
        }
    }
    assert!(odd > 0, "every unit has whole pluses");
}
