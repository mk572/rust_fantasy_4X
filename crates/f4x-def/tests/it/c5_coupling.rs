//! Class 5: code and content disagree.

use f4x_def::hero::HeroAbilities;
use f4x_def::map::{Plane, TerrainClass};
use f4x_def::rules::counter_effect::{CounterEffect, COUNTER_EFFECT};
use f4x_def::rules::damage_type::DamageType;
use f4x_def::rules::global_effect::{GlobalEffect, GLOBAL_EFFECT};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::unit_effect::{UnitEffect, UNIT_EFFECT};
use f4x_def::rules::{Ability, AbilityId, Id, SpellDef, UnitKind};
use f4x_def::settings::GameSettings;
use f4x_def::testdir::shipped;
use strum::IntoEnumIterator;

fn hook_args(hook: &'static str) -> impl Iterator<Item = (&'static SpellDef, &'static [String])> {
    shipped()
        .rules
        .spells
        .defs()
        .iter()
        .filter_map(move |s| s.hook_args(hook).map(|a| (s, a)))
}

fn names_are_unique_and_round_trip(names: &[&str], named: impl Fn(&str) -> Option<String>) {
    let unique: std::collections::BTreeSet<_> = names.iter().collect();
    assert_eq!(unique.len(), names.len(), "a name is twice in {names:?}");
    for n in names {
        assert_eq!(named(n).as_deref(), Some(*n), "{n} does not round trip");
    }
}

#[test]
fn every_unit_effect_is_given_by_a_spell_and_every_spell_argument_is_an_effect() {
    names_are_unique_and_round_trip(UnitEffect::NAMES, |n| {
        UnitEffect::named(n).map(|e| e.name().to_string())
    });
    for name in UnitEffect::NAMES {
        let effect = UnitEffect::named(name).expect("a name");
        if matches!(
            effect,
            UnitEffect::Sanctify
                | UnitEffect::LandLinking
                | UnitEffect::FocusMagic
                | UnitEffect::BloodLust
                | UnitEffect::MysticSurge
                | UnitEffect::ShadowStrike
                | UnitEffect::BlazeOfGlory
                | UnitEffect::LuckyStar
                | UnitEffect::Jinx
                | UnitEffect::Frenzy
        ) {
            continue;
        }
        assert!(
            effect.spell_in(&shipped().rules).is_some(),
            "no spell gives the unit effect {name}"
        );
    }
    for (spell, args) in hook_args(UNIT_EFFECT) {
        for a in args {
            assert!(
                UnitEffect::named(a).is_some(),
                "spell {:?} names the unit effect {a}, which does not exist",
                spell.id
            );
        }
    }
}

#[test]
fn every_global_effect_is_given_by_a_spell_and_every_spell_argument_is_an_effect() {
    names_are_unique_and_round_trip(GlobalEffect::NAMES, |n| {
        GlobalEffect::named(n).map(|e| e.name().to_string())
    });
    for name in GlobalEffect::NAMES {
        let effect = GlobalEffect::named(name).expect("a name");
        if matches!(
            effect,
            GlobalEffect::Enlightenment
                | GlobalEffect::Doomsday
                | GlobalEffect::RootsOfGenesis
                | GlobalEffect::RuneArray
                | GlobalEffect::AetherBinding
                | GlobalEffect::SeismicMastery
                | GlobalEffect::FairyRing
                | GlobalEffect::PowerLink
                | GlobalEffect::DivineOrder
                | GlobalEffect::BuildingTree
                | GlobalEffect::Clairvoyance
        ) {
            continue;
        }
        assert!(
            effect.spell_in(&shipped().rules).is_some(),
            "no spell gives the global effect {name}"
        );
    }
    for (spell, args) in hook_args(GLOBAL_EFFECT) {
        for a in args {
            assert!(
                GlobalEffect::named(a).is_some(),
                "spell {:?} names the global effect {a}, which does not exist",
                spell.id
            );
        }
    }
}

