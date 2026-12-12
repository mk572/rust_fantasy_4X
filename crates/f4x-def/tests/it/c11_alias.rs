//! A mod writes an id as the alias of a row (`"flying"`) wherever the shipped files write its number, and
//! the notes of what two mods set to the same field (`docs/modding.md`, "Numbers" and "Order and
//! conflicts"; task 999). Assertions are on the loaded rows and on what an issue or a note names.

use crate::c10_patch::{issues, layer, load, one};
use f4x_def::issue::IssueKind;
use f4x_def::rules::{AbilityDef, UnitDef};
use f4x_def::testdir::{shipped, shipped_dir, TestDir};

/// The text of a shipped row of `file` as a new row: without its number, under another id.
fn row_as(file: &str, id_new: &str, num: u16, id: &str) -> String {
    let text = std::fs::read_to_string(shipped_dir().join(file)).expect("the file");
    let start = format!("(num: {num}, id: \"{id}\", ");
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with(&start))
        .expect("the row's line");
    let body = line.trim_end_matches(',').replacen(&start, "(", 1);
    body.replacen('(', &format!("(id: \"{id_new}\", "), 1)
}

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

fn alias_of(num: u16) -> String {
    let a = shipped().rules.abilities.by_num(num).expect("an ability");
    format!("\"{}\"", a.id)
}

fn ability_list(u: &UnitDef, last: Option<&str>) -> String {
    let mut parts: Vec<String> = u.abilities.iter().map(|a| alias_of(a.num())).collect();
    parts.extend(last.map(str::to_string));
    format!("[{}]", parts.join(", "))
}

#[test]
fn an_alias_is_the_number_of_its_row() {
    let root = TestDir::new("c11-alias");
    let u = unit();
    let patch = format!(
        "(change: [(id: \"{}\", abilities: {})])",
        u.id,
        ability_list(u, None)
    );
    let m = layer(&root, "m", &[("units.ron", &patch)]);
    let c = load(&[&m]).expect("loads");
    assert_eq!(
        *c.rules.units.by_num(u.num).expect("row"),
        *u,
        "the same unit"
    );
    // Numbers and aliases mix in one list.
    let first = u.abilities[0].num();
    let patch = format!(
        "(change: [(id: \"{}\", abilities: [{first}, {}])])",
        u.id,
        alias_of(u.abilities[1].num())
    );
    let m = layer(&root, "n", &[("units.ron", &patch)]);
    let c = load(&[&m]).expect("loads");
    assert_eq!(
        c.rules.units.by_num(u.num).expect("row").abilities,
        u.abilities[..2]
    );
}

#[test]
fn a_row_added_by_a_mod_is_found_by_its_alias_in_the_same_patch_and_in_a_later_mod() {
    let root = TestDir::new("c11-added");
    let last = shipped()
        .rules
        .abilities
        .defs()
        .last()
        .expect("abilities")
        .num;
    let from = &shipped().rules.abilities.defs()[0];
    let new_ability = row_as("abilities.ron", "test_ability", from.num, &from.id);
    let u = unit();
    let change = format!(
        "change: [(id: \"{}\", abilities: {})]",
        u.id,
        ability_list(u, Some("\"test_ability\""))
    );
    // In one patch, the change naming the row the same patch adds.
    let one_patch = layer(
        &root,
        "one",
        &[
            ("abilities.ron", &format!("(add: [{new_ability}])")),
            ("units.ron", &format!("({change})")),
        ],
    );
    let c = load(&[&one_patch]).expect("loads");
    let unit = c.rules.units.by_num(u.num).expect("row");
    assert_eq!(unit.abilities.last().map(|a| a.num()), Some(last + 1));
    // In a mod that loads later.
    let a = layer(
        &root,
        "a",
        &[("abilities.ron", &format!("(add: [{new_ability}])"))],
    );
    let b = layer(&root, "b", &[("units.ron", &format!("({change})"))]);
    let c = load(&[&a, &b]).expect("loads");
    assert_eq!(
        c.rules
            .units
            .by_num(u.num)
            .expect("row")
            .abilities
            .last()
            .map(|a| a.num()),
        Some(last + 1)
    );
}

#[test]
fn an_alias_nothing_has_is_refused_naming_the_patch_file_and_the_row() {
    let root = TestDir::new("c11-unknown");
    let u = unit();
    let race = &shipped().rules.races.defs()[0].id;
    for (n, alias) in ["no_such_ability", race.as_str()].iter().enumerate() {
        let patch = format!("(change: [(id: \"{}\", abilities: [\"{alias}\"])])", u.id);
        let m = layer(&root, &format!("m{n}"), &[("units.ron", &patch)]);
        let found = one(load(&[&m]));
        assert_eq!(found.kind, IssueKind::Dangling, "{alias}: {found:?}");
        assert!(found.file.contains(&format!("m{n}")) && found.file.ends_with("units.ron"));
        assert_eq!(found.at, format!("change[{}]", u.id));
        assert!(found.detail.iter().any(|d| d.contains(alias)), "{found:?}");
    }
}

#[test]
fn a_number_past_what_an_id_can_be_is_still_out_of_range() {
    let root = TestDir::new("c11-range");
    let u = unit();
    let patch = format!("(change: [(id: \"{}\", abilities: [70000])])", u.id);
    let m = layer(&root, "m", &[("units.ron", &patch)]);
    let found = one(load(&[&m]));
    assert_eq!(found.kind, IssueKind::OutOfRange, "{found:?}");
}

