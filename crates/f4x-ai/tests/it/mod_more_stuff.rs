//! More Stuff over Caster of Magic II: its races build, fight and play.

use std::collections::BTreeSet;
use std::sync::Arc;

use f4x_ai::{computer_ais, play_round, Ai};
use f4x_battle::battle::content_ref::ContentRef;
use f4x_battle::battle::{Battle, Side, SpellAim};
use f4x_battle::testutil::{face_to_face, open_map};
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

/// A new game with a human of the race: one of the ready wizards who starts on its plane.
fn playing(content: &Content, race: &RaceDef, wizards: u8) -> NewGame {
    let myrran = f4x_def::rules::Id::new(9 /* myrran */);
    let wizard = (content.rules.wizards.defs().iter())
        .find(|w| w.retorts.contains(&myrran) == race.myrror)
        .map(|w| w.num);
    NewGame {
        seed: 5,
        preset: wizard,
        race: Some(race.num),
        ..NewGame::with_wizards(wizards)
    }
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
        let built = |u: &&UnitId| !rules.units.get(**u).never_built;
        for &u in race.units.iter().filter(built) {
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
        let mut game = Game::from(new_game(&content, &playing(&content, race, 3))?);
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
        let now = &content.rules.units.get(id).abilities;
        assert!(now.contains(&fury), "unit {num}");
        for ability in &below.rules.units.get(id).abilities {
            assert!(now.contains(ability), "unit {num} lost {ability:?}");
        }
    }
    Ok(())
}

/// A game of the race, its human player and that player's first city.
fn game_of(
    content: &Arc<Content>,
    race: u16,
) -> Result<(Game, PlayerId, hecs::Entity), Box<dyn std::error::Error>> {
    let race = (content.rules.races).get(f4x_def::rules::RaceId::new(race));
    let game = Game::from(new_game(content, &playing(content, race, 2))?);
    let player = game.human().ok_or("the wizard of the race")?;
    let city = game.economy().cities_of(player)[0].0;
    Ok((game, player, city))
}

#[test]
fn a_race_pays_for_its_buildings_what_its_row_says() -> TestResult {
    let content = more_stuff()?;
    let mut dearer = 0;
    for race in new_races(&content)? {
        let (game, _, city) = game_of(&content, race.num)?;
        for (id, def) in content.rules.buildings.iter() {
            if !def.discounts.is_empty() || !def.buildable_by(f4x_def::rules::RaceId::new(race.num))
            {
                continue;
            }
            let percent = (100 + race.building_cost_percent) as u32;
            let cost = game.economy().item_cost(city, ProductionItem::Building(id));
            assert_eq!(cost, def.cost * percent / 100, "{}: {}", race.id, def.id);
            dearer += usize::from(cost > def.cost);
        }
    }
    assert!(dearer > 0, "no race of the mod pays more");
    Ok(())
}

#[test]
fn a_building_that_drills_gives_its_garrison_the_experience_it_says() -> TestResult {
    let content = more_stuff()?;
    let race = new_races(&content)?[0].num;
    let drills = |d: &f4x_def::rules::BuildingDef| d.garrison_xp > 0;
    let (hall, def) = (content.rules.buildings.iter())
        .find(|(_, d)| drills(d))
        .ok_or("a building that drills")?;
    let gained = |with: bool| -> Result<u32, Box<dyn std::error::Error>> {
        let (mut game, player, city) = game_of(&content, race)?;
        let at = game.city_position(city).ok_or("the city")?;
        let unit = content
            .rules
            .races
            .get(f4x_def::rules::RaceId::new(race))
            .start_army[0];
        let unit = game.world_mut().spawn_unit(player, at, unit);
        if with {
            game.world_mut().cheat_add_building(city, hall);
        }
        let before = game.units().unit_experience(unit);
        game.play_round();
        Ok(game.units().unit_experience(unit) - before)
    };
    assert_eq!(gained(true)?, gained(false)? + def.garrison_xp);
    Ok(())
}

#[test]
fn a_unit_that_cannot_heal_keeps_its_wounds_in_a_city() -> TestResult {
    let content = more_stuff()?;
    let bears = |u: &f4x_def::rules::UnitDef| {
        let mut of = u.abilities.iter();
        of.any(|&a| content.rules.abilities.get(a).no_healing)
    };
    let mut seen = [0, 0];
    for race in new_races(&content)? {
        let (mut game, player, city) = game_of(&content, race.num)?;
        let at = game.city_position(city).ok_or("the city")?;
        let mut hurt = Vec::new();
        for &u in &race.units {
            let def = content.rules.units.get(u);
            let body = def.stats.get(&Stat::MaxHp).map_or(0, |v| v.floor());
            let heals_itself = def.abilities.contains(&Ability::new(54 /* regeneration */));
            if def.kind != UnitKind::Normal || body < 2 || heals_itself || hurt.len() > 3 {
                continue;
            }
            let unit = game.world_mut().spawn_unit(player, at, u);
            game.world_mut().scenario_set_hurt(unit, 1);
            hurt.push((unit, bears(def), def.id.clone()));
        }
        game.play_round();
        for (unit, unhealing, id) in hurt {
            let (now, most) = game.units().unit_hits(unit);
            assert_eq!(now < most, unhealing, "{id}: {now} of {most}");
            seen[usize::from(unhealing)] += 1;
        }
    }
    assert!(seen.iter().all(|&n| n > 0), "{seen:?}");
    Ok(())
}

