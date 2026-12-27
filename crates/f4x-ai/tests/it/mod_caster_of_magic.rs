//! The ability rules Caster of Magic switches on.

use std::sync::Arc;

use f4x_ai::battle::order::retreat;
use f4x_ai::Ai;
use f4x_battle::battle::content_ref::ContentRef;
use f4x_battle::battle::facts::{CityFacts, GroundFacts, Overland, OverlandSpell};
use f4x_battle::battle::{BattleCommand, BattleEvent, Side};
use f4x_battle::battlemagic::caster::SpellAim;
use f4x_battle::battlemagic::spell_type::SpellType;
use f4x_battle::battlemagic::wizard_cast::KnownSpell;
use f4x_battle::testutil::{battle_of, face_to_face, reseeded, StubWorld};
use f4x_battle::unit::Status;
use f4x_core::city::economy::{Item, Resource};
use f4x_core::city::production::{ProductionError, ProductionItem};
use f4x_core::city::FoundCityError;
use f4x_core::hero::{kind, Tier};
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::rules::exec::Target;
use f4x_core::rules::{Ability, MovementType, SpellId, Stat, UnitId, UnitKind};
use f4x_core::rules::{BuildingId, BuildingTag, RaceId, Realm};
use f4x_core::wizard::{BuildError, WizardBuild};
use f4x_core::world::rng::GameRng;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event};
use f4x_def::content::Content;
use f4x_def::half_int::HalfInt;
use f4x_def::load::load_help;
use f4x_def::modding::{ModList, Part, GAME_VERSION};
use f4x_def::rules::damage_type::RangedKind;
use f4x_def::rules::effects::Effect;
use f4x_def::rules::weapon::ranged_kind_of;
use f4x_def::rules::SpellTarget;
use f4x_def::testdir::{mods_dir, shipped_dir};
use f4x_master::Game;
use f4x_newgame::setup::{new_game, NewGame};

type TestResult = Result<(), Box<dyn std::error::Error>>;

pub(crate) fn with_mod() -> Result<Arc<Content>, Box<dyn std::error::Error>> {
    static KEPT: std::sync::Mutex<Option<Arc<Content>>> = std::sync::Mutex::new(None);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(content) = kept.as_ref() {
        return Ok(content.clone());
    }
    let list = ModList::load(&[mods_dir().join("caster_of_magic")], GAME_VERSION)?;
    let layers = list.layers(Part::Content);
    let ai = list.layers(Part::Ai);
    let ai: Vec<&std::path::Path> = ai.iter().map(|p| p.as_path()).collect();
    let shipped = shipped_dir();
    let dirs: Vec<&std::path::Path> = layers
        .iter()
        .map(|p| p.as_path())
        .chain([shipped.as_path()])
        .collect();
    let mut content = f4x_ai::setting::load_game(&dirs, &ai)?;
    content.mods = list.records();
    Ok(kept.insert(Arc::new(content)).clone())
}

#[test]
fn an_invisible_unit_is_missed_by_chance_and_no_longer_by_distance() -> TestResult {
    let invisibility = Ability::new(32 /* invisibility */);
    let mut battle = face_to_face(
        104, /* high_men_spearmen */
        63,  /* dark_elf_nightblades */
        1,
    );
    assert!(battle.units[1].abilities.contains(&invisibility));
    assert_eq!(battle.invisibility_miss(0, 1), 0);
    assert!(battle.invisibility_penalty(0, 1) > 0);

    let content = with_mod()?;
    let miss = content.rules.abilities.get(invisibility).miss_percent;
    battle.content = ContentRef::new(content);
    assert_eq!(battle.invisibility_miss(0, 1), miss);
    assert_eq!(battle.invisibility_miss(1, 0), 0, "a unit in plain sight");
    Ok(())
}

#[test]
fn an_armsmaster_trains_the_other_heroes_of_its_square_up_to_its_limit() -> TestResult {
    let content = with_mod()?;
    let spec = NewGame {
        seed: 5,
        all_ai: true,
        ..NewGame::with_wizards(2)
    };
    let (world, rng) = new_game(&content, &spec)?;
    let mut w = Table::new(world, rng);
    let player = w.wizards()[0];
    let home = w.economy().cities_of(player)[0].1;
    let content = w.content().clone();
    let rules = &content.rules;
    let names = w.names().clone();

    let hero = |w: &mut Table, k: usize, armsmaster: Tier| {
        let mut h = kind::roll_one(
            &mut GameRng::new(1),
            rules,
            &names,
            k,
            &rules.hero_templates[k],
        );
        h.abilities.armsmaster = armsmaster;
        w.scenario_spawn_hero_copy(player, home, h)
            .map_err(|e| format!("hero {k}: {e:?}"))
    };
    let trainer = hero(&mut w, 0, Tier::Super)?;
    let pupil = hero(&mut w, 1, Tier::None)?;
    let soldier = rules
        .units
        .defs()
        .iter()
        .find(|d| d.kind == UnitKind::Normal && d.level_path.is_some())
        .ok_or("no normal unit")?;
    let made = w.apply(Command::CreateUnit {
        owner: player,
        pos: home,
        unit: UnitId::new(soldier.num),
    });
    let recruit = made
        .iter()
        .find_map(|e| match e {
            Event::UnitCreated { unit, .. } => Some(*unit),
            _ => None,
        })
        .ok_or("no room")?;

    let gain = w.units().armsmaster_xp(trainer);
    let most = w.units().armsmaster_hero_most(trainer);
    let xp = |w: &Table, u| w.units().unit_experience(u);
    let before = [trainer, pupil, recruit].map(|u| xp(&w, u));
    let per_turn = rules.config.renown.xp_per_turn;
    w.start_player_turn(player, 2);
    let after = [trainer, pupil, recruit].map(|u| xp(&w, u));
    assert_eq!(after[0], before[0] + per_turn, "not itself");
    assert_eq!(after[1], before[1] + per_turn + gain.min(most), "a hero");
    assert_eq!(after[2], before[2] + per_turn + gain, "a soldier");
    Ok(())
}

#[test]
fn a_unit_with_pathfinding_pays_a_whole_move_for_every_step_off_a_road() -> TestResult {
    let content = with_mod()?;
    let spec = NewGame {
        seed: 5,
        all_ai: true,
        ..NewGame::with_wizards(2)
    };
    let (world, rng) = new_game(&content, &spec)?;
    let mut w = Table::new(world, rng);
    let player = w.wizards()[0];
    let home = w.economy().cities_of(player)[0].1;
    let walkers = [
        (48 /* non_corporeal */, false),
        (30 /* illusion_immunity: any such walker */, true),
    ];
    for (ability, pathfinding) in walkers {
        let walker = w
            .content()
            .rules
            .units
            .defs()
            .iter()
            .find(|d| {
                d.abilities.contains(&Ability::new(ability)) && d.movement == MovementType::Walking
            })
            .map(|d| UnitId::new(d.num))
            .ok_or("no unit with the ability")?;
        let made = w.apply(Command::CreateUnit {
            owner: player,
            pos: home,
            unit: walker,
        });
        let unit = made
            .iter()
            .find_map(|e| match e {
                Event::UnitCreated { unit, .. } => Some(*unit),
                _ => None,
            })
            .ok_or("no room")?;
        let economy = w.economy();
        let mut traits = economy.stack_traits(&[unit]);
        traits.pathfinding |= pathfinding;
        let costs: Vec<_> = [(0, 1), (1, 0), (2, 1), (1, 2)]
            .into_iter()
            .filter_map(|(dx, dy)| {
                let mut to = home;
                to.x = (to.x + dx).checked_sub(1)?;
                to.y = (to.y + dy).checked_sub(1)?;
                economy.step_cost(unit, home, to, traits).ok()
            })
            .collect();
        assert!(!costs.is_empty(), "ability {ability}: nowhere to step");
        assert!(
            costs.iter().all(|&c| c >= HalfInt::from_int(1)),
            "ability {ability}: {costs:?}"
        );
    }
    Ok(())
}

