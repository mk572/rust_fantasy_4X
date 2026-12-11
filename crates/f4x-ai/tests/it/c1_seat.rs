//! Class 1 (`docs/f4x-ai-test-design.md`): the AI reaches past its seat. The types and the lint
//! hold the boundary (task 906); these tests catch what they let through.

use std::path::{Path, PathBuf};

use f4x_def::testdir::shipped;

use crate::support::{end_text, played};

/// The crate's own folder.
pub(crate) fn crate_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Every `.rs` file under `dir`, in order.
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

/// The turn is its commands: every game of the cut, played again from its record (the commands
/// the players sent and the steps of the turn order, nothing else), ends where the played game
/// ended. A write that does not go through a command (a cache, an interior mutability, a static)
/// would leave the two apart.
#[test]
fn the_games_are_their_commands() {
    // Each game replays on its own, so they run on every core, failing as the loop did.
    f4x_def::testdir::par_map(played(), |game| {
        let replay = game.replay.as_ref().unwrap_or_else(|| {
            panic!(
                "{}: the record broke (a command that cannot be written)",
                game.name
            )
        });
        let (again, _) = replay
            .play(shipped().clone(), usize::MAX)
            .unwrap_or_else(|e| panic!("{}: the record plays again: {e:?}", game.name));
        assert!(
            end_text(&again) == game.end,
            "{}: the game played again from its commands differs from the game played",
            game.name
        );
    });
}

/// The state the AI may keep outside its `Ai`: the levers read once from the environment, and
/// the last order sent, for the report of a panic. `file:name` of each.
const KEPT: [&str; 4] = [
    "src/lever.rs:FROM_ENVIRONMENT",
    "src/lever.rs:MADE",
    "src/battle/lever.rs:FROM_ENVIRONMENT",
    "src/lib.rs:LAST_ORDER",
];

/// What makes state or chance of its own: a static (outside the list above, a thread local's
/// too), a clock, a random generator or hasher.
const MARKS: [&str; 7] = [
    "static ",
    "Instant::now",
    "SystemTime",
    "rand::",
    "RandomState",
    "GameRng::new",
    "getrandom",
];

/// No back channel and no dice of its own: no source line of the crate keeps state between AIs or
/// between turns outside an `Ai`, or draws, beyond [`KEPT`]. A state of its own could let one AI
/// tell another what its player knows, or make the same game play another way (class 4).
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
                // `'static` is a lifetime, not a static.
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

/// The lint is on: `clippy.toml` still refuses the world, the game, `Game::apply` and the seat's way
/// past itself, so the guard cannot be dropped quietly.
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

/// Just enough of TOML to read `clippy.toml`: which paths each list names.
mod toml_lite {
    pub struct Table(Vec<(String, String)>);

    impl Table {
        pub fn lists(&self, key: &str, path: &str) -> bool {
            self.0.iter().any(|(k, p)| k == key && p == path)
        }
    }

    /// The `path = "..."` entries, each with the list it stands in.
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
