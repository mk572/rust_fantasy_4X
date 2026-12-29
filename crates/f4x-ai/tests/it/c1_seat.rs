//! Class 1: the AI reaches past its seat.

use std::path::{Path, PathBuf};

use f4x_def::testdir::shipped;

use crate::support::{digest, end_text, played, Played, Stretch};

pub(crate) fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

pub(crate) fn sources(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut entries: Vec<_> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .map(|e| e.expect("a folder entry").path())
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            out.extend(sources(&path));
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
    out
}

#[test]
fn the_games_are_their_commands() {
    let mut stretches: Vec<(&Played, usize, &Stretch)> = played()
        .iter()
        .flat_map(|g| g.stretches.iter().enumerate().map(move |(n, s)| (g, n, s)))
        .collect();
    // The last rounds of a game are the longest to play: they go first, so that none is left over at the end.
    stretches.sort_by_key(|&(_, n, _)| std::cmp::Reverse(n));
    f4x_def::testdir::par_map(&stretches, |(game, n, stretch)| {
        let name = &game.name;
        let replay = stretch.replay.as_ref().unwrap_or_else(|| {
            panic!("{name}, stretch {n}: the record broke (a command that cannot be written)")
        });
        let (again, _) = replay
            .play(shipped().clone(), usize::MAX)
            .unwrap_or_else(|e| panic!("{name}, stretch {n}: the record plays again: {e:?}"));
        assert!(
            digest(&end_text(&again)) == stretch.end,
            "{name}, stretch {n}: the rounds played again from their commands differ from those played"
        );
    });
}

// What is read once and never changes, and the note of the last order.
const KEPT: [&str; 6] = [
    "src/lever.rs:FROM_ENVIRONMENT",
    "src/lever.rs:MADE",
    "src/battle/lever.rs:FROM_ENVIRONMENT",
    "src/lib.rs:LAST_ORDER",
    "src/setting/mod.rs:SHIPPED",
    "src/setting/mod.rs:LIMITS",
];

const MARKS: [&str; 7] = [
    "static ",
    "Instant::now",
    "SystemTime",
    "rand::",
    "RandomState",
    "GameRng::new",
    "getrandom",
];

#[test]
fn the_ai_keeps_no_state_and_no_dice_outside_its_plans() {
    let dir = crate_dir();
    let mut found = Vec::new();
    for path in sources(&dir.join("src")) {
        let file = path
            .strip_prefix(&dir)
            .expect("under the crate")
            .to_string_lossy()
            .replace('\\', "/");
        let text = std::fs::read_to_string(&path).expect("a source file");
        for (i, line) in text.lines().enumerate() {
            let code = line.split("//").next().unwrap_or_default();
            for mark in MARKS {
                let Some(at) = code.find(mark) else { continue };
                if mark == "static " && code[..at].ends_with('\'') {
                    continue;
                }
                let name = code[at + mark.len()..]
                    .trim_start_matches("mut ")
                    .split(|c: char| !c.is_alphanumeric() && c != '_')
                    .next()
                    .unwrap_or_default();
                if !KEPT.contains(&format!("{file}:{name}").as_str()) {
                    found.push(format!("{file}:{}: {}", i + 1, line.trim()));
                }
            }
        }
    }
    assert!(
        found.is_empty(),
        "state or chance outside the AI's plans:\n{}",
        found.join("\n")
    );
}

#[test]
fn the_lint_refuses_the_world_the_game_and_the_ways_past_the_seat() {
    let text = std::fs::read_to_string(crate_dir().join("clippy.toml")).expect("clippy.toml");
    let table: toml_lite::Table = toml_lite::parse(&text);
    for (key, path) in [
        ("disallowed-types", "f4x_core::world::World"),
        ("disallowed-types", "f4x_master::Game"),
        ("disallowed-methods", "f4x_master::Game::apply"),
        ("disallowed-methods", "f4x_master::Seat::game_mut"),
    ] {
        assert!(
            table.lists(key, path),
            "clippy.toml no longer lists {path} under {key}"
        );
    }
}

mod toml_lite {
    pub struct Table(Vec<(String, String)>);

    impl Table {
        pub fn lists(&self, key: &str, path: &str) -> bool {
            self.0.iter().any(|(k, p)| k == key && p == path)
        }
    }

    pub fn parse(text: &str) -> Table {
        let mut key = String::new();
        let mut out = Vec::new();
        for line in text.lines().map(str::trim) {
            if line.starts_with('#') {
                continue;
            }
            if let Some((k, _)) = line.split_once("= [") {
                key = k.trim().to_string();
            }
            if let Some(rest) = line.split("path = \"").nth(1) {
                if let Some(path) = rest.split('"').next() {
                    out.push((key.clone(), path.to_string()));
                }
            }
        }
        Table(out)
    }
}