#[test]
fn side_resistance_helps_every_unit_of_its_side() -> TestResult {
    let content = more_stuff()?;
    let (ability, def) = (content.rules.abilities.iter())
        .find(|(_, d)| d.side_resistance > 0)
        .ok_or("an ability that gives its side resistance")?;
    let resistance = |ability: u16, unit: usize| {
        let battle = facing(&content, ability);
        battle.now(unit).map(|u| u.resistance())
    };
    let none = 8 /* cavalry */;
    let without = resistance(none, 0).ok_or("it stands")?;
    assert_eq!(
        resistance(ability.num(), 0),
        Some(without + def.side_resistance)
    );
    assert_eq!(resistance(ability.num(), 1), resistance(none, 1));
    Ok(())
}

/// The creature a spell of the mod calls, if it calls one.
fn called(def: &f4x_def::rules::SpellDef) -> Option<UnitId> {
    def.effects.iter().find_map(|r| match &r.effect {
        f4x_def::rules::effects::Effect::Summon { unit, .. } => Some(*unit),
        _ => None,
    })
}

#[test]
fn every_creature_of_the_mod_comes_by_a_spell_or_guards_lairs() -> TestResult {
    let (below, content) = (with(&["caster_of_magic_2"])?, more_stuff()?);
    let rules = &content.rules;
    let calls: BTreeSet<UnitId> = (rules.spells.iter())
        .filter_map(|(_, d)| called(d))
        .collect();
    let mut creatures = 0;
    for (id, def) in rules.units.iter() {
        if def.kind != UnitKind::Summoned || below.rules.units.try_get(id).is_some() {
            continue;
        }
        creatures += 1;
        let met = calls.contains(&id) || !def.guard.never;
        assert!(met, "nobody meets {}", def.id);
    }
    assert!(creatures > 0);
    Ok(())
}

#[test]
fn what_a_unit_of_the_mod_casts_can_be_cast_in_a_battle() -> TestResult {
    let (below, content) = (with(&["caster_of_magic_2"])?, more_stuff()?);
    let rules = &content.rules;
    let mut casters = 0;
    for (id, def) in rules.units.iter() {
        let Some(cast) = &def.cast else { continue };
        let before = below.rules.units.try_get(id);
        if before.is_some_and(|d| d.cast.as_ref().is_some_and(|c| c.spell == cast.spell)) {
            continue;
        }
        casters += 1;
        let spell = rules.spells.get(cast.spell);
        let kind = f4x_battle::battlemagic::spell_type::SpellType::of(cast.spell, spell);
        assert!(kind.is_some(), "{} casts {}", def.id, spell.id);
    }
    assert!(casters > 0);
    Ok(())
}

#[test]
fn the_siren_song_kisses_every_normal_enemy_and_nobody_else() -> TestResult {
    let content = more_stuff()?;
    let rules = &content.rules;
    let song = SpellId::new(2264 /* siren_song */);
    let kiss = rules.spells.get(song).casts[0];
    let unit = |num: u16, side, cell| {
        let mut u = BattleUnit::from_def(rules, UnitId::new(num), side);
        u.bind(&content);
        u.at(cell)
    };
    let units = vec![
        unit(2362 /* sirens */, Side::Attacker, (9, 10)),
        unit(THROWS_NOT, Side::Attacker, (9, 11)),
        unit(THROWS_NOT, Side::Defender, (12, 10)),
        unit(THROWS, Side::Defender, (12, 11)),
        unit(155 /* hell_hounds */, Side::Defender, (12, 12)),
    ];
    let mut battle = Battle::new(
        content.clone(),
        PlayerId(0),
        PlayerId(1),
        open_map(),
        units,
        1,
    );
    let _ = battle.start();
    let cast = battle.unit_cast(0, song, SpellAim::None, 0);
    assert!(cast.is_ok(), "{cast:?}");
    let kissed: Vec<bool> = battle
        .units
        .iter()
        .map(|u| u.lasting().iter().any(|l| l.spell == kiss))
        .collect();
    assert_eq!(kissed, [false, false, true, true, false]);
    Ok(())
}

