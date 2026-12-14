//! Class 4: the ways a game is rebuilt from text (a save, a replay, an undo) lose nothing.

use crate::support::{content, text, worlds};
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::{Plane, Position};
use f4x_core::world::save::{ContentCheck, Integrity, LoadError, Snapshot};
use f4x_core::world::World;

fn saved() -> String {
    let (_, w) = worlds().remove(0);
    text(&w)
}

/// Read and rebuild `text`; a panic is a failure of its own and says where it came from.
fn load(text: &str, what: &str) -> Result<World, LoadError> {
    let result = std::panic::catch_unwind(|| Snapshot::from_text(text)?.restore(content()));
    match result {
        Ok(r) => r,
        Err(_) => panic!("loading panicked: {what}"),
    }
}

#[test]
fn text_that_is_no_save_is_refused() {
    for junk in [
        "",
        "   \n",
        "not a save",
        "(",
        "()",
        "// f4x save\n",
        "\u{0}\u{0}\u{0}",
    ] {
        assert!(
            matches!(load(junk, junk), Err(LoadError::Parse(_))),
            "{junk:?} was not refused as unreadable"
        );
    }
}

#[test]
fn a_save_cut_short_is_refused_wherever_it_is_cut() {
    let full = saved();
    let step = full.len() / 150;
    for cut in (0..full.len()).step_by(step.max(1)) {
        let Some(part) = full.get(..cut) else {
            continue;
        };
        assert!(
            load(part, &format!("cut at {cut}")).is_err(),
            "a save cut at byte {cut} of {} loaded",
            full.len()
        );
    }
}

#[test]
fn a_save_of_another_layout_or_game_version_is_refused_by_name() {
    use f4x_core::world::save::{GAME_VERSION, SAVE_VERSION};
    let full = saved();
    let edit = |from: &str, to: &str| {
        assert!(full.contains(from), "{from} is not in the save");
        full.replacen(from, to, 1)
    };
    let layout = edit(&format!("version: {SAVE_VERSION},"), "version: 9999,");
    assert!(matches!(
        load(&layout, "layout"),
        Err(LoadError::Version { found: 9999, .. })
    ));
    // Older than any game could be, newer than any, and not a version at all.
    for game in ["0.0.0", "9999.0.0", "", "banana", "0.0"] {
        let edited = edit(
            &format!("game_version: \"{GAME_VERSION}\""),
            &format!("game_version: \"{game}\""),
        );
        assert!(
            matches!(load(&edited, game), Err(LoadError::GameVersion { .. })),
            "game version {game:?} was not refused by name"
        );
    }
}

#[test]
fn a_save_of_other_content_is_refused_unless_the_player_chose_to_load_it() {
    let snapshot = Snapshot::from_text(&saved()).expect("reads");
    let mut other = content();
    other.fingerprint = "f".repeat(64);
    assert!(matches!(
        snapshot.clone().restore(other.clone()),
        Err(LoadError::Content(_))
    ));
    snapshot
        .restore_with(other, ContentCheck::Ignore)
        .expect("the player chose to load it");
}

#[test]
fn settings_out_of_range_are_refused_and_say_which() {
    let (_, w) = worlds().remove(0);
    let full = text(&w);
    let (tile, width) = (w.settings().rules.max_tile, w.settings().basic.map_width);
    for (name, now) in [("max_tile", tile), ("map_width", width as usize)] {
        let from = format!("{name}: {now}");
        assert!(full.contains(&from), "{from} is not in the save");
        let err = load(&full.replacen(&from, &format!("{name}: 0"), 1), name)
            .err()
            .expect("refused");
        let LoadError::Content(e) = err else {
            panic!("{name} 0: {err:?}")
        };
        assert!(
            format!("{e:?}").contains(name),
            "{name} is not named: {e:?}"
        );
    }
}

#[test]
fn an_edited_save_is_noticed() {
    let full = saved();
    assert_eq!(Snapshot::integrity(&full), Integrity::Intact);
    let edited = full.replacen("next_serial: ", "next_serial: 1", 1);
    assert_eq!(Snapshot::integrity(&edited), Integrity::Edited);
    assert!(
        load(&edited, "edited").is_ok(),
        "an edited save still loads"
    );
    let unsigned = full.split_once('\n').expect("a first line").1;
    assert_eq!(Snapshot::integrity(unsigned), Integrity::Unsigned);
}

/// A small fixed generator, so a failure names its own damage and repeats.
fn next(state: &mut u64) -> u64 {
    *state ^= *state << 13;
    *state ^= *state >> 7;
    *state ^= *state << 17;
    *state
}

