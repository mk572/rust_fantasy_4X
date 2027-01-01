//! A game of several humans (`docs/turn-structure.md` 11).

use f4x_core::diplomacy::{DiplomacyCommand, ProposalKind};
use f4x_core::player::PlayerId;
use f4x_core::world::endgame::EndKind;
use f4x_core::world::save::ContentCheck;
use f4x_core::world::{Command, Event};
use f4x_master::SaveFile;

use crate::support::{content, field, games, Field};

fn two() -> Field {
    let mut f = field();
    f.game.world_mut().set_humans(&[f.a, f.b]);
    f.game.world_mut().apply_wizard_settings();
    f.game.keep_mail();
    f
}

fn attack(f: &Field) -> Command {
    Command::AutoResolve {
        attackers: f.attackers.clone(),
        defenders: f.defenders.clone(),
        mana_budget: None,
    }
}

fn started(events: &[Event]) -> bool {
    (events.iter()).any(|e| matches!(e, Event::BattleStarted { .. }))
}

fn ended(events: &[Event]) -> bool {
    (events.iter()).any(|e| matches!(e, Event::BattleEnded { .. }))
}

#[test]
fn one_human_answers_the_attack_of_another() {
    let mut f = two();
    let command = attack(&f);
    assert_eq!(f.game.apply(f.a, command), []);
    let held = f.game.waiting_attack().expect("the attack is held");
    assert_eq!(held.defender, f.b);
    let fought = f.game.leave_attack(&held);
    assert!(started(&fought), "{fought:?}");
    assert!(!f.game.in_battle());
}

#[test]
fn the_attacker_reads_later_how_a_fight_went_that_the_defender_left_to_the_computer() {
    let mut f = two();
    let command = attack(&f);
    f.game.apply(f.a, command);
    let held = f.game.waiting_attack().expect("the attack is held");
    f.game.leave_attack(&held);
    assert!(f.game.take_mail(f.b).is_empty(), "the defender was there");
    let news = f.game.take_mail(f.a);
    assert!(ended(&news), "{news:?}");
    assert!(f.game.take_mail(f.a).is_empty(), "news are told once");
}

#[test]
fn what_a_human_does_waits_for_the_other_but_not_for_them() {
    let mut f = two();
    f.game.world_mut().make_contact(f.a, f.b);
    let war = DiplomacyCommand::DeclareWar {
        player: f.a,
        on: f.b,
    };
    let told = f.game.apply(f.a, Command::Diplomacy(war));
    assert!(!told.is_empty());
    assert_eq!(f.game.take_mail(f.a), []);
    assert_eq!(f.game.take_mail(f.b), told);
}

#[test]
fn a_game_of_one_human_keeps_no_mail() {
    let mut f = field();
    f.game.keep_mail();
    assert!(!f.game.keeps_mail());
    let command = attack(&f);
    f.game.apply(f.a, command);
    let held = f.game.waiting_attack().expect("the attack is held");
    f.game.leave_attack(&held);
    assert_eq!(f.game.take_mail(f.a), []);
}

#[test]
fn a_human_may_propose_to_another_and_the_proposal_waits() {
    let mut f = two();
    f.game.world_mut().make_contact(f.a, f.b);
    let propose = DiplomacyCommand::Propose {
        from: f.a,
        to: f.b,
        kind: ProposalKind::Pact,
    };
    f.game.apply(f.a, Command::Diplomacy(propose));
    let waits = f.game.diplomacy.proposals();
    assert!(waits.iter().any(|p| p.from == f.a && p.to == f.b));
}

#[test]
fn the_game_goes_on_until_every_human_has_fallen() {
    for (of, mut game) in games() {
        let wizards = game.world().wizards();
        let &[a, b, ..] = wizards.as_slice() else {
            continue;
        };
        game.world_mut().set_humans(&[a, b]);
        let Some(&victor) = wizards.iter().find(|&&p| p != a && p != b) else {
            continue;
        };
        game.cheat_defeat_player(a, b);
        assert_eq!(game.check_end(), [], "{of}: one human still plays");
        game.cheat_defeat_player(b, victor);
        game.check_end();
        let over = game.game_over().expect("no human is left");
        let want = (victor, EndKind::Conquest);
        assert_eq!((over.winner, over.kind), want, "{of}: the victor lives");
    }
}

#[test]
fn a_save_holds_every_human() {
    for (of, mut game) in games() {
        let wizards = game.world().wizards();
        for count in 0..=wizards.len() {
            let humans: Vec<PlayerId> = wizards[wizards.len() - count..].to_vec();
            game.world_mut().set_humans(&humans);
            assert_eq!(game.humans(), humans, "{of}");
            let saved = game.save_file(Vec::new()).to_text().expect("a save");
            let loaded = SaveFile::from_text(&saved)
                .and_then(|s| s.restore(content(), ContentCheck::Strict))
                .expect("the save loads");
            assert_eq!(loaded.game.humans(), humans, "{of}");
        }
    }
}