#[test]
fn a_spell_on_a_whole_side_reaches_those_its_conditions_name() -> TestResult {
    let content = more_stuff()?;
    let rules = &content.rules;
    let (living, ghostly, dead) = (THROWS_NOT, 170 /* wraiths */, 165 /* skeletons */);
    // The spell, whether it is for the own side, and whom of the living, the ghostly and the dead it reaches.
    let cases: [(u16, bool, Stat, [bool; 3]); 3] = [
        (
            2241, /* light_of_life */
            true,
            Stat::MaxHp,
            [true, false, false],
        ),
        (
            2245, /* funeral_march */
            true,
            Stat::Moves,
            [false, true, true],
        ),
        (
            2266, /* red_dawn */
            true,
            Stat::Melee,
            [true, true, true],
        ),
    ];
    for (spell, own, stat, reached) in cases {
        let spell = SpellId::new(spell);
        let part = rules.spells.get(spell).casts[0];
        let caster = if own { Side::Attacker } else { Side::Defender };
        let units = [living, ghostly, dead]
            .into_iter()
            .enumerate()
            .map(|(k, n)| {
                let mut u = BattleUnit::from_def(rules, UnitId::new(n), Side::Attacker);
                u.bind(&content);
                u.at((9, 9 + k as i32))
            });
        let mut foe = BattleUnit::from_def(rules, UnitId::new(living), Side::Defender);
        foe.bind(&content);
        let units = units.chain([foe.at((13, 10))]).collect();
        let mut battle = Battle::new(
            content.clone(),
            PlayerId(0),
            PlayerId(1),
            open_map(),
            units,
            1,
        );
        let _ = battle.start();
        assert!(battle
            .laid_on(caster, rules.spells.get(spell), part)
            .is_some());
        for id in battle
            .laid_on(caster, rules.spells.get(spell), part)
            .ok_or("none")?
        {
            battle.lay_enchantment(id, part, PlayerId(0));
        }
        for (k, expected) in reached.into_iter().enumerate() {
            let given = battle.units[k]
                .lasting()
                .iter()
                .any(|l| l.spell == part && l.mods.iter().any(|m| m.stat == stat));
            assert_eq!(given, expected, "{spell:?} on unit {k}");
        }
        assert!(battle.units[3].lasting().is_empty(), "the other side");
    }
    Ok(())
}

#[test]
fn the_global_spells_of_the_mod_do_what_they_say() -> TestResult {
    let content = more_stuff()?;
    let race = new_races(&content)?[0].num;
    let (mut game, player, city) = game_of(&content, race)?;
    let at = game.city_position(city).ok_or("the city")?;
    let worker = |d: &f4x_def::rules::UnitDef| d.founds_or_paves();
    let of = |ok: &dyn Fn(&f4x_def::rules::UnitDef) -> bool| {
        let mut all = content.rules.units.iter();
        all.find(|(_, d)| d.kind == UnitKind::Normal && ok(d))
            .map(|(id, _)| id)
    };
    let (works, fights) = (of(&worker), of(&|d| !worker(d) && d.is_fighter()));
    let works = game
        .world_mut()
        .spawn_unit(player, at, works.ok_or("a worker")?);
    let fights = game
        .world_mut()
        .spawn_unit(player, at, fights.ok_or("a fighter")?);
    let moves = |g: &Game, u| g.units().unit_stat(u, Stat::Moves);
    let before = (moves(&game, works), moves(&game, fights));
    let scenario = game.world_mut();
    scenario.scenario_add_global(player, SpellId::new(2250 /* gold_rush */));
    scenario.scenario_add_global(player, SpellId::new(2270 /* planar_mastery */));
    assert_eq!(
        (moves(&game, works), moves(&game, fights)),
        (before.0 + 1, before.1)
    );
    for unit in [works, fights] {
        for ability in [50 /* planar_travel */, 70 /* water_walking */] {
            assert!(game
                .units()
                .unit_abilities(unit)
                .contains(&Ability::new(ability)));
        }
    }
    Ok(())
}

/// Two ranks of these units, the attackers at x 9 and the defenders at x 11, in the open.
fn ranks(content: &Arc<Content>, attackers: &[u16], defenders: &[u16]) -> Battle {
    let row = |units: &[u16], side: Side, x: i32| -> Vec<BattleUnit> {
        let one = |(k, &n): (usize, &u16)| {
            let mut u = BattleUnit::from_def(&content.rules, UnitId::new(n), side);
            u.bind(content);
            u.at((x, 8 + k as i32))
        };
        units.iter().enumerate().map(one).collect()
    };
    let mut units = row(attackers, Side::Attacker, 9);
    units.extend(row(defenders, Side::Defender, 11));
    let mut battle = Battle::new(
        content.clone(),
        PlayerId(0),
        PlayerId(1),
        open_map(),
        units,
        1,
    );
    let _ = battle.start();
    battle
}

fn hits_left(unit: &BattleUnit) -> i32 {
    unit.figures as i32 * unit.hits - unit.front_damage
}

fn cast(battle: &mut Battle, spell: u16, aim: SpellAim) -> TestResult {
    let charge = f4x_battle::unit::AbilityCast::once(SpellId::new(spell));
    battle.units[0].casting.abilities = vec![charge];
    let all = battle.unit_cast(0, SpellId::new(spell), aim, 0);
    all.map(|_| ())
        .map_err(|e| format!("{spell}: {e:?}").into())
}

