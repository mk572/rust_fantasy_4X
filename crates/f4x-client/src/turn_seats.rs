//! The client's seat for `f4x-master`: the human's seat waits until the player ends the turn,
//! and holds another player's turn while an attack or a proposal waits for the human's answer, or
//! the battle of an attack is fought. The computer players play at the AI's own seats
//! (`f4x_ai::AiController`, the monsters' player too).
//!
//! Tests: none of its own; `tests/` plays turns through the client's `end_turns`.

use f4x_core::world::Event;
use f4x_master::{Controller, Seat, Status};
use std::cell::RefCell;

/// What persists between the client's calls into the master, besides the master's own state.
#[derive(Default)]
pub(crate) struct Seating {
    /// The player pressed End Turn: the human seat finishes on its next call.
    pub human_done: bool,
    /// Nobody sits at the screen (`App::end_turns`): what waits for the human is left.
    pub absent: bool,
}

/// The human: waiting until the turn is ended.
pub(crate) struct HumanSeat<'a> {
    pub seating: &'a RefCell<Seating>,
}

impl Controller for HumanSeat<'_> {
    fn play(&mut self, _: &mut Seat, _: &mut Vec<Event>) -> Status {
        if std::mem::take(&mut self.seating.borrow_mut().human_done) {
            Status::Done
        } else {
            Status::Waiting
        }
    }

    /// The battle screen plays the battle (`App::resume_turn`); with nobody at the screen the
    /// human's side is played by the scripted battle AI, as the human's own.
    fn fight(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        if self.seating.borrow().absent {
            events.extend(f4x_ai::battle::play_side(seat));
            Status::Done
        } else {
            Status::Waiting
        }
    }

    /// The map asks the player (`App::resume_turn`, `App::queue_proposal`).
    fn react(&mut self, _: &mut Seat, _: &mut Vec<Event>) -> Status {
        if self.seating.borrow().absent {
            Status::Done
        } else {
            Status::Waiting
        }
    }
}