#[test]
fn every_counter_effect_is_given_by_a_spell_and_every_spell_has_a_known_one() {
    names_are_unique_and_round_trip(CounterEffect::NAMES, |n| {
        CounterEffect::named(n).map(|e| e.name().to_string())
    });
    for name in CounterEffect::NAMES {
        let effect = CounterEffect::named(name).expect("a name");
        assert!(
            hook_args(COUNTER_EFFECT)
                .any(|(s, _)| CounterEffect::of(s).is_some_and(|(e, _)| e == effect)),
            "no spell gives the counter effect {name}"
        );
    }
    for (spell, args) in hook_args(COUNTER_EFFECT) {
        let first = args
            .first()
            .unwrap_or_else(|| panic!("spell {:?} has the hook without an argument", spell.id));
        assert!(
            CounterEffect::named(first).is_some(),
            "spell {:?}: {first} is no counter effect",
            spell.id
        );
    }
}

#[test]
fn the_realm_rows_are_the_realms_in_order_with_their_numbers_and_names() {
    let rows: Vec<Realm> = shipped()
        .rules
        .realms
        .defs()
        .iter()
        .map(|d| d.realm)
        .collect();
    assert_eq!(rows, Realm::ALL);
    for (i, realm) in Realm::ALL.into_iter().enumerate() {
        assert_eq!(usize::from(realm.num()), i);
        assert_eq!(realm.index(), i);
        assert_eq!(Realm::from_num(realm.num()), Some(realm));
        assert_eq!(format!("{realm:?}").to_lowercase(), realm.alias());
        assert_eq!(Realm::from_alias(realm.alias()), Some(realm));
        assert_eq!(realm.damage_type().realm_num(), Some(realm.num()));
    }
    let numbered = (0..=u16::MAX).filter_map(Realm::from_num).count();
    assert_eq!(numbered, Realm::ALL.len());
}

#[test]
fn the_damage_types_of_the_realms_are_the_realm_rows() {
    let rows = shipped().rules.realms.defs();
    let realm_types = DamageType::iter()
        .filter(|t| t.realm_num().is_some())
        .count();
    assert_eq!(realm_types, rows.len());
    for row in rows {
        assert!(
            DamageType::of_realm(row.realm.num()).is_some(),
            "realm {:?} has no damage type",
            row.realm
        );
    }
}

#[test]
fn the_realms_with_books_are_realms_of_the_content_and_arcane_has_none() {
    let rules = &shipped().rules;
    for realm in f4x_def::rules::BOOK_REALMS {
        assert!(
            rules.realms.try_get(*realm).is_some(),
            "book realm {} is not in realms.ron",
            realm.num()
        );
    }
    assert!(!f4x_def::rules::BOOK_REALMS.contains(&Realm::Arcane));
}

#[test]
fn the_node_realms_have_a_node_terrain_in_the_content_on_both_planes() {
    let terrains = &shipped().terrains;
    for row in shipped().rules.realms.defs() {
        let class = TerrainClass::of_node_realm(row.realm);
        if let Some(class) = class {
            assert!(class.is_node());
            for plane in Plane::all() {
                assert!(
                    terrains.first_of_class(class, plane).is_some(),
                    "{:?} node has no terrain on {plane:?}",
                    row.realm
                );
            }
        }
    }
}

fn ability_alias(n: u16) -> &'static str {
    &shipped()
        .rules
        .abilities
        .by_num(n)
        .unwrap_or_else(|| panic!("ability {n} is not in abilities.ron"))
        .id
}

#[test]
fn the_abilities_the_code_asks_for_by_number_are_those_it_says() {
    assert_eq!(ability_alias(11), "create_outpost");
    assert_eq!(ability_alias(41), "meld");
    let rules = &shipped().rules;
    let settlers = rules.units.defs().iter().filter(|u| u.is_settler()).count();
    assert!(settlers > 0, "no unit of the shipped content is a settler");
    for u in rules.units.defs().iter().filter(|u| u.is_settler()) {
        assert!(u.abilities.contains(&Id::new(11 /* create_outpost */)));
    }
}