#[test]
fn a_settler_that_settles_leaves_an_outpost_with_its_garrison() -> TestResult {
    let content = with_mod()?;
    let spec = NewGame {
        seed: 5,
        all_ai: true,
        ..NewGame::with_wizards(2)
    };
    let (world, rng) = new_game(&content, &spec)?;
    let mut w = Table::new(world, rng);
    let player = w.wizards()[0];
    let home = w.economy().cities_of(player)[0].1;
    let settler = w
        .content()
        .rules
        .units
        .defs()
        .iter()
        .find(|d| d.founding_leaves.is_some())
        .map(|d| (UnitId::new(d.num), d.founding_leaves))
        .ok_or("no settlers")?;
    let site = (0..30)
        .flat_map(|dx| (0..30).map(move |dy| (dx, dy)))
        .filter_map(|(dx, dy)| {
            let mut at = home;
            at.x = (at.x + dx).checked_sub(15)?;
            at.y = (at.y + dy).checked_sub(15)?;
            w.can_found_city(at).is_ok().then_some(at)
        })
        .next()
        .ok_or("nowhere to settle")?;
    let made = w.apply(Command::CreateUnit {
        owner: player,
        pos: site,
        unit: settler.0,
    });
    let unit = made
        .iter()
        .find_map(|e| match e {
            Event::UnitCreated { unit, .. } => Some(*unit),
            _ => None,
        })
        .ok_or("no settler")?;
    let events = w.apply(Command::SettleOutpost {
        unit,
        name: "New".to_owned(),
    });
    let city = w.economy().city_at(site).ok_or("no outpost")?;
    let has = w.city_buildings(city);
    for b in &content.rules.config.outpost.buildings {
        assert!(has.iter().any(|h| h.num() == b.num()), "{events:?}");
    }
    let there: Vec<_> = w
        .units()
        .units_at(site)
        .into_iter()
        .filter_map(|u| w.units().unit_def(u).map(|d| d.num))
        .collect();
    assert_eq!(there, settler.1.into_iter().collect::<Vec<_>>());
    let before = w.city_population(city);
    let mut game = Game::new(w.world, w.rng);
    game.play_round();
    assert_ne!(game.world().city_population(city), before, "it grows");
    Ok(())
}

#[test]
fn an_arch_angel_adds_its_primal_force_to_the_owners_power() -> TestResult {
    let content = with_mod()?;
    let spec = NewGame {
        seed: 5,
        all_ai: true,
        ..NewGame::with_wizards(2)
    };
    let (world, rng) = new_game(&content, &spec)?;
    let mut w = Table::new(world, rng);
    let player = w.wizards()[0];
    let home = w.economy().cities_of(player)[0].1;
    let primal = Ability::new(128 /* primal_force */);
    let angel = w
        .content()
        .rules
        .units
        .defs()
        .iter()
        .find(|d| d.id == "arch_angel")
        .ok_or("no arch angel")?;
    assert!(angel.abilities.contains(&primal));
    let unit = UnitId::new(angel.num);
    let power = w.content().rules.abilities.get(primal).power;
    let before = w.income(player).power_base;
    w.apply(Command::CreateUnit {
        owner: player,
        pos: home,
        unit,
    });
    assert_eq!(
        w.income(player).power_base,
        before + HalfInt::from_int(power)
    );
    Ok(())
}

fn added_spell(content: &Content, id: &str) -> Result<SpellId, String> {
    content
        .rules
        .spells
        .iter()
        .find(|(_, def)| def.id == id)
        .map(|(spell, _)| spell)
        .ok_or_else(|| format!("no spell {id}"))
}

#[test]
fn dispelling_wave_takes_the_spells_off_every_unit_of_a_battle() -> TestResult {
    let content = with_mod()?;
    let wave = added_spell(&content, "dispelling_wave")?;
    let cost = content.rules.spells.get(wave).cost as i32;
    let blessing = SpellId::new(129 /* heroism */);
    let mut battle = face_to_face(
        104, /* high_men_spearmen */
        104, /* high_men_spearmen */
        1,
    );
    battle.content = ContentRef::new(content);
    battle.magic[Side::Attacker.index()].spells = vec![KnownSpell {
        spell: wave,
        cost,
        cut: 0,
    }];
    let listed = battle.battle_spells(Side::Attacker);
    assert_eq!(
        listed[0].target,
        SpellTarget::Battlefield,
        "nothing to pick"
    );

    let enemy = battle.player_of(Side::Defender);
    let held = OverlandSpell {
        spell: blessing,
        caster: enemy,
        difficulty: 1,
        lock_difficulty: 0,
    };
    StubWorld::sourced(&battle).install(&mut battle);
    let mut without = std::collections::BTreeMap::new();
    without.insert(1, battle.units[1].sheet().clone());
    battle.overland.insert(
        1,
        Overland {
            spells: vec![held],
            without,
        },
    );
    let mut taken = false;
    for seed in 0..20 {
        let mut b = reseeded(&battle, seed);
        let cast = b.cast(wave, SpellAim::None, (cost * 10) as u32);
        let cast = cast.map_err(|e| format!("{e:?}"))?;
        taken |= cast.events.iter().any(
            |e| matches!(e, BattleEvent::SpellDispelled { unit: 1, removed, .. } if *removed > 0),
        );
    }
    assert!(taken, "a strong wave takes an easy spell off");
    Ok(())
}

#[test]
fn survival_instinct_strengthens_the_creatures_of_its_wizard_and_no_normal_unit() -> TestResult {
    let content = with_mod()?;
    let instinct = added_spell(&content, "survival_instinct")?;
    let spec = NewGame {
        seed: 5,
        all_ai: true,
        ..NewGame::with_wizards(2)
    };
    let (world, rng) = new_game(&content, &spec)?;
    let mut w = Table::new(world, rng);
    let player = w.wizards()[0];
    let home = w.economy().cities_of(player)[0].1;
    let made = |w: &mut Table, unit: u16| {
        w.apply(Command::CreateUnit {
            owner: player,
            pos: home,
            unit: UnitId::new(unit),
        })
        .iter()
        .find_map(|e| match e {
            Event::UnitCreated { unit, .. } => Some(*unit),
            _ => None,
        })
        .ok_or("no room")
    };
    let creature = w
        .content()
        .rules
        .units
        .defs()
        .iter()
        .find(|d| d.kind == UnitKind::Summoned)
        .ok_or("no creature")?
        .num;
    let beast = made(&mut w, creature)?;
    let soldier = made(&mut w, 104 /* high_men_spearmen */)?;
    let stats = |w: &Table, unit| {
        [Stat::Defense, Stat::Resistance, Stat::ToHit].map(|s| w.units().unit_stat(unit, s))
    };
    let before = [stats(&w, beast), stats(&w, soldier)];
    w.scenario_add_global(player, instinct);
    let after = [stats(&w, beast), stats(&w, soldier)];
    for (now, was) in after[0].iter().zip(before[0]) {
        assert!(*now > was, "the creature: {before:?} to {after:?}");
    }
    assert_eq!(after[1], before[1], "the soldier");
    Ok(())
}

#[test]
fn blazing_march_strengthens_every_unit_of_its_side_creatures_too() -> TestResult {
    let content = with_mod()?;
    let march = added_spell(&content, "blazing_march")?;
    let cost = content.rules.spells.get(march).cost as i32;
    let creature = content
        .rules
        .units
        .defs()
        .iter()
        .find(|d| {
            d.kind == UnitKind::Summoned && d.stats.get(&Stat::Melee).is_some_and(|v| v.floor() > 0)
        })
        .ok_or("no creature")?
        .num;
    let mut battle = face_to_face(creature, 104 /* high_men_spearmen */, 1);
    battle.content = ContentRef::new(content);
    battle.magic[Side::Attacker.index()].spells = vec![KnownSpell {
        spell: march,
        cost,
        cut: 0,
    }];
    let before = [0, 1].map(|u| battle.field_bonus_for(&battle.units[u]).melee);
    let cast = battle.cast(march, SpellAim::None, 0);
    cast.map_err(|e| format!("{e:?}"))?;
    let after = [0, 1].map(|u| battle.field_bonus_for(&battle.units[u]).melee);
    assert!(
        after[0] > before[0],
        "the creature: {before:?} to {after:?}"
    );
    assert_eq!(after[1], before[1], "the enemy");
    Ok(())
}

fn home_game() -> Result<(Table, PlayerId, hecs::Entity), Box<dyn std::error::Error>> {
    let content = with_mod()?;
    let spec = NewGame {
        seed: 5,
        all_ai: true,
        ..NewGame::with_wizards(2)
    };
    let (world, rng) = new_game(&content, &spec)?;
    let w = Table::new(world, rng);
    let player = w.wizards()[0];
    let at = w.economy().cities_of(player)[0].1;
    let city = w.economy().city_at(at).ok_or("no home city")?;
    Ok((w, player, city))
}

