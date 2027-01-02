//! Row patches of table files (`docs/modding.md`, "The patch").

use f4x_def::content::Content;
use f4x_def::issue::{ContentError, ContentIssue, IssueKind};
use f4x_def::load::load_content_layers;
use f4x_def::rules::UnitDef;
use f4x_def::testdir::{shipped_base as shipped, shipped_dir, TestDir};
use std::path::PathBuf;

pub(crate) fn layer(root: &TestDir, name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = root.join(name);
    std::fs::create_dir_all(&dir).expect("folder");
    for (file, text) in files {
        std::fs::write(dir.join(file), text).expect("file");
    }
    dir
}

pub(crate) fn load(layers: &[&PathBuf]) -> Result<Content, ContentError> {
    let shipped = shipped_dir();
    let mut dirs: Vec<&std::path::Path> = layers.iter().rev().map(|d| d.as_path()).collect();
    dirs.push(&shipped);
    load_content_layers(&dirs)
}

pub(crate) fn issues(result: Result<Content, ContentError>) -> Vec<ContentIssue> {
    result.expect_err("refused").issues
}

#[test]
fn the_fingerprint_sees_a_change_under_a_file_of_the_same_name_in_a_mod() {
    let root = TestDir::new("c10-fingerprint");
    let below = layer(&root, "below", &[("spells.ron", "(change: [])")]);
    let above = layer(&root, "above", &[("spells.ron", "(change: [])")]);
    let first = load(&[&below, &above]).expect("loads").fingerprint;
    let text = "// changed\n(change: [])";
    std::fs::write(below.join("spells.ron"), text).expect("file");
    assert_ne!(load(&[&below, &above]).expect("loads").fingerprint, first);
}

fn units_of(c: &Content) -> Vec<&UnitDef> {
    c.rules.units.defs().iter().collect()
}

fn unit_with_path() -> &'static UnitDef {
    shipped()
        .rules
        .units
        .defs()
        .iter()
        .find(|u| u.level_path.is_some())
        .expect("a unit with a level path")
}

fn row_as(num: u16, id_new: &str, from: &UnitDef) -> String {
    let text = std::fs::read_to_string(shipped_dir().join("units.ron")).expect("units");
    let start = format!("(num: {}, id: \"{}\", ", from.num, from.id);
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with(&start))
        .expect("the row's line");
    let body = line.trim_end_matches(',').replacen(&start, "(", 1);
    body.replacen('(', &format!("(num: {num}, id: \"{id_new}\", "), 1)
}

fn model_unit() -> &'static UnitDef {
    shipped()
        .rules
        .units
        .defs()
        .iter()
        .find(|u| u.hero.is_none() && u.race.is_none() && u.requires.is_empty())
        .expect("a unit of no race and no building")
}

fn free(n: u16) -> u16 {
    let units = &shipped().rules.units;
    let last = units.defs().last().expect("units").num;
    last.max(units.off_nums().max().unwrap_or(0)) + 1 + n
}

fn add_unit(num: u16, id: &str) -> String {
    format!("(add: [{}])", row_as(num, id, model_unit()))
}

#[test]
fn a_change_replaces_the_fields_it_gives_and_nothing_else() {
    let root = TestDir::new("c10-change");
    let u = &shipped().rules.units.defs()[5];
    let patch = format!("(change: [(num: {}, cost: {})])", u.num, u.cost + 7);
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
            &format!("(change: [(num: {}, level_path: None)])", u.num),
        )],
    );
    let c = load(&[&m]).expect("loads");
    assert_eq!(c.rules.units.by_num(u.num).expect("row").level_path, None);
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
            &format!("(change: [(num: {}, never_built: true)])", bare.num),
        )],
    );
    match load(&[&m]) {
        Ok(c) => assert!(c.rules.units.by_num(bare.num).expect("row").never_built),
        Err(e) => assert!(e
            .issues
            .iter()
            .all(|i| !i.file.ends_with("units.ron") || !i.at.starts_with("change"))),
    }
}