#[test]
fn a_snowstorm_grounds_and_freezes_but_for_those_it_spares() -> TestResult {
    let content = more_stuff()?;
    let snow = &content.rules.battle.fields.snowstorm;
    let flier = content.rules.units.iter().find(|(id, d)| {
        d.movement == f4x_def::rules::MovementType::Flying
            && !snow.spares.contains(id)
            && d.abilities
                .iter()
                .all(|a| ![9 /* cold_immunity */, 48 /* non_corporeal */].contains(&a.num()))
    });
    let (flier, _) = flier.ok_or("a flier")?;
    let spared = *snow
        .spares
        .iter()
        .find(|&&u| content.rules.units.get(u).movement == f4x_def::rules::MovementType::Flying)
        .ok_or("one spared")?;
    let mut battle = ranks(
        &content,
        &[THROWS_NOT, flier.num()],
        &[flier.num(), spared.num()],
    );
    let flies = |b: &Battle, u: usize| b.units[u].flag(f4x_def::rules::unit_flag::UnitFlag::Flies);
    assert!((1..4).all(|u| flies(&battle, u)));
    cast(&mut battle, 2239 /* snowstorm */, SpellAim::None)?;
    battle.note_invisibility();
    assert_eq!([1, 2, 3].map(|u| flies(&battle, u)), [false, false, true]);
    assert_eq!(
        [0, 1, 2, 3].map(|u| battle.units[u].frozen),
        [0, 0, snow.freeze_turns, 0]
    );
    Ok(())
}

#[test]
fn a_waterball_leaves_a_unit_in_water_that_wounds_it() -> TestResult {
    let content = more_stuff()?;
    let mut battle = ranks(
        &content,
        &[THROWS_NOT],
        &[164 /* great_drake */, 189 /* great_wyrm */],
    );
    battle.units[1].cell = (14, 9);
    battle.units[2].cell = (14, 12);
    cast(&mut battle, 2243 /* waterball */, SpellAim::Unit(2))?;
    let hit = battle.units[2].cell;
    assert!(battle.map.is_flooded(hit));
    assert!(battle.units[2].has(Ability::new(72 /* webbed */)));
    let left = hits_left(&battle.units[2]);
    battle.side_turn_effects(Side::Defender);
    assert_eq!(
        hits_left(&battle.units[2]),
        left - content.rules.battle.flooded_wound as i32
    );
    Ok(())
}

#[test]
fn rocks_rise_under_a_unit_which_steps_aside() -> TestResult {
    let content = more_stuff()?;
    let mut battle = ranks(&content, &[THROWS_NOT, THROWS_NOT], &[THROWS_NOT]);
    let at = battle.units[1].cell;
    cast(&mut battle, 2240 /* create_rocks */, SpellAim::Unit(1))?;
    let _ = battle.settle();
    assert!(battle.map.is_cliff(at));
    assert_ne!(battle.units[1].cell, at);
    Ok(())
}

#[test]
fn a_teleport_lasts_until_the_turn_ends() -> TestResult {
    let content = more_stuff()?;
    let mut battle = ranks(&content, &[THROWS_NOT, THROWS_NOT], &[THROWS_NOT]);
    cast(
        &mut battle,
        2254, /* teleport_unit */
        SpellAim::Unit(1),
    )?;
    assert!(battle.units[1].moves_instantly());
    battle.active = Side::Defender;
    let _ = battle.begin_side_turn();
    assert!(!battle.units[1].moves_instantly());
    Ok(())
}

#[test]
fn a_magic_missile_wounds_those_beside_its_target() -> TestResult {
    let content = more_stuff()?;
    let wyrm = 189 /* great_wyrm */;
    let mut wounded = false;
    for _ in 0..20 {
        let mut battle = ranks(&content, &[THROWS_NOT], &[wyrm, wyrm, wyrm]);
        cast(
            &mut battle,
            2269, /* magic_missile */
            SpellAim::Unit(1),
        )?;
        let left: Vec<i32> = battle.units.iter().map(hits_left).collect();
        assert_eq!(left[3], battle.units[3].hits, "two squares away");
        wounded |= left[2] < left[3];
        if wounded {
            break;
        }
    }
    assert!(wounded, "the blast reaches the next square");
    Ok(())
}

#[test]
fn oblivion_takes_flight_breath_and_immunities() -> TestResult {
    let content = more_stuff()?;
    let mut battle = ranks(&content, &[THROWS_NOT], &[164 /* great_drake */]);
    let drake = &battle.units[1];
    assert!(drake.own_thrown > 0 && drake.flag(f4x_def::rules::unit_flag::UnitFlag::Flies));
    battle.lay_enchantment(1, SpellId::new(2287 /* oblivion */), PlayerId(0));
    let drake = &battle.units[1];
    assert_eq!(drake.own_thrown, 0);
    assert!(!drake.flag(f4x_def::rules::unit_flag::UnitFlag::Flies));
    assert!(drake.own_melee > 0);
    Ok(())
}

#[test]
fn a_fortified_side_has_more_armor_only_as_it_defends() -> TestResult {
    let content = more_stuff()?;
    let fortifies = Ability::new(2009 /* fortifies */);
    let more = content.rules.abilities.get(fortifies).side_defense_afield;
    let mut battle = ranks(
        &content,
        &[THROWS_NOT, THROWS_NOT],
        &[THROWS_NOT, THROWS_NOT],
    );
    let armor = |b: &Battle, u: usize| b.field_bonus_for(&b.units[u]).defense;
    let before = [0, 1, 2, 3].map(|u| armor(&battle, u));
    battle.units[0].grant(fortifies);
    battle.units[2].grant(fortifies);
    let after = [0, 1, 2, 3].map(|u| armor(&battle, u));
    assert_eq!(
        after,
        [before[0], before[1], before[2] + more, before[3] + more]
    );
    Ok(())
}