#[test]
fn a_sanctified_unit_costs_no_gold_and_makes_power() -> TestResult {
    let (mut w, player, city) = home_game()?;
    let spell = added_spell(w.content(), "sanctify")?;
    let (_, home) = w.economy().cities_of(player)[0];
    let paid = w
        .content()
        .rules
        .units
        .defs()
        .iter()
        .find(|d| d.kind == UnitKind::Normal && d.upkeep.gold > HalfInt::ZERO)
        .map(|d| UnitId::new(d.num))
        .ok_or("no unit with pay")?;
    let unit = w
        .apply(Command::CreateUnit {
            owner: player,
            pos: home,
            unit: paid,
        })
        .iter()
        .find_map(|e| match e {
            Event::UnitCreated { unit, .. } => Some(*unit),
            _ => None,
        })
        .ok_or("no room")?;
    assert_eq!(w.economy().city_owner(city), Some(player));
    let power = w.units().units_power_income(player);
    assert!(w.units().unit_gold_upkeep(unit) > HalfInt::ZERO);
    w.scenario_enchant_unit(unit, spell, player);
    assert_eq!(w.units().unit_gold_upkeep(unit), HalfInt::ZERO);
    assert!(w.units().units_power_income(player) > power);
    Ok(())
}

#[test]
fn drought_lowers_the_size_limit_and_dark_ritual_raises_the_power_of_a_shrine() -> TestResult {
    let (mut w, player, city) = home_game()?;
    let drought = added_spell(w.content(), "drought")?;
    let ritual = added_spell(w.content(), "dark_ritual")?;
    let shrine = w.content().rules.buildings_tagged(BuildingTag::Religious)[0];
    w.scenario_set_building(city, shrine, true);
    let economy = |w: &Table| w.economy().city_economy(city).ok_or("no economy");

    let before = economy(&w)?;
    w.scenario_enchant_city(city, ritual, player);
    let ritual_on = economy(&w)?;
    assert!(ritual_on.mana > before.mana);
    w.scenario_enchant_city(city, drought, player);
    assert!(economy(&w)?.max_size < ritual_on.max_size);
    Ok(())
}

#[test]
fn enlightenment_adds_research_for_every_citizen() -> TestResult {
    let (mut w, player, city) = home_game()?;
    let spell = added_spell(w.content(), "enlightenment")?;
    let research = |w: &Table| w.economy().city_economy(city).map(|e| e.research);
    let before = research(&w).ok_or("no economy")?;
    w.scenario_add_global(player, spell);
    assert!(research(&w).ok_or("no economy")? > before);
    Ok(())
}

#[test]
fn doomsday_troubles_the_cities_of_the_others_only() -> TestResult {
    let (mut w, player, city) = home_game()?;
    let spell = added_spell(w.content(), "doomsday")?;
    let other = w.wizards()[1];
    let at = w.economy().cities_of(other)[0].1;
    let theirs = w.economy().city_at(at).ok_or("no rival city")?;
    let unrest = |w: &Table, city| {
        w.economy()
            .city_modifiers(city)
            .iter()
            .filter(|m| m.stat == Stat::CityUnrest)
            .count()
    };
    let before = [unrest(&w, city), unrest(&w, theirs)];
    w.scenario_add_global(player, spell);
    assert_eq!(unrest(&w, city), before[0]);
    assert_eq!(unrest(&w, theirs), before[1] + 1);
    Ok(())
}

fn battle_with(
    content: impl Into<Arc<Content>>,
    id: &str,
    enemy: u16,
) -> Result<(f4x_battle::battle::Battle, SpellId), String> {
    let content = content.into();
    let spell = added_spell(&content, id)?;
    let cost = content.rules.spells.get(spell).cost as i32;
    let mut battle = face_to_face(104 /* high_men_spearmen */, enemy, 1);
    for unit in &mut battle.units {
        unit.bind(&content);
    }
    battle.content = ContentRef::new(content);
    battle.magic[Side::Attacker.index()].spells = vec![KnownSpell {
        spell,
        cost,
        cut: 0,
    }];
    Ok((battle, spell))
}

fn life_left(battle: &f4x_battle::battle::Battle, unit: usize) -> i32 {
    battle.units[unit].hit_points()
}

#[test]
fn gate_of_hades_withers_creatures_that_death_does_not_touch() -> TestResult {
    let skeletons = 165 /* skeletons */;
    let (mut battle, gate) = battle_with(with_mod()?, "gate_of_hades", skeletons)?;
    battle
        .cast(gate, SpellAim::None, 0)
        .map_err(|e| format!("{e:?}"))?;
    let before = [life_left(&battle, 0), life_left(&battle, 1)];
    for _ in 0..20 {
        battle.gate_of_hades(Side::Attacker);
    }
    assert!(life_left(&battle, 1) < before[1], "the enemy");
    assert_eq!(life_left(&battle, 0), before[0], "the caster's unit");
    Ok(())
}

#[test]
fn wave_of_despair_hurts_the_enemy_units_only() -> TestResult {
    let (mut battle, wave) = battle_with(with_mod()?, "wave_of_despair", 104)?;
    let before = [life_left(&battle, 0), life_left(&battle, 1)];
    battle
        .cast(wave, SpellAim::None, 0)
        .map_err(|e| format!("{e:?}"))?;
    assert!(life_left(&battle, 1) < before[1], "the enemy");
    assert_eq!(life_left(&battle, 0), before[0], "the caster's unit");
    Ok(())
}

#[test]
fn syphon_life_drains_the_unit_it_is_aimed_at() -> TestResult {
    let (mut battle, syphon) = battle_with(with_mod()?, "syphon_life", 104)?;
    let before = life_left(&battle, 1);
    battle
        .cast(syphon, SpellAim::Unit(1), 0)
        .map_err(|e| format!("{e:?}"))?;
    assert!(life_left(&battle, 1) < before);
    Ok(())
}

#[test]
fn aether_binding_makes_dispels_stronger_and_adds_casting_skill() -> TestResult {
    let (mut w, player, _) = home_game()?;
    let binding = added_spell(w.content(), "aether_binding")?;
    w.start_round(3);
    let before = (w.dispel_power(player), w.income(player).split.skill);
    w.scenario_add_global(player, binding);
    let after = (w.dispel_power(player), w.income(player).split.skill);
    assert!(after.0 > before.0, "{before:?} to {after:?}");
    assert!(after.1 > before.1, "{before:?} to {after:?}");
    Ok(())
}

fn cast_paid(w: &mut Table, player: PlayerId, spell: SpellId, target: Target) {
    w.cheat_learn_spell(player, spell);
    w.scenario_casting(player, spell, 0);
    w.apply(Command::ResolveCast { player, target });
}

#[test]
fn divine_order_changes_what_every_wizard_pays() -> TestResult {
    let (mut w, player, _) = home_game()?;
    let order = added_spell(w.content(), "divine_order")?;
    let other = w.wizards()[1];
    let id = |w: &Table, id| added_spell(w.content(), id);
    let (bless, bears) = (id(&w, "bless")?, id(&w, "war_bears")?);
    let cost = |w: &Table, spell, in_battle| w.casting_cost(player, spell, in_battle);
    let before = [
        cost(&w, bless, false),
        cost(&w, bears, false),
        cost(&w, bless, true),
    ];
    w.scenario_add_global(other, order);
    assert!(cost(&w, bless, false) < before[0], "a unit enchantment");
    assert!(cost(&w, bears, false) > before[1], "a summoning");
    assert!(cost(&w, bless, true) > before[2], "a combat cast");
    let once = cost(&w, bears, false);
    w.scenario_add_global(player, order);
    assert!(cost(&w, bears, false) > once, "a second Divine Order adds");
    Ok(())
}

#[test]
fn power_link_takes_power_from_a_cheap_spell_of_another_wizard() -> TestResult {
    let (mut w, player, home) = home_game()?;
    let other = w.wizards()[1];
    let link = added_spell(w.content(), "power_link")?;
    let cheap = added_spell(w.content(), "stream_of_life")?;
    w.scenario_add_global(other, link);
    let mana = |w: &Table| {
        f4x_core::player::view::PlayerView::new(w, other)
            .treasury()
            .mana
    };
    let before = mana(&w);
    cast_paid(&mut w, player, cheap, Target::City(home));
    assert!(mana(&w) > before);
    Ok(())
}

#[test]
fn fairy_ring_answers_a_dear_spell_with_a_creature() -> TestResult {
    let (mut w, player, _) = home_game()?;
    let other = w.wizards()[1];
    let ring = added_spell(w.content(), "fairy_ring")?;
    let bears = added_spell(w.content(), "war_bears")?;
    let dear = added_spell(w.content(), "arch_angel")?;
    let rules = &w.content().rules;
    assert!(rules.spells.get(dear).cost >= rules.config.spell_effects.fairy_ring_cast_cost);
    w.scenario_add_global(other, ring);
    w.cheat_learn_spell(other, bears);
    let units = |w: &Table| w.units().player_units(other).len();
    let before = units(&w);
    let at = w.economy().cities_of(player)[0].1;
    cast_paid(&mut w, player, dear, Target::Tile(at));
    assert!(units(&w) > before);
    Ok(())
}

