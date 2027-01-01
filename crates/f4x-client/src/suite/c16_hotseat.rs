//! Class 16 (`docs/f4x-client-test-design.md`): several humans at one screen.

use super::support::{app, finite, frame, OPENERS};
use crate::create_screen::CreateState;
use crate::gfx::{headless, Draw};
use crate::input::Input;
use crate::modal::kind;
use crate::view::{App, Screen};
use f4x_core::diplomacy::{DiplomacyCommand, ProposalKind, Treaty};
use f4x_core::map::Position;
use f4x_core::player::PlayerId;
use f4x_core::world::Command;
use macroquad::prelude::KeyCode;

/// A new game of so many people, made on the screens for it. The first has not sat down yet.
fn hotseat(people: u8) -> App {
    let mut app = app();
    app.options.opponents = app.options.opponents.max(people);
    app.options.people = people;
    let defs = app.game.content().rules.wizards.defs();
    let presets: Vec<u16> = defs.iter().map(|d| d.num).collect();
    let races = app.game.content().rules.races.defs().to_vec();
    let myrran = app.game.content().rules.config.targets.myrran_retort;
    let mut state = CreateState::empty();
    for (k, &num) in presets.iter().take(people.into()).enumerate() {
        assert_eq!(state.humans.len(), k);
        state.pick_preset(&mut app, Some(num));
        state.build.banner = Some(k as u8);
        let myrror = state.build.retorts.contains(&myrran);
        let race = races.iter().find(|r| r.myrror == myrror).expect("a race");
        app.race = f4x_core::rules::RaceId::new(race.num);
        state.confirm_banner(&mut app);
        assert_eq!(state.warn, None);
    }
    headless::take_draws();
    app
}

fn sit(app: &mut App) -> PlayerId {
    let to = app.hand_over.expect("the screen waits for somebody");
    frame(app, &Input::key(KeyCode::Enter));
    assert_eq!((app.hand_over, app.me), (None, to));
    app.modals = Default::default();
    to
}

/// Ends the turn of the one at the screen and has the next one sit down, whatever the computers do between.
fn pass(app: &mut App) -> PlayerId {
    app.end_turn();
    let next = sit(app);
    for _ in 0..50 {
        if app.turn_events.is_none() {
            app.modals = Default::default();
            return next;
        }
        app.modals = Default::default();
        if app.next_defence().is_some() {
            let attack = app.next_defence().expect("an attack");
            app.run_auto_battle(attack, None);
        }
        app.resume_turn();
        if app.hand_over.is_some() {
            sit(app);
        }
    }
    panic!("the turn never came round");
}

fn two() -> (App, PlayerId, PlayerId) {
    let mut app = hotseat(2);
    let first = sit(&mut app);
    let &[a, b] = app.game.humans().as_slice() else {
        panic!("two people");
    };
    assert_eq!(first, a);
    (app, a, b)
}

/// Gives each of two a unit beside the other's, and returns the two.
fn face_off(app: &mut App, a: PlayerId, b: PlayerId) -> (hecs::Entity, hecs::Entity) {
    let units = app.game.units();
    let of = units.player_units(a)[0];
    let kind = units.unit_kind_id(of).expect("a kind");
    let map = app.game.map().expect("a map");
    let free = |p: Position| {
        let economy = app.game.economy();
        let class = economy.terrain_class_at(p);
        app.game.units().units_at(p).is_empty()
            && economy.city_at(p).is_none()
            && class == Some(f4x_core::map::terrain::TerrainClass::Grassland)
    };
    let plane = units.unit_position(of).expect("a square").plane;
    let (here, there) = (1..map.height() - 1)
        .flat_map(|y| (1..map.width() - 1).map(move |x| Position { plane, x, y }))
        .map(|p| (p, Position { x: p.x + 1, ..p }))
        .find(|&(p, q)| free(p) && free(q))
        .expect("two squares of grassland");
    let world = app.game.world_mut();
    (
        world.spawn_unit(a, here, kind),
        world.spawn_unit(b, there, kind),
    )
}

fn attack(app: &mut App, attacker: hecs::Entity, defender: hecs::Entity) {
    app.begin_battle(Command::BeginBattle {
        attackers: vec![attacker],
        defenders: vec![defender],
    });
}