#[test]
fn the_hero_abilities_the_code_numbers_are_the_rows_of_their_names() {
    const TIERED: &[&str] = &[
        "leadership",
        "legendary",
        "blademaster",
        "armsmaster",
        "constitution",
        "might",
        "arcane_power",
        "sage",
        "prayermaster",
        "agility",
        "divine_barrier",
        "soul_linker",
        "capacity",
        "battlemage",
        "ritual_master",
        "aether_master",
        "powershot",
        "rampage",
        "chosen_of_gaia",
        "chosen_of_aether",
        "chosen_of_chaos",
        "chosen_of_life",
        "chosen_of_death",
        "mechanical_master",
        "elemental_master",
        "irresistible_charge",
        "righteous_ward",
        "arcane_ward",
        "guiding_beacon",
        "logistics",
    ];
    const SINGLE: &[&str] = &["supply_commander", "chaos_boon", "death_ascension"];
    for name in SINGLE {
        let n = f4x_def::hero::tiered_number(name);
        assert_eq!(ability_alias(n), *name);
        assert!(HeroAbilities::default().tier(name).is_some());
    }
    for name in TIERED {
        let n = f4x_def::hero::tiered_number(name);
        assert_eq!(ability_alias(n), *name, "the plain form of {name}");
        assert_eq!(
            ability_alias(f4x_def::hero::super_number(name).expect("a doubled form")),
            format!("super_{name}"),
            "the doubled form of {name}"
        );
        assert!(HeroAbilities::default().tier(name).is_some());
    }
    for (n, name) in [
        (38, "lucky"),
        (94, "charmed"),
        (95, "noble"),
        (96, "female"),
    ] {
        assert_eq!(ability_alias(n), name);
    }
    let heroish = shipped()
        .rules
        .abilities
        .defs()
        .iter()
        .filter(|a| HeroAbilities::is_hero_ability(AbilityId::new(a.num)))
        .count();
    assert_eq!(heroish, TIERED.len() * 2 + SINGLE.len() + 4);
}

#[test]
fn hero_abilities_go_to_ids_and_back() {
    for a in shipped().rules.abilities.defs() {
        let id: Ability = Id::new(a.num);
        if HeroAbilities::is_hero_ability(id) {
            assert_eq!(HeroAbilities::from_ids(&[id]).ids(), vec![id], "{}", a.id);
        } else {
            assert!(HeroAbilities::from_ids(&[id]).ids().is_empty(), "{}", a.id);
        }
    }
}

#[test]
fn every_hero_unit_of_the_content_has_a_template_row_of_its_number() {
    let rules = &shipped().rules;
    assert!(rules.units.defs().iter().any(|u| u.kind == UnitKind::Hero));
    for u in rules
        .units
        .defs()
        .iter()
        .filter(|u| u.kind == UnitKind::Hero)
    {
        let t = rules
            .hero_templates
            .get(usize::from(u.num))
            .unwrap_or_else(|| panic!("hero {} has no template row", u.id));
        assert_eq!(t.unit.num(), u.num);
    }
}

#[test]
fn the_default_level_is_one_of_the_levels_the_file_has() {
    let def = &shipped().settings;
    assert!(!def.levels.is_empty());
    assert!(usize::from(def.new_game.difficulty) < def.levels.len());
}

#[test]
fn the_default_game_is_the_default_level_of_the_shipped_file() {
    let def = &shipped().settings;
    assert_eq!(
        GameSettings::default(),
        GameSettings::for_difficulty(def, def.new_game.difficulty)
    );
    assert!(GameSettings::default().is_level(def));
}

#[test]
fn every_spell_retort_and_realm_the_spell_library_names_exists_in_the_content() {
    let rules = &shipped().rules;
    let lib = &shipped().settings.spell_library;
    let spells = lib
        .always_known
        .iter()
        .chain(lib.retort_known.values().flatten())
        .chain(&lib.arcane_closed)
        .chain(lib.ai_main_realm_known.values())
        .chain(lib.ai_main_realm_researchable.values());
    for s in spells {
        assert!(rules.spells.try_get(*s).is_some(), "spell {}", s.num());
    }
    for r in lib.retort_known.keys() {
        assert!(rules.retorts.try_get(*r).is_some(), "retort {}", r.num());
    }
    for r in lib
        .ai_main_realm_known
        .keys()
        .chain(lib.ai_main_realm_researchable.keys())
    {
        assert!(rules.realms.try_get(*r).is_some(), "realm {}", r.num());
    }
}

fn source_files() -> Vec<(String, String)> {
    fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        for entry in std::fs::read_dir(dir).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                walk(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).expect("a source file");
                out.push((path.display().to_string(), text));
            }
        }
    }
    let mut out = Vec::new();
    walk(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut out,
    );
    out
}

