//! Class 7: code and content disagree.

use std::path::{Path, PathBuf};

use f4x_def::testdir::shipped;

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

fn reads(code: &str, name: &str) -> bool {
    let needle = format!(".{name}");
    code.match_indices(&needle).any(|(at, _)| {
        !code[at + needle.len()..]
            .chars()
            .next()
            .is_some_and(|c| c.is_alphanumeric() || c == '_')
    })
}

#[test]
fn every_lever_is_read() {
    let mut rules = shipped().rules.copy_to_change();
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
