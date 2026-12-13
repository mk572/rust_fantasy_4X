//! Class 8 of `docs/f4x-client-test-design.md`: the start, the mods and the content fail loudly or not at all.
//! `startup::load` is called on the shipped folders, on the mods at hand, and on copies of the content, the
//! texts and the client's tables with one file damaged in each way a disk or an editor does it. It gives a
//! start or a failure that says what failed, never a panic, and never a start on a file that is gone or cut.

use std::path::{Path, PathBuf};

use f4x_def::testdir::{example_mod_dir, mods_dir, TestDir};

use crate::startup::{load, Env};
use crate::view::App;

use super::support::{app, frame};

/// A copy of a folder, file by file.
fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), target)?;
        }
    }
    Ok(())
}

/// The `.ron` files under a folder.
fn ron_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<_> = read.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            ron_files(&p, out);
        } else if p.extension().is_some_and(|e| e == "ron") {
            out.push(p);
        }
    }
}

/// How a file is damaged.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Damage {
    Gone,
    Empty,
    CutInHalf,
    Garbage,
    /// One byte in the middle changed: a damage that may be harmless (inside a comment, a name).
    Flipped,
}

const DAMAGES: [Damage; 5] = [
    Damage::Gone,
    Damage::Empty,
    Damage::CutInHalf,
    Damage::Garbage,
    Damage::Flipped,
];

fn damage(file: &Path, how: Damage) -> std::io::Result<()> {
    let bytes = std::fs::read(file)?;
    match how {
        Damage::Gone => std::fs::remove_file(file),
        Damage::Empty => std::fs::write(file, ""),
        Damage::CutInHalf => std::fs::write(file, &bytes[..bytes.len() / 2]),
        Damage::Garbage => {
            let mut b = bytes;
            b.extend_from_slice(b"\n}}}(((");
            std::fs::write(file, b)
        }
        Damage::Flipped => {
            let mut b = bytes;
            let mid = b.len() / 2;
            b[mid] = b'~';
            std::fs::write(file, b)
        }
    }
}

fn env_of(app: &App) -> Env {
    app.startup_env()
}

/// What a load does: `Ok(degraded count)`, or the failure's text; the text of a failure is never empty.
fn run(env: &Env, mods: &[PathBuf], app: &App) -> Result<usize, String> {
    match load(env, mods, &app.texts) {
        Ok(loaded) => Ok(loaded.degraded.len()),
        Err(failed) => {
            let text = failed.text();
            assert!(!failed.rows.is_empty(), "a failure with no rows");
            assert!(!text.trim().is_empty(), "a failure that says nothing");
            Err(text)
        }
    }
}

#[test]
fn the_shipped_folders_start_with_nothing_left_out() {
    let app = app();
    let got = run(&env_of(&app), &[], &app);
    assert_eq!(got, Ok(0), "the shipped content starts clean");
}

#[test]
fn every_mod_at_hand_loads() {
    let app = app();
    let mut mods = vec![example_mod_dir()];
    if let Ok(read) = std::fs::read_dir(mods_dir()) {
        mods.extend(
            read.filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.join("mod.ron").is_file()),
        );
    }
    assert!(
        mods.len() >= 2,
        "the example and the shipped mods: {mods:?}"
    );
    for m in &mods {
        let got = run(&env_of(&app), std::slice::from_ref(m), &app);
        assert!(got.is_ok(), "{}: {got:?}", m.display());
    }
    // All of them together, in the order they are listed.
    let got = run(&env_of(&app), &mods, &app);
    assert!(
        got.is_ok() || got.as_ref().is_err_and(|e| !e.is_empty()),
        "{got:?}"
    );
}

/// Damage each file of one folder in each way, in a copy, and load: no panic, a failure that says
/// something, and no start when the file is gone, empty, cut or has garbage after it.
fn damaged_folder(
    label: &str,
    shipped: &Path,
    set: impl Fn(&mut Env, &Path),
    optional: &[(&str, Option<Damage>)],
    only_under: &str,
) {
    let app = app();
    let mut files = Vec::new();
    ron_files(shipped, &mut files);
    files.retain(|f| {
        f.strip_prefix(shipped)
            .is_ok_and(|r| r.starts_with(only_under))
    });
    assert!(
        !files.is_empty(),
        "{label}: no files in {}",
        shipped.display()
    );
    let mut started_on_damage = Vec::new();
    let take = f4x_def::testdir::sample(files.len(), 12);
    let files = f4x_def::testdir::evenly(&files, take);
    for file in &files {
        let rel = file.strip_prefix(shipped).expect("under the folder");
        for how in DAMAGES {
            let copy = TestDir::new("client-damaged");
            copy_tree(shipped, &copy).expect("a copy");
            damage(&copy.join(rel), how).expect("damage");
            let mut env = env_of(&app);
            set(&mut env, &copy);
            let got = run(&env, &[], &app);
            let must_fail = how != Damage::Flipped
                && !optional
                    .iter()
                    .any(|(o, d)| rel.to_string_lossy().ends_with(o) && d.is_none_or(|d| d == how));
            if must_fail && got.is_ok() {
                started_on_damage.push(format!("{label} {} {how:?}", rel.display()));
            }
        }
    }
    assert!(
        started_on_damage.is_empty(),
        "started on a damaged file ({} of {} files tried):\n{}",
        started_on_damage.len(),
        files.len(),
        started_on_damage.join("\n")
    );
}