#[test]
fn seismic_mastery_shows_the_world_feeds_the_nodes_and_shakes_an_enemy() -> TestResult {
    let (mut w, player, _) = home_game()?;
    let other = w.wizards()[1];
    let mastery = added_spell(w.content(), "seismic_mastery")?;
    let dear = added_spell(w.content(), "arch_angel")?;
    assert!(!w.sees_all(player));
    w.declare_war(player, other);
    w.cheat_reveal(player);
    w.cheat_learn_spell(player, mastery);
    w.scenario_casting(player, mastery, 0);
    let events = w.end_player_turn(player);
    let shakes = |e: &Event| matches!(e, Event::SpellReady { .. } | Event::EarthquakeStruck { .. });
    assert!(w.wizard(player).ok_or("a wizard")?.has_global(mastery));
    assert!(!events.iter().any(shakes), "not for itself: {events:?}");
    assert!(w.sees_all(player));
    w.cheat_learn_spell(player, dear);
    w.scenario_casting(player, dear, 0);
    let at = w.economy().cities_of(player)[0].1;
    let events = w.apply(Command::ResolveCast {
        player,
        target: Target::Tile(at),
    });
    let ready = events
        .iter()
        .any(|e| matches!(e, Event::SpellReady { player: p, .. } if *p == player));
    assert!(ready, "{events:?}");
    let target = w.economy().cities_of(other)[0].0;
    let events = w.apply(Command::ResolveCast {
        player,
        target: Target::City(target),
    });
    let shaken = events
        .iter()
        .any(|e| matches!(e, Event::EarthquakeStruck { city, .. } if *city == target));
    assert!(shaken, "{events:?}");
    Ok(())
}

#[test]
fn altar_of_peace_gives_research_more_of_it_among_friends() -> TestResult {
    let (mut w, player, home) = home_game()?;
    let altar = added_spell(w.content(), "altar_of_peace")?;
    let alone = w.income(player).city_research;
    w.scenario_enchant_city(home, altar, player);
    assert!(w.income(player).city_research > alone);
    let other = w.wizards()[1];
    w.declare_war(player, other);
    let at_war = w.altar_research(player);
    assert!(at_war < w.content().rules.config.spell_effects.altar_of_peace.base);
    Ok(())
}

#[test]
fn uranus_blessing_arms_and_feeds_its_city() -> TestResult {
    let (mut w, player, home) = home_game()?;
    let blessing = added_spell(w.content(), "uranus_blessing")?;
    let tagged = |tag: BuildingTag| {
        w.content()
            .rules
            .buildings
            .iter()
            .find(|(_, b)| b.tags.contains(&tag))
            .map(|(id, _)| id)
            .ok_or("a building carries the tag")
    };
    let tower = tagged(BuildingTag::UranusSkill)?;
    let guild = tagged(BuildingTag::UranusPower)?;
    for b in [tower, guild] {
        w.cheat_add_building(home, b);
    }
    let before = w.blessed_yield(player);
    w.scenario_enchant_city(home, blessing, player);
    let after = w.blessed_yield(player);
    assert!(after.power > before.power, "{before:?} to {after:?}");
    assert!(after.skill > before.skill, "{before:?} to {after:?}");
    Ok(())
}

fn enchanted(
    w: &mut Table,
    player: PlayerId,
    number: u16,
    spell: &str,
) -> Result<(hecs::Entity, SpellId), String> {
    let spell = added_spell(w.content(), spell)?;
    let at = w.economy().cities_of(player)[0].1;
    let made = w.apply(Command::CreateUnit {
        owner: player,
        pos: at,
        unit: UnitId::new(number),
    });
    let unit = made
        .iter()
        .find_map(|e| match e {
            Event::UnitCreated { unit, .. } => Some(*unit),
            _ => None,
        })
        .ok_or("no unit")?;
    Ok((unit, spell))
}

#[test]
fn land_linking_strengthens_a_creature_and_only_moves_a_normal_unit_better() -> TestResult {
    let (mut w, player, _) = home_game()?;
    let (bears, link) = enchanted(&mut w, player, 179 /* war_bears */, "land_linking")?;
    let (men, _) = enchanted(
        &mut w,
        player,
        104, /* high_men_spearmen */
        "land_linking",
    )?;
    let melee = |w: &Table, u| w.units().unit_stat(u, Stat::Melee);
    let before = [melee(&w, bears), melee(&w, men)];
    w.scenario_enchant_unit(bears, link, player);
    w.scenario_enchant_unit(men, link, player);
    assert!(melee(&w, bears) > before[0]);
    assert_eq!(melee(&w, men), before[1]);
    Ok(())
}

#[test]
fn focus_magic_turns_arrows_into_magic_and_gives_a_fighter_a_bolt() -> TestResult {
    let (mut w, player, _) = home_game()?;
    let bolt = w.content().rules.config.spell_effects.focus_magic.bolt;
    let bolt = bolt.ok_or("no bolt")?;
    for number in [
        105, /* high_men_swordsmen */
        41,  /* barbarian_bowmen */
    ] {
        let (unit, focus) = enchanted(&mut w, player, number, "focus_magic")?;
        w.scenario_enchant_unit(unit, focus, player);
        let abilities = w.units().unit_abilities(unit);
        assert!(abilities.contains(&bolt), "{number}: {abilities:?}");
        let least = w.content().rules.config.spell_effects.focus_magic.least;
        let ranged = w.units().unit_stat(unit, Stat::Ranged);
        assert!(ranged >= least, "{number}: {ranged:?}");
    }
    Ok(())
}

#[test]
fn blood_lust_leaves_its_unit_undead() -> TestResult {
    let (mut w, player, _) = home_game()?;
    let (men, lust) = enchanted(
        &mut w,
        player,
        104, /* high_men_spearmen */
        "blood_lust",
    )?;
    w.cheat_learn_spell(player, lust);
    w.scenario_casting(player, lust, 0);
    w.apply(Command::ResolveCast {
        player,
        target: Target::Unit(men),
    });
    assert!(w.units().unit_is_undead(men));
    Ok(())
}

#[test]
fn mystic_surge_makes_its_unit_a_creature_that_nothing_heals() -> TestResult {
    let (mut battle, surge) = battle_with(with_mod()?, "mystic_surge", 104)?;
    let moves = battle.units[0].moves;
    battle
        .cast(surge, SpellAim::Unit(0), 0)
        .map_err(|e| format!("{e:?}"))?;
    assert!(battle.units[0].is_fantastic());
    assert!(battle.units[0].moves > moves);
    assert_eq!(battle.units[0].healable(), 0);
    Ok(())
}

#[test]
fn mystic_surge_draws_no_spell_that_is_switched_off() -> TestResult {
    let shipped = with_mod()?;
    let spells = &shipped.rules.spells;
    let off = spells.off_nums().next().ok_or("no spell is off")?;
    let pool = &shipped.rules.battle.spells.mystic_surge.pool;
    let on = pool.iter().find(|s| !spells.is_off(s.num()));
    let on = *on.ok_or("nothing to draw")?;
    for (spell, laid) in [(on, true), (SpellId::new(off), false)] {
        let mut content = shipped.copy_to_change();
        let numbers = &mut content.rules.battle.spells.mystic_surge;
        numbers.pool = vec![spell; numbers.outcomes as usize];
        let (mut battle, surge) = battle_with(content, "mystic_surge", 104)?;
        battle
            .cast(surge, SpellAim::Unit(0), 0)
            .map_err(|e| format!("{e:?}"))?;
        let has = battle.units[0].enchantments.contains(&spell);
        assert_eq!(has, laid, "{spell:?}");
    }
    Ok(())
}

#[test]
fn apocalypse_strikes_every_enemy() -> TestResult {
    let (mut battle, apocalypse) = battle_with(with_mod()?, "apocalypse", 104)?;
    let events = battle
        .cast(apocalypse, SpellAim::None, 0)
        .map_err(|e| format!("{e:?}"))?;
    let struck = events.events.iter().any(|e| {
        matches!(
            e,
            f4x_battle::battle::BattleEvent::ChaosCalled { unit: 1, .. }
        )
    });
    assert!(struck, "{:?}", events.events);
    Ok(())
}

