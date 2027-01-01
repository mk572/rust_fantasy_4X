//! More Stuff over Caster of Magic II: its races build, fight and play.

use std::sync::Arc;

use f4x_ai::{computer_ais, play_round, Ai};
use f4x_battle::battle::content_ref::ContentRef;
use f4x_battle::battle::{Battle, Side};
use f4x_battle::testutil::face_to_face;
use f4x_battle::unit::{BattleUnit, Lasting};
use f4x_core::check::world_problems;
use f4x_core::city::production::{ProductionError, ProductionItem};
use f4x_core::player::PlayerId;
use f4x_def::content::Content;
use f4x_def::modding::{ModList, Part, GAME_VERSION};
use f4x_def::rules::stats::{compute, passive_modifiers, Source, Stat};
use f4x_def::rules::{Ability, BuildingId, RaceDef, SpellId, UnitId, UnitKind};
use f4x_def::testdir::{mods_dir, sample, shipped_dir};
use f4x_master::Game;
use f4x_newgame::setup::{new_game, NewGame};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn with(mods: &[&str]) -> Result<Arc<Content>, Box<dyn std::error::Error>> {
    let dirs: Vec<_> = mods.iter().map(|m| mods_dir().join(m)).collect();
    let list = ModList::load(&dirs, GAME_VERSION)?;
    let layers = list.layers(Part::Content);
    let shipped = shipped_dir();
    let dirs: Vec<&std::path::Path> = layers
        .iter()
        .map(|p| p.as_path())
        .chain([shipped.as_path()])
        .collect();
    let mut content = f4x_ai::setting::load_game(&dirs, &f4x_ai::setting::layers(&list))?;
    content.mods = list.records();
    Ok(Arc::new(content))
}

fn more_stuff() -> Result<Arc<Content>, Box<dyn std::error::Error>> {
    with(&["caster_of_magic_2", "more_stuff"])
}

/// The races that the mod adds to those of the version below it.
fn new_races(content: &Content) -> Result<Vec<&RaceDef>, Box<dyn std::error::Error>> {
    let below = with(&["caster_of_magic_2"])?;
    let old = |r: &&RaceDef| below.rules.races.defs().iter().any(|b| b.num == r.num);
    let races: Vec<_> = (content.rules.races.defs().iter())
        .filter(|r| !old(r))
        .collect();
    assert!(!races.is_empty());
    Ok(races)
}

fn facing(content: &Arc<Content>, ability: u16) -> Battle {
    let mut battle = face_to_face(
        104, /* high_men_spearmen */
        104, /* high_men_spearmen */
        1,
    );
    for unit in &mut battle.units {
        unit.bind(content);
    }
    battle.content = ContentRef::new(content.clone());
    battle.units[0].grant(Ability::new(ability));
    for side in [Side::Attacker, Side::Defender] {
        battle.ready_side(side);
    }
    battle
}

#[test]
fn every_unit_of_a_new_race_can_be_reached_with_the_buildings_the_race_has() -> TestResult {
    let content = more_stuff()?;
    let rules = &content.rules;
    for race in new_races(&content)? {
        let this = f4x_def::rules::RaceId::new(race.num);
        let mut open: Vec<BuildingId> = Vec::new();
        for &u in &race.units {
            open.extend(&rules.units.get(u).requires);
        }
        while let Some(b) = open.pop() {
            let def = rules.buildings.get(b);
            assert!(def.races.contains(&this), "{}: {}", race.id, def.id);
            open.extend(&def.requires);
        }
        let ships = |u: &&f4x_def::rules::UnitId| rules.units.get(**u).kind == UnitKind::Ship;
        assert!(race.units.iter().any(|u| ships(&u)), "{} sails", race.id);
    }
    Ok(())
}

#[test]
fn a_new_race_has_its_unrest_with_every_other() -> TestResult {
    let content = more_stuff()?;
    let table = &content.rules.config.racial_unrest;
    for race in new_races(&content)? {
        for u in &race.unrest {
            assert_eq!(table[&race.num][&u.race.num()], u.under_us, "{}", race.id);
            assert_eq!(table[&u.race.num()][&race.num], u.under_them, "{}", race.id);
        }
        for other in content.rules.races.defs() {
            assert!(table[&race.num].contains_key(&other.num), "{}", other.id);
            assert!(table[&other.num].contains_key(&race.num), "{}", other.id);
        }
    }
    Ok(())
}

#[test]
fn a_wizard_of_a_new_race_plays_a_game() -> TestResult {
    let content = more_stuff()?;
    for race in new_races(&content)? {
        let spec = NewGame {
            seed: 5,
            race: Some(race.num),
            ..NewGame::with_wizards(3)
        };
        let mut game = Game::from(new_game(&content, &spec)?);
        let player = game.human().ok_or("the wizard of the race")?;
        let mut ais = computer_ais(&game);
        ais.push(Ai::new(player));
        let first = game.economy().cities_of(player)[0].0;
        for &u in &race.without {
            assert_eq!(
                game.economy().can_build(first, ProductionItem::Unit(u)),
                Err(ProductionError::WrongRace),
                "{}",
                race.id
            );
        }
        for _ in 0..sample(60, 20) {
            play_round(&mut game, &mut ais);
            let problems = world_problems(&game);
            assert!(problems.is_empty(), "round {}: {problems:?}", game.round());
        }
    }
    Ok(())
}

