//! The shipped mods load cleanly and change only what they say.

use std::path::PathBuf;

use f4x_def::content::Content;
use f4x_def::load::load_content_layers;
use f4x_def::modding::{ModList, Part, GAME_VERSION};
use f4x_def::testdir::{mods_dir, shipped_dir, with_required};

const HALF_UPKEEP: &str = "half_upkeep";
const ABILITIES: &str = "cavalry_halberdier_abilities";

/// Whether the mod of the file `later` requires the one of the file `earlier`: it changes that mod's rows on purpose.
fn is_built_on(later: &str, earlier: &str) -> bool {
    let mod_of = |file: &str| {
        let mods = mods_dir();
        let inside = std::path::Path::new(file).strip_prefix(&mods).ok()?;
        Some(mods.join(inside.components().next()?))
    };
    match (mod_of(later), mod_of(earlier)) {
        (Some(later), Some(earlier)) => with_required(&later).contains(&earlier),
        _ => false,
    }
}

fn with(ids: &[&str]) -> Content {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for id in ids {
        dirs.extend(with_required(&mods_dir().join(id)));
    }
    let list = ModList::load(&dirs, GAME_VERSION).unwrap_or_else(|e| panic!("{e}"));
    let content = list.layers(Part::Content);
    let shipped = shipped_dir();
    let a_version = dirs.iter().any(|dir| {
        std::fs::read_to_string(dir.join("mod.ron")).is_ok_and(|t| t.contains("version_of: Some"))
    });
    let version = f4x_def::testdir::shipped_version_dir();
    let mut all: Vec<&std::path::Path> = content.iter().map(PathBuf::as_path).collect();
    if !a_version {
        all.push(&version);
    }
    all.push(&shipped);
    let loaded = load_content_layers(&all).unwrap_or_else(|e| panic!("{e}"));
    let notes: Vec<_> = loaded
        .notes
        .iter()
        .filter(|n| !n.earlier.starts_with(&*version.to_string_lossy()))
        .filter(|n| !is_built_on(&n.later, &n.earlier))
        .collect();
    assert!(notes.is_empty(), "{notes:?}");
    loaded
}

#[test]
fn every_mod_of_the_game_is_a_valid_mod_that_loads() {
    let mut found = 0;
    for entry in std::fs::read_dir(mods_dir()).expect("the mods folder") {
        let dir = entry.expect("an entry").path();
        if !dir.is_dir() {
            continue;
        }
        let id = dir
            .file_name()
            .and_then(|n| n.to_str())
            .expect("a name")
            .to_string();
        let _ = with(&[&id]);
        found += 1;
    }
    assert!(found >= 2, "the game ships its mods");
}

#[test]
fn two_mods_that_change_different_things_make_the_same_rules_in_either_order() {
    let a = with(&[HALF_UPKEEP, ABILITIES]);
    let b = with(&[ABILITIES, HALF_UPKEEP]);
    assert_eq!(a.rules, b.rules);
}

#[test]
fn warlords_lightning_resistance_keeps_the_defence_against_piercing_lightning() {
    use f4x_def::rules::damage_type::{DamageType, DamageTypes};
    use f4x_def::rules::immunity::{effective_defense, Immunities};
    let after = with(&["warlord"]);
    let rules = &after.rules;
    let (id, _) = rules
        .abilities
        .iter()
        .find(|(_, a)| a.id == "lightning_resistance")
        .expect("the mod's ability");
    let (resisting, plain) = (
        Immunities::of(&[id], &[], rules),
        Immunities::of(&[], &[], rules),
    );
    let lightning = DamageTypes::of(&[DamageType::Lightning]);
    let fire = DamageTypes::of(&[DamageType::Fire]);
    let against = |unit, types| effective_defense(8, unit, types, true, &rules.battle);
    assert_eq!(against(&resisting, lightning), Some(8));
    assert!(against(&plain, lightning) < Some(8));
    assert_eq!(against(&resisting, fire), against(&plain, fire));
}