#[test]
fn supreme_light_lifts_the_creatures_of_life() -> TestResult {
    let angel = 155; /* arch_angel */
    let (mut battle, light) = battle_with(with_mod()?, "supreme_light", angel)?;
    battle.units[0].realm = Some(f4x_def::rules::Realm::Life);
    let before = battle.now(0).ok_or("no unit")?.defense();
    battle
        .cast(light, SpellAim::None, 0)
        .map_err(|e| format!("{e:?}"))?;
    assert!(battle.now(0).ok_or("no unit")?.defense() > before);
    Ok(())
}

fn give_retort(w: &mut Table, player: PlayerId, name: &str) -> TestResult {
    let retort = w
        .content()
        .rules
        .retorts
        .iter()
        .find(|(_, d)| d.id == name)
        .map(|(id, _)| id)
        .ok_or(format!("no retort {name}"))?;
    assert!(w.cheat_set_retort(player, retort, true), "{name}");
    Ok(())
}

#[test]
fn guardian_gives_the_home_city_more_room() -> TestResult {
    let (mut w, player, city) = home_game()?;
    let before = w.economy().city_economy(city).ok_or("no economy")?.max_size;
    give_retort(&mut w, player, "guardian")?;
    let after = w.economy().city_economy(city).ok_or("no economy")?.max_size;
    assert!(after > before, "{before} {after}");
    Ok(())
}

#[test]
fn tactician_and_warlord_are_not_picked_together() -> TestResult {
    let content = with_mod()?;
    let rules = &content.rules;
    let by = |name: &str| {
        rules
            .retorts
            .iter()
            .find(|(_, d)| d.id == name)
            .map(|(id, _)| id)
            .ok_or(format!("no retort {name}"))
    };
    let (tactician, warlord) = (by("tactician")?, by("warlord")?);
    let picked = std::collections::BTreeSet::from([tactician]);
    assert!(f4x_core::wizard::retort_excluded(rules, warlord, &picked));
    let picked = std::collections::BTreeSet::from([warlord]);
    assert!(f4x_core::wizard::retort_excluded(rules, tactician, &picked));
    Ok(())
}

#[test]
fn an_armorers_guild_waits_for_its_year() -> TestResult {
    let (mut w, _, city) = home_game()?;
    let guild = BuildingId::new(3 /* armorers_guild */);
    let needs = w.content().rules.buildings.get(guild).requires.clone();
    for need in needs {
        w.cheat_add_building(city, need);
    }
    assert_eq!(
        w.economy().can_build(city, ProductionItem::Building(guild)),
        Err(ProductionError::TooEarly)
    );
    Ok(())
}

#[test]
fn razing_a_city_brings_fame() -> TestResult {
    let content = with_mod()?;
    let spec = NewGame {
        seed: 5,
        all_ai: true,
        ..NewGame::with_wizards(2)
    };
    let (world, rng) = new_game(&content, &spec)?;
    let mut w = Table::new(world, rng);
    let [player, other] = [w.wizards()[0], w.wizards()[1]];
    let city = w.economy().cities_of(other)[0].0;
    w.declare_war(player, other);
    w.conquer_city(city, player, 0);
    w.cheat_set_citizens(city, 10);
    let before = w.units().fame(player);
    w.apply(Command::RazeCity { player, city });
    assert!(w.units().fame(player) > before);
    Ok(())
}

#[test]
fn a_sleeper_drained_to_death_is_not_raised() -> TestResult {
    let (mut battle, _) = battle_with(with_mod()?, "wave_of_despair", 104)?;
    battle.winner = Some(Side::Attacker);
    battle.units[1].kill();
    battle.units[1].status = Status::Dead;
    battle.units[1].damage_kinds = [0, 100, 0];
    let rules = &battle.content.rules;
    let raised = |u| battle.is_raised_by(u, Some(UnitKind::Normal), false, rules);
    assert!(raised(&battle.units[1]), "awake");
    let mut asleep = battle.units[1].clone();
    asleep.in_stasis = true;
    assert!(!raised(&asleep), "asleep");
    Ok(())
}

#[test]
fn a_raised_unit_does_not_regenerate() -> TestResult {
    let (mut battle, _) = battle_with(
        with_mod()?,
        "wave_of_despair",
        147, /* troll_spearmen */
    )?;
    let content = battle.content.clone();
    let rules = &content.rules;
    assert!(battle.units[1].regenerates(rules));
    battle.units[1].undead = true;
    assert!(!battle.units[1].regenerates(rules));
    Ok(())
}

#[test]
fn a_heros_weapons_beat_weapon_immunity() -> TestResult {
    let (battle, _) = battle_with(with_mod()?, "wave_of_despair", 104)?;
    let rules = &battle.content.rules;
    let mut unit = battle.units[0].clone();
    assert!(!unit.weapons_beat_immunity(rules));
    let mut sheet = unit.sheet().clone();
    sheet.hero = Some(f4x_battle::HeroSheet {
        abilities: Default::default(),
        casting_skill: 0,
        mana_base: 0,
        item_spell_skill: 0,
    });
    unit.set_sheet(sheet);
    assert!(unit.weapons_beat_immunity(rules));
    Ok(())
}

#[test]
fn no_city_is_founded_by_a_pole() -> TestResult {
    let (w, player, _) = home_game()?;
    let mut at = w.economy().cities_of(player)[0].1;
    at.y = 0;
    assert_eq!(w.can_found_city(at), Err(FoundCityError::Polar));
    Ok(())
}

#[test]
fn exaltation_gives_an_unhurt_unit_more_life() -> TestResult {
    let (mut battle, spell) = battle_with(with_mod()?, "exaltation", 104)?;
    let before = life_left(&battle, 0);
    battle
        .cast(spell, SpellAim::Unit(0), 0)
        .map_err(|e| format!("{e:?}"))?;
    assert!(life_left(&battle, 0) > before);
    Ok(())
}

#[test]
fn counter_magic_and_life_drain_take_no_extra_mana() -> TestResult {
    let content = with_mod()?;
    for (number, id) in [(47, "counter_magic"), (166, "life_drain")] {
        let spell = SpellId::new(number);
        let def = content.rules.spells.get(spell);
        assert_eq!(def.id, id);
        let kind = SpellType::of(spell, def).ok_or(id)?;
        assert!(!kind.takes_extra_mana(&content.rules.battle), "{id}");
    }
    Ok(())
}

#[test]
fn a_tacticians_summoned_unit_gets_the_bonus() -> TestResult {
    let (mut battle, _) = battle_with(with_mod()?, "exaltation", 104)?;
    let tactician = battle
        .content
        .rules
        .retorts
        .iter()
        .find(|(_, d)| d.id == "tactician")
        .map(|(id, _)| id)
        .ok_or("no tactician")?;
    let unit = battle.units[0].clone();
    let plain = battle.add_summoned(Side::Attacker, unit.clone(), unit.cell);
    battle.wizards[0].retorts.push(tactician);
    let drilled = battle.add_summoned(Side::Attacker, unit.clone(), unit.cell);
    let defense = |i: usize| battle.units[i].sheet().modifiers.len();
    assert!(defense(drilled) > defense(plain));
    Ok(())
}

#[test]
fn every_help_topic_the_mods_spells_and_retorts_name_has_a_text() -> TestResult {
    let content = with_mod()?;
    let lang = shipped_dir().join("../../f4x-lang/content");
    let client = shipped_dir().join("../../f4x-client/content");
    let own = mods_dir().join("caster_of_magic");
    let help = load_help(&[own.as_path(), lang.as_path(), client.as_path()], "en")?;
    let told: std::collections::BTreeSet<u16> = help.topics.iter().map(|t| t.index).collect();
    let spells = content.rules.spells.defs().iter().filter_map(|d| d.help);
    let retorts = content.rules.retorts.defs().iter().filter_map(|d| d.help);
    for index in spells.chain(retorts) {
        assert!(told.contains(&index), "topic {index}");
    }
    Ok(())
}

#[test]
fn a_wizard_is_made_with_no_more_retorts_than_the_mod_allows() -> TestResult {
    let (w, _, _) = home_game()?;
    let rules = &w.content().rules.config.wizard;
    let retorts = w.content().rules.retorts.iter().map(|(id, _)| id);
    let build = WizardBuild {
        retorts: retorts.take(rules.max_chosen_retorts + 1).collect(),
        ..w.preset_build(0).ok_or("no ready-made wizard")?
    };
    let build = WizardBuild {
        preset: false,
        ..build
    };
    assert_eq!(
        w.check_wizard_build(&build),
        Err(BuildError::TooManyRetorts)
    );
    Ok(())
}