#[test]
fn a_damaged_save_never_panics_and_never_loads_into_a_broken_world() {
    use f4x_core::check::world_problems;
    let full = saved();
    let body = full.find('(').expect("a body");
    let mut state = 0x9E37_79B9_7F4A_7C15u64;
    let mut loaded = 0;
    for n in 0..400 {
        let at = body + (next(&mut state) as usize) % (full.len() - body);
        if !full.is_char_boundary(at) {
            continue;
        }
        let damage = match next(&mut state) % 3 {
            0 => {
                // One digit becomes another.
                let Some((i, c)) = full[at..].char_indices().find(|(_, c)| c.is_ascii_digit())
                else {
                    continue;
                };
                let new = char::from_digit(
                    (c as u32 - '0' as u32 + 1 + (next(&mut state) % 8) as u32) % 10,
                    10,
                )
                .expect("a digit");
                format!("{}{}{}", &full[..at + i], new, &full[at + i + 1..])
            }
            1 => {
                // A stretch of text is dropped.
                let end = (at + 1 + (next(&mut state) as usize) % 40).min(full.len());
                if !full.is_char_boundary(end) {
                    continue;
                }
                format!("{}{}", &full[..at], &full[end..])
            }
            _ => {
                // A stretch of text is said twice.
                let end = (at + 1 + (next(&mut state) as usize) % 40).min(full.len());
                if !full.is_char_boundary(end) {
                    continue;
                }
                format!("{}{}{}", &full[..end], &full[at..end], &full[end..])
            }
        };
        if let Ok(world) = load(&damage, &format!("damage {n} at byte {at}")) {
            loaded += 1;
            let bad = world_problems(&world);
            assert!(
                bad.is_empty(),
                "damage {n} at byte {at} loads into a broken world: {bad:#?}\n...{}...",
                &damage[at.saturating_sub(40)..(at + 40).min(damage.len())]
            );
        }
    }
    assert!(
        loaded > 0,
        "no damaged save loaded at all: the test is not reaching the loader"
    );
}

