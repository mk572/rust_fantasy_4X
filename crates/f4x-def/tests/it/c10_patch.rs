//! Row patches of the table files (`docs/modding.md`, "The patch"; task 997): a layer's file that
//! begins with `(` changes, removes and adds rows by id. Assertions are on the loaded rows and on what
//! an issue names (file, place, kind), never on a sentence.

use f4x_def::content::Content;
use f4x_def::issue::{ContentError, ContentIssue, IssueKind};
use f4x_def::load::load_content_layers;
use f4x_def::rules::UnitDef;
use f4x_def::testdir::{shipped, shipped_dir, TestDir};
use std::path::PathBuf;

/// A folder with the given files, as a layer over the shipped content.
pub(crate) fn layer(root: &TestDir, name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = root.join(name);
    std::fs::create_dir_all(&dir).expect("folder");
    for (file, text) in files {
        std::fs::write(dir.join(file), text).expect("file");
    }
    dir
}

/// The shipped content under the layers, the last layer highest.
pub(crate) fn load(layers: &[&PathBuf]) -> Result<Content, ContentError> {
    let shipped = shipped_dir();
    let mut dirs: Vec<&std::path::Path> = layers.iter().rev().map(|d| d.as_path()).collect();
    dirs.push(&shipped);
    load_content_layers(&dirs)
}

pub(crate) fn issues(result: Result<Content, ContentError>) -> Vec<ContentIssue> {
    result.expect_err("refused").issues
}

fn units_of(c: &Content) -> Vec<&UnitDef> {
    c.rules.units.defs().iter().collect()
}

/// A unit that has a level path (to change an `Option` field).
fn unit_with_path() -> &'static UnitDef {
    shipped()
        .rules
        .units
        .defs()
        .iter()
        .find(|u| u.level_path.is_some())
        .expect("a unit with a level path")
}

/// The text of a shipped row as a new row: without its number, under another id.
fn row_as(id_new: &str, from: &UnitDef) -> String {
    let text = std::fs::read_to_string(shipped_dir().join("units.ron")).expect("units");
    let start = format!("(num: {}, id: \"{}\", ", from.num, from.id);
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with(&start))
        .expect("the row's line");
    let body = line.trim_end_matches(',').replacen(&start, "(", 1);
    body.replacen('(', &format!("(id: \"{id_new}\", "), 1)
}

/// A unit that needs no hero template, race or building: the model of the units the tests add.
fn model_unit() -> &'static UnitDef {
    shipped()
        .rules
        .units
        .defs()
        .iter()
        .find(|u| u.hero.is_none() && u.race.is_none() && u.requires.is_empty())
        .expect("a unit of no race and no building")
}

fn add_unit(id: &str) -> String {
    format!("(add: [{}])", row_as(id, model_unit()))
}

#[test]
fn a_change_replaces_the_fields_it_gives_and_nothing_else() {
    let root = TestDir::new("c10-change");
    let u = &shipped().rules.units.defs()[5];
    let patch = format!("(change: [(id: \"{}\", cost: {})])", u.id, u.cost + 7);
    let m = layer(&root, "m", &[("units.ron", &patch)]);
    let c = load(&[&m]).expect("loads");
    let changed = c.rules.units.by_num(u.num).expect("the row");
    assert_eq!(changed.cost, u.cost + 7);
    let mut expected = u.clone();
    expected.cost += 7;
    assert_eq!(*changed, expected, "no other field moved");
    let before = units_of(shipped());
    let after = units_of(&c);
    assert_eq!(before.len(), after.len());
    for (a, b) in before.iter().zip(&after) {
        assert!(a.num == u.num || a == b, "{} moved", a.id);
    }
}

#[test]
fn a_field_is_given_whole_as_it_is_written_in_the_file_an_option_included() {
    let root = TestDir::new("c10-option");
    let u = unit_with_path();
    let m = layer(
        &root,
        "m",
        &[(
            "units.ron",
            &format!("(change: [(id: \"{}\", level_path: None)])", u.id),
        )],
    );
    let c = load(&[&m]).expect("loads");
    assert_eq!(c.rules.units.by_num(u.num).expect("row").level_path, None);
    // A field the row left out is added by a change.
    let bare = shipped()
        .rules
        .units
        .defs()
        .iter()
        .find(|u| !u.never_built)
        .expect("a unit");
    let m = layer(
        &root,
        "n",
        &[(
            "units.ron",
            &format!("(change: [(id: \"{}\", never_built: true)])", bare.id),
        )],
    );
    // (it may be refused by the rules, but not by the patch)
    match load(&[&m]) {
        Ok(c) => assert!(c.rules.units.by_num(bare.num).expect("row").never_built),
        Err(e) => assert!(e
            .issues
            .iter()
            .all(|i| !i.file.ends_with("units.ron") || !i.at.starts_with("change"))),
    }
}

