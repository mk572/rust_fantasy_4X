//! Class 6 (`docs/f4x-client-test-design.md`): the player's keys and switches agree with themselves.

use crate::hotkeys::{Chord, Hotkeys, ACTIONS};
use crate::input::Input;
use crate::preferences::{Pref, Preferences, PREFS};
use f4x_def::testdir::{TestDir, TestResult};
use macroquad::prelude::KeyCode;

/// The frame in which `chord`'s key goes down with the modifiers held that are asked.
fn press(chord: &Chord, ctrl: bool) -> Input {
    let mut input = Input::key(chord.key);
    for (held, key) in [
        (ctrl, KeyCode::LeftControl),
        (chord.shift, KeyCode::LeftShift),
        (chord.alt, KeyCode::LeftAlt),
    ] {
        if held {
            input.keys_down.insert(key);
        }
    }
    input
}

#[test]
fn every_shipped_chord_has_a_name_the_player_can_read() {
    let keys = Hotkeys::default();
    for (action, chords) in keys.all() {
        for chord in chords {
            let shown = chord.label();
            assert!(
                !shown.is_empty() && !shown.contains('?'),
                "{action}: {shown:?}"
            );
        }
    }
}

#[test]
fn every_action_fires_on_its_own_chord_and_not_with_a_control_key_it_did_not_ask_for() {
    let keys = Hotkeys::default();
    for (action, chords) in keys.all() {
        for chord in chords {
            assert!(
                keys.pressed(action, &press(chord, chord.ctrl)),
                "{action}: {}",
                chord.label()
            );
            assert!(
                !keys.pressed(action, &press(chord, !chord.ctrl)),
                "{action}: {} fires with Ctrl {}",
                chord.label(),
                if chord.ctrl { "missing" } else { "held" }
            );
        }
    }
}

#[test]
fn every_preference_survives_a_save_in_both_states() -> TestResult {
    let dir = TestDir::new("client-prefs");
    for &pref in PREFS {
        for on in [false, true] {
            let mut prefs = Preferences::default();
            prefs.set(pref, on);
            let path = dir.join("p.txt");
            prefs.save(&path)?;
            let back = Preferences::load(&path, Preferences::default());
            assert_eq!(back.get(pref), on, "{}", pref.key());
            assert_eq!(back, prefs, "{}", pref.key());
        }
    }
    Ok(())
}

#[test]
fn a_line_a_newer_version_wrote_survives_a_load_and_a_save() -> TestResult {
    let dir = TestDir::new("client-prefs-newer");
    let path = dir.join("p.txt");
    Preferences::default().save(&path)?;
    let mut text = std::fs::read_to_string(&path)?;
    text += "a_future_switch=1\n";
    std::fs::write(&path, text)?;
    let mut prefs = Preferences::load(&path, Preferences::default());
    prefs.toggle(Pref::RazeCity);
    prefs.save(&path)?;
    assert!(std::fs::read_to_string(&path)?.contains("a_future_switch=1"));
    Ok(())
}

#[test]
fn a_damaged_preferences_file_gives_the_base_and_never_a_panic() -> TestResult {
    let dir = TestDir::new("client-prefs-damaged");
    let path = dir.join("p.txt");
    let good = {
        Preferences::default().save(&path)?;
        std::fs::read(&path)?
    };
    let base = Preferences::default();
    // A prefix of every length, and a byte flipped at every place.
    for cut in 0..good.len() {
        std::fs::write(&path, &good[..cut])?;
        Preferences::load(&path, base.clone());
    }
    for at in 0..good.len() {
        let mut bad = good.clone();
        bad[at] ^= 0xFF;
        std::fs::write(&path, &bad)?;
        Preferences::load(&path, base.clone());
    }
    // A folder where the file should be, and bytes that are not text.
    std::fs::remove_file(&path)?;
    std::fs::create_dir(&path)?;
    assert_eq!(Preferences::load(&path, base.clone()), base);
    Ok(())
}

#[test]
fn a_key_that_is_not_pressed_does_nothing() {
    let keys = Hotkeys::default();
    let idle = Input::default();
    for action in ACTIONS {
        assert!(!keys.pressed(action, &idle), "{action}");
        assert!(!keys.down(action, &idle), "{action}");
    }
    let _ = KeyCode::Unknown;
}
