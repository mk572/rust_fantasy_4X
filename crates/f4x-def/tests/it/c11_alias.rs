//! A mod writes numbers, never names, and the notes of what two mods set to the same field
//! (`docs/modding.md`, "Numbers" and "Order and conflicts"; task 999).

use crate::c10_patch::{issues, layer, load, one};
use f4x_def::issue::IssueKind;
use f4x_def::rules::UnitDef;
use f4x_def::testdir::{shipped_base as shipped, shipped_dir, TestDir};

/// A shipped unit with at least two abilities.
fn unit() -> &'static UnitDef {
    shipped()
        .rules
        .units
        .defs()
        .iter()
        .find(|u| u.abilities.len() >= 2)
        .expect("a unit with abilities")
}

#[test]
fn a_name_where_a_number_belongs_is_refused() {
    let root = TestDir::new("c11-name");
    let u = unit();
    let ability = shipped().rules.abilities.get(u.abilities[0]);
    let patch = format!(
        "(change: [(num: {}, abilities: [\"{}\"])])",
        u.num, ability.id
    );
    let m = layer(&root, "m", &[("units.ron", &patch)]);
    let found = one(load(&[&m]));
    assert_eq!(found.kind, IssueKind::WrongType, "{found:?}");
}

#[test]
fn a_number_past_what_an_id_can_be_is_still_out_of_range() {
    let root = TestDir::new("c11-range");
    let u = unit();
    let patch = format!("(change: [(num: {}, abilities: [70000])])", u.num);
    let m = layer(&root, "m", &[("units.ron", &patch)]);
    let found = one(load(&[&m]));
    assert_eq!(found.kind, IssueKind::OutOfRange, "{found:?}");
}

#[test]
fn two_mods_that_set_the_same_field_leave_a_note_naming_both_and_the_later_wins() {
    let root = TestDir::new("c11-notes");
    let u = &shipped().rules.units.defs()[5];
    let set = |cost: u32| format!("(change: [(num: {}, cost: {cost})])", u.num);
    let a = layer(&root, "a", &[("units.ron", &set(u.cost + 1))]);
    let b = layer(&root, "b", &[("units.ron", &set(u.cost + 2))]);
    let c = load(&[&a, &b]).expect("loads");
    assert_eq!(c.rules.units.by_num(u.num).expect("row").cost, u.cost + 2);
    assert_eq!(c.notes.len(), 1, "{:?}", c.notes);
    let n = &c.notes[0];
    assert_eq!(
        (n.file.as_str(), n.at.as_str()),
        ("units.ron", format!("{}.cost", u.num).as_str())
    );
    assert!(
        n.earlier.contains("/a/") && n.later.contains("/b/"),
        "{n:?}"
    );
    // The other order names them the other way.
    let c = load(&[&b, &a]).expect("loads");
    assert!(c.notes[0].earlier.contains("/b/") && c.notes[0].later.contains("/a/"));
}

#[test]
fn no_note_for_other_fields_other_rows_one_mod_or_a_complete_file_between() {
    let root = TestDir::new("c11-no-notes");
    let (u, v) = (
        &shipped().rules.units.defs()[5],
        &shipped().rules.units.defs()[6],
    );
    let cost = |num: u16, n: u32| format!("(change: [(num: {num}, cost: {n})])");
    let a = layer(&root, "a", &[("units.ron", &cost(u.num, u.cost + 1))]);
    let other_row = layer(&root, "r", &[("units.ron", &cost(v.num, v.cost + 1))]);
    let other_field = layer(
        &root,
        "f",
        &[(
            "units.ron",
            &format!("(change: [(num: {}, upkeep: (gold: 9))])", u.num),
        )],
    );
    assert!(load(&[&a, &other_row]).expect("loads").notes.is_empty());
    assert!(load(&[&a, &other_field]).expect("loads").notes.is_empty());
    assert!(load(&[&a]).expect("loads").notes.is_empty());
    // A complete file between the two forgets what was set below it.
    let whole = std::fs::read_to_string(shipped_dir().join("units.ron")).expect("units");
    let w = layer(&root, "w", &[("units.ron", &whole)]);
    let b = layer(&root, "b", &[("units.ron", &cost(u.num, u.cost + 2))]);
    assert!(load(&[&a, &w, &b]).expect("loads").notes.is_empty());
    assert!(shipped().notes.is_empty());
    let _ = issues;
}

#[test]
fn record_patches_note_the_field_they_both_set_down_to_the_struct_field() {
    let root = TestDir::new("c11-record-notes");
    let c0 = &shipped().rules.config;
    let patch = |base: i32, turns: u32| {
        format!("Patch(casting_range: (base: {base}), upkeep_turns: {turns})",)
    };
    let a = layer(
        &root,
        "a",
        &[(
            "rules.ron",
            &patch(c0.casting_range.base + 1, c0.upkeep_turns + 1),
        )],
    );
    let b = layer(
        &root,
        "b",
        &[(
            "rules.ron",
            &format!(
                "Patch(casting_range: (step: {}))",
                c0.casting_range.step + 1
            ),
        )],
    );
    assert!(
        load(&[&a, &b]).expect("loads").notes.is_empty(),
        "other fields of the struct"
    );
    let c = layer(
        &root,
        "c",
        &[(
            "rules.ron",
            &patch(c0.casting_range.base + 2, c0.upkeep_turns + 2),
        )],
    );
    let notes = load(&[&a, &c]).expect("loads").notes;
    let at: Vec<&str> = notes.iter().map(|n| n.at.as_str()).collect();
    assert_eq!(at, ["casting_range.base", "upkeep_turns"], "{notes:?}");
    assert!(notes.iter().all(|n| n.file == "rules.ron"));
}
