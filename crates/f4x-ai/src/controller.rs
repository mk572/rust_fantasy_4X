//! The AI as `f4x-master` controllers, one seat per computer player.

use crate::Ai;
use f4x_core::player::view::PlayerView;
use f4x_core::player::{PlayerId, MONSTERS};
use f4x_core::world::Event;
use f4x_master::{Controller, Game, Master, Pass, Plans, PlayerSeat, Seat, Status, Until};
use std::borrow::BorrowMut;

/// Plays a seat with an [`Ai`] of its own or a borrowed one.
pub struct AiController<A>(pub A);

impl<A: BorrowMut<Ai>> Controller for AiController<A> {
    fn play(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        let (played, over) = self.0.borrow_mut().play_turn_step(seat);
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

    fn plans(&self) -> Plans {
        Ai::plans_of(std::slice::from_ref(self.0.borrow()))
    }

    fn recall(&mut self, plans: &Plans) {
        Ai::recall(plans, std::slice::from_mut(self.0.borrow_mut()));
    }

    fn react(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        events.extend(self.0.borrow().react(seat));
        Status::Done
    }

    fn notice(&mut self, game: &Game, events: &[Event]) {
        let ai = self.0.borrow_mut();
        ai.notice(&PlayerView::new(game, ai.player), events);
    }

    fn feeling(&self, game: &Game, toward: PlayerId) -> Option<i32> {
        let ai = self.0.borrow();
        Some(ai.feeling(&PlayerView::new(game, ai.player), toward))
    }

    fn set_feeling(&mut self, game: &Game, toward: PlayerId, to: i32) {
        let ai = self.0.borrow();
        ai.set_feeling(&PlayerView::new(game, ai.player), toward, to);
    }

    fn refuses_audience(&self, game: &Game, other: PlayerId) -> bool {
        let ai = self.0.borrow();
        ai.refuses_audience(&PlayerView::new(game, ai.player), other)
    }

    fn answer_resale(&mut self, seat: &mut Seat, events: &mut Vec<Event>) {
        crate::offer::answer_resale(self.0.borrow(), seat, events);
    }
}

pub fn computer_players(game: &Game) -> Vec<PlayerId> {
    // Not `player_ids`, which leaves the monsters out.
    game.turn_players()
        .iter()
        .copied()
        .filter(|&p| Some(p) != game.human())
        .filter(|&p| p == MONSTERS || game.is_wizard(p) || game.race_of_player(p).is_some())
        .collect()
}

pub fn computer_ais(game: &Game) -> Vec<Ai> {
    computer_players(game).into_iter().map(Ai::new).collect()
}

/// A seat with a new AI for every computer player, in a new game or a loaded one (whose plans
/// [`Master::recall`] gives back). The host adds the human's.
pub fn computer_seats(game: &Game) -> Vec<PlayerSeat<'static>> {
    computer_ais(game)
        .into_iter()
        .map(|ai| PlayerSeat::new(ai.player, Box::new(AiController(ai))))
        .collect()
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