#[test]
fn every_ready_made_wizard_of_the_mod_is_a_legal_build() -> TestResult {
    let (w, _, _) = home_game()?;
    for wizard in w.content().rules.wizards.defs() {
        let build = WizardBuild {
            preset: false,
            ..w.preset_build(wizard.num).ok_or("no build")?
        };
        assert_eq!(w.check_wizard_build(&build), Ok(()), "{}", wizard.id);
    }
    Ok(())
}

#[test]
fn holy_arms_ends_the_holy_weapons_it_replaces() -> TestResult {
    let (mut w, player, _) = home_game()?;
    let (men, weapon) = enchanted(
        &mut w,
        player,
        104, /* high_men_spearmen */
        "holy_weapon",
    )?;
    let arms = added_spell(w.content(), "holy_arms")?;
    w.scenario_enchant_unit(men, weapon, player);
    let held = |w: &Table| {
        w.units()
            .unit_enchantments(men)
            .iter()
            .any(|&(s, _)| s == weapon)
    };
    assert!(held(&w));
    w.scenario_add_global(player, arms);
    assert!(!held(&w));
    Ok(())
}

#[test]
fn drained_mana_becomes_the_casters_skill() -> TestResult {
    let (mut w, player, _) = home_game()?;
    let other = w.wizards()[1];
    let drain = added_spell(w.content(), "drain_power")?;
    w.treasury_mut(other).ok_or("a treasury")?.mana = HalfInt::from_int(1000);
    let skill = |w: &Table| w.wizard(player).map_or(0, |m| m.skill_points());
    let before = skill(&w);
    w.declare_war(player, other);
    cast_paid(&mut w, player, drain, Target::Player(other));
    assert!(skill(&w) > before);
    Ok(())
}

#[test]
fn a_bound_spell_is_copied_and_the_next_binding_waits() -> TestResult {
    let (mut w, player, _) = home_game()?;
    let other = w.wizards()[1];
    let link = added_spell(w.content(), "power_link")?;
    let binding = added_spell(w.content(), "spell_binding")?;
    w.scenario_add_global(other, link);
    let held = w
        .spells()
        .on(f4x_core::spell::instance::SpellTarget::Global)[0];
    assert!(!w.binding_recharges(player));
    cast_paid(&mut w, player, binding, Target::Spell(held));
    assert!(w.wizard(player).is_some_and(|m| m.knows(link)));
    assert!(w.has_global(other, link), "its owner keeps it");
    assert!(w.binding_recharges(player));
    Ok(())
}

#[test]
fn blessed_and_lifted_defenders() -> TestResult {
    let (mut battle, _) = battle_with(with_mod()?, "gate_of_hades", 104)?;
    let before: Vec<(i32, i32)> = battle
        .units
        .iter()
        .map(|u| (u.own_melee, u.own_defense))
        .collect();
    let ground = GroundFacts {
        ore: None,
        volcano: false,
        corrupted: false,
        frozen: false,
        frozen_by_owner: false,
        climate: 1,
        terrain: None,
        feature: None,
        roads: [false; 9],
        rivers: [false; 9],
        enchanted_roads: false,
        city: Some(CityFacts {
            population: 1,
            walled: false,
            fortress: true,
            flying_fortress: true,
            house_type: 0,
            wall_of_fire: false,
            wall_of_darkness: false,
            warded_realms: Vec::new(),
            wards: Vec::new(),
            cloud_of_shadow: None,
            heavenly_light: None,
            counter_magic: 0,
            curses: Vec::new(),
            defenders_cast: None,
            siege_fields: Vec::new(),
            cover: Vec::new(),
            ground: Vec::new(),
        }),
        node_aura: None,
        node_site: None,
        guarded_node: true,
    };
    battle.bless_the_ground(&ground);
    let defender = &battle.units[1];
    assert!(defender.own_melee > before[1].0);
    assert!(defender.own_defense > before[1].1);
    assert!(!defender.on_the_ground(), "it flies");
    assert_eq!(battle.units[0].own_melee, before[0].0, "the attacker");
    assert!(battle.units[0].on_the_ground());
    Ok(())
}

#[test]
fn fairy_ring_of_a_wizard_of_little_skill_brings_an_uncommon_creature_before_a_common_one(
) -> TestResult {
    let (mut w, player, _) = home_game()?;
    let other = w.wizards()[1];
    let ring = added_spell(w.content(), "fairy_ring")?;
    let dear = added_spell(w.content(), "arch_angel")?;
    let uncommon = added_spell(w.content(), "cockatrices")?;
    let common = added_spell(w.content(), "war_bears")?;
    w.scenario_add_global(other, ring);
    w.cheat_learn_spell(other, common);
    w.cheat_learn_spell(other, uncommon);
    w.scenario_set_casting_skill(other, 1);
    let rarity = |w: &Table, s| w.content().rules.spells.get(s).rarity;
    assert!(rarity(&w, common) < rarity(&w, uncommon));
    let before: Vec<_> = w.units().player_units(other);
    let at = w.economy().cities_of(player)[0].1;
    cast_paid(&mut w, player, dear, Target::Tile(at));
    let new: Vec<_> = w
        .units()
        .player_units(other)
        .into_iter()
        .filter(|u| !before.contains(u))
        .collect();
    let came = w.units().unit_kind_id(new[0]).ok_or("no creature")?;
    let summoned_by = |w: &Table, s| {
        w.content()
            .rules
            .spells
            .get(s)
            .effects
            .iter()
            .any(|r| matches!(r.effect, Effect::Summon { unit, .. } if unit == came))
    };
    let known = w.wizard(other).ok_or("a wizard")?.known();
    let from = known
        .into_iter()
        .find(|&s| summoned_by(&w, s))
        .ok_or("no spell summons it")?;
    assert_eq!(rarity(&w, from), rarity(&w, uncommon));
    Ok(())
}

fn cut(w: &Table, player: PlayerId, spell: &str) -> Result<i32, String> {
    let spell = added_spell(w.content(), spell)?;
    let rules = &w.content().rules;
    let magic = w.wizard(player).ok_or("a wizard")?;
    Ok(magic.cost_reduction(rules, rules.spells.get(spell), false))
}

#[test]
fn a_conjurers_cut_takes_its_share_of_what_the_books_leave() -> TestResult {
    let (mut w, player, _) = home_game()?;
    let content = w.content().clone();
    let rules = &content.rules;
    let books = w.settings().wizards.max_books_per_realm;
    for retort in w.wizard(player).ok_or("a wizard")?.retorts() {
        assert!(w.cheat_set_retort(player, retort, false));
    }
    assert!(w.cheat_set_books(player, f4x_def::rules::Realm::Nature, books));
    let from_books = cut(&w, player, "war_bears")?;
    give_retort(&mut w, player, "conjurer")?;
    let both = cut(&w, player, "war_bears")?;
    assert!(w.cheat_set_books(player, f4x_def::rules::Realm::Nature, 1));
    let alone = cut(&w, player, "war_bears")?;
    assert!(
        from_books > 0 && alone > 0,
        "{rules:?}",
        rules = rules.config.wizard
    );
    assert!(
        both > from_books.max(alone) && both < from_books + alone,
        "{both}"
    );
    Ok(())
}

#[test]
fn an_artificers_two_cuts_do_not_both_take_from_making_items() -> TestResult {
    let (mut w, player, _) = home_game()?;
    for retort in w.wizard(player).ok_or("a wizard")?.retorts() {
        assert!(w.cheat_set_retort(player, retort, false));
    }
    give_retort(&mut w, player, "artificer")?;
    let making = cut(&w, player, "create_artifact")?;
    let arcane = cut(&w, player, "summon_hero")?;
    assert_eq!(making, cut(&w, player, "enchant_item")?);
    assert!(arcane > 0 && making < 100 - (100 - making) * (100 - arcane) / 100);
    assert!(making > arcane);
    Ok(())
}

#[test]
fn a_specialists_realm_is_the_one_the_wizard_started_with() -> TestResult {
    let (mut w, player, _) = home_game()?;
    for retort in w.wizard(player).ok_or("a wizard")?.retorts() {
        assert!(w.cheat_set_retort(player, retort, false));
    }
    give_retort(&mut w, player, "specialist")?;
    let started = w
        .wizard(player)
        .and_then(|m| m.starting_primary_realm())
        .ok_or("no primary realm")?;
    let library = |realm| {
        w.content()
            .rules
            .spells
            .iter()
            .find(|(_, d)| d.realm == realm)
            .map(|(_, d)| d.id.clone())
            .ok_or("no spell of the realm")
    };
    let own = library(started)?;
    let other_realm = f4x_def::rules::Realm::ALL
        .into_iter()
        .find(|&r| r != started && r != f4x_def::rules::Realm::Arcane)
        .ok_or("one realm")?;
    let other = library(other_realm)?;
    let books = w.settings().wizards.max_books_per_realm;
    assert!(w.cheat_set_books(player, started, 1));
    let before = cut(&w, player, &own)?;
    assert!(before > 0);
    assert!(w.cheat_set_books(player, other_realm, books.min(7)));
    assert_eq!(cut(&w, player, &own)?, before);
    assert_eq!(cut(&w, player, &other)?, 0);
    Ok(())
}

