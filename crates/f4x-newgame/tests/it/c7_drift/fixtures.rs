//! The saved fresh games that the unit tests of `f4x-core` load instead of making a world (core
//! sits below this crate and cannot): `crates/f4x-core/tests/saves/fresh_w<wizards>_s<seed>.save`.
//! The test checks that each file is the game `new_game` makes today, so a change of the map
//! generator or the setup shows up here and the files are refreshed on purpose:
//! `F4X_REFRESH_FIXTURES=1 cargo test -p f4x-newgame --test it fixtures`, then read the tests of
//! `f4x-core` that load them.

use f4x_def::testdir::{shipped, TestResult};
use f4x_newgame::setup::{new_game, NewGame};

/// The file of the fresh game with `wizards` wizards on `seed` (`f4x_core::world::testutil::fresh`), or of the
/// one made on the mod `name` (`fresh_mod`).
fn fresh_file(name: Option<&str>, wizards: u8, seed: u64) -> std::path::PathBuf {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../f4x-core/tests/saves");
    match name {
        None => dir.join(format!("fresh_w{wizards}_s{seed}.save")),
        Some(name) => dir.join(format!("fresh_{name}_w{wizards}_s{seed}.save")),
    }
}

/// The games core's tests load: `(wizards, seed)`, every one played by the computer.
pub const FIXTURES: &[(u8, u64)] = &[(2, 7), (3, 3), (3, 7), (3, 11)];

/// The games made on a mod, for the tests that play it: `(mod, wizards, seed)` (`f4x_core::world::testutil::MOD_FRESH_WORLDS`).
pub const MOD_FIXTURES: &[(&str, u8, u64)] = &[
    ("caster_of_magic", 2, 7),
    ("caster_of_magic", 3, 3),
    ("warlord", 2, 7),
    ("warlord", 3, 3),
];

#[test]
fn the_fresh_games_core_loads_are_what_new_game_makes() -> TestResult {
    let refresh = std::env::var_os("F4X_REFRESH_FIXTURES").is_some();
    let mut stale = Vec::new();
    let games = FIXTURES
        .iter()
        .map(|&(wizards, seed)| (None, wizards, seed))
        .chain(
            MOD_FIXTURES
                .iter()
                .map(|&(name, wizards, seed)| (Some(name), wizards, seed)),
        );
    for (name, wizards, seed) in games {
        // A mod's game is made on the mod's content, at the level its new-game screen starts on.
        let owned = name.map(crate::support::with_mod);
        let content = owned.as_ref().unwrap_or_else(|| shipped());
        let settings = owned.as_ref().and_then(|c| c.settings.default_game());
        let mut spec = NewGame {
            seed,
            all_ai: true,
            ..NewGame::with_wizards(wizards)
        };
        if let Some(mut settings) = settings {
            settings.basic.opponents = wizards.saturating_sub(1);
            spec.settings = settings;
        }
        let (world, rng) = new_game(content, &spec)?;
        // The generator as the setup left it goes beside the world.
        let path = fresh_file(name, wizards, seed);
        for (path, text) in [
            (path.with_extension("rng"), ron::to_string(&rng)? + "\n"),
            (path, world.snapshot().to_text()?),
        ] {
            if refresh {
                std::fs::create_dir_all(path.parent().ok_or("no folder")?)?;
                std::fs::write(&path, &text)?;
            } else if std::fs::read_to_string(&path).ok().as_deref() != Some(text.as_str()) {
                stale.push(path.display().to_string());
            }
        }
    }
    assert!(
        stale.is_empty(),
        "stale or missing: {stale:?}; refresh with F4X_REFRESH_FIXTURES=1 cargo test -p f4x-newgame --test it fixtures"
    );
    Ok(())
}
