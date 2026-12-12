//! Class 12 (`docs/f4x-client-test-design.md`): the names the client's code uses and the files that
//! hold them agree.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use f4x_def::testdir::TestResult;

use crate::text::{root, sources};

/// The code of the client, before its tests, with the comments dropped, by file.
pub(crate) fn code() -> Result<Vec<(PathBuf, String)>, Box<dyn std::error::Error>> {
    let mut files = Vec::new();
    sources(&root().join("crates/f4x-client/src"), &mut files)?;
    let mut out = Vec::new();
    for file in files {
        if file.components().any(|c| c.as_os_str() == "suite") {
            continue;
        }
        let src = std::fs::read_to_string(&file)?;
        let body = src.split("\n#[cfg(test)]").next().unwrap_or(&src);
        let body: String = body
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        out.push((file, body));
    }
    Ok(out)
}

/// The action names of `hotkeys.ron`.
pub(crate) fn actions() -> Result<BTreeSet<String>, Box<dyn std::error::Error>> {
    let text = std::fs::read_to_string(root().join("crates/f4x-client/content/hotkeys.ron"))?;
    let file: BTreeMap<String, Vec<String>> = ron::from_str(&text)?;
    Ok(file.into_keys().collect())
}

/// The string literals the code hands to a call of `name`: `.pressed("end_turn", ...)`.
fn literals_of_calls(code: &str, names: &[&str]) -> Vec<String> {
    let mut out = Vec::new();
    for name in names {
        for part in code.split(&format!("{name}(")).skip(1) {
            let part = part.trim_start();
            if let Some(rest) = part.strip_prefix('"') {
                if let Some(end) = rest.find('"') {
                    out.push(rest[..end].to_string());
                }
            }
        }
    }
    out
}

#[test]
fn every_hotkey_the_code_asks_for_is_in_the_file() -> TestResult {
    let known = actions()?;
    let mut missing = Vec::new();
    for (file, code) in code()? {
        for action in literals_of_calls(&code, &["pressed", "pressed_moving", "down", "uses_key"]) {
            // `Input::key_pressed("..")`-like calls take a key, not an action: only the names that
            // look like an action (lower case with underscores) are held to the file.
            let looks_like_action = action.chars().all(|c| c.is_ascii_lowercase() || c == '_');
            if looks_like_action && !known.contains(&action) {
                missing.push(format!("{}: {action}", file.display()));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "actions the code asks for that hotkeys.ron lacks: {missing:#?}"
    );
    Ok(())
}

/// Kinds that two modals share on purpose, with why. `open` would replace the first with the second,
/// so a shared kind is only for notices that are enqueued, never opened.
const SHARED_KINDS: &[(&str, &str)] = &[(
    "built",
    "a finished building and a finished unit or housing are one family of notice: `has` and `remove` \
     treat them together, and both are only enqueued",
)];

/// Every modal's kind name and the files that give it one.
pub(crate) fn modal_kinds() -> Result<BTreeMap<String, Vec<String>>, Box<dyn std::error::Error>> {
    let mut named: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let consts: BTreeMap<String, String> = {
        let text = std::fs::read_to_string(root().join("crates/f4x-client/src/modal.rs"))?;
        text.lines()
            .filter_map(|l| {
                let l = l.trim().strip_prefix("pub(crate) const ")?;
                let (name, rest) = l.split_once(": &str = \"")?;
                Some((name.to_string(), rest.split('"').next()?.to_string()))
            })
            .collect()
    };
    for (file, code) in code()? {
        for part in code.split("fn kind(&self) -> &'static str {").skip(1) {
            let body = part.split('}').next().unwrap_or("").trim();
            let name = match body.strip_prefix("kind::") {
                Some(c) => consts.get(c).cloned().ok_or(format!("{c} is not a kind"))?,
                None => body.trim_matches('"').to_string(),
            };
            named
                .entry(name)
                .or_default()
                .push(file.display().to_string());
        }
    }
    Ok(named)
}

#[test]
fn no_two_kinds_of_modal_answer_to_the_same_name() -> TestResult {
    let named = modal_kinds()?;
    let twice: Vec<_> = named
        .iter()
        .filter(|(name, files)| files.len() > 1 && !SHARED_KINDS.iter().any(|(n, _)| n == name))
        .collect();
    assert!(
        twice.is_empty(),
        "one kind name for two modals (the second would replace the first): {twice:#?}"
    );
    assert!(
        named.len() > 40,
        "the scan found only {} kinds",
        named.len()
    );
    Ok(())
}
