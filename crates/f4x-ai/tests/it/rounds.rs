//! The AIs under the master: sequential turns, one round counter step per round, the plans
//! collected for a save. Determinism and the plans through a save are class 4 (`c4_persist.rs`), the
//! replay class 1 (`c1_seat.rs`).

use f4x_ai::{computer_ais, play_round};
use f4x_core::world::Event;
use f4x_master::Game;
use f4x_newgame::setup::{new_game, NewGame};

#[test]
fn rounds_with_two_ais_advance_the_round_counter_once_each() {
    let mut w = Game::from(
        new_game(
            f4x_def::testdir::shipped(),
            &NewGame {
                seed: 5,
                all_ai: true,
                ..NewGame::default()
            },
        )
        .expect("a new game"),
    );
    let mut ais = computer_ais(&w);
    let start = w.round();
    let mut started = 0;
    for _ in 0..8 {
        let events = play_round(&mut w, &mut ais);
        started += events
            .iter()
            .filter(|e| matches!(e, Event::TurnStarted { .. }))
            .count();
    }
    assert_eq!(w.round(), start + 8);
    assert_eq!(
        started, 8,
        "the round start runs once per round, not once per wizard"
    );
}

#[test]
fn the_master_collects_the_ais_plans_to_be_saved() {
    use f4x_master::{Master, Stopped, Until};
    let mut w = Game::from(
        new_game(
            f4x_def::testdir::shipped(),
            &NewGame {
                seed: 3,
                all_ai: true,
                ..NewGame::default()
            },
        )
        .expect("a new game"),
    );
    let mut ais = computer_ais(&w);
    let seats = f4x_ai::seats(&w, &mut ais);
    let mut master = Master::new(seats).checkpoints();
    let progress = master.run(&mut w, Until::Rounds(5));
    assert_eq!(progress.stopped, Stopped::RoundStart);
    let plans = master.plans();
    drop(master);
    // Every AI's plans, the wizards' and the race players' alike.
    let saved: Vec<_> = plans.iter().map(|(p, _)| *p).collect();
    let players: Vec<_> = ais.iter().map(|ai| ai.player).collect();
    assert_eq!(saved, players);
    assert!(saved.iter().any(|&p| w.race_of_player(p).is_some()));
    for ((_, text), ai) in plans.iter().zip(&ais) {
        assert_eq!(Some(text.clone()), ai.to_text().ok(), "the AI as it stands");
    }
}
