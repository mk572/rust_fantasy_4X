//! Class 8: the code and the content disagree. Every row of the content the crate names by number is
//! the row its comment says; the abilities that cast a spell cast the one their name says; the info
//! lines have their sentences and help topics; every unit of the content fights in the matrix. (The
//! refusals' sentences: `c1_refusal`. Call Chaos's outcomes are decided in `f4x-core`.)

use std::collections::BTreeSet;

use f4x_battle::battle::info;
use f4x_battle::testutil::{content, every_unit};
use f4x_battle::UnitCasting;

use crate::support::matrix;

/// Every `SpellId::new(N)`, `UnitId::new(N)` and `Ability::new(N)` of the crate's code (its test
/// support aside), with the alias written beside it: (file, kind, number, alias).
fn numbers_in_source() -> Vec<(String, &'static str, u16, Option<String>)> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = Vec::new();
    let mut files = vec![dir];
    while let Some(path) = files.pop() {
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "testutil") {
                continue;
            }
            for e in std::fs::read_dir(&path).expect("the source folder") {
                files.push(e.expect("an entry").path());
            }
            continue;
        }
        if path.extension().is_none_or(|e| e != "rs") || path.ends_with("testutil.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a source file");
        let code: String = text
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        for (kind, needle) in [
            ("spell", "SpellId::new("),
            ("unit", "UnitId::new("),
            ("ability", "Ability::new("),
        ] {
            let mut rest = code.as_str();
            while let Some(at) = rest.find(needle) {
                rest = &rest[at + needle.len()..];
                let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
                if digits.is_empty() {
                    continue;
                }
                let near: String = rest[digits.len()..].chars().take(40).collect();
                let alias = near.find("/*").and_then(|a| {
                    let inner = &near[a + 2..];
                    inner.find("*/").map(|b| inner[..b].trim().to_string())
                });
                let name = path
                    .file_name()
                    .expect("a name")
                    .to_string_lossy()
                    .to_string();
                found.push((name, kind, digits.parse().expect("a number"), alias));
            }
        }
    }
    found
}

#[test]
fn every_number_the_code_names_is_the_row_its_comment_says() {
    let c = content();
    let found = numbers_in_source();
    assert!(
        found.len() > 20,
        "the scan finds the numbers ({})",
        found.len()
    );
    for (file, kind, number, alias) in found {
        let id = match kind {
            "spell" => c
                .rules
                .spells
                .id_numbered(number)
                .map(|s| c.rules.spells.get(s).id.clone()),
            "unit" => c
                .rules
                .units
                .id_numbered(number)
                .map(|u| c.rules.units.get(u).id.clone()),
            _ => c
                .rules
                .abilities
                .id_numbered(number)
                .map(|a| c.rules.abilities.get(a).id.clone()),
        };
        let id = id.unwrap_or_else(|| panic!("{file}: {kind} {number} is not in the content"));
        let alias = alias.unwrap_or_else(|| panic!("{file}: {kind} {number} has no alias comment"));
        assert_eq!(id, alias, "{file}: {kind} {number}");
    }
}

#[test]
fn an_ability_that_casts_a_spell_casts_the_one_its_name_says() {
    let c = content();
    let mut casters = 0;
    for (id, def) in c.rules.abilities.iter() {
        let Some(spell) = def.id.strip_prefix("casts_") else {
            continue;
        };
        casters += 1;
        let casting = UnitCasting::of_abilities(&[id], &c.rules);
        let named: Vec<String> = casting
            .abilities
            .iter()
            .map(|&s| c.rules.spells.get(s).id.clone())
            .collect();
        assert_eq!(named, [spell.to_string()], "{}", def.id);
    }
    assert!(casters > 0, "the content has abilities that cast");
}