#[test]
fn a_mocked_city_riots_now_and_then_and_calms_down() -> TestResult {
    let content = more_stuff()?;
    let race = new_races(&content)?[0].num;
    let (mut game, player, city) = game_of(&content, race)?;
    game.world_mut().scenario_set_citizens(city, 6);
    let mockery = SpellId::new(2262 /* mockery */);
    game.world_mut()
        .scenario_enchant_city(city, mockery, PlayerId(1));
    let (mut riots, mut calm) = (0, 0);
    for _ in 0..100 {
        game.play_round();
        if game.economy().city_owner(city) != Some(player) {
            break;
        }
        let (all, rebels) = (
            game.economy().citizens(city),
            game.economy().city_economy(city).map_or(0, |y| y.rebels),
        );
        if rebels >= all {
            riots += 1;
        } else {
            calm += 1;
        }
    }
    assert!(
        riots > 0 && calm > riots,
        "{riots} riots, {calm} calm turns"
    );
    Ok(())
}

#[test]
fn mushrooms_and_a_lagoon_change_the_land_of_a_city() -> TestResult {
    use f4x_def::map::TerrainClass;
    let content = more_stuff()?;
    let race = new_races(&content)?[0].num;
    let (mut game, player, city) = game_of(&content, race)?;
    let at = game.city_position(city).ok_or("the city")?;
    let low = [
        TerrainClass::Grassland,
        TerrainClass::Desert,
        TerrainClass::Tundra,
    ];
    let count = |g: &Game, classes: &[TerrainClass]| {
        let economy = g.economy();
        let area = economy.city_area(at).into_iter().filter(|(p, _)| *p != at);
        area.filter(|(p, _)| {
            economy
                .terrain_class_at(*p)
                .is_some_and(|c| classes.contains(&c))
        })
        .count()
    };
    let before = (count(&game, &low), count(&game, &[TerrainClass::Ocean]));
    assert!(before.0 > 0, "low land to change");
    let mut rng = f4x_core::world::rng::GameRng::new(1);
    game.world_mut()
        .scenario_cast_on_city(player, SpellId::new(2291 /* lagoon */), city, &mut rng);
    assert!(count(&game, &[TerrainClass::Ocean]) >= before.1);
    game.world_mut().scenario_cast_on_city(
        player,
        SpellId::new(2289 /* magic_mushrooms */),
        city,
        &mut rng,
    );
    assert!(count(&game, &low) < before.0);
    assert!(world_problems(game.world()).is_empty());
    Ok(())
}

#[test]
fn the_wheel_of_fortune_changes_some_new_units_and_not_others() -> TestResult {
    use f4x_core::world::Command;
    let content = more_stuff()?;
    let race = new_races(&content)?[0].num;
    let (mut game, player, city) = game_of(&content, race)?;
    let at = game.city_position(city).ok_or("the city")?;
    let own = f4x_def::rules::RaceId::new(race);
    let unit = (content.rules.units.iter())
        .filter(|(_, d)| d.race == Some(own) && d.kind == UnitKind::Normal && d.is_fighter())
        .map(|(u, _)| ProductionItem::Unit(u))
        .find(|&item| game.economy().can_build(city, item).is_ok())
        .ok_or("a unit it trains")?;
    let world = game.world_mut();
    world.scenario_add_global(player, SpellId::new(2258 /* wheel_of_fortune */));
    let mut rng = f4x_core::world::rng::GameRng::new(1);
    let (mut changed, mut plain) = (0, 0);
    for _ in 0..60 {
        world.treasury_mut(player).ok_or("a treasury")?.gold += 1000;
        world.apply(Command::SetProduction { city, item: unit }, 1, &mut rng);
        world.apply(Command::BuyProduction { city }, 1, &mut rng);
        let before = world.units().units_at(at);
        world.end_player_turn(player, &mut rng);
        for new in world.units().units_at(at) {
            if before.contains(&new) {
                continue;
            }
            let units = world.units();
            let differs = !units.temp_effects(new).is_empty()
                || !units.unit_enchantments(new).is_empty()
                || units.unit_weapon_quality(new) > 0
                || units.unit_is_undead(new);
            if differs {
                changed += 1;
            } else {
                plain += 1;
            }
            world.scenario_remove_unit(new);
        }
    }
    assert!(
        changed > 0 && plain > changed,
        "{changed} changed, {plain} plain"
    );
    Ok(())
}