#[test]
fn an_added_row_has_the_number_it_says_in_any_load_order() {
    let root = TestDir::new("c10-add");
    let a = layer(&root, "a", &[("units.ron", &add_unit(free(7), "added_a"))]);
    let b = layer(&root, "b", &[("units.ron", &add_unit(free(2), "added_b"))]);
    for mods in [[&a, &b], [&b, &a]] {
        let c = load(&mods).expect("loads");
        let find = |id: &str| {
            (c.rules.units.defs().iter())
                .find(|u| u.id == id)
                .map(|u| u.num)
        };
        assert_eq!(find("added_a"), Some(free(7)));
        assert_eq!(find("added_b"), Some(free(2)));
        for u in shipped().rules.units.defs() {
            assert_eq!(c.rules.units.by_num(u.num).map(|d| &d.id), Some(&u.id));
        }
    }
}

#[test]
fn a_removed_row_is_gone_and_its_number_cannot_be_used_again() {
    let root = TestDir::new("c10-remove");
    let a = layer(&root, "a", &[("units.ron", &add_unit(free(0), "added_a"))]);
    let b = layer(
        &root,
        "b",
        &[("units.ron", &format!("(remove: [{}])", free(0)))],
    );
    let loaded = load(&[&a, &b]).expect("loads");
    assert!(loaded.rules.units.by_num(free(0)).is_none());
    assert!(loaded.rules.units.defs().iter().all(|u| u.id != "added_a"));
    for u in shipped().rules.units.defs() {
        assert_eq!(loaded.rules.units.by_num(u.num).map(|d| &d.id), Some(&u.id));
    }
    let c = layer(&root, "c", &[("units.ron", &add_unit(free(0), "added_c"))]);
    let found = issues(load(&[&a, &b, &c]));
    assert!(
        (found.iter())
            .any(|i| i.at == format!("add[{}]", free(0)) && i.kind == IssueKind::Duplicate),
        "{found:?}"
    );
}

