//! The client's seat for `f4x-master`: the human's seat waits until the player ends the turn, and
//! holds another player's turn while an attack or a proposal waits for the human's answer, or the
//! battle of an attack is fought.

use f4x_core::world::Event;
use f4x_master::{Controller, Seat, Status};
use std::cell::Cell;
use std::rc::Rc;

/// What the app tells the human's seat at the master.
#[derive(Default)]
pub(crate) struct Seating {
    pub human_done: Cell<bool>,
    pub absent: Cell<bool>,
}

pub(crate) struct HumanSeat {
    pub seating: Rc<Seating>,
}

impl Controller for HumanSeat {
    fn play(&mut self, _: &mut Seat, _: &mut Vec<Event>) -> Status {
        if self.seating.human_done.take() {
            Status::Done
        } else {
            Status::Waiting
        }
    }

    fn fight(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        if self.seating.absent.get() {
            events.extend(f4x_ai::battle::play_side(seat));
            Status::Done
        } else {
            Status::Waiting
        }
    }

    fn react(&mut self, _: &mut Seat, _: &mut Vec<Event>) -> Status {
        if self.seating.absent.get() {
            Status::Done
        } else {
            Status::Waiting
        }
    }
}