#[test]
fn a_gift_of_levels_raises_a_new_unit_or_sends_it_back_to_the_first() -> TestResult {
    use f4x_core::world::Command;
    use f4x_def::rules::UnitGift;
    let mut level = Vec::new();
    for gift in [
        UnitGift::Levels(0),
        UnitGift::Levels(1),
        UnitGift::FirstLevel,
    ] {
        let mut content = more_stuff()?;
        let wheel = 2258 /* wheel_of_fortune */;
        let own = Arc::get_mut(&mut content).ok_or("a copy of its own")?;
        let spells = &mut own.rules.spells;
        spells.by_num_mut(wheel).ok_or("the wheel")?.trained = vec![gift];
        let race = new_races(&content)?[0].num;
        let (mut game, player, city) = game_of(&content, race)?;
        let at = game.city_position(city).ok_or("the city")?;
        let own = f4x_def::rules::RaceId::new(race);
        let unit = (content.rules.units.iter())
            .filter(|(_, d)| d.race == Some(own) && d.kind == UnitKind::Normal && d.is_fighter())
            .map(|(u, _)| ProductionItem::Unit(u))
            .find(|&item| game.economy().can_build(city, item).is_ok())
            .ok_or("a unit it trains")?;
        let world = game.world_mut();
        world.scenario_add_global(player, SpellId::new(wheel));
        let mut rng = f4x_core::world::rng::GameRng::new(1);
        world.treasury_mut(player).ok_or("a treasury")?.gold += 1000;
        world.apply(Command::SetProduction { city, item: unit }, 1, &mut rng);
        world.apply(Command::BuyProduction { city }, 1, &mut rng);
        let before = world.units().units_at(at);
        world.end_player_turn(player, &mut rng);
        let new = (world.units().units_at(at).into_iter())
            .find(|u| !before.contains(u))
            .ok_or("a new unit")?;
        level.push(world.units().unit_xp_level(new));
    }
    assert_eq!(level[1], level[0] + 1);
    assert_eq!(level[2], 0);
    Ok(())
}

#[test]
fn a_recharge_arms_a_unit_that_does_not_shoot_and_only_once() -> TestResult {
    let content = more_stuff()?;
    let recharge = SpellId::new(2253 /* recharge */);
    let shot = content.rules.spells.get(recharge).random_shot.as_ref();
    let shot = shot.ok_or("it draws a shot")?;
    let mut kinds = BTreeSet::new();
    for seed in 0..40 {
        let fresh = ranks(&content, &[THROWS_NOT, THROWS_NOT], &[THROWS_NOT]);
        let mut battle = f4x_battle::testutil::reseeded(&fresh, seed);
        cast(&mut battle, recharge.num(), SpellAim::Unit(1))?;
        let more =
            (content.rules.spells.get(recharge).effects.iter()).find_map(|r| match r.effect {
                f4x_def::rules::effects::Effect::Modify {
                    stat: Stat::Ammo,
                    value,
                    ..
                } => Some(value.floor()),
                _ => None,
            });
        assert_eq!(Some(battle.units[1].ammo), more);
        let unit = &battle.units[1];
        let drawn: Vec<_> = shot.kinds.iter().filter(|&&a| unit.has(a)).collect();
        assert_eq!(drawn.len(), 1);
        kinds.insert(drawn[0].num());
        assert!(unit.ammo > 0 && unit.ranged_kind != f4x_def::rules::damage_type::RangedKind::None);
        assert!((1..=shot.most as i32).contains(&unit.own_ranged));
        let before = unit.own_ranged;
        battle.lay_enchantment(1, recharge, PlayerId(0));
        assert_eq!(battle.units[1].own_ranged, before);
    }
    assert!(kinds.len() > 1);
    Ok(())
}

#[test]
fn who_dies_of_the_kiss_of_death_may_rise() -> TestResult {
    use f4x_battle::unit::Fate;
    let content = more_stuff()?;
    let mut battle = facing(&content, 2001 /* kiss_of_death */);
    for _ in 0..1000 {
        if battle.units[0].hit_points() <= 0 {
            break;
        }
        battle.side_turn_effects(Side::Attacker);
    }
    assert!(battle.units[0].hit_points() <= 0);
    assert_eq!(battle.units[0].fate(), Fate::Drained);
    Ok(())
}

#[test]
fn a_start_option_sets_what_the_wizards_feel() -> TestResult {
    let content = more_stuff()?;
    let race = new_races(&content)?[0].num;
    let (mut game, player, _) = game_of(&content, race)?;
    let rival = (f4x_core::diplomacy::wizards(&game).into_iter())
        .find(|&p| p != player)
        .ok_or("a rival")?;
    for option in &content.settings.score_options {
        let Some(feeling) = option.rules.start_feeling else {
            continue;
        };
        let num = option.num;
        game.world_mut()
            .scenario_change_settings(|s| s.score_options = s.score_options.with(num));
        let view = f4x_core::player::view::PlayerView::new(&game, rival);
        assert_eq!(Ai::new(rival).feeling(&view, player), feeling, "{num}");
        game.world_mut()
            .scenario_change_settings(|s| s.score_options = Default::default());
    }
    Ok(())
}

#[test]
fn mockery_of_a_capital_is_heard_by_all_and_of_another_city_by_nobody() -> TestResult {
    use f4x_core::diplomacy::DiplomacyEvent;
    let content = more_stuff()?;
    let race = new_races(&content)?[0].num;
    let mockery = SpellId::new(2262 /* mockery */);
    let (mut game, player, capital) = game_of(&content, race)?;
    let rival = (f4x_core::diplomacy::wizards(&game).into_iter())
        .find(|&p| p != player)
        .ok_or("a rival")?;
    let at = game.city_position(capital).ok_or("the capital")?;
    let world = game.world_mut();
    let beside = f4x_core::map::Position { x: at.x + 1, ..at };
    let village = world.scenario_found_city(player, beside, "Village", None, 3);
    let mut rng = f4x_core::world::rng::GameRng::new(1);
    for (city, all_hear) in [(capital, true), (village, false)] {
        let _ = world.drain_diplomacy_events();
        let _ = world.scenario_cast_on_city(rival, mockery, city, &mut rng);
        let heard = world.drain_diplomacy_events().iter().any(|e| {
            use f4x_core::world::Event::Diplomacy;
            matches!(e, Diplomacy(DiplomacyEvent::Mocked { target, .. }) if *target == player)
        });
        assert_eq!(heard, all_hear);
    }
    Ok(())
}

