//! Setting sets: the layers a game's settings are made of (the difficulty level, a set, the
//! player's own changes), the table of settings, and the set files.

use f4x_def::issue::ContentIssue;
use f4x_def::settings::row::{changed, rebased, rows, Kind, Row};
use f4x_def::settings::set::{SetValue, SettingSet};
use f4x_def::settings::{DefaultGame, GameSettings, SettingsDef};
use f4x_def::testdir::{shipped, version_settings, TestDir};

/// The shipped settings with the sets of the version mods side by side.
fn def() -> &'static SettingsDef {
    version_settings()
}

fn row(id: &str) -> Row {
    rows()
        .into_iter()
        .find(|r| r.id == id)
        .unwrap_or_else(|| panic!("no row {id}"))
}

/// Another value of `row` than the one `s` has, within its range.
fn other(row: &Row, s: &GameSettings) -> i32 {
    let (min, max) = match row.kind {
        Kind::Num { min, max, .. } | Kind::Half { min, max } => (min, max),
        Kind::Flag => (0, 1),
        Kind::Choice(words) => (0, words.keys.len() as i32 - 1),
    };
    if (row.get)(s) == min {
        max
    } else {
        min
    }
}

#[test]
fn every_row_changes_the_record_and_reads_back() {
    for row in rows() {
        let mut s = GameSettings::default();
        let v = other(&row, &s);
        (row.set)(&mut s, v);
        assert_ne!(s, GameSettings::default(), "{} changes nothing", row.id);
        assert_eq!((row.get)(&s), v, "{} does not read back", row.id);
    }
}

#[test]
fn no_two_rows_have_one_id() {
    let mut ids: Vec<_> = rows().iter().map(|r| r.id).collect();
    let all = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), all);
}

/// With every row moved, the only field left as it was is the difficulty, which is the layer
/// under the sets.
#[test]
fn the_rows_reach_every_field_of_the_record() {
    let before = GameSettings::default();
    let mut after = before;
    for row in rows() {
        let v = other(&row, &after);
        (row.set)(&mut after, v);
    }
    let pretty = ron::ser::PrettyConfig::default();
    let (a, b) = (
        ron::ser::to_string_pretty(&before, pretty.clone()).expect("ron"),
        ron::ser::to_string_pretty(&after, pretty).expect("ron"),
    );
    let same: Vec<_> = a
        .lines()
        .zip(b.lines())
        .filter(|(x, y)| x == y && x.contains(':') && !x.trim_end().ends_with('('))
        .map(|(x, _)| x.trim().to_string())
        .collect();
    let difficulty = format!("difficulty: {},", before.basic.difficulty);
    assert_eq!(same, [difficulty], "fields no row changes: {same:?}");
}

#[test]
fn every_shipped_set_gives_valid_settings_at_every_level() {
    for set in &def().setting_sets {
        assert_eq!(set.validate(), Vec::<ContentIssue>::new(), "{}", set.id);
        for level in 0..=def().last_level() {
            let made = set.settings(def(), level);
            assert_eq!(
                made.validate(),
                Vec::<ContentIssue>::new(),
                "{} at {level}",
                set.id
            );
            assert_eq!(made.basic.difficulty, level);
        }
    }
}

#[test]
fn a_set_changes_only_the_rows_it_names() {
    for set in &def().setting_sets {
        let plain = GameSettings::for_difficulty(def(), 2);
        for id in changed(&set.settings(def(), 2), &plain) {
            assert!(set.changes.contains_key(id), "{} changes {id}", set.id);
        }
    }
}

#[test]
fn a_larger_map_is_one_change_not_one_for_every_count_that_follows_it() {
    let plain = GameSettings::for_difficulty(def(), 2);
    for size in &def().map_sizes {
        let mut s = plain;
        (s.basic.map_width, s.basic.map_height) = (size.width, size.height);
        let own = changed(&s, &plain);
        assert!(
            own.iter()
                .all(|id| matches!(*id, "map_width" | "map_height")),
            "{}: {own:?}",
            size.id
        );
    }
}

#[test]
fn the_players_changes_come_along_to_other_settings() {
    let old = GameSettings::for_difficulty(def(), 2);
    let new = GameSettings::for_difficulty(def(), 5);
    for row in rows() {
        let mut work = old;
        let v = other(&row, &work);
        (row.set)(&mut work, v);
        let moved = rebased(&work, &old, new);
        assert_eq!((row.get)(&moved), v, "{}", row.id);
        assert_eq!(moved.basic.difficulty, 5);
    }
    assert_eq!(rebased(&old, &old, new), new);
}

/// Sites are none without lairs, and the number kept is still the one that comes back.
#[test]
fn switching_the_lairs_off_does_not_count_as_changing_the_sites() {
    let plain = GameSettings::for_difficulty(def(), 2);
    let mut s = plain;
    s.world.lairs_enabled = false;
    assert_eq!(changed(&s, &plain), ["lairs"]);
}

#[test]
fn a_saved_set_loads_again_and_gives_the_same_settings() {
    let dir = TestDir::new("c8-set-round");
    for row in rows() {
        let mut work = def().base_set().settings(def(), 3);
        let v = other(&row, &work);
        (row.set)(&mut work, v);
        let set = SettingSet::from_settings("Mine", &work, def());
        set.save(&dir).expect("saved");
        let read = SettingSet::load(&SettingSet::path(&dir, "Mine"))
            .unwrap_or_else(|e| panic!("{}: {e}", row.id));
        assert_eq!(read, set, "{}", row.id);
        let made = read.settings(def(), 3);
        assert!(
            changed(&work, &made).is_empty(),
            "{}: {:?}",
            row.id,
            changed(&work, &made)
        );
    }
}