fn texts(draws: &[Draw]) -> Vec<String> {
    let text = |d: &Draw| match d {
        Draw::Text { text, .. } => Some(text.clone()),
        _ => None,
    };
    draws.iter().filter_map(text).collect()
}

#[test]
fn each_person_makes_a_wizard_and_sits_down_to_it() {
    for people in 1..=3 {
        let mut app = hotseat(people);
        assert_eq!(app.game.humans().len(), usize::from(people));
        assert!(matches!(app.screen, Screen::Map));
        assert_eq!(app.is_hotseat(), people > 1);
        assert_eq!(app.hand_over.is_some(), people > 1);
        if people > 1 {
            sit(&mut app);
        }
        let taken: Vec<PlayerId> = (0..people)
            .map(|_| {
                let me = app.me;
                if people > 1 {
                    pass(&mut app);
                }
                me
            })
            .collect();
        assert_eq!(taken, app.game.humans(), "in turn");
    }
}

#[test]
fn a_banner_is_taken_once() {
    let mut app = app();
    app.options.people = 2;
    let num = app.game.content().rules.wizards.defs()[0].num;
    let mut state = CreateState::empty();
    for taken in [false, true] {
        state.pick_preset(&mut app, Some(num));
        state.build.banner = Some(0);
        state.confirm_banner(&mut app);
        assert_eq!(state.warn.is_some(), taken);
        assert_eq!(state.humans.len(), 1);
    }
}

#[test]
fn nothing_of_the_game_is_drawn_until_the_next_person_is_there() {
    let (mut app, a, b) = two();
    app.selection = vec![app.game.units().player_units(a)[0]];
    app.log.push("a secret".into());
    app.end_turn();
    assert_eq!(app.hand_over, Some(b));
    let map = {
        let mut bare = hotseat(2);
        frame(&mut bare, &Input::default()).len()
    };
    for key in [KeyCode::Escape, KeyCode::M, KeyCode::C, KeyCode::F1] {
        let draws = frame(&mut app, &Input::key(key));
        assert!(finite(&draws));
        assert!(draws.len() <= map + 20, "{key:?}: more than the question");
        assert_eq!((app.hand_over, app.me), (Some(b), a), "{key:?}");
        assert!(app.modals.is_empty() || !texts(&draws).contains(&"a secret".into()));
    }
    sit(&mut app);
    assert!(app.selection.is_empty());
    assert!(!app.log.contains(&"a secret".to_string()));
}

#[test]
fn each_person_finds_the_screen_as_they_left_it() {
    let (mut app, a, _) = two();
    let unit = app.game.units().player_units(a)[0];
    app.selection = vec![unit];
    app.set_camera(3.0, 2.0);
    let plane = app.plane;
    pass(&mut app);
    assert!(!app.selection.contains(&unit));
    assert_eq!(pass(&mut app), a);
    assert_eq!(app.selection, [unit]);
    assert_eq!((app.cam.x, app.cam.y, app.plane), (3.0, 2.0, plane));
}

#[test]
fn a_round_passes_when_every_person_has_played() {
    let (mut app, a, b) = two();
    let round = app.game.round();
    for n in 1..4 {
        assert_eq!(pass(&mut app), b);
        assert_eq!(app.game.round(), round + n - 1);
        assert_eq!(pass(&mut app), a);
        assert_eq!(app.game.round(), round + n);
    }
}

#[test]
fn every_screen_opens_for_the_second_person() {
    for opener in OPENERS {
        let (mut app, _, b) = two();
        pass(&mut app);
        assert_eq!(app.me, b);
        (opener.open)(&mut app);
        let draws = frame(&mut app, &Input::default());
        assert!(finite(&draws), "{}", opener.name);
    }
}

#[test]
fn an_attack_on_another_person_is_fought_at_once_and_the_turn_goes_on() {
    let (mut app, a, b) = two();
    let round = app.game.round();
    let (attacker, defender) = face_off(&mut app, a, b);
    attack(&mut app, attacker, defender);
    assert_eq!(app.hand_over, Some(b), "the defender is called");
    frame(&mut app, &Input::key(KeyCode::Enter));
    app.resume_turn();
    assert!(app.modals.has(kind::ATTACK), "the defender is asked");
    let pending = app.next_defence().expect("an attack");
    app.modals = Default::default();
    app.run_auto_battle(pending, None);
    assert!(app.combat_results.is_some(), "the defender sees the result");
    app.combat_results = None;
    app.resume_turn();
    assert_eq!(app.hand_over, Some(a), "back to the attacker");
    frame(&mut app, &Input::key(KeyCode::Enter));
    app.resume_turn();
    assert_eq!((app.me, app.game.round()), (a, round));
    assert_eq!(app.master.active_player(), Some(a), "still their turn");
    assert!(app.turn_events.is_none(), "they may play on");
    assert!(app.modals.has(kind::COMBAT_RESULT), "the attacker reads it");
    assert!(!app.modals.has(kind::CHANCELLOR), "no new turn began");
    assert_eq!(pass(&mut app), b, "then the other has a turn");
}