#[test]
fn guardian_reaches_a_unit_summoned_to_defend_its_own_city() -> TestResult {
    let (mut battle, _) = battle_with(with_mod()?, "exaltation", 104)?;
    let guardian = battle
        .content
        .rules
        .retorts
        .iter()
        .find(|(_, d)| d.id == "guardian")
        .map(|(id, _)| id)
        .ok_or("no guardian")?;
    let unit = battle.units[0].clone();
    for side in [Side::Attacker, Side::Defender] {
        battle.wizards[side.index()].retorts.push(guardian);
    }
    let changed = |battle: &mut f4x_battle::battle::Battle, side| {
        let id = battle.add_summoned(side, unit.clone(), unit.cell);
        battle.units[id].sheet().modifiers.len()
    };
    let away = changed(&mut battle, Side::Defender);
    battle.wizards[Side::Defender.index()].at_home = true;
    assert!(changed(&mut battle, Side::Defender) > away);
    assert_eq!(changed(&mut battle, Side::Attacker), away);
    Ok(())
}

#[test]
fn the_heroes_waiting_for_a_famous_wizard_gain_levels() -> TestResult {
    let (mut w, player, _) = home_game()?;
    give_retort(&mut w, player, "famous")?;
    let gains = |w: &Table| w.wizard(player).map(|m| m.hero_gains()).unwrap_or_default();
    for round in 1..=200 {
        w.start_player_turn(player, round);
    }
    let gained = gains(&w);
    // A level costs a famous wizard nothing, so it shows on the hero who joins and not in the price.
    let (mut fresh, other, _) = home_game()?;
    give_retort(&mut fresh, other, "famous")?;
    let &(kind, _) = gained.first().ok_or("nobody gained a level")?;
    let joined = |w: &mut Table, player| -> Result<u32, String> {
        let hero = w.cheat_hire_hero(player, kind, None)?;
        Ok(w.units().hero_xp(hero))
    };
    let (later, at_once) = (joined(&mut w, player)?, joined(&mut fresh, other)?);
    assert!(later > at_once, "{gained:?}: {at_once} {later}");
    Ok(())
}

#[test]
fn a_runemasters_library_holds_more_global_enchantments() -> TestResult {
    let content = with_mod()?;
    let globals = |retort: &str| -> Result<usize, Box<dyn std::error::Error>> {
        let mut total = 0;
        for seed in 1..=20 {
            let spec = NewGame {
                seed,
                all_ai: true,
                ..NewGame::with_wizards(2)
            };
            let (world, rng) = new_game(&content, &spec)?;
            let mut w = Table::new(world, rng);
            let player = w.wizards()[0];
            let content = w.content().clone();
            let rules = &content.rules;
            let id = rules
                .retorts
                .iter()
                .find(|(_, d)| d.id == retort)
                .map(|(id, _)| id)
                .ok_or("no retort")?;
            w.init_wizard(player, &[(f4x_def::rules::Realm::Life, 6)], &[id], None)
                .map_err(|e| format!("{e:?}"))?;
            let magic = w.wizard(player).ok_or("a wizard")?;
            total += magic
                .known()
                .into_iter()
                .chain(magic.researchable())
                .filter(|&s| {
                    let def = rules.spells.get(s);
                    def.realm == f4x_def::rules::Realm::Life
                        && def.effects.iter().any(|r| {
                            matches!(&r.effect, Effect::Custom { name, .. } if name == "global_effect")
                        })
                })
                .count();
        }
        Ok(total)
    };
    let (with, without) = (globals("runemaster")?, globals("alchemy")?);
    assert!(with > without, "{with} {without}");
    Ok(())
}

#[test]
fn housing_helps_a_young_city_more_than_a_grown_one() -> TestResult {
    let (mut w, _, city) = home_game()?;
    let gain = |w: &mut Table, citizens: u32| -> Result<i32, &str> {
        w.scenario_set_citizens(city, citizens);
        let farmers = w.economy().city_min_farmers(city);
        w.apply(Command::SetFarmers { city, farmers });
        let growth = |w: &mut Table, item| {
            w.apply(Command::SetProduction { city, item });
            w.economy().city_economy(city).map(|e| e.growth_tens)
        };
        let other = growth(w, ProductionItem::TradeGoods).ok_or("no economy")?;
        let housing = growth(w, ProductionItem::Housing).ok_or("no economy")?;
        Ok(housing - other)
    };
    let full = w.economy().city_economy(city).ok_or("no economy")?.max_size;
    let young = gain(&mut w, 2)?;
    let grown = gain(&mut w, full - 1)?;
    assert!(young > grown, "{young} {grown}");
    Ok(())
}

#[test]
fn a_granary_raises_the_size_limit_and_a_farmers_market_only_feeds() -> TestResult {
    let (mut w, _, city) = home_game()?;
    let building = |w: &Table, id: &str| {
        w.content()
            .rules
            .buildings
            .iter()
            .find(|(_, d)| d.id == id)
            .map(|(b, _)| b)
            .ok_or("no such building")
    };
    let granary = building(&w, "granary")?;
    let market = building(&w, "farmers_market")?;
    let economy = |w: &Table| w.economy().city_economy(city).ok_or("no economy");

    w.scenario_set_building(city, market, false);
    w.scenario_set_building(city, granary, false);
    let bare = economy(&w)?;
    w.scenario_set_building(city, granary, true);
    let stored = economy(&w)?;
    assert!(stored.max_size > bare.max_size);
    w.scenario_set_building(city, market, true);
    let fed = economy(&w)?;
    assert_eq!(fed.max_size, stored.max_size);
    assert!(fed.food > stored.food);
    Ok(())
}

fn heals_in_a_turn(given: &[&str]) -> Result<i32, Box<dyn std::error::Error>> {
    let (mut battle, _) = battle_with(
        with_mod()?,
        "wave_of_despair",
        147, /* troll_spearmen */
    )?;
    for &id in given {
        let ability = battle
            .content
            .rules
            .abilities
            .iter()
            .find(|(_, d)| d.id == id)
            .map(|(a, _)| a)
            .ok_or("no such ability")?;
        battle.units[1].grant(ability);
    }
    let front = battle.units[1].max_hit_points() / battle.units[1].figures as i32 - 1;
    battle.units[1].set_front_damage(front);
    let before = life_left(&battle, 1);
    battle.regenerate(1);
    Ok(life_left(&battle, 1) - before)
}

#[test]
fn a_regenerating_unit_heals_the_most_of_its_own_amounts() -> TestResult {
    let content = with_mod()?;
    let amount = |id: &str| {
        content
            .rules
            .abilities
            .iter()
            .find(|(_, d)| d.id == id)
            .and_then(|(_, d)| d.regeneration_heals)
            .ok_or("no amount")
    };
    assert_eq!(
        heals_in_a_turn(&["regeneration", "regeneration_1"])?,
        amount("regeneration_1")?
    );
    assert_eq!(
        heals_in_a_turn(&["regeneration", "regeneration_1", "regeneration_2"])?,
        amount("regeneration_2")?
    );
    assert_eq!(heals_in_a_turn(&["regeneration", "regeneration_0"])?, 0);
    Ok(())
}

#[test]
fn a_side_that_could_save_nothing_by_fleeing_fights_on() {
    let content = with_mod().expect("the mod loads");
    let weak = 111; // high_men_settlers
    let strong = 189; // great_wyrm
    let mut battle = battle_of(
        &[(weak, (3, 5)), (weak, (3, 6))],
        &[(strong, (10, 5)), (strong, (10, 6))],
        1,
    );
    for unit in &mut battle.units {
        unit.bind(&content);
    }
    battle.content = ContentRef::new(content);
    let mut paced = |ours: i32, theirs: i32| {
        for unit in &mut battle.units {
            let mut sheet = unit.sheet().clone();
            sheet.overland_moves = if unit.side == Side::Attacker {
                ours
            } else {
                theirs
            };
            unit.set_sheet(sheet);
        }
        retreat(&battle)
    };
    assert_eq!(paced(1, 3), None);
    assert_eq!(paced(3, 3), Some(BattleCommand::Flee));
}