#[test]
fn an_added_row_is_numbered_after_the_highest_and_the_next_mod_after_it() {
    let root = TestDir::new("c10-add");
    let last = shipped().rules.units.defs().last().expect("units").num;
    let a = layer(&root, "a", &[("units.ron", &add_unit("added_a"))]);
    let b = layer(&root, "b", &[("units.ron", &add_unit("added_b"))]);
    let c = load(&[&a, &b]).expect("loads");
    let find = |id: &str| {
        c.rules
            .units
            .defs()
            .iter()
            .find(|u| u.id == id)
            .map(|u| u.num)
    };
    assert_eq!(find("added_a"), Some(last + 1));
    assert_eq!(find("added_b"), Some(last + 2));
    // The other order numbers them the other way: the number follows the load order.
    let c = load(&[&b, &a]).expect("loads");
    let find = |id: &str| {
        c.rules
            .units
            .defs()
            .iter()
            .find(|u| u.id == id)
            .map(|u| u.num)
    };
    assert_eq!(find("added_b"), Some(last + 1));
    assert_eq!(find("added_a"), Some(last + 2));
    // The shipped rows keep their numbers.
    for u in shipped().rules.units.defs() {
        assert_eq!(c.rules.units.by_num(u.num).map(|d| &d.id), Some(&u.id));
    }
}

#[test]
fn a_removed_row_is_gone_and_the_others_keep_their_numbers_and_its_number_is_not_given_again() {
    let root = TestDir::new("c10-remove");
    let last = shipped().rules.units.defs().last().expect("units").num;
    let a = layer(&root, "a", &[("units.ron", &add_unit("added_a"))]);
    let b = layer(&root, "b", &[("units.ron", "(remove: [\"added_a\"])")]);
    let c = layer(&root, "c", &[("units.ron", &add_unit("added_c"))]);
    let loaded = load(&[&a, &b, &c]).expect("loads");
    assert!(
        loaded.rules.units.by_num(last + 1).is_none(),
        "the number stays empty"
    );
    assert!(loaded.rules.units.defs().iter().all(|u| u.id != "added_a"));
    let new = loaded
        .rules
        .units
        .defs()
        .iter()
        .find(|u| u.id == "added_c")
        .expect("added");
    assert_eq!(new.num, last + 2, "a removed number is not used again");
    for u in shipped().rules.units.defs() {
        assert_eq!(loaded.rules.units.by_num(u.num).map(|d| &d.id), Some(&u.id));
    }
}

#[test]
fn a_row_something_refers_to_cannot_be_removed() {
    let root = TestDir::new("c10-referred");
    let id = &shipped().rules.abilities.defs()[0].id;
    let m = layer(
        &root,
        "m",
        &[("abilities.ron", &format!("(remove: [\"{id}\"])"))],
    );
    let found = issues(load(&[&m]));
    assert!(
        found.iter().any(|i| i.kind == IssueKind::Dangling),
        "{found:?}"
    );
}

#[test]
fn a_complete_file_in_a_higher_layer_replaces_the_rows_and_a_patch_above_it_applies_to_those() {
    let root = TestDir::new("c10-complete");
    let text = std::fs::read_to_string(shipped_dir().join("units.ron")).expect("units");
    let u = &shipped().rules.units.defs()[5];
    let a = layer(&root, "a", &[("units.ron", &text)]);
    let b = layer(
        &root,
        "b",
        &[(
            "units.ron",
            &format!("(change: [(id: \"{}\", cost: {})])", u.id, u.cost + 1),
        )],
    );
    let c = load(&[&a, &b]).expect("loads");
    assert_eq!(c.rules.units.by_num(u.num).expect("row").cost, u.cost + 1);
}

