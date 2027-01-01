//! An attack on the human waits for its answer (`docs/turn-structure.md` 10.4).

use std::cell::RefCell;
use std::rc::Rc;

use f4x_core::battle::world::BattleStartError;
use f4x_core::map::Position;
use f4x_core::player::PlayerId;
use f4x_core::world::save::ContentCheck;
use f4x_core::world::{Command, Event, Rejection};
use f4x_master::{
    Controller, Game, Master, Phase, PlayerSeat, SaveFile, Seat, Status, Stopped, Until,
};

use crate::support::{content, field, text, Field};

impl Field {
    fn attack(&self) -> Command {
        Command::AutoResolve {
            attackers: self.attackers.clone(),
            defenders: self.defenders.clone(),
            mana_budget: None,
        }
    }

    fn defend(&self, fighters: &[hecs::Entity], auto: bool) -> Command {
        Command::Defend {
            attackers: self.attackers.clone(),
            fighters: fighters.to_vec(),
            auto,
            mana: None,
        }
    }
}

#[track_caller]
fn takes(game: &mut Game, player: PlayerId, command: Command) -> Vec<Event> {
    let events = game.apply(player, command.clone());
    let refused: Vec<&Event> = events
        .iter()
        .filter(|e| matches!(e, Event::Rejected(_)))
        .collect();
    assert!(refused.is_empty(), "{command:?}: {refused:?}");
    events
}

fn fought(events: &[Event]) -> bool {
    events
        .iter()
        .any(|e| matches!(e, Event::BattleStarted { .. }))
}

fn no_such_attack() -> [Event; 1] {
    [Event::Rejected(Rejection::BattleStart(
        BattleStartError::NoSuchAttack,
    ))]
}

#[test]
fn an_attack_on_the_human_is_held() {
    let mut f = field();
    let command = f.attack();
    let events = takes(&mut f.game, f.a, command);
    assert_eq!(events, [], "nothing was fought");
    let attack = f.game.waiting_attack().expect("an attack");
    assert_eq!(
        (attack.attackers, attack.defenders, attack.defender),
        (f.attackers.clone(), f.defenders.clone(), f.b)
    );
}

#[test]
fn an_attack_costs_the_same_moves_whoever_is_attacked() {
    let moves = |human: bool| {
        let mut f = field();
        let defender = f.b;
        f.game.world_mut().set_human(human.then_some(defender));
        let command = f.attack();
        takes(&mut f.game, f.a, command);
        if let Some(attack) = f.game.waiting_attack() {
            f.game.leave_attack(&attack);
        }
        let units = f.game.units();
        let of = |&u: &hecs::Entity| units.unit_owner(u).map(|_| units.unit_moves_left(u));
        f.attackers.iter().map(of).collect::<Vec<_>>()
    };
    assert_eq!(moves(true), moves(false));
}

#[test]
fn an_attack_on_a_computer_player_is_fought_as_it_is_sent() {
    let mut f = field();
    f.game.world_mut().set_human(None);
    let command = f.attack();
    let events = takes(&mut f.game, f.a, command);
    assert!(fought(&events), "{events:?}");
    assert_eq!(f.game.waiting_attack(), None);
}

#[test]
fn an_attack_from_afar_is_refused() {
    let mut f = field();
    let far = f.game.units().unit_position(f.attackers[0]).expect("at");
    let far = Position {
        x: far.x - 1,
        ..far
    };
    for &u in &f.attackers.clone() {
        f.game.world_mut().cheat_move_unit(u, far);
    }
    let command = f.attack();
    let events = f.game.apply(f.a, command);
    let why = Rejection::BattleStart(BattleStartError::NotAdjacent);
    assert_eq!(events, [Event::Rejected(why)]);
    assert_eq!(f.game.waiting_attack(), None);
}

