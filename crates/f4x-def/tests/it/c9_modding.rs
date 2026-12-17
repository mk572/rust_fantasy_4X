//! Mods: the manifest, the list in load order and its checks (`docs/modding.md`, task 996).
//! Assertions are on what an issue names (file, place, kind), never on a sentence.

use f4x_def::issue::{ContentError, IssueKind};
use f4x_def::modding::{untested, ModList, Part, Version, VersionReq, GAME_VERSION, MANIFEST};
use f4x_def::testdir::TestDir;
use std::path::PathBuf;

/// A mod's folder `id` under `root` with a manifest made of `fields` (what goes between the
/// brackets after the id, name and version it always has).
fn make(root: &TestDir, id: &str, fields: &str) -> PathBuf {
    let dir = root.join(id);
    std::fs::create_dir_all(&dir).expect("the folder");
    std::fs::write(
        dir.join(MANIFEST),
        format!("(id: \"{id}\", name: \"{id}\", version: \"1.0.0\", game: \">=0.0.1\", {fields})"),
    )
    .expect("the manifest");
    dir
}

fn load(dirs: &[PathBuf]) -> Result<ModList, ContentError> {
    ModList::load_accepting(dirs, GAME_VERSION, &untested(dirs))
}

/// The places and kinds of the issues, as `at:kind`.
fn found(r: Result<ModList, ContentError>) -> Vec<String> {
    r.expect_err("refused")
        .issues
        .iter()
        .map(|i| format!("{}:{:?}", i.at, i.kind))
        .collect()
}

#[test]
fn versions_read_and_compare_by_their_numbers() {
    assert_eq!(Version::parse("1.2.3"), Some(Version(1, 2, 3)));
    assert!(Version::parse("1.10.0") > Version::parse("1.9.9"));
    for bad in [
        "", "1", "1.2", "1.2.3.4", "1.2.x", "v1.2.3", "1..3", "-1.0.0",
    ] {
        assert_eq!(Version::parse(bad), None, "{bad}");
    }
    assert_eq!(Version(0, 1, 0).to_string(), "0.1.0");
}

#[test]
fn a_requirement_holds_when_every_comparison_holds() {
    let req = |t: &str| VersionReq::parse(t).expect("a requirement");
    let v = |a, b, c| Version(a, b, c);
    assert!(req(">=0.1.0").matches(v(0, 1, 0)) && !req(">=0.1.0").matches(v(0, 0, 9)));
    assert!(req(">0.1.0").matches(v(0, 1, 1)) && !req(">0.1.0").matches(v(0, 1, 0)));
    assert!(req("<=1.0.0").matches(v(1, 0, 0)) && !req("<=1.0.0").matches(v(1, 0, 1)));
    assert!(req("<1.0.0").matches(v(0, 9, 9)) && !req("<1.0.0").matches(v(1, 0, 0)));
    assert!(req("=1.2.3").matches(v(1, 2, 3)) && !req("=1.2.3").matches(v(1, 2, 4)));
    assert!(
        req("1.2.3").matches(v(1, 2, 3)),
        "a bare version is an equality"
    );
    let range = req(">=1.0.0, <2.0.0");
    assert!(range.matches(v(1, 5, 0)) && !range.matches(v(2, 0, 0)) && !range.matches(v(0, 9, 0)));
    for bad in ["", ">=", "~1.0.0", ">=1.0", ">=1.0.0,", "latest"] {
        assert_eq!(VersionReq::parse(bad), None, "{bad}");
    }
}

#[test]
fn no_mod_is_an_empty_list_with_no_layers() {
    let list = load(&[]).expect("loads");
    assert!(list.is_empty());
    assert!(list.layers(Part::Content).is_empty());
}

#[test]
fn the_mods_come_in_the_order_given_and_the_last_one_wins_the_layers() {
    let root = TestDir::new("c9-order");
    let (a, b) = (make(&root, "alpha", ""), make(&root, "beta", ""));
    for d in [&a, &b] {
        std::fs::create_dir_all(d.join("content")).expect("content");
    }
    for folder in ["assets", "assets-local"] {
        std::fs::create_dir_all(b.join(folder)).expect(folder);
    }
    let list = load(&[a.clone(), b.clone()]).expect("loads");
    let ids: Vec<_> = list.mods().iter().map(|m| m.id()).collect();
    assert_eq!(ids, ["alpha", "beta"]);
    assert_eq!(
        list.layers(Part::Content),
        [b.join("content"), a.join("content")]
    );
    assert_eq!(
        list.layers(Part::Assets),
        [b.join("assets"), b.join("assets-local")],
        "a mod's own art wins over imported art; a folder a mod does not have is not a layer"
    );
    assert!(list.layers(Part::Text).is_empty() && list.layers(Part::Client).is_empty());
    let reversed = load(&[b.clone(), a.clone()]).expect("loads");
    assert_eq!(
        reversed.layers(Part::Content),
        [a.join("content"), b.join("content")]
    );
}