#[test]
fn terrain_and_feature_rows_are_patched_too() {
    let root = TestDir::new("c10-others");
    let t = &shipped().terrains.defs()[0];
    let f = &shipped().features.defs()[0];
    let m = layer(
        &root,
        "m",
        &[
            (
                "terrain.ron",
                &format!(
                    "(change: [(id: \"{}\", move_cost: {})])",
                    t.id,
                    t.move_cost + 1
                ),
            ),
            ("features.ron", "(change: [])"),
        ],
    );
    let c = load(&[&m]).expect("loads");
    let changed = c
        .terrains
        .defs()
        .iter()
        .find(|d| d.id == t.id)
        .expect("row");
    assert_eq!(changed.move_cost, t.move_cost + 1);
    assert_eq!(c.features.defs().len(), shipped().features.defs().len());
    let _ = f;
}

#[test]
fn comments_strings_and_brackets_inside_a_patch_do_not_confuse_the_cut() {
    let root = TestDir::new("c10-trivia");
    let u = &shipped().rules.units.defs()[5];
    let patch = format!(
        "// a patch, with commas, (brackets] and \"quotes\"\n(\n  /* block /* nested */ , ) */\n  change: [\n    (id: \"{}\", // why, because\n     cost: {} // trailing, comment\n    ,),\n  ],\n  remove: [],\n)\n",
        u.id,
        u.cost + 2
    );
    let m = layer(&root, "m", &[("units.ron", &patch)]);
    let c = load(&[&m]).expect("loads");
    assert_eq!(c.rules.units.by_num(u.num).expect("row").cost, u.cost + 2);
}

pub(crate) fn one(result: Result<Content, ContentError>) -> ContentIssue {
    let mut found = issues(result);
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)
}

#[test]
fn a_mistake_in_a_patch_names_the_patch_file_the_section_and_the_row() {
    let root = TestDir::new("c10-mistakes");
    let u = &shipped().rules.units.defs()[5];
    let add = row_as("fresh", model_unit());
    let cases: Vec<(String, String, IssueKind)> = vec![
        (
            "(change: [(id: \"nobody\", cost: 1)])".into(),
            "change[nobody]".to_string(),
            IssueKind::Dangling,
        ),
        (
            "(remove: [\"nobody\"])".into(),
            "remove[nobody]".to_string(),
            IssueKind::Dangling,
        ),
        (
            format!(
                "(change: [(id: \"{0}\", cost: 1), (id: \"{0}\", cost: 2)])",
                u.id
            ),
            format!("change[{}]", u.id),
            IssueKind::Duplicate,
        ),
        (
            format!("(change: [(id: \"{}\", num: 9)])", u.id),
            format!("change[{}]", u.id),
            IssueKind::Conflict,
        ),
        (
            format!("(remove: [\"{0}\", \"{0}\"])", u.id),
            format!("remove[{}]", u.id),
            IssueKind::Duplicate,
        ),
        (
            format!("(add: [{}, {}])", add, add),
            "add[fresh]".to_string(),
            IssueKind::Duplicate,
        ),
        (
            format!("(add: [{}])", add.replacen("(id:", "(num: 5, id:", 1)),
            "add[fresh]".to_string(),
            IssueKind::Conflict,
        ),
        (
            format!("(change: [(id: \"{}\", no_such_field: 1)])", u.id),
            format!("change[{}]", u.id),
            IssueKind::UnknownKey,
        ),
        (
            "(change: [], nonsense: [])".into(),
            "nonsense".to_string(),
            IssueKind::UnknownKey,
        ),
        (
            "(change: [(cost: 1)])".into(),
            "change".into(),
            IssueKind::Missing,
        ),
        ("(change: [".into(), "".into(), IssueKind::Corrupt),
    ];
    for (n, (patch, at, kind)) in cases.iter().enumerate() {
        let m = layer(&root, &format!("m{n}"), &[("units.ron", patch)]);
        let found = one(load(&[&m]));
        assert_eq!(found.kind, *kind, "{patch}: {found:?}");
        assert!(
            found.file.ends_with("units.ron") && found.file.contains(&format!("m{n}")),
            "{found:?}"
        );
        assert!(
            found.at.starts_with(at) || found.at == *at,
            "{patch}: {} vs {at}",
            found.at
        );
    }
}

