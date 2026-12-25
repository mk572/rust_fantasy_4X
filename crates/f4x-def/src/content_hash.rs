//! The guard of the content files: a `content.sha256` record per crate (`docs/content-policy.md`).

use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::Path;

pub const RECORD: &str = "content.sha256";

pub fn hex_of(bytes: &[u8]) -> String {
    hex(bytes)
}

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn collect(dir: &Path, root: &Path, out: &mut BTreeMap<String, String>) -> Result<(), String> {
    let entries = std::fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| e.to_string())?;
        let path = entry.path();
        let kind = entry
            .file_type()
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if kind.is_dir() {
            if path.file_name().is_some_and(|n| n != "target") {
                collect(&path, root, out)?;
            }
        } else if kind.is_file() && path.extension().is_some_and(|e| e == "ron") {
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let name = path
                .strip_prefix(root)
                .map_err(|e| e.to_string())?
                .components()
                .map(|c| c.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.insert(name, hex(&bytes));
        }
    }
    Ok(())
}

pub fn hashes_of(crate_dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut out = BTreeMap::new();
    collect(crate_dir, crate_dir, &mut out)?;
    Ok(out)
}

pub fn recorded(crate_dir: &Path) -> Result<BTreeMap<String, String>, String> {
    let file = crate_dir.join(RECORD);
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    text.lines()
        .map(|line| {
            line.split_once("  ")
                .map(|(hash, path)| (path.to_string(), hash.to_string()))
                .ok_or_else(|| format!("{RECORD}: bad line \"{line}\""))
        })
        .collect()
}

pub fn differences(crate_dir: &Path) -> Result<Vec<String>, String> {
    let now = hashes_of(crate_dir)?;
    let then = recorded(crate_dir)?;
    let mut out = Vec::new();
    for (path, hash) in &now {
        match then.get(path) {
            None => out.push(format!("added: {path}")),
            Some(old) if old != hash => out.push(format!("changed: {path}")),
            Some(_) => {}
        }
    }
    out.extend(
        then.keys()
            .filter(|p| !now.contains_key(*p))
            .map(|p| format!("removed: {p}")),
    );
    Ok(out)
}

/// For the tests: fails when a file differs from the record.
#[expect(clippy::panic, reason = "a check for tests")]
pub fn assert_unchanged(crate_dir: &Path) {
    let differ = differences(crate_dir).unwrap_or_else(|e| panic!("{e}"));
    assert!(
        differ.is_empty(),
        "the .ron files of {} differ from {RECORD}:\n  {}\nIf the change is meant, record it with \
         `python3 scripts/ron_hashes.py --update` and commit {RECORD} with it; if not, find out \
         who changed the files.",
        crate_dir.display(),
        differ.join("\n  ")
    );
}

/// Every file of every folder counts: a file of a mod adds to the one of the same name below it.
pub fn fingerprint_of(dirs: &[&Path]) -> String {
    let mut lines = String::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        let files: BTreeMap<String, String> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_file() && path.extension().is_some_and(|e| e == "ron"))
            .filter_map(|path| {
                let name = path.file_name()?.to_string_lossy().into_owned();
                Some((name, hex(&std::fs::read(&path).ok()?)))
            })
            .collect();
        for (name, hash) in files {
            lines.push_str(&format!("{name} {hash}\n"));
        }
    }
    hex(lines.as_bytes())
}