#[test]
fn a_content_file_belongs_to_the_last_mod_that_has_it() {
    let root = TestDir::new("c9-owner");
    let (a, b) = (make(&root, "alpha", ""), make(&root, "beta", ""));
    for d in [&a, &b] {
        std::fs::create_dir_all(d.join("content")).expect("content");
    }
    std::fs::write(a.join("content/units.ron"), "[]").expect("file");
    std::fs::write(a.join("content/spells.ron"), "[]").expect("file");
    std::fs::write(b.join("content/units.ron"), "[]").expect("file");
    let list = load(&[a.clone(), b.clone()]).expect("loads");
    let owner = |f: &str| list.owner_of(f).map(|m| m.id().to_string());
    assert_eq!(owner("units.ron").as_deref(), Some("beta"));
    assert_eq!(owner("spells.ron").as_deref(), Some("alpha"));
    assert_eq!(owner("rules.ron"), None, "a file no mod has is the game's");
    let manifest = a.join(MANIFEST).display().to_string();
    assert_eq!(owner(&manifest).as_deref(), Some("alpha"));
}

#[test]
fn the_optional_fields_may_be_left_out_and_nothing_else_may_be_added() {
    let root = TestDir::new("c9-fields");
    let full = make(
        &root,
        "full",
        "author: \"A\", description: \"D\", requires: [], compatible: [\"x\"]",
    );
    let list = load(&[full]).expect("loads");
    assert_eq!(list.mods()[0].manifest.compatible, ["x"]);
    let bare = make(&root, "bare", "");
    assert!(load(&[bare]).expect("loads").mods()[0]
        .manifest
        .requires
        .is_empty());
    let extra = make(&root, "extra", "scripting: true");
    let at = found(load(&[extra]));
    assert_eq!(at.len(), 1);
    assert!(
        at[0].ends_with(&format!(":{:?}", IssueKind::UnknownKey)),
        "{at:?}"
    );
}

#[test]
fn a_manifest_that_is_missing_or_broken_is_refused_naming_its_path() {
    let root = TestDir::new("c9-manifest");
    let empty = root.join("empty");
    std::fs::create_dir_all(&empty).expect("folder");
    let broken = root.join("broken");
    std::fs::create_dir_all(&broken).expect("folder");
    std::fs::write(broken.join(MANIFEST), "(id: ").expect("file");
    for (dir, kind) in [(empty, IssueKind::Missing), (broken, IssueKind::Corrupt)] {
        let e = load(std::slice::from_ref(&dir)).expect_err("refused");
        assert_eq!(e.issues.len(), 1);
        assert_eq!(e.issues[0].kind, kind);
        assert!(
            e.issues[0].file.contains(&dir.display().to_string()),
            "{:?}",
            e.issues[0]
        );
    }
}

#[test]
fn the_problems_of_every_mod_are_reported_together() {
    let root = TestDir::new("c9-all");
    let empty = root.join("empty");
    std::fs::create_dir_all(&empty).expect("folder");
    let bad = root.join("bad");
    std::fs::create_dir_all(&bad).expect("folder");
    std::fs::write(
        bad.join(MANIFEST),
        "(id: \"bad\", name: \"bad\", version: \"x\", game: \"soon\")",
    )
    .expect("file");
    let e = load(&[empty, bad]).expect_err("refused");
    let at: Vec<_> = e.issues.iter().map(|i| i.at.as_str()).collect();
    assert!(
        at.contains(&"version") && at.contains(&"game") && at.contains(&""),
        "{at:?}"
    );
}