#[test]
fn only_the_known_types_have_a_hand_written_default() {
    let allowed = ["BasicSettings", "GameSettings"];
    for (file, text) in source_files() {
        for line in text
            .lines()
            .filter(|l| l.trim_start().starts_with("impl Default for "))
        {
            let name = line.trim_start().trim_start_matches("impl Default for ");
            let name = name.split([' ', '<']).next().unwrap_or_default();
            assert!(
                allowed.contains(&name),
                "{file}: a hand-written Default for {name}"
            );
        }
    }
}

#[test]
fn a_field_default_function_is_only_a_save_fallback_or_a_neutral_effect_part() {
    for (file, text) in source_files() {
        for line in text.lines().filter(|l| l.contains("serde(default = \"")) {
            let name = line
                .split("default = \"")
                .nth(1)
                .and_then(|r| r.split('"').next());
            let name = name.unwrap_or_default();
            let ok = (file.ends_with("settings.rs")
                && (name.starts_with("fb_") || name.starts_with("default_")))
                || (file.ends_with("effects.rs") && ["passive", "always", "this"].contains(&name));
            assert!(ok, "{file}: the field default `{name}` carries a value");
        }
    }
}

#[test]
fn no_test_of_the_content_reads_the_wording_of_an_issue() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it");
    for name in [
        "c1_content",
        "c2_loading",
        "c4_values",
        "c6_behaviour",
        "c7_degrade",
    ] {
        let text = std::fs::read_to_string(dir.join(format!("{name}.rs"))).expect("a test file");
        for (n, line) in text.lines().enumerate() {
            let reads_words = line.contains("e.to_string().contains(")
                || line.contains("error.to_string().contains(")
                || line.contains("issue.to_string().contains(");
            assert!(!reads_words, "{name}.rs:{}: {}", n + 1, line.trim());
        }
    }
}

#[test]
fn the_sight_flag_follows_the_rows_of_the_content() {
    use crate::support::{copy_of_shipped, edit, load};
    use f4x_def::rules::effects::Effect;
    use f4x_def::rules::stats::Stat;
    let rules = &shipped().rules;
    assert_eq!(rules.sight_unmodified, rules.scan_sight_unmodified());
    let dir = copy_of_shipped("sight_flag");
    edit::<Vec<SpellDef>>(&dir, "spells.ron", |spells| {
        for spell in spells {
            for rule in &mut spell.effects {
                if let Effect::Modify { stat, .. } = &mut rule.effect {
                    *stat = Stat::Sight;
                }
            }
        }
    });
    let changed = load(&dir).expect("the changed content loads");
    assert!(!changed.rules.sight_unmodified);
}

/// A description that told of "True Sight" once switched the short way off for the whole game.
#[test]
fn a_text_that_names_a_sight_changes_no_sight() {
    let mut rules = shipped().rules.copy_to_change();
    let before = rules.scan_sight_unmodified();
    let nums: Vec<u16> = rules.abilities.iter().map(|(id, _)| id.num()).collect();
    for num in nums {
        if let Some(ability) = rules.abilities.by_num_mut(num) {
            ability.description = "A \"True\" Sight".to_string();
        }
    }
    assert_eq!(rules.scan_sight_unmodified(), before);
}

#[test]
fn the_list_of_reforms_follows_the_rows_of_the_content() {
    let rules = &shipped().rules;
    assert_eq!(rules.reforms, rules.scan_reforms());
    assert_eq!(rules.unit_reforms, rules.scan_unit_reforms());
}

/// `scripts/check_id_aliases.py`: every content number written in the code has its alias beside it.
#[test]
fn every_content_number_in_the_code_has_the_right_alias_beside_it() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let run = std::process::Command::new("python3")
        .arg("scripts/check_id_aliases.py")
        .current_dir(root)
        .output()
        .expect("python3 runs");
    let said = String::from_utf8_lossy(&run.stdout);
    let failed = String::from_utf8_lossy(&run.stderr);
    assert!(
        run.status.success(),
        "`python3 scripts/check_id_aliases.py --fix` puts most of these right:\n{said}{failed}"
    );
}
