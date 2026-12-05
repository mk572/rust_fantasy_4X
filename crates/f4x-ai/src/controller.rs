//! The AI as controllers for `f4x-master`: every player a computer plays has a seat of its own
//! (task 908). A wizard and the player of a race are played alike, each by its own [`Ai`]
//! ([`AiController`]); the monsters' player by [`MonsterController`].
//!
//! Tests: in tests/it.

use crate::{Ai, Diplomats};
use f4x_core::player::{PlayerId, MONSTERS};
use f4x_core::world::Event;
use f4x_master::{Controller, Game, Master, Pass, PlayerSeat, Seat, Status, Until};

/// The controller of a player played by its own [`Ai`]: a wizard or the player of a race.
pub struct AiController<'a>(pub &'a mut Ai);

impl Controller for AiController<'_> {
    fn play(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        let game = seat.game_mut();
        events.extend(self.0.play_turn(game));
        Status::Done
    }

    fn plans(&self) -> Vec<(PlayerId, String)> {
        self.0
            .to_text()
            .ok()
            .map(|t| (self.0.player, t))
            .into_iter()
            .collect()
    }

    fn react(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        let game = seat.game_mut();
        events.extend(self.0.react(game));
        Status::Done
    }

    fn notice(&mut self, game: &Game, events: &[Event]) {
        self.0.notice(game, events);
    }
}

/// The controller of the monsters' player: its roaming monsters (`monster.rs`). Task 829 has it
/// played by an [`Ai`] as the other players are.
pub struct MonsterController;

impl Controller for MonsterController {
    fn play(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        crate::battle::install();
        events.extend(crate::monster::roam(seat.game_mut()));
        Status::Done
    }
}

/// The players a computer plays in `game`, in the order of their numbers: every wizard but the
/// human, and the player of each race. Not the monsters' player, which has its own controller.
pub fn computer_players(game: &Game) -> Vec<PlayerId> {
    game.player_ids()
        .into_iter()
        .filter(|&p| Some(p) != game.human())
        .filter(|&p| game.is_wizard(p) || game.race_of_player(p).is_some())
        .collect()
}

/// One [`Ai`] for each player a computer plays ([`computer_players`]), sharing one table of
/// memories.
pub fn computer_ais(game: &Game) -> Vec<Ai> {
    let diplomats = Diplomats::new();
    computer_players(game)
        .into_iter()
        .map(|p| {
            let mut ai = Ai::new(p);
            ai.join(&diplomats);
            ai
        })
        .collect()
}

/// The seats of `game` for these AIs, one for each player that takes turns
/// ([`Game::turn_players`], the monsters' player too): each AI's player plays by it, the monsters
/// by [`MonsterController`], and every other player passes (a human the caller does not drive).
pub fn seats<'a>(game: &Game, ais: &'a mut [Ai]) -> Vec<PlayerSeat<'a>> {
    let mut by_player: std::collections::BTreeMap<PlayerId, &'a mut Ai> =
        ais.iter_mut().map(|ai| (ai.player, ai)).collect();
    game.turn_players()
        .iter()
        .copied()
        .map(|p| -> PlayerSeat<'a> {
            match by_player.remove(&p) {
                Some(ai) => PlayerSeat::new(p, Box::new(AiController(ai))),
                None if p == MONSTERS => PlayerSeat::new(p, Box::new(MonsterController)),
                None => PlayerSeat::new(p, Box::new(Pass)),
            }
        })
        .collect()
}

/// Play the rest of the current round with these AIs and begin the next one ([`seats`]).
/// Returns all the events.
pub fn play_round(game: &mut Game, ais: &mut [Ai]) -> Vec<Event> {
    crate::battle::install();
    let seats = seats(game, ais);
    Master::new(seats).run(game, Until::Rounds(1)).events
}