#[test]
fn a_kissed_unit_loses_its_hit_points_as_often_as_the_curse_says() -> TestResult {
    let content = more_stuff()?;
    let kiss = 2001 /* kiss_of_death */;
    let def = content.rules.abilities.get(Ability::new(kiss));
    let percent = def.turn_wound_percent.ok_or("it has a chance")? as f32;
    let battles = 400;
    let mut hurt = 0;
    for seed in 0..battles {
        let mut battle = f4x_battle::testutil::reseeded(&facing(&content, kiss), seed);
        let before = battle.units[0].hit_points();
        battle.side_turn_effects(Side::Attacker);
        let lost = before - battle.units[0].hit_points();
        assert!(lost == 0 || lost == def.turn_wound as i32);
        hurt += u32::from(lost > 0);
    }
    let got = hurt as f32 * 100.0 / battles as f32;
    assert!(
        (got - percent).abs() < 10.0,
        "{got}, the curse says {percent}"
    );
    Ok(())
}

#[test]
fn fury_doubles_the_attack_of_a_wounded_unit_only() -> TestResult {
    let content = more_stuff()?;
    let with = facing(&content, 2002 /* berserk_fury */);
    let melee = |b: &Battle| b.now(0).map(|u| u.melee());
    let whole = melee(&with).ok_or("it stands")?;
    let mut hurt = with.clone();
    hurt.units[0].set_lost(1);
    assert!(hurt.units[0].hit_points() > 0);
    let own = hurt.units[0].own_melee;
    assert!(own > 0);
    assert_eq!(melee(&hurt), Some(whole + own));
    Ok(())
}

/// A unit that throws and one that does not.
const THROWS: u16 = 45 /* barbarian_berserkers */;
const THROWS_NOT: u16 = 104 /* high_men_spearmen */;

/// What the ability adds to the melee, the defense and the thrown attack of a unit that has all three.
fn gifts(content: &Content, ability: u16) -> [i32; 3] {
    let def = content.rules.abilities.get(Ability::new(ability));
    let mods = passive_modifiers(&def.effects, Source::Ability(Ability::new(ability)));
    [Stat::Melee, Stat::Defense, Stat::Thrown].map(|s| compute(s, 0, &mods))
}

fn own(unit: &BattleUnit) -> [i32; 3] {
    [unit.own_melee, unit.own_defense, unit.own_thrown]
}

/// The gifts for a unit: the one to the thrown attack is for a unit that has one.
fn gained(before: [i32; 3], [melee, defense, thrown]: [i32; 3]) -> [i32; 3] {
    let thrown = if before[2] > 0 { thrown } else { 0 };
    [before[0] + melee, before[1] + defense, before[2] + thrown]
}

#[test]
fn stone_strength_cast_in_battle_gives_all_that_its_ability_says() -> TestResult {
    let content = more_stuff()?;
    let rules = &content.rules;
    let stone = 2003 /* stone_strength */;
    let spell = SpellId::new(2237 /* stone_strength */);
    let gifts = gifts(&content, stone);
    assert!(gifts.iter().all(|&g| g > 0), "{gifts:?}");
    for num in [THROWS, THROWS_NOT] {
        let mut unit = BattleUnit::from_def(rules, UnitId::new(num), Side::Attacker);
        unit.bind(&content);
        let before = own(&unit);
        assert_eq!(before[2] > 0, num == THROWS);
        unit.lasting_mut().push(Lasting {
            spell,
            caster: PlayerId(0),
            mods: Vec::new(),
            grants: vec![Ability::new(stone)],
        });
        assert_eq!(own(&unit), gained(before, gifts), "unit {num}");
        let once = own(&unit);
        let again = unit.lasting()[0].clone();
        unit.lasting_mut().push(again);
        assert_eq!(own(&unit), once, "it does not add up");
    }
    Ok(())
}

#[test]
fn an_ability_conferred_in_battle_gives_its_numbers_once() -> TestResult {
    let content = more_stuff()?;
    let stone = Ability::new(2003 /* stone_strength */);
    let gifts = gifts(&content, stone.num());
    for num in [THROWS, THROWS_NOT] {
        let mut unit = BattleUnit::from_def(&content.rules, UnitId::new(num), Side::Defender);
        unit.bind(&content);
        let before = own(&unit);
        unit.confer(&content.rules, stone);
        unit.confer(&content.rules, stone);
        assert_eq!(own(&unit), gained(before, gifts), "unit {num}");
    }
    Ok(())
}

#[test]
fn the_units_the_mod_names_have_the_fury_and_keep_what_they_had() -> TestResult {
    let (below, content) = (with(&["caster_of_magic_2"])?, more_stuff()?);
    let fury = Ability::new(2002 /* berserk_fury */);
    for num in [
        1,   /* barbarian */
        45,  /* barbarian_berserkers */
        168, /* werewolves */
    ] {
        let id = UnitId::new(num);
        let mut expected = below.rules.units.get(id).abilities.clone();
        expected.push(fury);
        assert_eq!(
            content.rules.units.get(id).abilities,
            expected,
            "unit {num}"
        );
    }
    Ok(())
}
