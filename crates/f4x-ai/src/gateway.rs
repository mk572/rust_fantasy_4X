//! The one way the AI changes the game: commands through its seat (`clippy.toml` enforces it).

use f4x_core::world::{Command, Event};
use f4x_master::Seat;

pub(crate) fn send(seat: &mut Seat, command: Command) -> Vec<Event> {
    seat.send(command)
}