#[test]
fn a_patch_with_no_rows_under_it_is_refused() {
    let root = TestDir::new("c10-nobase");
    let m = layer(&root, "m", &[("rows.ron", "(change: [])")]);
    // Only this one layer has the file: nothing to patch.
    let dir = m.clone();
    let e = f4x_def::load::load_content(&dir).expect_err("refused");
    assert!(e.issues.iter().any(|i| i.kind == IssueKind::Missing));
    let _ = (root, m);
}

// ---- the files that are one record ----

#[test]
fn a_record_patch_merges_a_struct_field_by_field_and_replaces_anything_else_whole() {
    let root = TestDir::new("c10-record");
    let c0 = &shipped().rules.config;
    let patch = format!(
        "Patch(\n    // a struct on both sides: only `base` moves\n    casting_range: (base: {}),\n    upkeep_turns: {},\n)",
        c0.casting_range.base + 1,
        c0.upkeep_turns + 1
    );
    let m = layer(&root, "m", &[("rules.ron", &patch)]);
    let c = load(&[&m]).expect("loads");
    let r = &c.rules.config;
    assert_eq!(r.casting_range.base, c0.casting_range.base + 1);
    assert_eq!(
        r.casting_range.step, c0.casting_range.step,
        "the rest of the struct stays"
    );
    assert_eq!(r.casting_range.beyond, c0.casting_range.beyond);
    assert_eq!(r.upkeep_turns, c0.upkeep_turns + 1);
    let mut expected = c0.clone();
    expected.casting_range.base += 1;
    expected.upkeep_turns += 1;
    assert_eq!(*r, expected, "no other field moved");
}

#[test]
fn a_list_in_a_record_patch_is_replaced_whole() {
    let root = TestDir::new("c10-record-list");
    let c0 = &shipped().rules.config;
    let mut beyond = c0.casting_range.beyond.clone();
    beyond.pop();
    let list: Vec<String> = beyond.iter().map(|n| n.to_string()).collect();
    let patch = format!("Patch(casting_range: (beyond: [{}]))", list.join(", "));
    let m = layer(&root, "m", &[("rules.ron", &patch)]);
    let c = load(&[&m]).expect("loads");
    assert_eq!(c.rules.config.casting_range.beyond, beyond);
}

#[test]
fn the_other_record_files_are_patched_too() {
    let root = TestDir::new("c10-records");
    let s = shipped();
    let m = layer(
        &root,
        "m",
        &[
            (
                "battle.ron",
                &format!("Patch(wall_defence: {})", s.rules.battle.wall_defence + 1),
            ),
            (
                "lairs.ron",
                &format!("Patch(max_guards: {})", s.rules.lairs.max_guards - 1),
            ),
            (
                "rules_settings.ron",
                &format!(
                    "Patch(myrror_fortress_power: {})",
                    s.settings.myrror_fortress_power + 1
                ),
            ),
            (
                "unit_estimate.ron",
                &format!(
                    "Patch(hero_factor: {:?})",
                    s.rules.estimate.hero_factor + 1.0
                ),
            ),
        ],
    );
    let c = load(&[&m]).expect("loads");
    assert_eq!(c.rules.battle.wall_defence, s.rules.battle.wall_defence + 1);
    assert_eq!(c.rules.lairs.max_guards, s.rules.lairs.max_guards - 1);
    assert_eq!(
        c.settings.myrror_fortress_power,
        s.settings.myrror_fortress_power + 1
    );
    assert_eq!(
        c.rules.estimate.hero_factor,
        s.rules.estimate.hero_factor + 1.0
    );
    assert_eq!(c.rules.estimate.weights, s.rules.estimate.weights);
}