#[test]
fn an_id_must_be_lower_case_letters_digits_and_underscores_and_the_folders_name() {
    let root = TestDir::new("c9-id");
    for bad in ["Upper", "has-dash", "has space", ""] {
        let dir = root.join("folder");
        std::fs::create_dir_all(&dir).expect("folder");
        std::fs::write(
            dir.join(MANIFEST),
            format!("(id: \"{bad}\", name: \"n\", version: \"1.0.0\", game: \">=0.0.1\")"),
        )
        .expect("file");
        assert_eq!(found(load(&[dir])), ["id:OutOfRange"], "{bad:?}");
    }
    let dir = root.join("other_name");
    std::fs::create_dir_all(&dir).expect("folder");
    std::fs::write(
        dir.join(MANIFEST),
        "(id: \"right\", name: \"n\", version: \"1.0.0\", game: \">=0.0.1\")",
    )
    .expect("file");
    assert_eq!(found(load(&[dir])), ["id:Conflict"]);
}

#[test]
fn a_mod_for_other_versions_of_the_game_is_refused_with_both_versions() {
    let root = TestDir::new("c9-game");
    let dir = make(&root, "late", "");
    std::fs::write(
        dir.join(MANIFEST),
        "(id: \"late\", name: \"n\", version: \"1.0.0\", game: \">=99.0.0\")",
    )
    .expect("file");
    let e = load(std::slice::from_ref(&dir)).expect_err("refused");
    assert_eq!(e.issues.len(), 1);
    let i = &e.issues[0];
    assert_eq!((i.at.as_str(), i.kind), ("game", IssueKind::OutOfRange));
    assert!(
        i.detail.contains(&GAME_VERSION.to_string()) && i.detail.contains(&">=99.0.0".to_string())
    );
    // The same mod is fine for a game it was made for.
    assert!(ModList::load(&[dir], "99.1.0").is_ok());
}

#[test]
fn a_game_version_that_is_not_a_version_is_refused() {
    assert!(ModList::load(&[], "nightly").is_err());
}

#[test]
fn a_required_mod_must_be_active_before_the_mod_and_of_the_version_asked() {
    let root = TestDir::new("c9-requires");
    let base = make(&root, "base", "");
    let needs = make(&root, "needs", "requires: [(\"base\", \">=1.0.0\")]");
    assert!(load(&[base.clone(), needs.clone()]).is_ok());
    assert_eq!(
        found(load(std::slice::from_ref(&needs))),
        ["requires[0]:Dangling"],
        "not active"
    );
    assert_eq!(
        found(load(&[needs.clone(), base.clone()])),
        ["requires[0]:Conflict"],
        "comes later"
    );
    let high = make(&root, "high", "requires: [(\"base\", \">=2.0.0\")]");
    assert_eq!(
        found(load(&[base.clone(), high])),
        ["requires[0]:OutOfRange"],
        "too old"
    );
    let bad = make(&root, "bad", "requires: [(\"base\", \"newest\")]");
    assert_eq!(
        found(load(&[base.clone(), bad])),
        ["requires[0]:OutOfRange"],
        "bad requirement"
    );
    let myself = make(&root, "myself", "requires: [(\"myself\", \">=1.0.0\")]");
    assert!(found(load(&[myself])).contains(&"requires[0]:Conflict".to_string()));
}

#[test]
fn two_mods_go_together_only_when_one_says_so_or_the_player_accepts() {
    let root = TestDir::new("c9-compatible");
    let light = make(&root, "light", "");
    let dark = make(&root, "dark", "");
    let friend = make(&root, "friend", "compatible: [\"light\"]");
    let needy = make(&root, "needy", "requires: [(\"light\", \">=1.0.0\")]");
    for alone in [&light, &dark] {
        assert!(ModList::load(std::slice::from_ref(alone), GAME_VERSION).is_ok());
    }
    for both in [[light.clone(), dark.clone()], [dark.clone(), light.clone()]] {
        assert_eq!(
            found(ModList::load(&both, GAME_VERSION)),
            ["compatible:Conflict"]
        );
        let ids = ["light".to_string(), "dark".to_string()];
        assert!(
            ModList::load_accepting(&both, GAME_VERSION, &f4x_def::modding::pairs(&ids)).is_ok()
        );
    }
    // Either side may say it, whatever the order.
    assert!(ModList::load(&[light.clone(), friend.clone()], GAME_VERSION).is_ok());
    assert!(ModList::load(&[friend, light.clone()], GAME_VERSION).is_ok());
    // A requirement is such a word too.
    assert!(ModList::load(&[light, needy], GAME_VERSION).is_ok());
}