/// FNV-1a of the bytes, worked out here from its definition.
fn fnv1a(text: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

#[test]
fn the_checksum_of_a_save_is_the_fnv_hash_of_the_rest() {
    for (name, w) in worlds() {
        let full = text(&w);
        let (first, body) = full.split_once('\n').expect("a first line");
        let sum = first.rsplit_once("checksum ").expect("a checksum").1;
        assert_eq!(sum, format!("{:016x}", fnv1a(body)), "{name}");
    }
}

#[test]
fn a_save_that_contradicts_itself_is_refused() {
    let full = saved();
    // A change made inside the one list (`units: [(` or `cities: [(`) of the save.
    let in_list = |list: &str, from: &str, to: &str| {
        let at = full.find(list).expect("the list");
        let rest = &full[at..];
        assert!(rest.contains(from), "{from} is not in {list}");
        format!("{}{}", &full[..at], rest.replacen(from, to, 1))
    };
    // The values of the first two cities and the first unit, read from the save.
    let value = |list: &str, nth: usize, key: &str| -> String {
        let at = full.find(list).expect("the list");
        let line = full[at..]
            .lines()
            .filter(|l| {
                l.trim().starts_with(key)
                    || l.trim()
                        .starts_with(&format!("pos: (plane: Arcanus, {key}"))
            })
            .nth(nth)
            .unwrap_or_else(|| panic!("no {key} in {list}"));
        line.trim().to_string()
    };
    let serial_line = |nth| value("cities: [(", nth, "serial: ");
    let (first, second) = (serial_line(0), serial_line(1));
    let next = full
        .lines()
        .find_map(|l| l.trim().strip_prefix("next_serial: "))
        .expect("the next serial")
        .to_string();
    let city_pos = value("cities: [(", 0, "pos: (plane");
    let unit_pos = value("units: [(", 0, "pos: (plane");
    let sea = {
        let (_, w) = worlds().remove(0);
        let map = w.map().expect("a map");
        let mut squares = (0..map.height()).flat_map(|y| {
            (0..map.width()).map(move |x| Position {
                plane: Plane::Arcanus,
                x,
                y,
            })
        });
        let sea = squares
            .find(|&at| w.economy().terrain_class_at(at) == Some(TerrainClass::Ocean))
            .expect("a map has sea");
        format!("pos: (plane: Arcanus, x: {}, y: {}),", sea.x, sea.y)
    };
    let off = |pos: &str| {
        pos.replacen(
            pos.split("x: ").nth(1).unwrap().split(',').next().unwrap(),
            "9999",
            1,
        )
    };
    let cases = [
        (
            "a creation number of zero",
            in_list("cities: [(", &first, "serial: 0,"),
        ),
        (
            "a creation number not yet given out",
            in_list("cities: [(", &first, &format!("serial: {next}")),
        ),
        (
            "one creation number twice",
            in_list("cities: [(", &second, &first),
        ),
        (
            "a unit off the map",
            in_list("units: [(", &unit_pos, &off(&unit_pos)),
        ),
        (
            "a city off the map",
            in_list("cities: [(", &city_pos, &off(&city_pos)),
        ),
        ("a city in the sea", in_list("cities: [(", &city_pos, &sea)),
        (
            "a hundred tens of people",
            in_list("cities: [(", "tens: 0,", "tens: 100,"),
        ),
    ];
    for (what, edited) in cases {
        match load(&edited, what) {
            Err(LoadError::Inconsistent(_)) => {}
            other => panic!("{what}: {:?}", other.map(|_| "it loaded")),
        }
    }
}

#[test]
fn a_refusal_says_what_is_wrong_in_words() {
    let full = saved();
    let err = load(&full.replacen("tens: 0,", "tens: 100,", 1), "tens")
        .err()
        .expect("refused");
    let said = err.to_string();
    assert!(said.contains("impossible population"), "{said}");
    let said = load("nonsense", "nonsense")
        .err()
        .expect("refused")
        .to_string();
    assert!(said.contains("not a readable save"), "{said}");
    // A save of other content names the fingerprints, cut to a length a person can read.
    let snapshot = Snapshot::from_text(&full).expect("reads");
    let mut other = content();
    other.fingerprint = "abcdef0123456789".repeat(4);
    let Err(LoadError::Content(e)) = snapshot.restore(other) else {
        panic!("other content loaded")
    };
    let said = format!("{e:?}");
    assert!(said.contains("abcdef012345"), "{said}");
    assert!(!said.contains("abcdef0123456"), "{said}");
}

#[test]
fn a_city_saved_with_more_farmers_than_citizens_loads_with_every_citizen_farming() {
    let mut s = Snapshot::from_text(&saved()).expect("reads");
    let citizens = s.cities[0].figures;
    s.cities[0].farmers = citizens + 1;
    let serial = s.cities[0].serial;
    let back = s.restore(content()).expect("loads").snapshot();
    let city = back.cities.iter().find(|c| c.serial == serial);
    let city = city.expect("the city");
    assert_eq!((city.figures, city.farmers), (citizens, citizens));
}

#[test]
fn a_banner_and_a_portrait_out_of_range_are_brought_into_it_and_a_feature_off_the_map_is_refused() {
    let base = Snapshot::from_text(&saved()).expect("reads");
    let mut s = base.clone();
    s.wizards[0].banner = 250;
    s.wizards[0].portrait = 250;
    let back = s.restore(content()).expect("loads").snapshot();
    let last = content().rules.wizards.defs().last().expect("wizards").num;
    assert_eq!(u16::from(back.wizards[0].portrait), last);
    assert_eq!(back.wizards[0].banner, f4x_core::player::NEUTRAL_BANNER);
    for (what, edit) in [
        ("east of the map", (9999u32, None)),
        ("south of the map", (0, Some(9999u32))),
    ] {
        let mut s = base.clone();
        let f = s.features.first_mut().expect("a feature");
        match edit.1 {
            None => f.at.x = edit.0,
            Some(y) => f.at.y = y,
        }
        assert!(
            matches!(s.restore(content()), Err(LoadError::Inconsistent(_))),
            "a feature {what} was accepted"
        );
    }
}

#[test]
fn a_save_from_before_the_kind_of_a_player_loads_each_player_as_the_kind_it_was() {
    // Task 908: such a save says only which players are neutral, as `neutral: true`.
    let (_, w) = worlds().remove(0);
    let old: String = text(&w)
        .lines()
        .map(|line| match line.trim() {
            l if l.starts_with("kind: Race(") => "neutral: true,",
            "kind: Wizard," => "neutral: false,",
            _ => line,
        })
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        old.contains("neutral: true,"),
        "the old text has a race's player"
    );
    let back = Snapshot::from_text(&old)
        .expect("reads")
        .restore(content())
        .expect("loads");
    let kinds = |w: &World| {
        w.player_ids()
            .into_iter()
            .map(|p| (p, w.player_kind(p)))
            .collect::<Vec<_>>()
    };
    assert_eq!(kinds(&back), kinds(&w));
    assert!(
        kinds(&w)
            .iter()
            .any(|(_, k)| matches!(k, Some(f4x_core::player::PlayerKind::Race(_)))),
        "the world has a race's player"
    );
    // Written again, it says each player's kind.
    assert!(back
        .snapshot()
        .players
        .iter()
        .all(|p| p.saved_kind.is_some()));
}

