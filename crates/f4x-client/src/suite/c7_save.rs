//! Class 7 of `docs/f4x-client-test-design.md`, the rest: a save the client writes loads back and writes the
//! same file again, at each round of a short play; a damaged save is refused, names a cause, and leaves the game
//! as it was; a save that needs a mod the player does not have is not taken without it; the hall of fame keeps
//! its order and survives damage.

use std::path::Path;

use f4x_def::testdir::{deep, evenly, example_mod_dir, sample, TestDir};

use crate::hall_of_fame::{self, Entry};
use crate::view::App;

use super::support::app;

/// A save is a couple of hundred kilobytes: a deep run tries this many cuts and flips, spread over the file, not each byte.
const DEEP_MOST: usize = 400;

fn bytes_of(app: &mut App, dir: &Path, name: &str) -> Vec<u8> {
    let path = dir.join(name);
    app.save_to(&path);
    std::fs::read(&path).expect("the save was written")
}

#[test]
fn a_save_loads_back_and_saves_the_same_file_at_each_round() -> Result<(), String> {
    let dir = TestDir::new("client-save-trip");
    let mut app = app();
    let rounds = if deep() { 10 } else { 3 };
    for round in 0..rounds {
        let first = bytes_of(&mut app, &dir, "a.save");
        app.load_from(&dir.join("a.save"))?;
        let second = bytes_of(&mut app, &dir, "b.save");
        assert!(
            first == second,
            "round {round}: the save written after a load differs from the one loaded ({} and {} bytes)",
            first.len(),
            second.len()
        );
        app.end_turns(1);
    }
    Ok(())
}

/// What the game is, for "as it was": the round and the bytes a save of it gives.
fn state(app: &mut App, dir: &Path) -> (u32, Vec<u8>) {
    let round = app.game.round();
    (round, bytes_of(app, dir, "state.save"))
}

fn must_refuse_and_keep(app: &mut App, dir: &TestDir, bad: &[u8], what: &str) {
    let file = dir.join("bad.save");
    std::fs::write(&file, bad).expect("write");
    let before = state(app, dir);
    let got = app.load_from(&file);
    let err = got.expect_err(what);
    assert!(!err.trim().is_empty(), "{what}: a refusal with no words");
    assert_eq!(state(app, dir), before, "{what}: the game changed");
}

#[test]
fn a_damaged_save_is_refused_and_the_game_stays() {
    let dir = TestDir::new("client-save-damaged");
    let mut app = app();
    app.end_turns(1);
    let good = bytes_of(&mut app, &dir, "good.save");
    assert!(good.len() > 1000, "a save of {} bytes", good.len());
    must_refuse_and_keep(&mut app, &dir, b"", "an empty file");
    must_refuse_and_keep(&mut app, &dir, &good[..good.len() / 2], "half a file");
    // Cut at lengths across the file; the whole file is the one length that loads.
    // (A file that only lost its last newline is the same save.)
    let whole = good.trim_ascii_end().len();
    let lengths: Vec<usize> = (0..whole).collect();
    for cut in evenly(&lengths, sample(lengths.len(), 12).min(DEEP_MOST)) {
        must_refuse_and_keep(&mut app, &dir, &good[..cut], &format!("cut at {cut}"));
    }
    // A newer version of the format loads nothing.
    let written = format!("version: {}", f4x_core::world::save::SAVE_VERSION);
    let text = String::from_utf8_lossy(&good).replace(&written, "version: 99");
    must_refuse_and_keep(&mut app, &dir, text.as_bytes(), "a newer save version");
    // A directory where the file should be.
    let folder = dir.join("folder.save");
    std::fs::create_dir_all(&folder).expect("dir");
    let before = state(&mut app, &dir);
    assert!(app.load_from(&folder).is_err(), "a folder is no save");
    assert_eq!(state(&mut app, &dir), before);
    assert!(app.load_from(&dir.join("not-there.save")).is_err());
}

#[test]
fn a_flipped_byte_never_panics_and_a_refusal_leaves_the_game() {
    let dir = TestDir::new("client-save-flip");
    let mut app = app();
    let good = bytes_of(&mut app, &dir, "good.save");
    let at: Vec<usize> = (0..good.len()).collect();
    let mut refused = 0;
    let tried = evenly(&at, sample(at.len(), 24).min(DEEP_MOST));
    for i in &tried {
        let mut bad = good.clone();
        bad[*i] = if bad[*i] == b'~' { b'!' } else { b'~' };
        let file = dir.join("flip.save");
        std::fs::write(&file, &bad).expect("write");
        let before = state(&mut app, &dir);
        if app.load_from(&file).is_err() {
            refused += 1;
            assert_eq!(
                state(&mut app, &dir),
                before,
                "byte {i}: a refusal changed the game"
            );
        }
    }
    assert!(
        refused > 0,
        "none of {} flipped bytes was refused",
        tried.len()
    );
}

