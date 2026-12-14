//! Class 7 (`docs/f4x-ai-test-design.md`): the code and the content disagree. The AI reads every
//! lever, values every spell, building and unit of the content, and names its numbers by alias.

use std::path::{Path, PathBuf};

use f4x_def::content::Content;
use f4x_def::testdir::shipped;

/// The source files of the crate.
fn sources(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// The code that may read a lever, outside its tests and comments: each file up to its `#[cfg(test)]`
/// module. The crate's own, and the crates it stands on, which hold what the AI's ships and paths
/// read (`f4x-core`'s `voyage.rs` reads the transport levers).
fn code() -> String {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut all = String::new();
    let files = ["f4x-ai", "f4x-core", "f4x-master"]
        .iter()
        .flat_map(|name| sources(&crates.join(name).join("src")));
    for path in files {
        let text = std::fs::read_to_string(&path).expect("a source file");
        let lines: Vec<&str> = text.lines().collect();
        for (i, line) in lines.iter().enumerate() {
            let module = lines.get(i + 1).is_some_and(|next| {
                let next = next.trim_start();
                next.starts_with("mod ") || next.starts_with("pub mod ")
            });
            if line.trim_start().starts_with("#[cfg(test)]") && module {
                break;
            }
            all.push_str(line.split("//").next().unwrap_or_default());
            all.push('\n');
        }
    }
    all
}

/// Whether `code` reads a field called `name`: `.name` not followed by more of a word.
fn reads(code: &str, name: &str) -> bool {
    let needle = format!(".{name}");
    code.match_indices(&needle).any(|(at, _)| {
        !code[at + needle.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}

/// Every lever the strategic and the battle AI have is read somewhere in the crate. A lever no code
/// reads is a finding: it is removed, or the code that should read it is found.
#[test]
fn every_lever_is_read() {
    let mut rules = shipped().rules.clone();
    let mut names: Vec<(String, String)> = Vec::new();
    rules
        .ai_strategy
        .each(&mut |group, _, name, _| names.push((group.to_string(), name.to_string())));
    rules
        .ai_battle
        .each(&mut |group, name, _| names.push((group.to_string(), name.to_string())));
    assert!(names.len() > 100, "the levers are listed ({})", names.len());
    let code = code();
    let unread: Vec<String> = names
        .iter()
        .filter(|(_, name)| !reads(&code, name))
        .map(|(group, name)| format!("{group}.{name}"))
        .collect();
    assert!(unread.is_empty(), "levers no code reads: {unread:?}");
}

/// The two sides of the scan of the lever check: a name is read as a field, not as part of another.
#[test]
fn a_lever_is_read_only_as_a_field_of_its_own_name() {
    let code = "let a = levers.reach * 2; let b = levers.reach_far; let c = near_reach;";
    assert!(reads(code, "reach"), "levers.reach is a read");
    assert!(reads(code, "reach_far"));
    assert!(!reads(code, "near"), "near_reach is no field");
    assert!(
        !reads("let reach = 1;", "reach"),
        "a local of the name is no field"
    );
    assert!(
        !reads("levers.reached", "reach"),
        "a longer name is another"
    );
}

/// Every `N /* alias */` of a text: (number, alias).
fn aliases_in(text: &str) -> Vec<(u16, String)> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("/* ") {
        let before = rest[..at].trim_end().trim_end_matches(',');
        let digits: String = before
            .chars()
            .rev()
            .take_while(char::is_ascii_digit)
            .collect();
        let after = &rest[at + 3..];
        rest = after;
        let Some(end) = after.find(" */") else { break };
        let alias = &after[..end];
        if digits.is_empty() || !alias.chars().all(|c| c.is_ascii_lowercase() || c == '_') {
            continue;
        }
        let number: String = digits.chars().rev().collect();
        found.push((number.parse().expect("a number"), alias.to_string()));
    }
    found
}

#[test]
fn the_scan_of_aliases_reads_a_number_with_or_without_a_comma() {
    let text = "spawn(w, 104 /* a_b */, 1); (113, /* c */), x /* d */, 7 /* Not an alias */";
    assert_eq!(
        aliases_in(text),
        [(104, "a_b".to_string()), (113, "c".to_string())]
    );
}

/// Every `N /* alias */` of the crate and its tests: (file, number, alias). A number may be followed
/// by a comma, as the formatter leaves one before a comment on its own line.
fn numbers_with_aliases() -> Vec<(String, u16, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut found = Vec::new();
    for path in sources(&root.join("src"))
        .into_iter()
        .chain(sources(&root.join("tests/it")))
    {
        let name = path
            .strip_prefix(root)
            .expect("under the crate")
            .to_string_lossy()
            .to_string();
        // This file's own samples of a wrong alias are no claim about the content.
        if name.ends_with("c7_coupling.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a source file");
        found.extend(
            aliases_in(&text)
                .into_iter()
                .map(|(number, alias)| (name.clone(), number, alias)),
        );
    }
    found
}

/// The ids of the unit, spell, ability, building, race, item, terrain and feature with this number.
fn rows_numbered(content: &Content, number: u16) -> [Option<String>; 8] {
    let r = &content.rules;
    let (terrains, features) = (&content.terrains, &content.features);
    [
        r.units
            .id_numbered(number)
            .map(|u| r.units.get(u).id.clone()),
        r.spells
            .id_numbered(number)
            .map(|s| r.spells.get(s).id.clone()),
        r.abilities
            .id_numbered(number)
            .map(|a| r.abilities.get(a).id.clone()),
        r.buildings
            .id_numbered(number)
            .map(|b| r.buildings.get(b).id.clone()),
        r.races
            .id_numbered(number)
            .map(|x| r.races.get(x).id.clone()),
        r.items
            .id_numbered(number)
            .map(|x| r.items.get(x).id.clone()),
        terrains
            .id_numbered(number)
            .and_then(|x| terrains.get(x))
            .map(|d| d.id.clone()),
        features
            .id_numbered(number)
            .and_then(|x| features.get(x))
            .map(|d| d.id.clone()),
    ]
}

/// Every `N /* alias */` of the crate names that unit, spell, ability, building, race, item, terrain or feature (the check of
/// `f4x-battle`'s class 8, which scans its own tests the same way). Races and items have numbers too.
#[test]
fn every_number_with_an_alias_names_the_row_of_its_alias() {
    let base = shipped();
    let modded = crate::mod_caster_of_magic::with_mod().expect("the mod loads");
    let found = numbers_with_aliases();
    assert!(
        found.len() > 200,
        "the scan finds the numbers ({})",
        found.len()
    );
    let mut wrong = Vec::new();
    for (file, number, alias) in found {
        // A mod's own test names the rows of the game with that mod.
        let content = if file.ends_with("mod_caster_of_magic.rs") {
            &modded
        } else {
            base
        };
        let ids = rows_numbered(content, number);
        if !ids.iter().flatten().any(|id| *id == alias) {
            wrong.push(format!("{file}: {number} /* {alias} */ is none of {ids:?}"));
        }
    }
    wrong.dedup();
    assert!(
        wrong.is_empty(),
        "{} wrong, the first: {:#?}",
        wrong.len(),
        &wrong[..wrong.len().min(15)]
    );
}
