//! The AI as `f4x-master` controllers, one seat per computer player.

use crate::Ai;
use f4x_core::player::view::PlayerView;
use f4x_core::player::{PlayerId, MONSTERS};
use f4x_core::world::Event;
use f4x_master::{Controller, Game, Master, Pass, PlayerSeat, Seat, Status, Until};

pub struct AiController<'a>(pub &'a mut Ai);

impl Controller for AiController<'_> {
    fn play(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        let (played, over) = self.0.play_turn_step(seat);
        events.extend(played);
        if over {
            Status::Done
        } else {
            Status::Waiting
        }
    }

    fn defers_fights(&self) -> bool {
        true
    }

    fn fight(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        events.extend(crate::battle::play_side(seat));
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
        events.extend(self.0.react(seat));
        Status::Done
    }

    fn notice(&mut self, game: &Game, events: &[Event]) {
        let view = PlayerView::new(game, self.0.player);
        self.0.notice(&view, game.round(), events);
    }
}

pub fn computer_players(game: &Game) -> Vec<PlayerId> {
    game.player_ids()
        .into_iter()
        .filter(|&p| Some(p) != game.human())
        .filter(|&p| p == MONSTERS || game.is_wizard(p) || game.race_of_player(p).is_some())
        .collect()
}

pub fn computer_ais(game: &Game) -> Vec<Ai> {
    computer_players(game).into_iter().map(Ai::new).collect()
}

pub fn seats<'a>(game: &Game, ais: &'a mut [Ai]) -> Vec<PlayerSeat<'a>> {
    let mut by_player: std::collections::BTreeMap<PlayerId, &'a mut Ai> =
        ais.iter_mut().map(|ai| (ai.player, ai)).collect();
    game.turn_players()
        .iter()
        .copied()
        .map(|p| -> PlayerSeat<'a> {
            match by_player.remove(&p) {
                Some(ai) => PlayerSeat::new(p, Box::new(AiController(ai))),
                None => PlayerSeat::new(p, Box::new(Pass)),
            }
        })
        .collect()
}

pub fn play_round(game: &mut Game, ais: &mut [Ai]) -> Vec<Event> {
    let seats = seats(game, ais);
    Master::new(seats).run(game, Until::Rounds(1)).events
}