#[test]
fn a_saved_race_player_under_another_number_is_refused() {
    let mut s = Snapshot::from_text(&saved()).expect("reads");
    let wizard_number = s
        .players
        .iter()
        .find(|p| p.saved_kind == Some(f4x_core::world::save::KindSave::Wizard))
        .expect("a wizard")
        .id;
    let race = s
        .players
        .iter_mut()
        .find(|p| matches!(p.saved_kind, Some(f4x_core::world::save::KindSave::Race(_))))
        .expect("a race's player");
    // The race's number put on a number that is no race's.
    race.id = wizard_number.saturating_add(50);
    assert!(matches!(
        s.restore(content()),
        Err(LoadError::Inconsistent(_))
    ));
}

#[test]
fn a_save_from_before_the_guards_were_units_gives_each_lair_its_guards_as_hiding_units() {
    // Task 829: such a save lists the guards of a lair as counts, with the hit points each lost.
    let (_, w) = worlds().remove(0);
    let mut snap = w.snapshot();
    let mut wounded = 0;
    for f in &mut snap.features {
        let Some(lair) = f.lair.as_mut() else {
            continue;
        };
        let at = f.at;
        let mut kept = Vec::new();
        for u in std::mem::take(&mut snap.units) {
            if u.hiding && u.pos == at {
                match lair.guards.last_mut() {
                    Some((num, n)) if *num == u.unit => *n += 1,
                    _ => lair.guards.push((u.unit, 1)),
                }
                lair.hurt.push(u.hurt.max(3));
                wounded += 1;
            } else {
                kept.push(u);
            }
        }
        snap.units = kept;
        if lair.hurt.iter().all(|&h| h == 0) {
            lair.hurt.clear();
        }
    }
    assert!(wounded > 0, "the world has guards");
    let back = snap.restore(content()).expect("the old save loads");
    for lair in w.economy().lairs() {
        let now = back.economy().lair_of(lair.entity).expect("the lair");
        assert_eq!(now.guards, lair.guards, "{:?}", lair.pos);
        let units = back.units().units_at(lair.pos);
        assert!(units.iter().all(|&u| back.units().unit_is_hiding(u)));
        // Each guard comes back with the wounds the old save gave it.
        assert!(units.iter().all(|&u| back
            .component::<f4x_core::unit::Hurt>(u)
            .is_some_and(|h| h.0 >= 3)));
    }
}

/// The version a save carries is the workspace's (`Cargo.toml`), and the documents that state it say
/// the same, so that nobody reading them is told a stale number.
#[test]
fn the_docs_state_the_version_the_saves_carry() {
    let version = f4x_core::world::save::GAME_VERSION;
    assert_eq!(version, env!("CARGO_PKG_VERSION"));
    assert!(saved()
        .lines()
        .next()
        .is_some_and(|l| l.contains(&format!("game {version},"))));
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let line = format!("**Version: {version}**");
    for file in ["CLAUDE.md", "README.md", "docs/ecs-structure.md"] {
        let text =
            std::fs::read_to_string(root.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert!(text.contains(&line), "{file} must hold the line `{line}`");
    }
}

/// The `.rs` files under `dir`.
fn rust_files(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("a folder") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                folders.push(path);
            } else if path.extension().is_some_and(|e| e == "rs") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// The fields of a type that serde writes (`#[derive(.. Serialize ..)]`) that hold a `hecs`
/// entity raw: each as "file: type: line".
fn raw_entity_fields(path: &std::path::Path, text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find("#[derive(") {
        let derive = &rest[at..];
        let Some(end) = derive.find(")]") else { break };
        rest = &derive[end..];
        if !derive[..end].contains("Serialize") {
            continue;
        }
        // The type's body: from its first brace or parenthesis to the one that closes it.
        let Some(open) = rest.find(['{', '(', ';']) else {
            break;
        };
        let close = match rest.as_bytes()[open] {
            b'{' => b'}',
            b'(' => b')',
            _ => continue,
        };
        let name = rest[..open]
            .split_whitespace()
            .last()
            .unwrap_or("?")
            .to_owned();
        let mut depth = 0;
        let mut stop = open;
        for (i, b) in rest.bytes().enumerate().skip(open) {
            if b == rest.as_bytes()[open] {
                depth += 1;
            } else if b == close {
                depth -= 1;
                if depth == 0 {
                    stop = i;
                    break;
                }
            }
        }
        let lines: Vec<&str> = rest[open..stop]
            .lines()
            .map(|l| l.split("//").next().unwrap_or("").trim())
            .filter(|l| !l.is_empty())
            .collect();
        for (i, line) in lines.iter().enumerate() {
            let named = line
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|w| w == "Entity");
            let said = |l: &str| l.contains("stable_ref") || l.contains("serde(skip");
            if named && !said(line) && !(i > 0 && said(lines[i - 1])) {
                found.push(format!("{}: {name}: {line}", path.display()));
            }
        }
        rest = &rest[stop..];
    }
    found
}