#[test]
fn the_ai_raises_rocks_under_a_shooter_only_before_the_enemy_is_there() -> TestResult {
    use f4x_battle::battle::BattleCommand;
    let content = more_stuff()?;
    let rocks = SpellId::new(2240 /* create_rocks */);
    let reach = f4x_ai::setting::of(&content)
        .battle
        .ground_spells
        .rock_reach as i32;
    let bowmen = 106 /* high_men_bowmen */;
    for (gap, raises) in [(reach, true), (reach + 3, false), (1, false)] {
        let mut battle = ranks(&content, &[THROWS_NOT, bowmen], &[THROWS_NOT; 3]);
        let (x, y) = battle.units[1].cell;
        for (k, enemy) in battle.units[2..].iter_mut().enumerate() {
            enemy.cell = (x + gap, y + k as i32 - 1);
        }
        battle.units[0].casting.abilities = vec![f4x_battle::unit::AbilityCast::once(rocks)];
        let chosen = f4x_ai::battle::cast::unit_cast_choice(&battle);
        let cast = matches!(
            chosen,
            Some(BattleCommand::UnitCast { spell, aim: SpellAim::Unit(1), .. }) if spell == rocks
        );
        assert_eq!(cast, raises, "an enemy {gap} squares away: {chosen:?}");
    }
    Ok(())
}

/// What is left of the attackers of a battle, what is left of the other side, and the gold it brought the human.
struct Fought {
    game: Game,
    attackers: Vec<hecs::Entity>,
    defenders: Vec<hecs::Entity>,
    gold: i32,
}

impl Fought {
    fn alive(&self, units: &[hecs::Entity]) -> Vec<hecs::Entity> {
        let of = |u: &&hecs::Entity| self.game.units().unit_owner(**u).is_some();
        units.iter().filter(of).copied().collect()
    }
}

/// The units of the human attack those of a rival beside them, in the open or in the rival's city, which may have a
/// building.
#[allow(clippy::disallowed_methods)]
fn fight(
    content: &Arc<Content>,
    ours: (u16, usize),
    theirs: (u16, usize),
    held: Option<(BuildingId, bool)>,
    seed: u64,
) -> Result<Fought, Box<dyn std::error::Error>> {
    use f4x_core::world::Command;
    let spec = NewGame {
        seed,
        ..NewGame::with_wizards(2)
    };
    let mut game = Game::from(new_game(content, &spec)?);
    let human = game.human().ok_or("a human")?;
    let rival = (game.wizards().into_iter()).find(|&p| p != human);
    let rival = rival.ok_or("a rival")?;
    let city = game.economy().cities_of(rival)[0].0;
    let home = game.city_position(city).ok_or("the city")?;
    let width = game.map().ok_or("a map")?.width();
    let east = |by: u32| f4x_core::map::Position {
        x: (home.x + by) % width,
        ..home
    };
    let (here, there) = if held.is_some() {
        (east(1), home)
    } else {
        (east(3), east(4))
    };
    let world = game.world_mut();
    let sails = |n: u16| content.rules.units.get(UnitId::new(n)).kind == UnitKind::Ship;
    let class = if sails(ours.0) {
        f4x_def::map::TerrainClass::Ocean
    } else {
        f4x_def::map::TerrainClass::Grassland
    };
    for place in [here, there].into_iter().filter(|&p| p != home) {
        let terrain = content.terrains.first_of_class(class, place.plane);
        world.scenario_set_terrain(place, terrain.ok_or("the terrain")?);
    }
    if let Some((building, there)) = held {
        world.scenario_set_building(city, building, there);
    }
    let mut spawn = |(kind, count): (u16, usize), owner, at| -> Vec<hecs::Entity> {
        let one = |_| world.spawn_unit(owner, at, UnitId::new(kind));
        (0..count).map(one).collect()
    };
    let (ours, theirs) = (spawn(ours, human, here), spawn(theirs, rival, there));
    for &unit in ours.iter().chain(&theirs) {
        world.scenario_set_weapon_quality(unit, 0);
    }
    world.declare_war(rival, human);
    game.set_battle_brain(Some(f4x_ai::battle::brain()));
    let gold = |g: &Game| {
        let player = g.player(human);
        player.map_or(0, |p| p.treasury().gold.floor())
    };
    let before = gold(&game);
    let (attackers, defenders) = (ours, theirs);
    let command = Command::AutoResolve {
        attackers: attackers.clone(),
        defenders: defenders.clone(),
        mana_budget: None,
    };
    let events = game.apply(human, command);
    let refused = events
        .iter()
        .any(|e| matches!(e, f4x_core::world::Event::Rejected(_)));
    assert!(!refused && !events.is_empty(), "{events:?}");
    while game.in_battle() {
        game.play_battle_command();
    }
    let gold = gold(&game) - before;
    Ok(Fought {
        game,
        attackers,
        defenders,
        gold,
    })
}