#[test]
fn an_alias_works_in_a_record_patch_and_in_a_complete_file_of_a_mod() {
    let root = TestDir::new("c11-record");
    let ability: &AbilityDef = shipped().rules.abilities.defs().last().expect("abilities");
    let m = layer(
        &root,
        "m",
        &[(
            "unit_estimate.ron",
            &format!("Patch(ignored: [\"{}\"])", ability.id),
        )],
    );
    let c = load(&[&m]).expect("loads");
    assert_eq!(
        c.rules
            .estimate
            .ignored
            .iter()
            .map(|a| a.num())
            .collect::<Vec<_>>(),
        [ability.num]
    );
    // A complete file of a mod whose rows refer to others by alias.
    let text = std::fs::read_to_string(shipped_dir().join("units.ron")).expect("units");
    let u = unit();
    let start = format!("(num: {}, id: \"{}\", ", u.num, u.id);
    let whole: String = text
        .lines()
        .map(|l| {
            if l.trim_start().starts_with(&start) {
                let at = l.find("abilities: [").expect("abilities") + "abilities: ".len();
                let end = at + l[at..].find(']').expect("a list") + 1;
                format!("{}{}{}\n", &l[..at], ability_list(u, None), &l[end..])
            } else {
                format!("{l}\n")
            }
        })
        .collect();
    let w = layer(&root, "w", &[("units.ron", &whole)]);
    assert_eq!(
        *load(&[&w])
            .expect("loads")
            .rules
            .units
            .by_num(u.num)
            .expect("row"),
        *u
    );
}

#[test]
fn two_mods_that_set_the_same_field_leave_a_note_naming_both_and_the_later_wins() {
    let root = TestDir::new("c11-notes");
    let u = &shipped().rules.units.defs()[5];
    let set = |cost: u32| format!("(change: [(id: \"{}\", cost: {cost})])", u.id);
    let a = layer(&root, "a", &[("units.ron", &set(u.cost + 1))]);
    let b = layer(&root, "b", &[("units.ron", &set(u.cost + 2))]);
    let c = load(&[&a, &b]).expect("loads");
    assert_eq!(c.rules.units.by_num(u.num).expect("row").cost, u.cost + 2);
    assert_eq!(c.notes.len(), 1, "{:?}", c.notes);
    let n = &c.notes[0];
    assert_eq!(
        (n.file.as_str(), n.at.as_str()),
        ("units.ron", format!("{}.cost", u.id).as_str())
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
    let cost = |id: &str, n: u32| format!("(change: [(id: \"{id}\", cost: {n})])");
    let a = layer(&root, "a", &[("units.ron", &cost(&u.id, u.cost + 1))]);
    let other_row = layer(&root, "r", &[("units.ron", &cost(&v.id, v.cost + 1))]);
    let other_field = layer(
        &root,
        "f",
        &[(
            "units.ron",
            &format!("(change: [(id: \"{}\", upkeep: (gold: 9))])", u.id),
        )],
    );
    assert!(load(&[&a, &other_row]).expect("loads").notes.is_empty());
    assert!(load(&[&a, &other_field]).expect("loads").notes.is_empty());
    assert!(load(&[&a]).expect("loads").notes.is_empty());
    // A complete file between the two forgets what was set below it.
    let whole = std::fs::read_to_string(shipped_dir().join("units.ron")).expect("units");
    let w = layer(&root, "w", &[("units.ron", &whole)]);
    let b = layer(&root, "b", &[("units.ron", &cost(&u.id, u.cost + 2))]);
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

#[test]
fn the_rows_rules_ron_names_may_be_written_as_ids() {
    let root = TestDir::new("c11-config");
    let s = shipped();
    let c = &s.rules.config;
    let r = &s.rules;
    let building = |b: f4x_def::rules::BuildingId| format!("\"{}\"", r.buildings.get(b).id);
    let unit = |u: f4x_def::rules::UnitId| format!("\"{}\"", r.units.get(u).id);
    let retort =
        |x: f4x_def::rules::Id<f4x_def::rules::RetortDef>| format!("\"{}\"", r.retorts.get(x).id);
    let ability = |a: f4x_def::rules::Ability| format!("\"{}\"", r.abilities.get(a).id);
    let buildings: Vec<String> = c
        .spell_effects
        .religious_buildings
        .iter()
        .map(|&b| building(b))
        .collect();
    let patch = format!(
        "Patch(
            targets: (miners_guild: {}, trireme_unit: {}, galley_unit: {}, alchemy_retort: {}, myrran_retort: {}),
            spell_effects: (city_walls: {}, floating_island: {}, religious_buildings: [{}]),
            abilities: (armsmaster: {}, stack_carriers: [{}]),
            wizard: (start_spirit: {}),
        )",
        building(c.targets.miners_guild),
        unit(c.targets.trireme_unit),
        unit(c.targets.galley_unit),
        retort(c.targets.alchemy_retort),
        retort(c.targets.myrran_retort),
        building(c.spell_effects.city_walls),
        unit(c.spell_effects.floating_island),
        buildings.join(", "),
        ability(c.abilities.armsmaster),
        c.abilities
            .stack_carriers
            .iter()
            .map(|&a| ability(a))
            .collect::<Vec<_>>()
            .join(", "),
        unit(c.wizard.start_spirit),
    );
    let m = layer(&root, "m", &[("rules.ron", &patch)]);
    let loaded = load(&[&m]).expect("loads");
    assert_eq!(
        loaded.rules.config, *c,
        "ids name the rows the numbers named"
    );
    // An id no row has is refused naming the patch file.
    let bad = layer(
        &root,
        "bad",
        &[(
            "rules.ron",
            "Patch(targets: (miners_guild: \"no_such_building\"))",
        )],
    );
    let found = issues(load(&[&bad]));
    assert!(
        found.iter().any(|i| i.file.ends_with("rules.ron")),
        "{found:?}"
    );
}