#[test]
fn a_record_patch_applies_over_a_lower_patch_and_a_complete_file_replaces_the_record() {
    let root = TestDir::new("c10-record-layers");
    let c0 = &shipped().rules.config;
    let a = layer(
        &root,
        "a",
        &[(
            "rules.ron",
            &format!("Patch(upkeep_turns: {})", c0.upkeep_turns + 1),
        )],
    );
    let b = layer(
        &root,
        "b",
        &[(
            "rules.ron",
            &format!("Patch(upkeep_turns: {})", c0.upkeep_turns + 5),
        )],
    );
    let c = load(&[&a, &b]).expect("loads");
    assert_eq!(
        c.rules.config.upkeep_turns,
        c0.upkeep_turns + 5,
        "the later mod wins"
    );
    let c = load(&[&b, &a]).expect("loads");
    assert_eq!(c.rules.config.upkeep_turns, c0.upkeep_turns + 1);
    // A complete file in the middle: what the patch below it gave is gone, a patch above it applies.
    let whole = std::fs::read_to_string(shipped_dir().join("rules.ron")).expect("rules");
    let w = layer(&root, "w", &[("rules.ron", &whole)]);
    let c = load(&[&a, &w]).expect("loads");
    assert_eq!(c.rules.config.upkeep_turns, c0.upkeep_turns);
    let c = load(&[&w, &b]).expect("loads");
    assert_eq!(c.rules.config.upkeep_turns, c0.upkeep_turns + 5);
}

#[test]
fn a_mistake_in_a_record_patch_names_the_patch_file_and_the_field() {
    let root = TestDir::new("c10-record-mistakes");
    let cases: Vec<(&str, &str, IssueKind)> = vec![
        (
            "Patch(no_such_field: 1)",
            "no_such_field",
            IssueKind::UnknownKey,
        ),
        (
            "Patch(upkeep_turns: \"many\")",
            "upkeep_turns",
            IssueKind::WrongType,
        ),
        (
            "Patch(casting_range: (no_such: 1))",
            "casting_range",
            IssueKind::UnknownKey,
        ),
        ("Patch(upkeep_turns: 5", "", IssueKind::Corrupt),
    ];
    for (n, (patch, at, kind)) in cases.iter().enumerate() {
        let m = layer(&root, &format!("m{n}"), &[("rules.ron", patch)]);
        let found = one(load(&[&m]));
        assert_eq!(found.kind, *kind, "{patch}: {found:?}");
        assert!(
            found.file.ends_with("rules.ron") && found.file.contains(&format!("m{n}")),
            "{found:?}"
        );
        assert_eq!(found.at, *at, "{patch}");
    }
}

#[test]
fn a_record_patch_with_no_record_under_it_is_refused() {
    let root = TestDir::new("c10-record-nobase");
    let m = layer(&root, "m", &[("rules.ron", "Patch(upkeep_turns: 5)")]);
    let e = f4x_def::load::load_content(&m).expect_err("refused");
    assert!(e
        .issues
        .iter()
        .any(|i| i.kind == IssueKind::Missing && i.file.ends_with("rules.ron")));
}

// ---- the files keyed by `unit` and `realm` (task 1006) ----

/// The template of a shipped hero, to model the one a test adds.
fn model_template() -> &'static f4x_def::rules::HeroTemplate {
    shipped()
        .rules
        .hero_templates
        .first()
        .expect("a hero template")
}

/// A hero unit under a new id, written as the row of a patch.
fn new_hero_unit(id: &str) -> String {
    let hero = shipped()
        .rules
        .units
        .defs()
        .iter()
        .find(|u| u.num == model_template().unit.num())
        .expect("the unit of the template");
    row_as(id, hero)
}

fn new_hero_files(id: &str) -> [(String, String); 2] {
    [
        ("units.ron".into(), format!("(add: [{}])", new_hero_unit(id))),
        (
            "heroes.ron".into(),
            format!(
                "(add: [(unit: \"{id}\", picks: 0, pick_type: Warrior, abilities: [], casting_skill: 0, spells: [], gender: Feminine, class: Hero)])"
            ),
        ),
    ]
}

fn layer_of(root: &TestDir, name: &str, files: &[(String, String)]) -> PathBuf {
    let files: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    layer(root, name, &files)
}

#[test]
fn a_mod_adds_a_hero_with_its_unit_and_its_template() {
    let root = TestDir::new("c10-hero-add");
    let m = layer_of(&root, "m", &new_hero_files("added_hero"));
    let c = load(&[&m]).expect("loads");
    let s = shipped();
    assert_eq!(
        c.rules.hero_templates.len(),
        s.rules.hero_templates.len() + 1
    );
    // The shipped templates keep their rows (a saved hero's type is its row).
    assert_eq!(
        c.rules.hero_templates[..s.rules.hero_templates.len()],
        s.rules.hero_templates[..]
    );
    let added = c.rules.hero_templates.last().expect("the added template");
    let unit = c.rules.units.get(added.unit);
    assert_eq!(unit.id, "added_hero");
    assert_eq!(added.gender, f4x_def::text::Gender::Feminine);
}