fn version_mods() -> Vec<String> {
    let mut ids: Vec<String> = std::fs::read_dir(mods_dir())
        .expect("the mods folder")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|d| d.is_dir())
        .filter(|d| {
            let text = std::fs::read_to_string(d.join("mod.ron")).expect("a manifest");
            ron::from_str::<f4x_def::modding::ModManifest>(&text)
                .expect("reads")
                .version_of
                .is_some()
        })
        .filter_map(|d| d.file_name().and_then(|n| n.to_str()).map(str::to_string))
        .collect();
    ids.sort();
    ids
}

#[test]
fn the_versions_of_the_original_game_are_mods_that_load_and_exclude_each_other() {
    let versions = version_mods();
    assert!(versions.len() >= 2, "the game ships its versions");
    for id in &versions {
        let _ = with(&[id]);
    }
    for (i, a) in versions.iter().enumerate() {
        for b in &versions[i + 1..] {
            let dirs = [mods_dir().join(a), mods_dir().join(b)];
            assert!(ModList::load(&dirs, GAME_VERSION).is_err(), "{a} and {b}");
        }
    }
}

fn rule_set_mods() -> Vec<String> {
    version_mods()
        .into_iter()
        .filter(|id| {
            std::fs::read_to_string(mods_dir().join(id).join("content/rules_settings.ron"))
                .is_ok_and(|t| t.contains("setting_sets"))
        })
        .collect()
}

#[test]
fn a_version_mod_that_sets_the_rules_is_the_only_set_on_offer() {
    let sets = rule_set_mods();
    assert!(!sets.is_empty(), "no shipped mod is a rule set");
    for id in sets {
        let after = with(&[&id]);
        assert_eq!(after.settings.setting_sets.len(), 1, "{id}");
        let set = after.settings.base_set();
        assert_eq!(set.validate(), Vec::new(), "{id}");
        let dirs = [mods_dir().join(&id), mods_dir().join(HALF_UPKEEP)];
        let list = ModList::load(&dirs, GAME_VERSION);
        assert!(list.is_ok(), "{id}: {:?}", list.err());
    }
}

#[test]
fn a_casters_own_mana_replaces_the_abilitys() {
    use f4x_def::rules::weapon::{caster_mana_of, caster_mana_with};
    use f4x_def::rules::Stat;
    let mut own = 0;
    for ids in [
        vec![],
        vec!["caster_of_magic"],
        vec!["caster_of_magic_2"],
        vec!["warlord"],
    ] {
        let c = with(&ids);
        for u in c.rules.units.defs() {
            let stat = u.stats.get(&Stat::CasterMana).map_or(0, |v| v.floor());
            let by_ability = caster_mana_of(&u.abilities, &c.rules);
            let got = caster_mana_with(&u.abilities, stat, &c.rules);
            if stat > 0 {
                own += 1;
                assert!(
                    by_ability > 0,
                    "{} has a caster mana and no caster ability",
                    u.id
                );
                assert_eq!(got, stat, "{} (mods {ids:?})", u.id);
            } else {
                assert_eq!(got, by_ability, "{} (mods {ids:?})", u.id);
            }
        }
    }
    assert!(own > 0, "no unit states its own caster mana");
}

#[test]
fn the_lair_tiers_of_a_young_game_fall_with_the_level() {
    for name in ["caster_of_magic", "caster_of_magic_2", "warlord"] {
        let c = with(&[name]);
        let young = c.rules.lairs.young_game.expect("the mod sets the tiers");
        let flat = young.limit(0);
        let first = young.level_least.max(young.level_from + 1);
        for level in 0..first {
            assert_eq!(
                young.limit(level),
                flat,
                "{name}: no change up to the level"
            );
        }
        for level in first..first + 3 {
            let steps = level - young.level_from;
            assert_eq!(
                young.limit(level),
                flat - steps * young.limit_months,
                "{name}: one step of months a level"
            );
        }
    }
}

