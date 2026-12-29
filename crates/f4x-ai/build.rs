//! Builds the AI settings of the game's mods (`mods/<mod id>/`) into the crate, so that a copy of the crate, the frozen
//! reference too, carries its own and reads no other's.

use std::fmt::Write;
use std::path::{Path, PathBuf};

const FILES: [&str; 2] = ["ai_strategy.ron", "ai_battle.ron"];

fn entries(dir: &Path) -> Vec<PathBuf> {
    let read = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let mut found: Vec<PathBuf> = read
        .map(|e| e.expect("an entry of the folder").path())
        .filter(|p| {
            !p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .collect();
    found.sort();
    found
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=mods");
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let mut rows = String::new();
    for folder in entries(&root.join("mods")) {
        for path in entries(&folder) {
            let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
            let (id, file) = (name(&folder).expect("a name"), name(&path).expect("a name"));
            assert!(
                FILES.contains(&file.as_str()),
                "{}: no file of the AI; it reads {FILES:?}",
                path.display()
            );
            writeln!(rows, "    ({id:?}, {file:?}, include_str!({path:?})),").expect("written");
        }
    }
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("set by cargo"));
    let text = format!("&[\n{rows}]\n");
    std::fs::write(out.join("mods.rs"), text).expect("the table is written");
}