#[test]
fn a_hero_template_is_changed_by_its_unit_as_a_number_or_as_an_id() {
    let root = TestDir::new("c10-hero-change");
    let s = shipped();
    let first = &s.rules.hero_templates[0];
    let second = &s.rules.hero_templates[1];
    let id = &s.rules.units.get(second.unit).id;
    let m = layer(
        &root,
        "m",
        &[(
            "heroes.ron",
            &format!(
                "(change: [(unit: {}, casting_skill: {}), (unit: \"{id}\", casting_skill: {})])",
                first.unit.num(),
                first.casting_skill + 1,
                second.casting_skill + 1
            ),
        )],
    );
    let c = load(&[&m]).expect("loads");
    assert_eq!(
        c.rules.hero_templates[0].casting_skill,
        first.casting_skill + 1
    );
    assert_eq!(
        c.rules.hero_templates[1].casting_skill,
        second.casting_skill + 1
    );
    // Nothing else of the templates moved.
    assert_eq!(c.rules.hero_templates[0].spells, first.spells);
    assert_eq!(c.rules.hero_templates[2..], s.rules.hero_templates[2..]);
}

#[test]
fn a_hero_whose_template_is_removed_is_missing_it() {
    let root = TestDir::new("c10-hero-remove");
    let unit = model_template().unit.num();
    let m = layer(
        &root,
        "m",
        &[("heroes.ron", &format!("(remove: [{unit}])"))],
    );
    let found = issues(load(&[&m]));
    assert!(
        found
            .iter()
            .any(|i| i.file == "heroes.ron" && i.kind == IssueKind::Missing),
        "{found:?}"
    );
}

#[test]
fn a_mistake_in_a_hero_patch_names_the_patch_file_and_the_unit() {
    let root = TestDir::new("c10-hero-mistakes");
    let unit = model_template().unit.num();
    let cases: Vec<(String, String, IssueKind)> = vec![
        (
            "(change: [(unit: \"nobody\", picks: 1)])".into(),
            "change".into(),
            IssueKind::Missing,
        ),
        (
            format!("(add: [(unit: {unit}, picks: 0, pick_type: Warrior, abilities: [], casting_skill: 0, spells: [], class: Hero)])"),
            format!("add[{unit}]"),
            IssueKind::Duplicate,
        ),
        (
            format!("(remove: [{unit}, {unit}])"),
            format!("remove[{unit}]"),
            IssueKind::Duplicate,
        ),
        (
            "(remove: [60000])".into(),
            "remove[60000]".into(),
            IssueKind::Dangling,
        ),
    ];
    for (i, (patch, at, kind)) in cases.iter().enumerate() {
        let m = layer(&root, &format!("m{i}"), &[("heroes.ron", patch)]);
        let found = issues(load(&[&m]));
        assert!(
            found
                .iter()
                .any(|f| f.file.ends_with("heroes.ron") && f.at == *at && f.kind == *kind),
            "{patch}: {found:?}"
        );
    }
}

#[test]
fn a_realm_row_is_changed_by_its_realm_and_cannot_be_removed() {
    let root = TestDir::new("c10-realm");
    let s = shipped();
    let first = &s.rules.realms.defs()[0];
    let color = (first.color.0 ^ 1, first.color.1, first.color.2);
    let m = layer(
        &root,
        "m",
        &[(
            "realms.ron",
            &format!("(change: [(realm: {:?}, color: {color:?})])", first.realm),
        )],
    );
    let c = load(&[&m]).expect("loads");
    assert_eq!(c.rules.realms.defs()[0].color, color);
    assert_eq!(
        c.rules.realms.defs()[0].default_spells,
        first.default_spells
    );
    assert_eq!(c.rules.realms.defs()[1..], s.rules.realms.defs()[1..]);
    let m = layer(
        &root,
        "gone",
        &[("realms.ron", &format!("(remove: [{:?}])", first.realm))],
    );
    let found = issues(load(&[&m]));
    assert!(
        found.iter().any(|i| i.file == "realms.ron"),
        "a realm without its row is refused: {found:?}"
    );
}