#[test]
fn a_save_that_cannot_be_written_says_so_in_the_log() {
    let dir = TestDir::new("client-save-fail");
    let mut app = app();
    let in_the_way = dir.join("slot.save");
    std::fs::create_dir_all(&in_the_way).expect("dir");
    let lines = app.log.len();
    app.save_to(&in_the_way);
    assert_eq!(app.log.len(), lines + 1, "one line about it");
    let line = app.log.last().cloned().unwrap_or_default();
    assert!(!line.is_empty() && !line.contains('{'), "{line:?}");
    assert!(in_the_way.is_dir(), "the folder is still there");
    // The line for a good save is another line.
    let ok = dir.join("ok.save");
    app.save_to(&ok);
    assert_ne!(app.log.last().cloned().unwrap_or_default(), line);
}

#[test]
fn a_save_made_with_a_mod_is_not_loaded_without_it() -> Result<(), Box<dyn std::error::Error>> {
    let dir = TestDir::new("client-save-mod");
    let mut app = app();
    app.apply_mods(vec![example_mod_dir()])?;
    let file = dir.join("modded.save");
    app.save_to(&file);
    assert!(
        !f4x_master::saved_mods(&file)?.is_empty(),
        "the save names the mod"
    );
    // The same player without the mod at hand.
    let mut other = super::support::app();
    other.mod_pool = Vec::new();
    // The test app is built on the shipped game (the base with a version mod); a load with no mods
    // at hand puts the plain mod-free content in, so the state to compare with is that one.
    other.apply_mods(Vec::new())?;
    let before = state(&mut other, &dir);
    let refused = other.load_with_saved_mods(&file);
    assert!(refused.is_err(), "taken without its mod");
    assert!(
        other.active_mods.is_empty(),
        "the mods changed on a refusal"
    );
    assert_eq!(state(&mut other, &dir), before);
    // With the mod at hand it loads, and the mod is on.
    other.mod_pool = vec![example_mod_dir()];
    other.load_with_saved_mods(&file)?;
    assert_eq!(other.active_mods, [example_mod_dir()]);
    Ok(())
}

fn entry(name: &str, score: i32) -> Entry {
    Entry {
        name: name.into(),
        race: "Elves".into(),
        score,
    }
}

#[test]
fn the_hall_of_fame_keeps_its_order_its_size_and_its_ties() -> std::io::Result<()> {
    let dir = TestDir::new("client-hall");
    let path = dir.join("saves/hall.txt");
    assert_eq!(
        hall_of_fame::load(&path),
        Ok(vec![]),
        "no file is an empty table"
    );
    let mut table = Vec::new();
    for (i, score) in [50, 70, 70, 10, 90].into_iter().enumerate() {
        hall_of_fame::insert(&mut table, entry(&format!("w{i}"), score));
    }
    let names: Vec<&str> = table.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(
        names,
        ["w4", "w1", "w2", "w0", "w3"],
        "a tie goes below the old score"
    );
    for i in 0..30 {
        hall_of_fame::insert(&mut table, entry(&format!("x{i}"), 100 + i));
    }
    assert_eq!(table.len(), hall_of_fame::SCORES);
    assert!(table.windows(2).all(|w| w[0].score >= w[1].score));
    hall_of_fame::save(&path, &table)?;
    assert_eq!(hall_of_fame::load(&path), Ok(table.clone()), "a round trip");
    // A name with a tab or a newline in it stays one line.
    let mut odd = vec![entry("a\tb\nc", 5)];
    hall_of_fame::save(&path, &odd)?;
    let back = hall_of_fame::load(&path).expect("loads");
    assert_eq!(back.len(), 1);
    assert_eq!(back[0].score, 5);
    odd.clear();
    Ok(())
}

#[test]
fn a_damaged_hall_of_fame_is_read_or_refused_never_taken_for_empty() -> std::io::Result<()> {
    let dir = TestDir::new("client-hall-damaged");
    let path = dir.join("hall.txt");
    let table: Vec<Entry> = (0..hall_of_fame::SCORES as i32)
        .map(|i| entry(&format!("wizard {i}"), 1000 - i))
        .collect();
    hall_of_fame::save(&path, &table)?;
    let good = std::fs::read(&path)?;
    let lengths: Vec<usize> = (0..=good.len()).collect();
    for cut in evenly(&lengths, sample(lengths.len(), 20)) {
        std::fs::write(&path, &good[..cut])?;
        let got = hall_of_fame::load(&path);
        // A cut file is a shorter table, never more than was there, and still in order.
        if let Ok(t) = got {
            assert!(t.len() <= table.len(), "cut at {cut}");
            assert!(
                t.windows(2).all(|w| w[0].score >= w[1].score),
                "cut at {cut}"
            );
        }
    }
    std::fs::write(&path, b"\xff\xfe not text \x00")?;
    assert!(
        hall_of_fame::load(&path).is_err(),
        "bytes that are no text are an error, not an empty table"
    );
    std::fs::remove_file(&path)?;
    std::fs::create_dir(&path)?;
    assert!(hall_of_fame::load(&path).is_err(), "a folder in its place");
    Ok(())
}
