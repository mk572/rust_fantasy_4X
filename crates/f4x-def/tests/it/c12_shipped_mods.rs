//! The mods the game ships (`mods/`, task 1009): each loads over the shipped content without an issue, changes
//! what it says it changes and nothing else, and the ones that change units work together. The two mods
//! are what the settings `half_upkeep` and `cavalry_halberdier_abilities` were.

use std::path::PathBuf;

use f4x_def::content::Content;
use f4x_def::load::load_content_layers;
use f4x_def::modding::{ModList, Part, GAME_VERSION};
use f4x_def::rules::{AbilityDef, UnitDef, UnitKind};
use f4x_def::testdir::{mods_dir, shipped, shipped_dir};

const HALF_UPKEEP: &str = "half_upkeep";
const ABILITIES: &str = "cavalry_halberdier_abilities";

/// The shipped content with these mods (ids) on, in this order.
fn with(ids: &[&str]) -> Content {
    let dirs: Vec<PathBuf> = ids.iter().map(|id| mods_dir().join(id)).collect();
    let list = ModList::load(&dirs, GAME_VERSION).unwrap_or_else(|e| panic!("{e}"));
    let content = list.layers(Part::Content);
    let shipped = shipped_dir();
    let mut all: Vec<&std::path::Path> = content.iter().map(PathBuf::as_path).collect();
    all.push(&shipped);
    let loaded = load_content_layers(&all).unwrap_or_else(|e| panic!("{e}"));
    assert!(loaded.notes.is_empty(), "{:?}", loaded.notes);
    loaded
}

fn ability(c: &Content, alias: &str) -> u16 {
    let a: &AbilityDef = c
        .rules
        .abilities
        .defs()
        .iter()
        .find(|a| a.id == alias)
        .unwrap_or_else(|| panic!("no ability {alias}"));
    a.num
}

fn basic_troop(u: &UnitDef) -> bool {
    u.kind == UnitKind::Normal && (u.id.ends_with("_spearmen") || u.id.ends_with("_swordsmen"))
}

/// Every unit of `after` that differs from the shipped one, with the shipped one.
fn changed(after: &Content) -> Vec<(&UnitDef, &UnitDef)> {
    after
        .rules
        .units
        .defs()
        .iter()
        .zip(shipped().rules.units.defs())
        .filter(|(a, b)| a != b)
        .collect()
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
fn half_upkeep_halves_the_basic_troops_and_changes_nothing_else() {
    let after = with(&[HALF_UPKEEP]);
    let mut halved = 0;
    for (now, before) in after
        .rules
        .units
        .defs()
        .iter()
        .zip(shipped().rules.units.defs())
    {
        if basic_troop(before) {
            assert_eq!(now.upkeep.food, before.upkeep.food.half(), "{}", now.id);
            assert_eq!(now.upkeep.gold, before.upkeep.gold.half(), "{}", now.id);
            let mut same = now.clone();
            same.upkeep = before.upkeep;
            assert_eq!(&same, before, "{}: only the upkeep changes", now.id);
            halved += 1;
        } else {
            assert_eq!(now, before, "{}", now.id);
        }
    }
    assert!(halved >= 20, "{halved} basic troops halved");
    // Everything but the units is as shipped.
    assert_eq!(after.rules.buildings, shipped().rules.buildings);
    assert_eq!(after.settings, shipped().settings);
}

#[test]
fn the_ability_mod_gives_every_cavalry_first_strike_and_every_halberdier_negate_first_strike() {
    let after = with(&[ABILITIES]);
    let first_strike = ability(&after, "first_strike");
    let negate = ability(&after, "negate_first_strike");
    let (mut riders, mut pikes) = (0, 0);
    for (now, before) in after
        .rules
        .units
        .defs()
        .iter()
        .zip(shipped().rules.units.defs())
    {
        let has = |u: &UnitDef, n: u16| u.abilities.iter().any(|a| a.num() == n);
        if now.kind == UnitKind::Normal && now.id.ends_with("_cavalry") {
            assert!(has(now, first_strike), "{}", now.id);
            riders += 1;
        }
        if now.kind == UnitKind::Normal && now.id.ends_with("_halberdiers") {
            assert!(has(now, negate), "{}", now.id);
            pikes += 1;
        }
        // The ability is added and none taken away, at the end of the list.
        assert!(now.abilities.starts_with(&before.abilities), "{}", now.id);
        let mut same = now.clone();
        same.abilities = before.abilities.clone();
        assert_eq!(&same, before, "{}: only the abilities change", now.id);
    }
    assert!(
        riders >= 5 && pikes >= 10,
        "{riders} riders, {pikes} halberdiers"
    );
    assert!(!changed(&after).is_empty());
}

#[test]
fn the_mods_together_do_what_each_does_in_either_order() {
    let a = with(&[HALF_UPKEEP, ABILITIES]);
    let b = with(&[ABILITIES, HALF_UPKEEP]);
    assert_eq!(a.rules, b.rules);
    let (only_upkeep, only_abilities) = (with(&[HALF_UPKEEP]), with(&[ABILITIES]));
    for ((both, up), ab) in a
        .rules
        .units
        .defs()
        .iter()
        .zip(only_upkeep.rules.units.defs())
        .zip(only_abilities.rules.units.defs())
    {
        assert_eq!(both.upkeep, up.upkeep, "{}", both.id);
        assert_eq!(both.abilities, ab.abilities, "{}", both.id);
    }
}