/// A command, a save and a replay name a unit, a city or any other entity by its creation number,
/// never by its `hecs` id, which a loaded game does not share (task 979): every field of a type
/// that serde writes that holds an entity goes through `world::stable_ref` (or is skipped).
#[test]
fn a_written_type_names_an_entity_only_by_its_creation_number() {
    let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let mut raw = Vec::new();
    let mut seen = 0;
    for folder in std::fs::read_dir(&crates).expect("the crates") {
        let src = folder.expect("a crate").path().join("src");
        if !src.is_dir() {
            continue;
        }
        for path in rust_files(&src) {
            let text = std::fs::read_to_string(&path).expect("a source file");
            seen += text.matches("stable_ref::").count();
            raw.extend(raw_entity_fields(&path, &text));
        }
    }
    // The scan finds the fields that are written the right way, so it reads the code at all.
    assert!(seen > 10, "the scan found only {seen} uses of stable_ref");
    assert!(raw.is_empty(), "entities written raw:\n{}", raw.join("\n"));
}

#[test]
fn a_save_keeps_the_mods_it_was_made_with_and_a_load_with_other_mods_is_refused_by_mod() {
    let record = |id: &str, hash: &str| f4x_def::modding::ModRecord {
        id: id.into(),
        version: "1.0.0".into(),
        hash: hash.into(),
    };
    let mut made_with = content();
    made_with.mods = vec![record("alpha", "h1"), record("beta", "h2")];
    let mut snapshot = Snapshot::from_text(&saved()).expect("reads");
    snapshot.mods = made_with.mods.clone();
    // A game made with mods writes them into its save.
    let world = snapshot
        .clone()
        .restore(made_with.clone())
        .expect("the same mods load");
    assert_eq!(world.snapshot().mods, made_with.mods);
    // The mods are told by mod, and the fingerprint says nothing more.
    let mut other = made_with.clone();
    other.mods = vec![record("alpha", "changed")];
    let Err(LoadError::Content(e)) = snapshot.clone().restore(other.clone()) else {
        panic!("other mods loaded")
    };
    let at: Vec<_> = e.issues.iter().map(|i| i.at.as_str()).collect();
    assert_eq!(at, ["mod alpha", "mod beta"], "{e:?}");
    // No mods at all is a difference too, and the player may load it anyway.
    other.mods.clear();
    assert!(snapshot.clone().restore(other.clone()).is_err());
    snapshot
        .restore_with(other, ContentCheck::Ignore)
        .expect("the player chose to load it");
    // A save made with no mods names none and loads into none.
    let plain = Snapshot::from_text(&saved()).expect("reads");
    assert!(plain.mods.is_empty());
    assert!(!saved().contains("mods:"), "an empty list is not written");
}

#[test]
fn a_weapon_quality_is_kept_by_a_save_and_a_load() {
    let (name, mut w) = worlds().remove(0);
    let units = w.units().all_units();
    let kept: Vec<_> = units.iter().copied().take(3).collect();
    assert!(!kept.is_empty(), "{name}: no unit");
    for (i, &u) in kept.iter().enumerate() {
        w.scenario_set_weapon_quality(u, i as u8 + 1);
    }
    let loaded = Snapshot::from_text(&text(&w))
        .expect("reads")
        .restore(content())
        .expect("loads");
    for (i, &u) in kept.iter().enumerate() {
        let serial = w.units().serial_of(u);
        let again = loaded
            .units()
            .entity_of_serial(serial)
            .expect("the unit is still there");
        assert_eq!(
            loaded.units().unit_weapon_quality(again),
            i as u8 + 1,
            "{name}: unit {serial:?}"
        );
    }
}