#[test]
fn only_the_defender_answers_and_only_with_the_stack_attacked() {
    let mut f = field();
    let nothing_waits = f.defend(&f.defenders, true);
    assert_eq!(f.game.apply(f.b, nothing_waits), no_such_attack());
    let command = f.attack();
    takes(&mut f.game, f.a, command);
    let before = text(f.game.world());
    let events = f.game.apply(f.a, f.defend(&f.defenders, true));
    assert_eq!(events, [Event::Rejected(Rejection::NotYourCommand)]);
    assert_eq!(f.game.apply(f.b, f.defend(&[], true)), no_such_attack());
    let elsewhere = f.game.units().player_units(f.b)[0];
    assert!(!f.defenders.contains(&elsewhere), "a unit elsewhere");
    let command = f.defend(&[elsewhere], true);
    assert_eq!(f.game.apply(f.b, command), no_such_attack());
    assert_eq!(text(f.game.world()), before);
    assert!(f.game.waiting_attack().is_some());
}

#[test]
fn the_defender_may_leave_the_fight_to_the_computer() {
    let mut f = field();
    let command = f.attack();
    takes(&mut f.game, f.a, command);
    let command = f.defend(&f.defenders[..1], true);
    let events = takes(&mut f.game, f.b, command.clone());
    assert!(fought(&events), "{events:?}");
    assert!(!f.game.in_battle());
    assert_eq!(f.game.waiting_attack(), None);
    assert_eq!(f.game.apply(f.b, command), no_such_attack());
}

#[test]
fn the_defender_may_fight_in_person() {
    let mut f = field();
    let command = f.attack();
    takes(&mut f.game, f.a, command);
    let command = f.defend(&f.defenders, false);
    takes(&mut f.game, f.b, command);
    assert!(f.game.in_battle());
    assert_eq!(f.game.waiting_attack(), None);
}

#[test]
fn a_held_attack_is_saved_with_the_game() {
    let mut f = field();
    let command = f.attack();
    takes(&mut f.game, f.a, command);
    let saved = f.game.save_file(Vec::new()).to_text().expect("a save");
    let loaded = SaveFile::from_text(&saved)
        .and_then(|s| s.restore(content(), ContentCheck::Strict))
        .expect("the save loads")
        .game;
    let serials = |game: &Game| {
        let attack = game.waiting_attack().expect("an attack");
        let units = game.units();
        let of = |stack: &[hecs::Entity]| -> Vec<_> {
            stack.iter().map(|&u| units.serial_of(u)).collect()
        };
        (
            of(&attack.attackers),
            of(&attack.defenders),
            attack.defender,
        )
    };
    assert_eq!(serials(&loaded), serials(&f.game));
}

#[derive(Clone, Copy, PartialEq)]
enum Answer {
    Wait,
    Leave,
}

struct Sides {
    send: Option<Command>,
    answer: Rc<RefCell<Answer>>,
}

impl Controller for Sides {
    fn play(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        let player = seat.player();
        let game = seat.game_mut();
        if let Some(command) = self.send.take() {
            events.extend(takes(game, player, command));
        }
        Status::Done
    }

    fn react(&mut self, _: &mut Seat, _: &mut Vec<Event>) -> Status {
        match *self.answer.borrow() {
            Answer::Wait => Status::Waiting,
            Answer::Leave => Status::Done,
        }
    }

    fn fight(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        self.react(seat, events)
    }
}

fn master(f: &Field, answer: &Rc<RefCell<Answer>>) -> Master<'static> {
    let seat = |player, send| {
        let sides = Sides {
            send,
            answer: answer.clone(),
        };
        PlayerSeat::new(player, Box::new(sides))
    };
    Master::new(vec![seat(f.a, Some(f.attack())), seat(f.b, None)])
}