#[test]
fn pirates_are_paid_for_ships_and_bounty_hunters_for_heroes() -> TestResult {
    use f4x_def::rules::Booty;
    let content = more_stuff()?;
    let booty = |unit: u16| {
        let abilities = &content.rules.units.get(UnitId::new(unit)).abilities;
        (abilities.iter()).find_map(|&a| content.rules.abilities.get(a).booty)
    };
    let (pirates, hunters) = (
        2305, /* ms_goblin_galley */
        203,  /* gnoll_jackal_riders */
    );
    let Some(Booty::Ships(most)) = booty(pirates) else {
        return Err("no pirates".into());
    };
    let Some(Booty::HeroLevels(each)) = booty(hunters) else {
        return Err("no bounty hunters".into());
    };
    let (mut ships, mut heroes) = (Vec::new(), 0);
    for seed in 1..6 {
        let sea = fight(&content, (pirates, 8), (35 /* trireme */, 1), None, seed)?;
        if sea.alive(&sea.defenders).is_empty() {
            ships.push(sea.gold);
        }
        let land = fight(&content, (hunters, 8), (2 /* sage */, 1), None, seed)?;
        if land.alive(&land.defenders).is_empty() {
            assert!(land.gold >= each as i32, "{}", land.gold);
            heroes += 1;
        }
        let spearmen = (104 /* high_men_spearmen */, 1);
        let plain = fight(&content, (hunters, 8), spearmen, None, seed)?;
        assert_eq!(plain.gold, 0, "no hero, no bounty");
    }
    assert!(heroes > 0 && ships.iter().any(|&g| g > 0), "{ships:?}");
    assert!(
        ships.iter().all(|g| (0..=most as i32).contains(g)),
        "{ships:?}"
    );
    Ok(())
}

#[test]
fn who_holds_a_city_takes_up_the_weapons_it_makes() -> TestResult {
    let content = more_stuff()?;
    let smithy = BuildingId::new(16 /* alchemists_guild */);
    let mut armed = 0;
    for built in [false, true] {
        let spearmen = 104 /* high_men_spearmen */;
        let f = fight(
            &content,
            (spearmen, 1),
            (spearmen, 6),
            Some((smithy, built)),
            1,
        )?;
        assert!(f.alive(&f.attackers).is_empty(), "the city holds");
        let at = f.alive(&f.defenders)[0];
        let at = f.game.units().unit_position(at).ok_or("a place")?;
        let city = f.game.economy().city_at(at).ok_or("the city")?;
        let made = f.game.economy().city_weapon_quality(city);
        for unit in f.alive(&f.defenders) {
            assert_eq!(f.game.units().unit_weapon_quality(unit), made);
            armed += usize::from(made > 0);
        }
    }
    assert!(armed > 0);
    Ok(())
}

#[test]
fn a_tactician_and_every_creature_fight_better_on_ground_they_know() -> TestResult {
    use f4x_def::map::TerrainClass;
    use f4x_def::rules::battle_ground::Laid;
    let content = more_stuff()?;
    let ground = &content.rules.battle.ground;
    let (tactician, tactics) = (content.rules.retorts.iter())
        .find_map(|(r, d)| Some((r, d.tactics.clone()?)))
        .ok_or("a retort with tactics")?;
    let creatures = ground.home_creatures.ok_or("creatures at home")?;
    let (_, vantage) = ground.vantage.ok_or("higher ground")?;
    let bonus = |unit: u16, laid: Laid, led: bool| {
        let mut battle = ranks(&content, &[unit], &[104 /* high_men_spearmen */]);
        battle.site_terrain = Some(TerrainClass::Grassland);
        if led {
            battle.wizards[Side::Attacker.index()]
                .retorts
                .push(tactician);
        }
        let cell = battle.units[0].cell;
        let there = battle.field_bonus_for(&battle.units[0]);
        battle.map.lay(cell, Some(laid));
        let here = battle.field_bonus_for(&battle.units[0]);
        (
            here.to_hit - there.to_hit,
            here.to_block - there.to_block,
            here.shot_to_hit - there.shot_to_hit,
        )
    };
    let (nomads, mammoths) = (133 /* nomad_horsebowmen */, 2357 /* mammoths */);
    let home = tactics.home_bonus;
    assert_eq!(bonus(nomads, Laid::Sand, false), (0, 0, 0));
    assert_eq!(
        bonus(nomads, Laid::Sand, true),
        (home.hit_percent, home.block_percent, 0)
    );
    assert_eq!(bonus(nomads, Laid::Rocks, true).2, vantage);
    for led in [false, true] {
        let wanted = (creatures.hit_percent, creatures.block_percent, 0);
        assert_eq!(bonus(mammoths, Laid::Ice, led), wanted);
        assert_eq!(bonus(mammoths, Laid::Bog, led), (0, 0, 0));
    }
    Ok(())
}
