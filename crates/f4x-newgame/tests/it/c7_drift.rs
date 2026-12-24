//! Class 7 (`docs/f4x-newgame-test-design.md`): the world does not drift unnoticed.

mod fixtures;

use crate::support::*;

#[test]
fn a_game_of_another_seed_is_not_the_pinned_fresh_game() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../f4x-core/tests/saves/fresh_w3_s7.save");
    let pinned = std::fs::read_to_string(path).expect("the pinned game");
    let other = WorldCase {
        seed: 8,
        wizards: 3,
        ..standard()
    };
    let text = fresh_game(other).snapshot().to_text().expect("saves");
    assert_ne!(pinned, text);
}

#[test]
fn the_pinned_games_have_the_seeds_and_numbers_of_wizards_core_asks_for() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../f4x-core/tests/saves");
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .expect("the fixtures folder")
        .map(|e| {
            e.expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|n| n.starts_with("fresh_"))
        .collect();
    files.sort();
    let mut wanted: Vec<String> = fixtures::FIXTURES
        .iter()
        .flat_map(|&(w, s)| ["rng", "save"].map(|kind| format!("fresh_w{w}_s{s}.{kind}")))
        .collect();
    wanted.extend(
        fixtures::MOD_FIXTURES.iter().flat_map(|&(m, w, s)| {
            ["rng", "save"].map(|kind| format!("fresh_{m}_w{w}_s{s}.{kind}"))
        }),
    );
    wanted.sort();
    assert_eq!(files, wanted);
    assert_eq!(
        fixtures::MOD_FIXTURES,
        f4x_core::world::testutil::MOD_FRESH_WORLDS
    );
}