/// What `load` does not decide, and why (each is a finding of the design doc's table, not a pass):
/// - `hotkeys.ron` is read at `install`, and a file that does not read falls back to the shipped keys with a
///   line in the log (`log.hotkeys_failed`): loud, but not by `load`.
/// - `font_colour_*.ron` are read by the font set-up of `main`, not by `load`.
/// - `client_settings.ron`, `help_screens.ron` and `sound.ron` are layers a folder may lack; a missing one
///   gives the defaults, no help areas, no sounds. A damaged one is refused.
const CLIENT_NOT_READ_BY_LOAD: [(&str, Option<Damage>); 6] = [
    ("hotkeys.ron", None),
    ("font_colour_ramps.ron", None),
    ("font_colour_sets.ron", None),
    ("client_settings.ron", Some(Damage::Gone)),
    ("help_screens.ron", Some(Damage::Gone)),
    ("sound.ron", Some(Damage::Gone)),
];

#[test]
fn damaged_content_never_starts_the_game_unreported() {
    damaged_folder(
        "content",
        Path::new(crate::test_app::CONTENT),
        |e, d| e.content = d.to_path_buf(),
        &[],
        "",
    );
}

#[test]
fn damaged_client_tables_never_start_the_game_unreported() {
    damaged_folder(
        "client",
        Path::new(crate::test_app::CLIENT_CONTENT),
        |e, d| e.client = d.to_path_buf(),
        &CLIENT_NOT_READ_BY_LOAD,
        "",
    );
}

/// A text file of the language in use that is gone starts the game with the bare keys of what it held
/// (the content's hash test is what catches it in a shipped tree); damage that leaves a file is refused.
#[test]
fn damaged_texts_never_start_the_game_unreported() {
    damaged_folder(
        "text",
        Path::new(crate::test_app::LANG_CONTENT),
        |e, d| e.lang = d.to_path_buf(),
        &[("", Some(Damage::Gone))],
        "text/en",
    );
}

#[test]
fn the_same_mods_applied_twice_leave_the_same_game() -> Result<(), Box<dyn std::error::Error>> {
    let mut app = app();
    app.apply_mods(vec![example_mod_dir()])?;
    let units = |a: &App| a.game.content().rules.units.defs().len();
    let first = (
        units(&app),
        app.game.content().mods.len(),
        app.texts.language().to_string(),
    );
    app.apply_mods(vec![example_mod_dir()])?;
    let second = (
        units(&app),
        app.game.content().mods.len(),
        app.texts.language().to_string(),
    );
    assert_eq!(first, second);
    frame(&mut app, &crate::input::Input::default());
    Ok(())
}

#[test]
fn a_start_with_no_art_an_empty_art_folder_or_junk_for_art_still_draws() {
    for (label, junk) in [("empty", false), ("junk", true)] {
        let dir = TestDir::new("client-art");
        if junk {
            // Files named as the art's are, with bytes that are no picture.
            let real = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets-local/art");
            let mut names = Vec::new();
            fn walk(d: &Path, out: &mut Vec<PathBuf>) {
                let Ok(r) = std::fs::read_dir(d) else { return };
                for e in r.filter_map(Result::ok) {
                    if e.path().is_dir() {
                        walk(&e.path(), out);
                    } else {
                        out.push(e.path());
                    }
                }
            }
            walk(&real, &mut names);
            if names.is_empty() {
                eprintln!("SKIPPED junk art: no local art (assets-local/art)");
                continue;
            }
            for n in &names {
                let rel = n.strip_prefix(&real).expect("under");
                let to = dir.join(rel);
                std::fs::create_dir_all(to.parent().expect("a parent")).expect("dirs");
                std::fs::write(to, b"not a picture").expect("junk");
            }
        }
        let mut app = App::for_test_with_art_dir(dir.to_path_buf());
        for round in 0..3 {
            let draws = frame(&mut app, &crate::input::Input::default());
            assert!(super::support::finite(&draws), "{label} art, frame {round}");
        }
        for o in super::support::OPENERS {
            (o.open)(&mut app);
            let draws = frame(&mut app, &crate::input::Input::default());
            assert!(super::support::finite(&draws), "{label} art: {}", o.name);
        }
    }
}

#[test]
fn the_mods_a_player_turned_on_are_the_folders_found_plus_those_of_the_command_line() {
    let mut app = super::support::app();
    let found = crate::mods_screen::discover(&app.mods_root);
    assert!(!found.is_empty(), "the shipped mods folder has mods");
    let ids: Vec<String> = found.iter().map(|f| f.id.clone()).collect();
    let dirs = app.mod_dirs_for(&ids);
    assert_eq!(
        dirs,
        found.iter().map(|f| f.dir.clone()).collect::<Vec<_>>()
    );
    assert!(app.mod_dirs_for(&[]).is_empty());
    assert!(app.mod_dirs_for(&["no such mod".into()]).is_empty());
    app.cli_mods = vec![std::path::PathBuf::from("from-the-command-line")];
    let both = app.mod_dirs_for(&ids[..1]);
    assert_eq!(both, [found[0].dir.clone(), "from-the-command-line".into()]);
}