#[test]
fn the_attackers_turn_does_not_end_until_the_defender_has_answered_and_fought() {
    let mut f = field();
    let answer = Rc::new(RefCell::new(Answer::Wait));
    let mut master = master(&f, &answer);
    let held = Phase::TurnEnd(f.a);
    let progress = master.run(&mut f.game, Until::Waiting);
    assert_eq!(progress.stopped, Stopped::Waiting(f.b));
    assert_eq!(master.state().phase, held);

    let command = f.defend(&f.defenders, false);
    takes(&mut f.game, f.b, command);
    let progress = master.step(&mut f.game);
    assert_eq!(progress.stopped, Stopped::Waiting(f.b));
    assert_eq!(master.state().phase, held);

    f.game.scenario_edit_battle(|battle| {
        for u in battle.units.iter_mut() {
            if u.side == f4x_battle::side::Side::Attacker {
                u.kill();
                u.status = f4x_battle::unit::Status::Dead;
            }
        }
    });
    let battle = f.game.battle().expect("a battle");
    let to_play = battle.player_of(battle.active);
    let order = Command::Battle(f4x_battle::battle::BattleCommand::EndTurn);
    takes(&mut f.game, to_play, order);
    assert!(!f.game.in_battle());
    let progress = master.step(&mut f.game);
    assert_eq!(progress.stopped, Stopped::Ready);
    assert_eq!(master.state().phase, Phase::TurnStart(f.b));
}

#[test]
fn an_attack_that_is_left_is_fought_by_the_computer() {
    let mut f = field();
    let answer = Rc::new(RefCell::new(Answer::Leave));
    let mut master = master(&f, &answer);
    let mut events = Vec::new();
    for _ in 0..3 {
        events.extend(master.step(&mut f.game).events);
    }
    assert!(fought(&events), "{events:?}");
    assert!(!f.game.in_battle());
    assert_eq!(f.game.waiting_attack(), None);
    assert_eq!(master.state().phase, Phase::TurnStart(f.b));
}

#[test]
fn a_battle_nobody_takes_is_played_by_the_master_command_by_command() {
    let mut f = field();
    let answer = Rc::new(RefCell::new(Answer::Wait));
    let mut master = master(&f, &answer);
    master.run(&mut f.game, Until::Waiting);
    let command = f.defend(&f.defenders, false);
    takes(&mut f.game, f.b, command);
    assert!(f.game.in_battle());
    *answer.borrow_mut() = Answer::Leave;
    let progress = master.step(&mut f.game);
    assert!(
        progress
            .events
            .iter()
            .any(|e| matches!(e, Event::Battle(_))),
        "the master played a command: {:?}",
        progress.events
    );
}

/// Attacks once, and ends its turn when it has seen how the fight went.
struct Attacker {
    send: Option<Command>,
    log: Rc<RefCell<Vec<&'static str>>>,
}

impl Controller for Attacker {
    fn play(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        let player = seat.player();
        let Some(command) = self.send.take() else {
            assert!(!seat.fight_is_open(), "the fight is over");
            self.log.borrow_mut().push("goes on");
            return Status::Done;
        };
        self.log.borrow_mut().push("attacks");
        events.extend(takes(seat.game_mut(), player, command));
        let other = Command::BalanceFarmers { player };
        let why = Rejection::BattleStart(BattleStartError::InProgress);
        assert_eq!(seat.send(other), [Event::Rejected(why)], "the attack first");
        Status::Waiting
    }
}

#[test]
fn an_attack_is_fought_in_the_attackers_turn_which_then_goes_on() {
    let mut f = field();
    let log = Rc::new(RefCell::new(Vec::new()));
    let attacker = Attacker {
        send: Some(f.attack()),
        log: log.clone(),
    };
    let answer = Rc::new(RefCell::new(Answer::Wait));
    let defender = Sides { send: None, answer };
    let mut master = Master::new(vec![
        PlayerSeat::new(f.a, Box::new(attacker)),
        PlayerSeat::new(f.b, Box::new(defender)),
    ]);
    let progress = master.run(&mut f.game, Until::Waiting);
    assert_eq!(progress.stopped, Stopped::Waiting(f.b));
    assert_eq!(master.state().phase, Phase::Acting(f.a), "still their turn");
    assert_eq!(*log.borrow(), ["attacks"]);

    let command = f.defend(&f.defenders, true);
    assert!(fought(&takes(&mut f.game, f.b, command)));
    master.step(&mut f.game);
    assert_eq!(*log.borrow(), ["attacks", "goes on"]);
    assert_eq!(master.state().phase, Phase::TurnEnd(f.a));
}