#[test]
fn an_ore_that_arms_recruits_arms_them_where_the_city_can_work_it() -> TestResult {
    let content = with_mod()?;
    let ores: Vec<_> = content
        .features
        .defs()
        .iter()
        .filter_map(|f| Some((f.num, f.city.recruit_ability?)))
        .collect();
    for (num, ability) in ores {
        let (mut w, player, city) = home_game()?;
        let at = w.economy().cities_of(player)[0].1;
        let ore = w.content().features.id_numbered(num).ok_or("no ore")?;
        let mut map = w.map().ok_or("no map")?.clone();
        for (p, _) in w.economy().city_area(at) {
            map.plane_mut(p.plane).set_mineral(p.x, p.y, Some(ore));
        }
        w.set_map(map);
        for building in w.content().rules.buildings.defs().to_vec() {
            w.scenario_set_building(city, BuildingId::new(building.num), true);
        }
        let Some(item) = (w.content().rules.units.defs().iter())
            .map(|d| ProductionItem::Unit(UnitId::new(d.num)))
            .find(|&i| w.economy().can_build(city, i).is_ok())
        else {
            continue;
        };
        w.apply(Command::SetProduction { city, item });
        let before = w.units().units_at(at);
        let mut game = Game::new(w.world, w.rng);
        let mut new = None;
        for _ in 0..200 {
            game.play_round();
            new = (game.units().units_at(at).into_iter()).find(|u| !before.contains(u));
            if new.is_some() {
                break;
            }
        }
        let new = new.ok_or("nothing was trained")?;
        let armed = game.units().unit_weapon_quality(new) > 0;
        let has = game
            .units()
            .unit_abilities(new)
            .contains(&Ability::new(ability));
        assert_eq!(has, armed, "ore {num}");
    }
    Ok(())
}

#[test]
fn a_magic_ranged_bonus_strengthens_only_a_magical_ranged_attack() -> TestResult {
    let (mut w, player, _) = home_game()?;
    let at = w.economy().cities_of(player)[0].1;
    let abilities: Vec<_> = (w.content().rules.abilities.defs().iter())
        .filter(|a| a.magic_ranged_bonus != 0)
        .map(|a| (Ability::new(a.num), a.magic_ranged_bonus))
        .collect();
    let units: Vec<_> = (w.content().rules.units.defs().iter())
        .filter(|d| d.kind == UnitKind::Normal)
        .map(|d| UnitId::new(d.num))
        .collect();
    for &(ability, bonus) in &abilities {
        let own = w.content().rules.abilities.get(ability).effects.clone();
        let flat: i32 = own
            .iter()
            .filter_map(|r| match r.effect {
                Effect::Modify {
                    stat: Stat::Ranged,
                    value,
                    ..
                } => Some(value.floor()),
                _ => None,
            })
            .sum();
        for &kind in &units {
            let made = w.apply(Command::CreateUnit {
                owner: player,
                pos: at,
                unit: kind,
            });
            let Some(unit) = made.iter().find_map(|e| match e {
                Event::UnitCreated { unit, .. } => Some(*unit),
                _ => None,
            }) else {
                continue;
            };
            if !w.units().unit_abilities(unit).contains(&ability) {
                let magic = ranged_kind_of(&w.units().unit_abilities(unit), &w.content().rules)
                    == RangedKind::Magic;
                let bare = w.units().unit_stat(unit, Stat::Ranged);
                w.grant_temp_ability(Target::Unit(unit), ability);
                let gained = w.units().unit_stat(unit, Stat::Ranged) - bare;
                let expected = flat + if magic { bonus } else { 0 };
                assert_eq!(gained, expected, "unit {}", kind.num());
            }
            w.scenario_remove_unit(unit);
        }
    }
    Ok(())
}

fn city_of_race(w: &mut Table, player: PlayerId, race: u16) -> Result<hecs::Entity, String> {
    let mut at = w.economy().cities_of(player)[0].1;
    at.x = (at.x + 6) % w.map().ok_or("no map")?.width();
    Ok(w.scenario_found_city(player, at, "Test", Some(RaceId::new(race)), 8))
}

fn line(w: &Table, city: hecs::Entity, resource: Resource, item: Item) -> Result<HalfInt, String> {
    let breakdown = w
        .economy()
        .city_breakdown(city, resource)
        .ok_or("no breakdown")?;
    Ok(breakdown
        .lines
        .iter()
        .filter(|l| l.item == item)
        .map(|l| l.amount)
        .sum())
}

#[test]
fn a_city_pays_taxes_and_studies_as_its_race_and_the_rate_say() -> TestResult {
    let (mut w, player, _) = home_game()?;
    let races = w.content().rules.races.defs().to_vec();
    let quarters = w.content().rules.config.tax_gold_quarters.clone();
    for race in races {
        let city = city_of_race(&mut w, player, race.num)?;
        for (rate, &quarters) in (0u8..).zip(&quarters) {
            w.apply(Command::SetTaxRate { player, rate });
            let economy = w.economy().city_economy(city).ok_or("no economy")?;
            let taxes = HalfInt::HALF * ((economy.figures - economy.rebels) * quarters / 2) as i32;
            let collected = taxes.scaled(i64::from(race.tax_percent()), 100);
            assert_eq!(line(&w, city, Resource::Gold, Item::Taxes)?, taxes);
            assert_eq!(
                line(&w, city, Resource::Gold, Item::Dwarves)?,
                collected - taxes,
                "{}",
                race.id
            );
            assert_eq!(
                line(&w, city, Resource::Research, Item::Citizens)?,
                HalfInt::from_int(race.research_per_citizen * economy.figures as i32),
                "{}",
                race.id
            );
        }
    }
    Ok(())
}

#[test]
fn a_building_adds_its_fame_and_casting_skill_to_its_wizard() -> TestResult {
    let (mut w, player, city) = home_game()?;
    for building in w.content().rules.buildings.defs().to_vec() {
        let sum = |wanted: Stat| -> i32 {
            (building.effects.iter())
                .filter_map(|r| match r.effect {
                    Effect::Modify { stat, value, .. } if stat == wanted => Some(value.floor()),
                    _ => None,
                })
                .sum()
        };
        let id = BuildingId::new(building.num);
        let of = |w: &Table| {
            (
                w.units().fame(player),
                w.overland_building_skill(player),
                w.combat_casting_skill(player),
            )
        };
        w.scenario_set_building(city, id, false);
        let without = of(&w);
        w.scenario_set_building(city, id, true);
        let with = of(&w);
        assert_eq!(with.0 - without.0, sum(Stat::Fame), "{}", building.id);
        assert_eq!(
            with.1 - without.1,
            sum(Stat::OverlandSkill) + sum(Stat::CastingSkill),
            "{}",
            building.id
        );
        if sum(Stat::CombatSkillPool) == 0 {
            assert_eq!(
                with.2 - without.2,
                sum(Stat::CastingSkill),
                "{}",
                building.id
            );
        }
        w.scenario_set_building(city, id, false);
    }
    Ok(())
}

#[test]
fn a_first_feeling_is_the_books_two_wizards_share_less_how_far_apart_their_alignments_are(
) -> TestResult {
    let content = with_mod()?;
    let spec = NewGame {
        seed: 7,
        all_ai: true,
        ..NewGame::with_wizards(5)
    };
    let (world, rng) = new_game(&content, &spec)?;
    let w = Table::new(world, rng);
    let players = w.wizards();
    for &me in players.iter() {
        let view = PlayerView::new(&w, me);
        let k = &f4x_ai::setting::of(view.content()).strategy.opinion;
        assert!(k.start_alignment_weight > 0, "the mod weighs alignments");
        let books = |p, r| view.mirror(p).map_or(0, |m| m.books_in(r));
        let alignment = |p| {
            books(p, Realm::Nature) + books(p, Realm::Life)
                - books(p, Realm::Chaos)
                - books(p, Realm::Death)
        };
        for &other in players.iter().filter(|&&o| o != me) {
            let shared: i32 = [
                Realm::Nature,
                Realm::Sorcery,
                Realm::Chaos,
                Realm::Life,
                Realm::Death,
            ]
            .iter()
            .map(|&r| books(me, r).min(books(other, r)))
            .sum();
            let apart = (alignment(me) - alignment(other)).abs() - k.start_alignment_free;
            let expected =
                (shared * k.shared_book - apart * k.start_alignment_weight).max(-k.start_floor);
            assert_eq!(
                Ai::new(me).feeling(&view, other),
                expected,
                "{me:?} {other:?}"
            );
        }
    }
    Ok(())
}