#[test]
fn a_set_of_untouched_settings_changes_nothing_at_any_level() {
    for level in 0..=def().last_level() {
        let work = def().base_set().settings(def(), level);
        let set = SettingSet::from_settings("Plain", &work, def());
        assert_eq!(set.changes, def().base_set().changes, "level {level}");
    }
}

#[test]
fn a_file_name_is_made_of_the_sets_name() {
    let dir = std::path::Path::new("sets");
    assert_eq!(
        SettingSet::path(dir, " My Rules v2! "),
        dir.join("my_rules_v2_.ron")
    );
    // A name cannot leave the folder.
    assert_eq!(SettingSet::path(dir, "../x"), dir.join("___x.ron"));
    assert_eq!(SettingSet::path(dir, ""), dir.join("set.ron"));
}

#[test]
fn a_file_without_a_name_takes_its_files_name_and_a_bad_one_is_refused() {
    let dir = TestDir::new("c8-set-bad");
    let path = dir.join("halves.ron");
    std::fs::write(&path, "(changes: {\"start_reveal_radius\": 2.5})").expect("written");
    let set = SettingSet::load(&path).expect("loads");
    assert_eq!((set.id.as_str(), set.name.as_str()), ("halves", "halves"));
    assert_eq!(
        (row("start_reveal_radius").get)(&set.settings(def(), 2)),
        5,
        "halves"
    );
    for bad in [
        "",
        "garbage",
        "(changes: {\"no_such_setting\": 1})",
        "(changes: {\"max_tile\": 100000})",
        "(changes: {\"max_tile\": true})",
        "(changes: {\"heroes\": 1})",
        "(changes: {\"spell_of_return\": \"some\"})",
        "(changes: {\"start_reveal_radius\": 2.25})",
        "(chnges: {})",
    ] {
        std::fs::write(&path, bad).expect("written");
        let err = SettingSet::load(&path).expect_err(bad);
        assert!(err.contains("halves.ron"), "{err}");
    }
}

#[test]
fn a_value_out_of_range_changes_nothing() {
    let mut set = SettingSet::default();
    set.changes
        .insert("max_tile".into(), SetValue::Whole(i64::MAX));
    set.changes.insert("nothing".into(), SetValue::Flag(true));
    assert_eq!(set.validate().len(), 2);
    assert_eq!(
        set.settings(def(), 2),
        GameSettings::for_difficulty(def(), 2)
    );
}

#[test]
fn only_set_files_are_listed() {
    let dir = TestDir::new("c8-set-files");
    for name in ["b.ron", "a.ron", "notes.txt"] {
        std::fs::write(dir.join(name), "()").expect("written");
    }
    std::fs::create_dir(dir.join("c.ron")).expect("a folder");
    assert_eq!(
        SettingSet::files(&dir),
        [dir.join("a.ron"), dir.join("b.ron")]
    );
    assert!(SettingSet::files(&dir.join("none")).is_empty());
}

#[test]
fn a_default_game_file_from_before_sets_is_still_read() {
    let dir = TestDir::new("c8-old-default");
    let path = dir.join("default_game.ron");
    let rec = DefaultGame::factory(def());
    let settings = ron::to_string(&rec.settings).expect("written");
    for preset in ["V131", "V160", "MkMod", "Custom"] {
        std::fs::write(&path, format!("(preset: {preset}, settings: {settings})"))
            .expect("written");
        let read = DefaultGame::load(&path).unwrap_or_else(|| panic!("{preset}"));
        assert_eq!(read.settings, rec.settings);
        assert_eq!(&read.current_set(def()), def().base_set());
    }
}

#[test]
fn a_kept_shipped_set_follows_the_content_and_a_players_own_stays() {
    let mut rec = DefaultGame::factory(def());
    let shipped_set = def().setting_sets.last().expect("sets").clone();
    rec.set = SettingSet {
        changes: Default::default(),
        ..shipped_set.clone()
    };
    assert_eq!(rec.current_set(def()), shipped_set);
    rec.set.name = "Mine".into();
    assert_eq!(rec.current_set(def()), rec.set);
}

/// The arcane cap stops one below the content's research slots, on the screen and in the check: a
/// cap of every slot caps nothing.
#[test]
fn the_arcane_cap_stops_one_below_the_research_slots() {
    let rules = &shipped().rules;
    let slots = rules.config.wizard.research_slots;
    let most = slots - 1;
    let Kind::Num { max, .. } = row("arcane_cap").kind_in(rules) else {
        panic!("the arcane cap is a number");
    };
    assert_eq!(usize::try_from(max).expect("a count"), most);
    let cap = |n: usize| u8::try_from(n).expect("a cap");
    let problem = |n| f4x_def::settings::arcane_cap_problem(cap(n), rules, "f", "at");
    assert_eq!(problem(most), None);
    assert!(problem(slots).is_some());
}

/// A game's content keeps the content as it was loaded, and `as_loaded` gives that one; content
/// loaded from files has no other and is its own.
#[test]
fn the_content_as_loaded_is_the_one_a_game_keeps_beside_its_own() {
    let loaded = shipped().clone();
    assert!(loaded.loaded.is_none());
    assert!(std::ptr::eq(loaded.as_loaded(), &loaded));
    let original = std::sync::Arc::new(shipped().clone());
    let mut game = shipped().clone();
    game.loaded = Some(std::sync::Arc::clone(&original));
    assert!(std::ptr::eq(game.as_loaded(), &*original));
    assert!(!std::ptr::eq(game.as_loaded(), &game));
}
