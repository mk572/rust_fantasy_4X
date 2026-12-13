//! The rules the Caster of Magic mod switches on through its ability rows (`abilities.ron`): an
//! invisible unit is missed by chance instead of being harder to hit by distance, and an Armsmaster
//! trains the other heroes of its square too, First Strike is capped and an easy step costs a whole move.

use std::sync::Arc;

use f4x_battle::battle::content_ref::ContentRef;
use f4x_battle::testutil::face_to_face;
use f4x_core::hero::{kind, Tier};
use f4x_core::rules::{Ability, MovementType, UnitId, UnitKind};
use f4x_core::world::rng::GameRng;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event};
use f4x_def::content::Content;
use f4x_def::half_int::HalfInt;
use f4x_def::load::load_content_layers;
use f4x_def::modding::{ModList, Part, GAME_VERSION};
use f4x_def::testdir::{mods_dir, shipped_dir};
use f4x_newgame::setup::{new_game, NewGame};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn with_mod() -> Result<Content, Box<dyn std::error::Error>> {
    let list = ModList::load(&[mods_dir().join("caster_of_magic")], GAME_VERSION)?;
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
fn an_invisible_unit_is_missed_by_chance_and_no_longer_by_distance() -> TestResult {
    let invisibility = Ability::new(33 /* invisibility */);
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
    battle.content = ContentRef::new(Arc::new(content));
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
    let rules = w.content().rules.clone();
    let names = w.names().clone();

    let hero = |w: &mut Table, k: usize, armsmaster: Tier| {
        let mut h = kind::roll_one(
            &mut GameRng::new(1),
            &rules,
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
    // A Non-Corporeal unit has its own ability; Pathfinding is shared by the stack.
    let walkers = [
        (49 /* non_corporeal */, false),
        (31 /* illusion_immunity: any such walker */, true),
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
fn a_settler_that_settles_is_a_city_and_a_unit_of_swordsmen() -> TestResult {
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
    assert!(w.economy().city_at(site).is_some(), "{events:?}");
    let there: Vec<_> = w
        .units()
        .units_at(site)
        .into_iter()
        .filter_map(|u| w.units().unit_def(u).map(|d| d.num))
        .collect();
    assert_eq!(there, settler.1.into_iter().collect::<Vec<_>>());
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
    let primal = Ability::new(130 /* primal_force */);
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
