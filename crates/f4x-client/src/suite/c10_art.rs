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
    // The tables name the pictures of every version's rows (the base holds the union); the pictures of
    // the rows a version brings are in that version mod's folder.
    let mods: Vec<std::path::PathBuf> = std::fs::read_dir(crate::test_app::MODS)
        .expect("the mods")
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|d| d.join("mod.ron").is_file())
        .flat_map(|d| [d.join("assets/art"), d.join("assets-local/art")])
        .collect();
    let mut missing = Vec::new();
    for u in shipped::unit_art() {
        for file in u.picture.iter().chain(&u.portrait) {
            if !app.art.has_file_in(&mods, file) {
                missing.push(format!("unit {}: {file}", u.num));
            }
        }
    }
    let icons = shipped::icon_art();
    let files = icons
        .items
        .iter()
        .map(|i| i.picture.as_str())
        .chain(icons.item_pictures.values().map(String::as_str))
        .chain(icons.battle_info.values().map(String::as_str))
        .chain(icons.buildings.values().map(String::as_str));
    for file in files {
        if !app.art.has_file_in(&mods, file) {
            missing.push(format!("icon: {file}"));
        }
    }
    for w in shipped::wizard_art() {
        let p = &w.pictures;
        let files = [
            &p.portrait,
            &p.mirror,
            &p.talk,
            &p.lab,
            &p.face,
            &p.appear,
            &p.hall,
            &p.summon,
            &p.win,
            &p.hands,
            &p.lose,
            &p.sphere,
            &p.sphere_figure,
            &p.stand,
            &p.pieces,
            &p.seize,
            &p.parade,
            &p.parade_rival,
        ];
        for file in files {
            if !app.art.has_file_in(&mods, file) {
                missing.push(format!("wizard {}: {file}", w.num));
            }
        }
    }
    let icons = shipped::icon_art();
    let slots = crate::item_screen::SLOT_LINES;
    for key in crate::unit_sheet::LIST_LINES
        .iter()
        .chain(crate::unit_sheet::rank_lines())
        .chain(slots)
    {
        if !icons
            .line(key)
            .is_some_and(|(file, _)| app.art.has_file_in(&mods, file))
        {
            missing.push(format!("line {key}"));
        }
    }
    let spells = shipped::spell_art();
    let pictures = spells
        .spells
        .iter()
        .flat_map(|(id, ps)| ps.iter().map(move |p| (format!("spell {id}"), p)))
        .chain(spells.shared.iter().map(|p| ("shared".to_string(), p)));
    for (at, p) in pictures {
        if !app.art.has_file_in(&mods, &p.file) {
            missing.push(format!("{at}: {}", p.file));
        }
    }
    missing.sort();
    assert!(
        missing.is_empty(),
        "{} pictures the tables name that neither the art folder nor a mod has:\n{}",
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
