//! Class 10 of `docs/f4x-client-test-design.md`: the art and the sound match the content. The tables are
//! checked against the rules at every start (`asset_check`, tested there); here the pictures they name are looked
//! for in the author's art folder, and the music every screen and prompt asks for is a track that exists.

use crate::audio::music;
use crate::test_app::shipped;

use super::support::{app, app_with_art, frame, OPENERS};

#[test]
fn every_picture_the_shipped_tables_name_is_in_the_art_folder() {
    let Some(app) = app_with_art("every_picture_the_shipped_tables_name_is_in_the_art_folder")
    else {
        return;
    };
    let mut missing = Vec::new();
    for u in shipped::unit_art() {
        let mut wanted: Vec<(String, usize)> = u.art.iter().cloned().collect();
        wanted.extend(u.portrait.map(|p| ("portrait".to_string(), p)));
        for (lbx, entry) in wanted {
            if !app.art.has_picture_in(&[], &lbx, entry) {
                missing.push(format!("unit {}: {lbx} {entry}", u.id));
            }
        }
    }
    let spells = shipped::spell_art();
    let pictures = spells
        .spells
        .iter()
        .flat_map(|(id, ps)| ps.iter().map(move |p| (format!("spell {id}"), p)))
        .chain(spells.shared.iter().map(|p| ("shared".to_string(), p)));
    for (at, p) in pictures {
        if !app.art.has_picture_in(&[], &p.lbx, p.entry) {
            missing.push(format!("{at}: {} {}", p.lbx, p.entry));
        }
    }
    missing.sort();
    assert!(
        missing.is_empty(),
        "{} pictures the tables name that the art folder lacks:\n{}",
        missing.len(),
        missing.join("\n")
    );
}

#[test]
fn the_music_every_screen_and_prompt_asks_for_is_a_track_that_exists() {
    let mut app = app();
    let mut asked = 0;
    for o in OPENERS {
        (o.open)(&mut app);
        // Two frames: a page asks for its music after it has drawn.
        frame(&mut app, &crate::input::Input::default());
        frame(&mut app, &crate::input::Input::default());
        if let Some(track) = app.want_music() {
            asked += 1;
            assert!(
                track.entry <= music::FANFARE,
                "{}: track {} is past the last entry of MUSIC.LBX",
                o.name,
                track.entry
            );
            assert!(
                !(track.event && track.looped),
                "{}: an event piece that loops never ends",
                o.name
            );
        }
    }
    assert!(asked > 5, "only {asked} screens asked for music");
}

#[test]
fn a_silent_game_asks_the_sound_for_nothing_and_survives_every_screen() {
    let mut app = app();
    assert!(!app.sound_on, "tests run without a sound device");
    for o in OPENERS {
        (o.open)(&mut app);
        frame(&mut app, &crate::input::Input::default());
    }
    // Asking for music of a muted app changes nothing and does not touch a device.
    let want = app.want_music();
    app.audio.music(want);
}
