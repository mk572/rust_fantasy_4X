//! The German of the game and of every mod is whole: what the English files hold, the German ones hold too
//! (`docs/text.md`). Names of persons and cities are the same in every language and have no German file.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use f4x_def::help::HelpTopic;
use f4x_def::testdir::mods_dir;
use serde::de::DeserializeOwned;

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;

/// Tables of proper names.
const PROPER: [&str; 4] = ["city", "hero", "rival", "wizard"];

/// The text folder of the game and of each mod that has one.
fn text_folders() -> TestResult<Vec<PathBuf>> {
    let mut all = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("content/text")];
    for entry in std::fs::read_dir(mods_dir())? {
        let folder = entry?.path().join("text");
        if folder.join("en").is_dir() {
            all.push(folder);
        }
    }
    assert!(all.iter().all(|f| f.join("en").is_dir()), "{all:?}");
    Ok(all)
}

fn ron_files(folder: &Path) -> TestResult<Vec<PathBuf>> {
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.extension().is_some_and(|e| e == "ron") {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

fn read<T: DeserializeOwned + Default>(path: &Path) -> TestResult<T> {
    if !path.exists() {
        return Ok(T::default());
    }
    Ok(ron::from_str(&std::fs::read_to_string(path)?)
        .map_err(|e| format!("{}: {e}", path.display()))?)
}

/// The keys of a table: a message's words in quotes, a name's number or word, a sentence's event and voice. Each
/// starts a line and stands before the first colon, a sentence's before its text.
fn keys(path: &Path) -> TestResult<BTreeSet<String>> {
    if !path.exists() {
        return Ok(BTreeSet::new());
    }
    let text = std::fs::read_to_string(path)?;
    let keys = text
        .lines()
        .filter_map(|line| line.strip_prefix("    "))
        .filter_map(|line| match line.chars().next() {
            Some('(') => line.split_once(", text:"),
            Some(c) if c == '"' || c.is_ascii_alphanumeric() => line.split_once(':'),
            _ => None,
        })
        .map(|(key, _)| key.to_string());
    Ok(keys.collect())
}

/// The keys of the tables in `sub` that the German folder lacks.
fn missing_keys(text: &Path, sub: &str) -> TestResult<Vec<String>> {
    let mut missing = Vec::new();
    for en in ron_files(&text.join("en").join(sub))? {
        let name = en.file_name().unwrap_or_default();
        let stem = en.file_stem().unwrap_or_default().to_string_lossy();
        if sub == "name" && PROPER.contains(&stem.as_ref()) {
            continue;
        }
        let of = text.join("de").join(sub).join(name);
        let (want, have) = (keys(&en)?, keys(&of)?);
        assert!(!want.is_empty(), "no keys read from {}", en.display());
        for key in want.difference(&have) {
            missing.push(format!("{}: {key}", of.display()));
        }
    }
    Ok(missing)
}

#[test]
fn every_message_and_name_of_the_game_and_its_mods_has_its_german() -> TestResult {
    let mut missing = Vec::new();
    for text in text_folders()? {
        missing.extend(missing_keys(&text, "")?);
        missing.extend(missing_keys(&text, "name")?);
        missing.extend(missing_keys(&text, "message")?);
    }
    assert!(
        missing.is_empty(),
        "{} missing:\n{}",
        missing.len(),
        missing.join("\n")
    );
    Ok(())
}

/// What a translation may not change: the `{...}` marks and the numbers, whose decimal sign is a comma in German.
fn marks_and_numbers(text: &str) -> (BTreeMap<String, usize>, BTreeMap<String, usize>) {
    let mut marks = BTreeMap::new();
    let mut plain = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('{') {
        plain.push_str(before);
        plain.push(' ');
        let (mark, behind) = after.split_once('}').unwrap_or((after, ""));
        *marks.entry(mark.to_string()).or_insert(0) += 1;
        rest = behind;
    }
    plain.push_str(rest);
    let mut numbers = BTreeMap::new();
    for word in plain.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == ',')) {
        let number = word.trim_matches(['.', ',']).replace(',', ".");
        if !number.is_empty() {
            *numbers.entry(number).or_insert(0) += 1;
        }
    }
    (marks, numbers)
}

#[test]
fn every_help_topic_of_the_game_and_its_mods_has_its_german() -> TestResult {
    let mut problems = Vec::new();
    for text in text_folders()? {
        let of = |lang: &str| text.join(lang).join("help/help.ron");
        let en: Vec<HelpTopic> = read(&of("en"))?;
        let de: Vec<HelpTopic> = read(&of("de"))?;
        let place = of("de");
        let place = place.display();
        for topic in &en {
            let index = topic.index;
            let Some(german) = de.iter().find(|t| t.index == index) else {
                problems.push(format!("{place}: no topic {index} ({})", topic.title));
                continue;
            };
            if german.title.is_empty() || german.text.is_empty() {
                problems.push(format!("{place}: topic {index} is empty"));
            }
            if (&german.picture, german.include) != (&topic.picture, topic.include) {
                problems.push(format!(
                    "{place}: topic {index} has another picture or follow-up"
                ));
            }
            let (want, have) = (
                marks_and_numbers(&topic.text),
                marks_and_numbers(&german.text),
            );
            if want != have {
                problems.push(format!("{place}: topic {index}: {want:?}, German {have:?}"));
            }
        }
        let known: BTreeSet<u16> = en.iter().map(|t| t.index).collect();
        for topic in de.iter().filter(|t| !known.contains(&t.index)) {
            problems.push(format!("{place}: English has no topic {}", topic.index));
        }
    }
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
    Ok(())
}