#[test]
fn two_versions_of_the_game_are_never_played_together_even_when_accepted() {
    let root = TestDir::new("c9-versions");
    let a = make(
        &root,
        "one",
        "version_of: Some(\"A\"), compatible: [\"two\"]",
    );
    let b = make(&root, "two", "version_of: Some(\"B\")");
    let plain = make(&root, "plain", "compatible: [\"one\", \"two\"]");
    assert!(ModList::load(&[a.clone(), plain.clone()], GAME_VERSION).is_ok());
    assert!(ModList::load(&[b.clone(), plain], GAME_VERSION).is_ok());
    // Written to go together, accepted anyway: still refused, at the manifest of the second.
    let both = [a, b];
    let ids = ["one".to_string(), "two".to_string()];
    for result in [
        ModList::load(&both, GAME_VERSION),
        ModList::load_accepting(&both, GAME_VERSION, &f4x_def::modding::pairs(&ids)),
    ] {
        assert!(found(result).contains(&"version_of:Conflict".to_string()));
    }
}

#[test]
fn the_same_mod_twice_is_refused() {
    let root = TestDir::new("c9-twice");
    let a = make(&root, "alpha", "");
    let e = load(&[a.clone(), a]).expect_err("refused");
    assert_eq!(e.issues.len(), 1);
    assert_eq!(e.issues[0].kind, IssueKind::Duplicate);
    assert_eq!(e.issues[0].detail, ["mod", "alpha"]);
}

fn record(id: &str, version: &str, hash: &str) -> f4x_def::modding::ModRecord {
    f4x_def::modding::ModRecord {
        id: id.into(),
        version: version.into(),
        hash: hash.into(),
    }
}

#[test]
fn the_records_of_a_list_follow_its_order_and_the_hash_follows_the_files() {
    let root = TestDir::new("c9-records");
    let (a, b) = (make(&root, "aa", ""), make(&root, "bb", ""));
    let list = load(&[b.clone(), a.clone()]).expect("loads");
    let ids: Vec<_> = list.records().into_iter().map(|r| r.id).collect();
    assert_eq!(ids, ["bb", "aa"]);
    let before = list.records();
    assert_eq!(
        load(&[b.clone(), a.clone()]).expect("loads").records(),
        before
    );
    std::fs::create_dir_all(a.join("content")).expect("folder");
    std::fs::write(a.join("content").join("units.ron"), "()").expect("file");
    let after = load(&[b, a]).expect("loads").records();
    assert_eq!(after[0], before[0], "the other mod is the same");
    assert_ne!(after[1].hash, before[1].hash, "a new file is another hash");
    assert_eq!(after[1].version, before[1].version);
    // Pictures and sounds do not play.
    let art = root.join("aa").join("assets");
    std::fs::create_dir_all(&art).expect("folder");
    std::fs::write(art.join("x.png"), "x").expect("file");
    let list = load(&[root.join("bb"), root.join("aa")]).expect("loads");
    assert_eq!(list.records(), after);
}

#[test]
fn what_differs_between_the_saved_mods_and_the_active_ones_is_told_by_mod() {
    use f4x_def::modding::{differences, ModDifference as D};
    let (a, b, c) = (
        record("a", "1.0.0", "h1"),
        record("b", "1.0.0", "h2"),
        record("c", "1.0.0", "h3"),
    );
    assert!(differences(&[], &[]).is_empty());
    assert!(differences(&[a.clone(), b.clone()], &[a.clone(), b.clone()]).is_empty());
    assert_eq!(
        differences(&[a.clone(), b.clone()], std::slice::from_ref(&a)),
        [D::Missing("b".into())]
    );
    assert_eq!(
        differences(std::slice::from_ref(&a), &[a.clone(), c.clone()]),
        [D::Extra("c".into())]
    );
    let newer = record("a", "1.1.0", "h1");
    assert_eq!(
        differences(std::slice::from_ref(&a), &[newer]),
        [D::Version("a".into(), "1.0.0".into(), "1.1.0".into())]
    );
    let edited = record("a", "1.0.0", "other");
    assert_eq!(
        differences(std::slice::from_ref(&a), &[edited]),
        [D::Changed("a".into())]
    );
    assert_eq!(
        differences(&[a.clone(), b.clone()], &[b.clone(), a.clone()]),
        [D::Order]
    );
    // A missing mod and the order of the others are both told.
    assert_eq!(
        differences(&[a.clone(), b.clone(), c.clone()], &[c, a]),
        [D::Missing("b".into()), D::Order]
    );
}
