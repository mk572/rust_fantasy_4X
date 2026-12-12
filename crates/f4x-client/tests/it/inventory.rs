//! Class 14 (`docs/f4x-client-test-design.md`): what the client has, pinned, so that a new screen,
//! prompt, key or switch is a change somebody sees. Refresh with
//! `F4X_REFRESH_PINS=1 cargo test -p f4x-client --test it inventory` and read the diff.

use std::collections::BTreeMap;
use std::path::Path;

use f4x_def::testdir::{pin, TestResult};

use crate::coupling::modal_kinds;
use crate::text::root;

const REFRESH: &str = "F4X_REFRESH_PINS=1 cargo test -p f4x-client --test it inventory";

/// The variants of `pub enum Screen` in `view.rs`.
fn screens() -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let text = std::fs::read_to_string(root().join("crates/f4x-client/src/view.rs"))?;
    let start = text.find("pub enum Screen {").ok_or("no Screen enum")?;
    let body = &text[start..];
    let body = &body[..body.find("\n}").ok_or("the Screen enum does not end")?];
    Ok(body
        .lines()
        .skip(1)
        .filter(|l| {
            l.starts_with("    ") && !l.starts_with("     ") && !l.trim_start().starts_with("//")
        })
        .map(|l| {
            l.trim()
                .trim_end_matches(',')
                .split('(')
                .next()
                .unwrap_or("")
                .to_string()
        })
        .collect())
}

/// The inventory, one line for each kind of thing: `name: field=value ...` (`pin` reports the fields
/// that moved).
fn inventory() -> Result<BTreeMap<String, String>, Box<dyn std::error::Error>> {
    let mut now = BTreeMap::new();
    let screens = screens()?;
    now.insert(
        "screens".to_string(),
        format!("count={} names={}", screens.len(), screens.join(",")),
    );
    let kinds = modal_kinds()?;
    now.insert(
        "modal_kinds".to_string(),
        format!(
            "count={} names={}",
            kinds.len(),
            kinds.keys().cloned().collect::<Vec<_>>().join(",")
        ),
    );
    let keys = std::fs::read_to_string(root().join("crates/f4x-client/content/hotkeys.ron"))?;
    let keys: BTreeMap<String, Vec<String>> = ron::from_str(&keys)?;
    for (action, chords) in &keys {
        now.insert(
            format!("hotkey {action}"),
            format!("chords={}", chords.join("+").replace(' ', "")),
        );
    }
    let settings =
        std::fs::read_to_string(root().join("crates/f4x-client/content/client_settings.ron"))?;
    let mut switches: Vec<String> = settings
        .lines()
        .filter_map(|l| {
            let l = l.trim().strip_prefix('"')?;
            let (name, rest) = l.split_once("\": ")?;
            Some(format!("{name}={}", rest.starts_with("true")))
        })
        .collect();
    switches.sort();
    now.insert(
        "switches".to_string(),
        format!("count={} {}", switches.len(), switches.join(" ")),
    );
    let text = root().join("crates/f4x-lang/content/text");
    for lang in std::fs::read_dir(&text)? {
        let lang = lang?.path();
        if !lang.is_dir() {
            continue;
        }
        let name = lang
            .file_name()
            .ok_or("a language has no name")?
            .to_string_lossy()
            .into_owned();
        let mut keys = 0;
        for file in std::fs::read_dir(&lang)? {
            let path = file?.path();
            if path.extension().is_some_and(|e| e == "ron") {
                let entries: BTreeMap<String, ron::Value> =
                    ron::from_str(&std::fs::read_to_string(&path)?)?;
                keys += entries.len();
            }
        }
        now.insert(format!("text {name}"), format!("chords={keys}"));
    }
    Ok(now)
}

#[test]
fn the_screens_prompts_keys_switches_and_messages_are_what_was_pinned() -> TestResult {
    pin::check(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pins/inventory.txt"),
        "# What the client has (class 14 of docs/f4x-client-test-design.md). Refresh: see inventory.rs.\n",
        REFRESH,
        &inventory()?,
    );
    Ok(())
}

#[test]
fn the_pin_can_fail() -> TestResult {
    // The comparison must be able to say no: a screen added to a copy of the inventory moves it.
    let mut other = inventory()?;
    let line = other.get_mut("screens").ok_or("no screens line")?;
    *line = line.replace("count=", "count=1");
    let moved = std::panic::catch_unwind(|| {
        pin::check(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/pins/inventory.txt"),
            "",
            REFRESH,
            &other,
        )
    });
    assert!(moved.is_err(), "a changed inventory was accepted");
    Ok(())
}