#[test]
fn what_the_caster_of_magic_mod_switches_off_nothing_that_stays_asks_for() {
    let c = with(&["caster_of_magic"]);
    let r = &c.rules;
    assert!(r.retorts.off_nums().next().is_some() && r.buildings.off_nums().next().is_some());
    for (_, wizard) in r.wizards.iter() {
        for retort in &wizard.retorts {
            assert!(
                r.retorts.is_on(retort.num()),
                "wizard {} holds retort {} that is off",
                wizard.num,
                retort.num()
            );
        }
    }
    for (_, building) in r.buildings.iter() {
        for need in building.requires.iter().chain(building.replaces.iter()) {
            assert!(
                r.buildings.is_on(need.num()),
                "building {} needs {} that is off",
                building.num,
                need.num()
            );
        }
    }
    for (_, race) in r.races.iter() {
        for (_, building) in &race.neutral_buildings {
            assert!(
                r.buildings.is_on(building.num()),
                "race {} builds {} in a neutral city, which is off",
                race.num,
                building.num()
            );
        }
    }
    for &retort in &r.lairs.retort_never {
        assert!(r.retorts.try_get(f4x_def::rules::Id::new(retort)).is_some());
    }
}

/// A stat that stops at 0 loses what a spell, a building or a retort takes from it, unless something of its own is there
/// to be lowered: the percents of cities and wizards start from nothing.
#[test]
fn a_percent_that_is_lowered_may_go_below_nothing() {
    use f4x_def::half_int::HalfInt;
    use f4x_def::rules::effects::Effect;
    use f4x_def::rules::{ModOp, Stat};
    let mut lowered = 0;
    for id in version_mods() {
        let content = with(&[&id]);
        let rules = &content.rules;
        let own = |stat: Stat| rules.units.iter().any(|(_, u)| u.stats.contains_key(&stat));
        let scaled = |s: &f4x_def::rules::Scaled| (s.stat, HalfInt::from_int(s.times.unwrap_or(1)));
        let effect = |r: &f4x_def::rules::effects::EffectRule| match r.effect {
            Effect::Modify {
                stat,
                op: ModOp::Add,
                value,
                ..
            } => Some((stat, value)),
            _ => None,
        };
        let spells = rules.spells.iter().flat_map(|(_, d)| {
            let effects = d.effects.iter().filter_map(effect);
            effects.chain(d.scaled.iter().chain(&d.enemy_scaled).map(scaled))
        });
        let buildings = rules.buildings.iter().flat_map(|(_, d)| {
            let effects = d.effects.iter().filter_map(effect);
            effects.chain(d.scaled.iter().map(scaled))
        });
        let retorts = rules.retorts.iter();
        let retorts = retorts.flat_map(|(_, d)| d.effects.iter().filter_map(effect));
        for (stat, value) in spells.chain(buildings).chain(retorts) {
            let percent = format!("{stat:?}").ends_with("Percent");
            if percent && value < HalfInt::ZERO && !own(stat) {
                assert_eq!(stat.floor(), None, "{id}: {stat:?} {value:?} is lost");
                lowered += 1;
            }
        }
    }
    assert!(lowered > 0, "no version lowers a percent");
}

#[test]
fn a_row_of_the_original_mod_is_the_source_of_one_unit() {
    let mut named = 0;
    for id in version_mods() {
        let rules = with(&[&id]).rules;
        let mut seen = std::collections::BTreeMap::new();
        for (_, unit) in rules.units.iter() {
            let Some(source) = unit.source else { continue };
            named += 1;
            if let Some(other) = seen.insert(source, unit.num) {
                panic!(
                    "{id}: units {other} and {} both have the source {source}",
                    unit.num
                );
            }
        }
    }
    assert!(
        named > 0,
        "no version mod says which rows its units come from"
    );
}
