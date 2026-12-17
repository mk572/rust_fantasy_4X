//! The example mod (`mods-example/example`, task 1005): it loads over the shipped content and does what
//! its manifest says, the AIs play a game with it, and the game is saved with the mod and loaded back
//! only with the mod.

use f4x_ai::{computer_ais, play_round, Ai};
use f4x_core::check::world_problems;
use f4x_core::world::save::SaveError;
use f4x_core::world::save::{ContentCheck, LoadError};
use f4x_def::content::Content;
use f4x_def::load::load_content_layers;
use f4x_def::modding::{ModList, Part, GAME_VERSION};
use f4x_def::testdir::{example_mod_dir, sample, shipped_dir, TestDir, TestResult};
use f4x_master::{load_game, save_game, Game};
use f4x_newgame::setup::{new_game, NewGame};

fn with_example() -> Result<Content, Box<dyn std::error::Error>> {
    let list = ModList::load(&[example_mod_dir()], GAME_VERSION)?;
    let layers = list.layers(Part::Content);
    let shipped = shipped_dir();
    let dirs: Vec<&std::path::Path> = layers
        .iter()
        .map(|p| p.as_path())
        .chain([shipped.as_path()])
        .collect();
    let mut content = load_content_layers(&dirs)?;
    content.mods = list.records();
    Ok(content)
}

#[test]
fn the_example_mod_changes_one_unit_adds_one_and_takes_a_building_out() -> TestResult {
    let (shipped, mine) = (f4x_def::testdir::shipped(), with_example()?);
    let unit = |c: &Content, id: &str| c.rules.units.defs().iter().find(|u| u.id == id).cloned();
    let (before, after) = (
        unit(shipped, "dwarven_swordsmen").ok_or("no swordsmen")?,
        unit(&mine, "dwarven_swordsmen").ok_or("no swordsmen")?,
    );
    assert!(after.cost < before.cost, "the swordsmen got cheaper");
    let new = unit(&mine, "dwarven_slingers").ok_or("no slingers")?;
    assert!(unit(shipped, "dwarven_slingers").is_none());
    assert!(
        mine.rules.units.defs().iter().all(|u| u.num <= new.num),
        "the new row has the next free number"
    );
    let race = mine
        .rules
        .races
        .defs()
        .iter()
        .find(|r| r.id == "dwarven")
        .ok_or("no dwarves")?;
    assert!(race.units.iter().any(|u| u.num() == new.num));
    let guild = |c: &Content| {
        c.rules
            .buildings
            .defs()
            .iter()
            .any(|b| b.id == "merchants_guild")
    };
    assert!(guild(shipped) && !guild(&mine));
    Ok(())
}

#[test]
fn a_game_with_the_example_mod_is_played_saved_and_loaded_back_with_the_mod_only() -> TestResult {
    let content = with_example()?;
    let spec = NewGame {
        seed: 5,
        all_ai: true,
        ..NewGame::with_wizards(3)
    };
    let mut game = Game::from(new_game(&content, &spec)?);
    let mut ais = computer_ais(&game);
    for _ in 0..sample(60, 20) {
        play_round(&mut game, &mut ais);
        let problems = world_problems(&game);
        assert!(problems.is_empty(), "round {}: {problems:?}", game.round());
    }
    let dir = TestDir::new("mod_example_save");
    let path = dir.join("example.save");
    save_game(&path, &game, Ai::plans_of(&ais))?;
    // Back with the mod: the same game.
    let back = load_game(&path, content.clone(), ContentCheck::Strict)?;
    assert_eq!(back.game.round(), game.round());
    // Without the mod, or with another version of it, the load says which mod differs.
    let refused = |c: Content| match load_game(&path, c, ContentCheck::Strict) {
        Err(SaveError::Load(LoadError::Content(e))) => {
            e.issues.iter().map(|i| i.at.clone()).collect::<Vec<_>>()
        }
        _ => panic!("the load was not refused for its content"),
    };
    assert_eq!(
        refused(f4x_def::testdir::shipped().clone()),
        ["mod example"]
    );
    let mut other = content.clone();
    other.mods[0].hash = "0".repeat(64);
    assert_eq!(refused(other), ["mod example"]);
    Ok(())
}

/// A mod that adds a hero: its unit (a copy of a shipped hero's row) and its template.
fn with_a_new_hero() -> Result<Content, Box<dyn std::error::Error>> {
    let shipped = f4x_def::testdir::shipped();
    let model = shipped
        .rules
        .hero_templates
        .first()
        .ok_or("no hero template")?;
    let unit = shipped.rules.units.get(model.unit);
    let text = std::fs::read_to_string(shipped_dir().join("units.ron"))?;
    let start = format!("(num: {}, id: \"{}\", ", unit.num, unit.id);
    // A number no row has, switched-off rows of the base included (the layers below are the base alone).
    let units = &shipped.rules.units;
    let free = units
        .defs()
        .iter()
        .map(|u| u.num)
        .chain(units.off_nums())
        .max()
        .ok_or("no units")?
        + 1;
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| l.starts_with(&start))
        .ok_or("the hero's row")?;
    let row = line.trim_end_matches(',').replacen(
        &start,
        &format!("(num: {free}, id: \"mod_hero\", "),
        1,
    );
    let dir = TestDir::new("mod_hero");
    let layer = dir.join("content");
    std::fs::create_dir_all(&layer)?;
    std::fs::write(layer.join("units.ron"), format!("(add: [{row}])"))?;
    std::fs::write(
        layer.join("heroes.ron"),
        format!("(add: [(unit: {free}, picks: 1, paths: [Warrior, Mage], abilities: [], casting_skill: 1, spells: [], gender: Feminine, class: Hero)])"),
    )?;
    let shipped_path = shipped_dir();
    Ok(load_content_layers(&[
        layer.as_path(),
        shipped_path.as_path(),
    ])?)
}

#[test]
fn a_hero_a_mod_adds_is_made_with_the_game_found_by_its_unit_and_played() -> TestResult {
    use f4x_core::hero::kind::{kind_of, unit_of};
    let content = with_a_new_hero()?;
    let rules = &content.rules;
    let unit = rules
        .units
        .defs()
        .iter()
        .find(|u| u.id == "mod_hero")
        .ok_or("no new hero unit")?;
    let id = f4x_def::rules::UnitId::new(unit.num);
    let kind = kind_of(rules, id).ok_or("no type for the new hero")?;
    assert_eq!(kind, rules.hero_templates.len() - 1);
    assert_eq!(unit_of(rules, kind), Some(id));
    let spec = NewGame {
        seed: 9,
        all_ai: true,
        ..NewGame::with_wizards(3)
    };
    let mut game = Game::from(new_game(&content, &spec)?);
    assert!(
        game.units().hero_entity(kind).is_some(),
        "the new hero is one of the game's heroes"
    );
    let mut ais = computer_ais(&game);
    for _ in 0..sample(40, 15) {
        play_round(&mut game, &mut ais);
        let problems = world_problems(&game);
        assert!(problems.is_empty(), "round {}: {problems:?}", game.round());
    }
    Ok(())
}