#[test]
fn a_battle_of_two_people_is_led_by_the_one_whose_side_moves() {
    let (mut app, a, b) = two();
    let (attacker, defender) = face_off(&mut app, a, b);
    attack(&mut app, attacker, defender);
    sit(&mut app);
    app.begin_battle(Command::Defend {
        attackers: vec![attacker],
        fighters: vec![defender],
        auto: false,
        mana: None,
    });
    let mut led = std::collections::BTreeSet::new();
    for _ in 0..20_000 {
        let Some(battle) = app.game.battle() else {
            break;
        };
        let mover = battle.player_of(battle.active);
        frame(&mut app, &Input::default());
        let still = app.game.battle().map(|b| b.player_of(b.active));
        if app.me == mover && still == Some(mover) {
            led.insert(mover);
            app.game.play_battle_command();
        }
    }
    assert!(!app.game.in_battle(), "the battle ended");
    assert_eq!(led.into_iter().collect::<Vec<_>>(), [a, b]);
    for _ in 0..200 {
        app.modals = Default::default();
        app.combat_results = None;
        frame(&mut app, &Input::key(KeyCode::Enter));
        if app.me == a && app.hand_over.is_none() && app.turn_events.is_none() {
            break;
        }
    }
    assert_eq!(app.me, a, "the attacker plays on");
    assert_eq!(app.master.active_player(), Some(a));
}

#[test]
fn a_proposal_reaches_the_other_person_and_its_answer_comes_back() {
    let (mut app, a, b) = two();
    app.game.world_mut().make_contact(a, b);
    let before = app.game.treaty(a, b);
    assert_eq!(before, Treaty::None);
    let kind = ProposalKind::Pact;
    let propose = DiplomacyCommand::Propose {
        from: a,
        to: b,
        kind,
    };
    app.game.apply(a, Command::Diplomacy(propose));
    app.end_turn();
    assert_eq!(app.hand_over, Some(b));
    frame(&mut app, &Input::key(KeyCode::Enter));
    app.modals = Default::default();
    app.queue_proposal();
    assert!(app.modals.has(kind::PROPOSAL), "they are asked");
    app.modals = Default::default();
    app.answer_offer(a, true);
    assert_eq!(app.game.treaty(a, b), Treaty::Pact);
    app.resume_turn();
    app.modals = Default::default();
    app.end_turn();
    frame(&mut app, &Input::key(KeyCode::Enter));
    while app.turn_events.is_some() && app.hand_over.is_none() {
        app.resume_turn();
    }
    assert_eq!(app.me, a);
    assert!(app.modals.has("hotseat_notice"), "the answer is told");
}

#[test]
fn a_loaded_game_waits_for_the_person_whose_turn_it_was() {
    let (mut app, _, b) = two();
    pass(&mut app);
    let dir = f4x_def::testdir::TestDir::new("client-hotseat");
    let file = dir.join("seats.save");
    app.save_to(&file);
    let mut other = super::support::app();
    other.load_from(&file).expect("the game loads");
    assert_eq!(other.hand_over, Some(b));
    assert_eq!(sit(&mut other), b);
    assert!(other.is_hotseat());
    assert!(!other.game.undo_enabled());
}

#[test]
fn the_game_goes_on_without_a_person_who_has_fallen() {
    let (mut app, a, b) = two();
    app.game.cheat_defeat_player(b, a);
    app.end_turn();
    for _ in 0..20 {
        if app.hand_over.is_some() || app.turn_events.is_none() {
            break;
        }
        app.modals = Default::default();
        app.resume_turn();
    }
    assert!(app.game.game_over().is_none());
    assert_eq!((app.hand_over, app.me), (None, a));
}