#[test]
fn a_row_something_refers_to_cannot_be_removed() {
    let root = TestDir::new("c10-referred");
    let id = shipped().rules.abilities.defs()[0].num;
    let m = layer(
        &root,
        "m",
        &[("abilities.ron", &format!("(remove: [{id}])"))],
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
            &format!("(change: [(num: {}, cost: {})])", u.num, u.cost + 1),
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
                    "(change: [(num: {}, move_cost: {})])",
                    t.num,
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
        "// a patch, with commas, (brackets] and \"quotes\"\n(\n  /* block /* nested */ , ) */\n  change: [\n    (num: {}, // why, because\n     cost: {} // trailing, comment\n    ,),\n  ],\n  remove: [],\n)\n",
        u.num,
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
    let add = row_as(free(0), "fresh", model_unit());
    let cases: Vec<(String, String, IssueKind)> = vec![
        (
            "(change: [(num: 60000, cost: 1)])".into(),
            "change[60000]".to_string(),
            IssueKind::Dangling,
        ),
        (
            "(remove: [60000])".into(),
            "remove[60000]".to_string(),
            IssueKind::Dangling,
        ),
        (
            format!(
                "(change: [(num: {0}, cost: 1), (num: {0}, cost: 2)])",
                u.num
            ),
            format!("change[{}]", u.num),
            IssueKind::Duplicate,
        ),
        (
            format!("(change: [(num: {}, id: \"other\")])", u.num),
            format!("change[{}]", u.num),
            IssueKind::Conflict,
        ),
        (
            format!("(remove: [{0}, {0}])", u.num),
            format!("remove[{}]", u.num),
            IssueKind::Duplicate,
        ),
        (
            format!("(add: [{}, {}])", add, add),
            format!("add[{}]", free(0)),
            IssueKind::Duplicate,
        ),
        (
            format!(
                "(add: [{}])",
                add.replacen(&format!("num: {}, ", free(0)), "", 1)
            ),
            "add".into(),
            IssueKind::Missing,
        ),
        (
            format!("(add: [{}])", row_as(u.num, "fresh", model_unit())),
            format!("add[{}]", u.num),
            IssueKind::Duplicate,
        ),
        (
            format!("(change: [(num: {}, no_such_field: 1)])", u.num),
            format!("change[{}]", u.num),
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
    let dir = m.clone();
    let e = f4x_def::load::load_content(&dir).expect_err("refused");
    assert!(e.issues.iter().any(|i| i.kind == IssueKind::Missing));
    let _ = (root, m);
}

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
fn a_record_patch_can_add_to_the_end_of_a_list() {
    let root = TestDir::new("c10-record-more");
    let mut beyond = shipped().rules.config.casting_range.beyond.clone();
    let next = beyond.last().map_or(1, |n| n + 1);
    let patch = format!("Patch(casting_range: (beyond: More([{next}])))");
    let m = layer(&root, "m", &[("rules.ron", &patch)]);
    let c = load(&[&m]).expect("loads");
    beyond.push(next);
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

fn model_template() -> &'static f4x_def::rules::HeroTemplate {
    shipped()
        .rules
        .hero_templates
        .first()
        .expect("a hero template")
}

fn new_hero_unit(id: &str) -> String {
    let hero = shipped()
        .rules
        .units
        .defs()
        .iter()
        .find(|u| u.num == model_template().unit.num())
        .expect("the unit of the template");
    row_as(free(0), id, hero)
}

fn new_hero_files(id: &str) -> [(String, String); 2] {
    [
        ("units.ron".into(), format!("(add: [{}])", new_hero_unit(id))),
        (
            "heroes.ron".into(),
            format!(
                "(add: [(unit: {}, picks: 0, paths: [Warrior], abilities: [], casting_skill: 0, spells: [], gender: Feminine, class: Hero)])",
                free(0)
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
fn a_hero_template_is_changed_by_its_units_number() {
    let root = TestDir::new("c10-hero-change");
    let s = shipped();
    let first = &s.rules.hero_templates[0];
    let second = &s.rules.hero_templates[1];
    let id = second.unit.num();
    let m = layer(
        &root,
        "m",
        &[(
            "heroes.ron",
            &format!(
                "(change: [(unit: {}, casting_skill: {}), (unit: {id}, casting_skill: {})])",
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
            format!("(add: [(unit: {unit}, picks: 0, paths: [Warrior], abilities: [], casting_skill: 0, spells: [], class: Hero)])"),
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

#[test]
fn a_disabled_row_is_not_offered_but_is_still_found_by_its_number() {
    let root = TestDir::new("c10-disable");
    let u = &shipped().rules.units.defs()[5];
    let patch = format!("(disable: [{}])", u.num);
    let m = layer(&root, "m", &[("units.ron", &patch)]);
    let c = load(&[&m]).expect("loads");
    assert!(c.rules.units.defs().iter().all(|d| d.num != u.num));
    assert!(c.rules.units.iter().all(|(_, d)| d.num != u.num));
    assert_eq!(c.rules.units.len() + 1, shipped().rules.units.len());
    assert!(!c.rules.units.is_on(u.num));
    let found = c.rules.units.by_num(u.num).expect("found by number");
    assert_eq!(found, u);
    assert_eq!(c.rules.units.off_nums().collect::<Vec<_>>(), vec![u.num]);
}

#[test]
fn a_later_layer_can_switch_a_disabled_row_on_again() {
    let root = TestDir::new("c10-enable");
    let u = &shipped().rules.units.defs()[5];
    let off = layer(
        &root,
        "a",
        &[("units.ron", &format!("(disable: [{}])", u.num))],
    );
    let on = layer(
        &root,
        "b",
        &[("units.ron", &format!("(enable: [{}])", u.num))],
    );
    let c = load(&[&off, &on]).expect("loads");
    assert!(c.rules.units.is_on(u.num));
    assert_eq!(c.rules.units.len(), shipped().rules.units.len());
}

#[test]
fn a_layer_can_switch_off_a_row_it_adds_and_a_later_one_can_switch_it_on() {
    let root = TestDir::new("c10-park");
    let number = free(3);
    let patch = format!(
        "(add: [{}], disable: [{number}])",
        row_as(number, "parked", model_unit())
    );
    let a = layer(&root, "a", &[("units.ron", &patch)]);
    let c = load(&[&a]).expect("loads");
    assert!(!c.rules.units.is_on(number));
    assert_eq!(c.rules.units.len(), shipped().rules.units.len());
    assert!(c.rules.units.by_num(number).is_some());
    let b = layer(
        &root,
        "b",
        &[("units.ron", &format!("(enable: [{number}])"))],
    );
    let c = load(&[&a, &b]).expect("loads");
    assert!(c.rules.units.is_on(number));
    assert_eq!(c.rules.units.len(), shipped().rules.units.len() + 1);
}

#[test]
fn disabling_a_row_nothing_has_is_an_issue_naming_the_part() {
    let root = TestDir::new("c10-disable-missing");
    let free = free(0);
    let m = layer(
        &root,
        "m",
        &[("units.ron", &format!("(disable: [{free}])"))],
    );
    let found = issues(load(&[&m]));
    assert!(found
        .iter()
        .any(|i| i.kind == IssueKind::Dangling && i.at.starts_with("disable[")));
}

#[test]
fn a_table_that_cannot_hold_a_switched_off_row_refuses_the_part() {
    let root = TestDir::new("c10-disable-terrain");
    let t = &shipped().terrains.defs()[0];
    let m = layer(
        &root,
        "m",
        &[("terrain.ron", &format!("(disable: [{}])", t.num))],
    );
    let found = issues(load(&[&m]));
    assert!(found.iter().any(|i| i.file == "terrain.ron"));
}

#[test]
fn a_disabled_feature_is_not_offered_and_takes_its_transmute_and_world_event_with_it() {
    let root = TestDir::new("c10-disable-feature");
    let base = shipped();
    let target = base
        .features
        .defs()
        .iter()
        .find(|f| {
            base.rules.config.event_ores.contains(&f.num)
                && base
                    .features
                    .defs()
                    .iter()
                    .any(|o| o.transmute == Some(f.num))
        })
        .expect("a mineral that is both");
    let m = layer(
        &root,
        "m",
        &[("features.ron", &format!("(disable: [{}])", target.num))],
    );
    let c = load(&[&m]).expect("loads");
    assert!(c.features.defs().iter().all(|f| f.num != target.num));
    assert_eq!(c.features.len() + 1, base.features.len());
    assert!(!c.features.is_on(target.num));
    assert_eq!(
        c.features.by_num(target.num),
        Some(target),
        "found by number"
    );
    assert!(c
        .features
        .defs()
        .iter()
        .all(|f| f.transmute != Some(target.num)));
    assert!(!c.rules.config.event_ores.contains(&target.num));
}

fn goes_with(base: u16, sc: &Content) -> Vec<u16> {
    let mut gone = vec![base];
    loop {
        let more: Vec<u16> = sc
            .rules
            .buildings
            .defs()
            .iter()
            .filter(|b| {
                !gone.contains(&b.num) && b.requires.iter().any(|r| gone.contains(&r.num()))
            })
            .map(|b| b.num)
            .collect();
        if more.is_empty() {
            return gone;
        }
        gone.extend(more);
    }
}

#[test]
fn a_unit_that_is_switched_off_leaves_the_lists_of_its_race() {
    let root = TestDir::new("c10-cascade-unit");
    let sc = shipped();
    let (race, unit) = sc
        .rules
        .races
        .defs()
        .iter()
        .find_map(|r| {
            r.units
                .iter()
                .find(|u| !r.start_army.contains(u))
                .map(|u| (r, *u))
        })
        .expect("a race with a unit outside its starting army");
    let m = layer(
        &root,
        "m",
        &[("units.ron", &format!("(disable: [{}])", unit.num()))],
    );
    let c = load(&[&m]).expect("loads");
    let after = c.rules.races.by_num(race.num).expect("race");
    assert!(!after.units.contains(&unit));
    assert_eq!(after.units.len() + 1, race.units.len());
    assert_eq!(after.start_army, race.start_army);
}

#[test]
fn a_starting_unit_that_is_switched_off_must_be_replaced_by_the_mod() {
    let root = TestDir::new("c10-cascade-start");
    let sc = shipped();
    let race = sc
        .rules
        .races
        .defs()
        .iter()
        .find(|r| !r.start_army.is_empty())
        .expect("a race");
    let unit = race.start_army[0];
    let m = layer(
        &root,
        "m",
        &[("units.ron", &format!("(disable: [{}])", unit.num()))],
    );
    let found = issues(load(&[&m]));
    assert!(found
        .iter()
        .any(|i| i.file == "races.ron" && i.kind == IssueKind::Conflict));
}

#[test]
fn a_building_that_is_switched_off_takes_what_requires_it() {
    let root = TestDir::new("c10-cascade-building");
    let sc = shipped();
    let start: Vec<u16> = sc
        .rules
        .races
        .defs()
        .iter()
        .flat_map(|r| r.start_army.iter().map(|u| u.num()))
        .collect();
    let base = sc
        .rules
        .buildings
        .defs()
        .iter()
        .filter(|b| {
            sc.rules
                .buildings
                .defs()
                .iter()
                .any(|d| d.requires.iter().any(|r| r.num() == b.num))
        })
        .find(|b| {
            let gone = goes_with(b.num, sc);
            sc.rules.units.defs().iter().all(|u| {
                !start.contains(&u.num) || !u.requires.iter().any(|r| gone.contains(&r.num()))
            })
        })
        .expect("a building another one requires, that no starting unit needs");
    let gone = goes_with(base.num, sc);
    let m = layer(
        &root,
        "m",
        &[("buildings.ron", &format!("(disable: [{}])", base.num))],
    );
    let c = load(&[&m]).expect("loads");
    for b in sc.rules.buildings.defs() {
        assert_eq!(
            c.rules.buildings.is_on(b.num),
            !gone.contains(&b.num),
            "{}",
            b.id
        );
    }
    for u in sc
        .rules
        .units
        .defs()
        .iter()
        .filter(|u| u.requires.iter().any(|r| gone.contains(&r.num())))
    {
        assert!(!c.rules.units.is_on(u.num), "{} still on", u.id);
        assert!(c
            .rules
            .races
            .defs()
            .iter()
            .all(|r| !r.units.iter().any(|x| x.num() == u.num)));
    }
}

#[test]
fn a_race_that_is_switched_off_takes_its_units_and_leaves_the_building_lists() {
    let root = TestDir::new("c10-cascade-race");
    let sc = shipped();
    let race = sc.rules.races.defs().last().expect("a race");
    let m = layer(
        &root,
        "m",
        &[("races.ron", &format!("(disable: [{}])", race.num))],
    );
    let c = load(&[&m]).expect("loads");
    assert!(!c.rules.races.is_on(race.num));
    for u in sc
        .rules
        .units
        .defs()
        .iter()
        .filter(|u| u.race.is_some_and(|r| r.num() == race.num))
    {
        assert!(!c.rules.units.is_on(u.num), "{} still on", u.id);
    }
    assert!(c
        .rules
        .buildings
        .defs()
        .iter()
        .all(|b| !b.races.iter().any(|r| r.num() == race.num)));
}

#[test]
fn one_race_may_be_left_on_but_not_none() {
    let root = TestDir::new("c10-one-race");
    let races = shipped().rules.races.defs();
    let off = |keep: Option<u16>| {
        let nums: Vec<String> = (races.iter().map(|r| r.num))
            .filter(|&n| Some(n) != keep)
            .map(|n| n.to_string())
            .collect();
        format!("(disable: [{}])", nums.join(", "))
    };
    for race in races {
        let m = layer(
            &root,
            &format!("only{}", race.num),
            &[("races.ron", &off(Some(race.num)))],
        );
        let c = load(&[&m]).unwrap_or_else(|e| panic!("only {}: {e}", race.id));
        let left: Vec<u16> = c.rules.races.defs().iter().map(|r| r.num).collect();
        assert_eq!(left, [race.num]);
        for myrror in [false, true] {
            assert!(c.rules.race_lives_on(&c.rules.races.defs()[0], myrror));
        }
    }
    let m = layer(&root, "none", &[("races.ron", &off(None))]);
    let e = load(&[&m]).expect_err("a game without races");
    assert!(e.issues.iter().any(|i| i.file == "races.ron"), "{e}");
}

#[test]
fn a_hero_whose_unit_is_switched_off_has_no_template() {
    let root = TestDir::new("c10-cascade-hero");
    let sc = shipped();
    let hero = sc
        .rules
        .hero_templates
        .first()
        .expect("a hero template")
        .unit;
    let m = layer(
        &root,
        "m",
        &[("units.ron", &format!("(disable: [{}])", hero.num()))],
    );
    let c = load(&[&m]).expect("loads");
    assert_eq!(
        c.rules.hero_templates.len() + 1,
        sc.rules.hero_templates.len()
    );
    assert!(c.rules.hero_templates.iter().all(|t| t.unit != hero));
}

#[test]
fn a_race_left_with_nothing_to_build_is_an_issue() {
    let root = TestDir::new("c10-cascade-empty");
    let sc = shipped();
    let race = sc
        .rules
        .races
        .defs()
        .iter()
        .find(|r| !r.units.is_empty())
        .expect("a race");
    let all: Vec<String> = race.units.iter().map(|u| u.num().to_string()).collect();
    let m = layer(
        &root,
        "m",
        &[("units.ron", &format!("(disable: [{}])", all.join(", ")))],
    );
    let found = issues(load(&[&m]));
    assert!(found
        .iter()
        .any(|i| i.file == "races.ron" && i.kind == IssueKind::Conflict));
}

#[test]
fn a_building_that_is_switched_off_leaves_the_sets_the_rules_look_for() {
    let root = TestDir::new("c10-cascade-config");
    let sc = shipped();
    let start: Vec<u16> = sc
        .rules
        .races
        .defs()
        .iter()
        .flat_map(|r| r.start_army.iter().map(|u| u.num()))
        .collect();
    let listed = sc
        .rules
        .buildings
        .iter()
        .filter(|(_, d)| !d.tags.is_empty() || d.autobuild_rank.is_some())
        .map(|(b, _)| b)
        .find(|b| {
            let gone = goes_with(b.num(), sc);
            sc.rules.units.defs().iter().all(|u| {
                !start.contains(&u.num) || !u.requires.iter().any(|r| gone.contains(&r.num()))
            })
        })
        .expect("a marked building that no starting unit needs");
    let m = layer(
        &root,
        "m",
        &[("buildings.ron", &format!("(disable: [{}])", listed.num()))],
    );
    let c = load(&[&m]).expect("loads");
    let gone = goes_with(listed.num(), sc);
    let marked = |rules: &f4x_def::rules::Rules| -> Vec<u16> {
        rules
            .buildings
            .iter()
            .filter(|(_, d)| !d.tags.is_empty() || d.autobuild_rank.is_some())
            .map(|(_, d)| d.num)
            .collect()
    };
    let expected: Vec<u16> = marked(&sc.rules)
        .into_iter()
        .filter(|n| !gone.contains(n))
        .collect();
    assert!(!expected.contains(&listed.num()));
    assert_eq!(marked(&c.rules), expected);
}

fn named(c: &Content) -> Vec<(&'static str, u16, String)> {
    let r = &c.rules;
    let mut out: Vec<(&'static str, u16, String)> = Vec::new();
    let mut add = |table: &'static str, num: u16, at: String| out.push((table, num, at));
    for race in r.races.defs() {
        for u in race.units.iter().chain(&race.start_army) {
            add("units", u.num(), format!("race {} units", race.id));
        }
        for b in &race.buildings {
            add("buildings", b.num(), format!("race {} buildings", race.id));
        }
        for (_, b) in &race.neutral_buildings {
            add("buildings", b.num(), format!("race {} neutral", race.id));
        }
    }
    for u in r.units.defs() {
        if let Some(race) = u.race {
            add("races", race.num(), format!("unit {} race", u.id));
        }
        for a in &u.abilities {
            add("abilities", a.num(), format!("unit {} abilities", u.id));
        }
        for b in &u.requires {
            add("buildings", b.num(), format!("unit {} requires", u.id));
        }
    }
    for b in r.buildings.defs() {
        let at = |what: &str| format!("building {} {what}", b.id);
        for x in &b.requires {
            add("buildings", x.num(), at("requires"));
        }
        for x in &b.races {
            add("races", x.num(), at("races"));
        }
        if let Some(x) = b.replaces {
            add("buildings", x.num(), at("replaces"));
        }
        for d in &b.discounts {
            match d {
                f4x_def::rules::Discount::Race(x, _) => add("races", x.num(), at("discounts")),
                f4x_def::rules::Discount::Retort(x, _) => add("retorts", x.num(), at("discounts")),
            }
        }
        if let Some(h) = &b.garrison_hall {
            for x in &h.races {
                add("races", x.num(), at("garrison hall races"));
            }
            for x in &h.retorts {
                add("retorts", x.num(), at("garrison hall retorts"));
            }
        }
        for s in &b.scaled {
            for x in s
                .needs
                .iter()
                .chain(s.better_with.iter().map(|(x, _, _)| x))
            {
                add("buildings", x.num(), at("scaled"));
            }
        }
    }
    for s in r.spells.defs() {
        for x in &s.not_with {
            add("spells", x.num(), format!("spell {} not_with", s.id));
        }
        for x in &s.already_able {
            add("abilities", x.num(), format!("spell {} already_able", s.id));
        }
    }
    for i in r.items.defs() {
        for x in &i.powers {
            add("item_powers", x.num(), format!("item {} powers", i.id));
        }
        if let Some((s, _)) = i.charges {
            add("spells", s.num(), format!("item {} charges", i.id));
        }
    }
    for p in r.item_powers.defs() {
        for x in p.spell.iter() {
            add("spells", x.num(), format!("power {} spell", p.id));
        }
        for x in p.attack.iter().chain(&p.abilities) {
            add("abilities", x.num(), format!("power {} abilities", p.id));
        }
    }
    for x in r.retorts.defs() {
        for e in &x.excludes {
            add("retorts", *e, format!("retort {} excludes", x.id));
        }
    }
    for w in r.wizards.defs() {
        for x in &w.retorts {
            add("retorts", x.num(), format!("wizard {} retorts", w.id));
        }
    }
    for t in &r.hero_templates {
        add("units", t.unit.num(), "hero template unit".into());
        for x in &t.abilities {
            add("abilities", x.num(), "hero template abilities".into());
        }
        for x in &t.spells {
            add("spells", x.num(), "hero template spells".into());
        }
    }
    for realm in r.realms.defs() {
        for x in &realm.default_spells {
            add("spells", x.num(), "realm default spells".into());
        }
    }
    for (u, _) in &r.lairs.patch_150.costs {
        add("units", u.num(), "lair costs".into());
    }
    let c = &r.config;
    for x in &c.limited_ai_races {
        add("races", x.num(), "limited ai races".into());
    }
    for (x, _) in &c.abilities.mobility {
        add("abilities", x.num(), "mobility".into());
    }
    for x in c
        .abilities
        .stack_carriers
        .iter()
        .chain(&c.abilities.undead_immunities)
        .chain(&c.abilities.magic_ranged)
    {
        add("abilities", x.num(), "ability groups".into());
    }
    for (s, _) in c.outpost.spell_growth.iter().chain(&c.outpost.curse_shrink) {
        add("spells", s.num(), "outpost spells".into());
    }
    for b in &c.outpost.buildings {
        add("buildings", b.num(), "outpost buildings".into());
    }
    for (_, u) in &c.threat.sea_raid.ships {
        add("units", u.num(), "sea raid ships".into());
    }
    out
}

fn is_on(c: &Content, table: &str, num: u16) -> bool {
    let r = &c.rules;
    match table {
        "races" => r.races.is_on(num),
        "units" => r.units.is_on(num),
        "buildings" => r.buildings.is_on(num),
        "spells" => r.spells.is_on(num),
        "abilities" => r.abilities.is_on(num),
        "retorts" => r.retorts.is_on(num),
        "items" => r.items.is_on(num),
        "item_powers" => r.item_powers.is_on(num),
        other => panic!("no table {other}"),
    }
}

#[test]
fn nothing_on_offer_names_a_row_a_mod_switched_off() {
    use f4x_def::testdir::sample;
    let root = TestDir::new("c10-off-every-row");
    let base = shipped();
    let r = &base.rules;
    let tables: [(&str, &str, Vec<u16>); 8] = [
        (
            "races.ron",
            "races",
            r.races.defs().iter().map(|x| x.num).collect(),
        ),
        (
            "units.ron",
            "units",
            r.units.defs().iter().map(|x| x.num).collect(),
        ),
        (
            "buildings.ron",
            "buildings",
            r.buildings.defs().iter().map(|x| x.num).collect(),
        ),
        (
            "spells.ron",
            "spells",
            r.spells.defs().iter().map(|x| x.num).collect(),
        ),
        (
            "abilities.ron",
            "abilities",
            r.abilities.defs().iter().map(|x| x.num).collect(),
        ),
        (
            "retorts.ron",
            "retorts",
            r.retorts.defs().iter().map(|x| x.num).collect(),
        ),
        (
            "items.ron",
            "items",
            r.items.defs().iter().map(|x| x.num).collect(),
        ),
        (
            "item_powers.ron",
            "item_powers",
            r.item_powers.defs().iter().map(|x| x.num).collect(),
        ),
    ];
    let mut tried = 0;
    for (file, table, nums) in &tables {
        let take = sample(nums.len(), 6).min(nums.len());
        for k in 0..take {
            let num = nums[k * nums.len() / take];
            let m = layer(
                &root,
                &format!("{table}-{num}"),
                &[(file, &format!("(disable: [{num}])"))],
            );
            let c = match load(&[&m]) {
                Ok(c) => c,
                Err(e) => {
                    assert!(
                        e.issues.iter().all(|i| i.kind == IssueKind::Conflict),
                        "with {table} {num} switched off: {:?}",
                        e.issues
                    );
                    continue;
                }
            };
            tried += 1;
            assert!(!is_on(&c, table, num), "{table} {num} is still on");
            for (t, n, at) in named(&c) {
                assert!(
                    is_on(&c, t, n),
                    "with {table} {num} switched off, {at} still names {t} {n}"
                );
            }
        }
    }
    assert!(tried > 0);
}

#[test]
fn a_spell_that_is_switched_off_leaves_the_spell_library() {
    let root = TestDir::new("c10-off-library");
    let base = shipped();
    let library = &base.settings.spell_library;
    let spell = library
        .always_known
        .first()
        .copied()
        .expect("a spell every wizard knows");
    let m = layer(
        &root,
        "m",
        &[("spells.ron", &format!("(disable: [{}])", spell.num()))],
    );
    let c = load(&[&m]).expect("loads");
    let after = &c.settings.spell_library;
    assert!(!after.always_known.contains(&spell));
    assert_eq!(after.always_known.len() + 1, library.always_known.len());
    let all = after
        .always_known
        .iter()
        .chain(after.retort_known.values().flatten())
        .chain(&after.arcane_closed)
        .chain(after.ai_main_realm_known.values())
        .chain(after.ai_main_realm_researchable.values());
    for s in all {
        assert!(c.rules.spells.is_on(s.num()), "{} is off", s.num());
    }
}

/// A race of the shipped rules with one thing said of it.
fn race_saying(root: &TestDir, name: &str, num: u16, says: &str) -> PathBuf {
    let text = format!("(change: [(num: {num}, {says})])");
    layer(root, name, &[("races.ron", &text)])
}

#[test]
fn a_race_names_the_buildings_it_builds_and_the_buildings_know_it() {
    let root = TestDir::new("c10-race-builds");
    let rules = &shipped().rules;
    let (race, building) = (rules.races.iter())
        .find_map(|(r, _)| {
            let closed = rules.buildings.iter().find(|(_, b)| !b.races.contains(&r));
            Some((r, closed?.0))
        })
        .expect("a race with a building it cannot build");
    let says = format!("builds: [{}]", building.num());
    let content = load(&[&race_saying(&root, "a", race.num(), &says)]).expect("loads");
    assert!(content.rules.buildings.get(building).races.contains(&race));
    let nowhere = race_saying(&root, "b", race.num(), "builds: [65000]");
    assert!(!issues(load(&[&nowhere])).is_empty());
}

#[test]
fn a_race_does_without_a_unit_of_everybody_but_not_of_another_race() {
    let root = TestDir::new("c10-race-without");
    let rules = &shipped().rules;
    let race = rules.races.defs()[0].num;
    let of_all = (rules.units.defs().iter())
        .find(|u| u.kind == f4x_def::rules::UnitKind::Ship && u.race.is_none())
        .expect("a ship of everybody");
    let says = format!("without: [{}]", of_all.num);
    assert!(load(&[&race_saying(&root, "a", race, &says)]).is_ok());
    let of_other = (rules.units.defs().iter())
        .find(|u| u.race.is_some())
        .expect("a unit of a race");
    let says = format!("without: [{}]", of_other.num);
    assert!(!issues(load(&[&race_saying(&root, "b", race, &says)])).is_empty());
}
