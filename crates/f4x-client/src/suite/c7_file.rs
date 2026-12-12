//! Class 7 (`docs/f4x-client-test-design.md`): the player's files. Today: a test app never writes
//! the working folder.

use super::support::{app, OPENERS};
use crate::input::Input;
use macroquad::prelude::KeyCode;
use std::path::Path;

#[test]
fn a_test_app_keeps_the_players_files_in_a_folder_of_its_own() {
    let mut app = app();
    assert_ne!(app.player_dir, Path::new("."));
    app.save_preferences();
    let file = app.player_dir.join(crate::preferences::FILE);
    assert!(file.is_file(), "the preferences went to {}", file.display());
}

#[test]
fn opening_and_answering_every_screen_leaves_the_working_folder_alone() {
    // What the working folder holds before: the player's files of a real run are in its `settings/`.
    // The folders a real run keeps the player's files in: what they hold is not touched.
    let folders = [Path::new(crate::player_files::FOLDER), Path::new("saves")];
    let state = || -> Vec<_> {
        folders
            .iter()
            .map(|f| {
                (
                    std::fs::metadata(f).and_then(|m| m.modified()).ok(),
                    std::fs::read_dir(f).map(|d| d.count()).ok(),
                )
            })
            .collect()
    };
    let before = state();
    for opener in OPENERS {
        let mut app = app();
        (opener.open)(&mut app);
        for key in [KeyCode::Enter, KeyCode::Y, KeyCode::Space, KeyCode::Escape] {
            super::support::frame(&mut app, &Input::key(key));
        }
    }
    assert_eq!(
        state(),
        before,
        "a test changed settings/ or saves/ of the working folder"
    );
}
