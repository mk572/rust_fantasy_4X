//! The client's seat for `f4x-master`: the human's seat waits until the player ends the turn, and
//! holds another player's turn while an attack or a proposal waits for the human's answer, or the
//! battle of an attack is fought.

use f4x_core::world::Event;
use f4x_master::{Controller, Seat, Status};
use std::cell::RefCell;

#[derive(Default)]
pub(crate) struct Seating {
    pub human_done: bool,
    pub absent: bool,
}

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

    fn fight(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        if self.seating.borrow().absent {
            events.extend(f4x_ai::battle::play_side(seat));
            Status::Done
        } else {
            Status::Waiting
        }
    }

    fn react(&mut self, _: &mut Seat, _: &mut Vec<Event>) -> Status {
        if self.seating.borrow().absent {
            Status::Done
        } else {
            Status::Waiting
        }
    }
}