/// The help topics of the info lines that have no text in the game's own help yet (the original's
/// is not read): a right-click on them opens nothing. When the text is written, the topic leaves this
/// list.
const NO_HELP_TEXT_YET: [u16; 15] = [
    198, 612, 613, 614, 615, 616, 617, 618, 619, 620, 621, 622, 623, 624, 625,
];

fn lang(file: &str) -> String {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../f4x-lang/content/text/en")
        .join(file);
    std::fs::read_to_string(path).expect("the text file")
}

#[test]
fn every_info_line_has_its_sentence_and_a_help_topic_with_text_or_named_as_waiting_for_one() {
    let texts: std::collections::BTreeMap<String, ron::Value> =
        ron::from_str(&lang("battle_info.ron")).expect("a map of texts");
    let help = lang("help/help.ron");
    let topics: BTreeSet<u16> = help
        .match_indices("(index: ")
        .filter_map(|(at, m)| {
            let rest = &help[at + m.len()..];
            rest[..rest.find(',')?].trim().parse().ok()
        })
        .collect();
    assert!(!topics.is_empty(), "the help is read");
    for item in info::ALL {
        assert!(texts.contains_key(item.key), "{} has no sentence", item.key);
        let has_text = topics.contains(&item.help);
        let waiting = NO_HELP_TEXT_YET.contains(&item.help);
        assert!(
            has_text != waiting,
            "{}: help topic {} has text {has_text}, is listed as waiting {waiting}",
            item.key,
            item.help
        );
    }
}

#[test]
fn every_unit_of_the_content_fights_on_each_side_of_the_matrix() {
    let cases = matrix();
    let on = |side: fn(&f4x_battle::testutil::Case) -> &Vec<u16>| -> BTreeSet<u16> {
        cases.iter().flat_map(|c| side(c).iter().copied()).collect()
    };
    let (attackers, defenders) = (on(|c| &c.attackers), on(|c| &c.defenders));
    for u in every_unit() {
        assert!(
            attackers.contains(&u) && defenders.contains(&u),
            "unit {u} does not fight on both sides"
        );
    }
}

/// Every `N /* alias */` of the tests and their support: (file, number, alias).
fn numbers_in_tests() -> Vec<(String, u16, String)> {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![
        root.join("tests/it"),
        root.join("src/testutil"),
        root.join("src/testutil.rs"),
    ];
    let mut found = Vec::new();
    while let Some(path) = files.pop() {
        if path.is_dir() {
            for e in std::fs::read_dir(&path).expect("a folder") {
                files.push(e.expect("an entry").path());
            }
            continue;
        }
        let name = path
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .to_string();
        let text = std::fs::read_to_string(&path).expect("a source file");
        let mut rest = text.as_str();
        while let Some(at) = rest.find(" /* ") {
            let digits: String = rest[..at]
                .chars()
                .rev()
                .take_while(char::is_ascii_digit)
                .collect();
            let after = &rest[at + 4..];
            rest = after;
            let Some(end) = after.find(" */") else { break };
            let alias = &after[..end];
            if digits.is_empty() || !alias.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
                continue;
            }
            let number: String = digits.chars().rev().collect();
            found.push((
                name.clone(),
                number.parse().expect("a number"),
                alias.to_string(),
            ));
        }
    }
    found
}

#[test]
fn every_number_the_tests_name_is_the_row_of_its_comment() {
    let r = &content().rules;
    let found = numbers_in_tests();
    assert!(
        found.len() > 20,
        "the scan finds the numbers ({})",
        found.len()
    );
    for (file, number, alias) in found {
        let ids = [
            r.units
                .id_numbered(number)
                .map(|u| r.units.get(u).id.clone()),
            r.spells
                .id_numbered(number)
                .map(|s| r.spells.get(s).id.clone()),
            r.abilities
                .id_numbered(number)
                .map(|a| r.abilities.get(a).id.clone()),
        ];
        assert!(
            ids.iter().flatten().any(|id| *id == alias),
            "{file}: {number} /* {alias} */ is none of {ids:?}"
        );
    }
}
