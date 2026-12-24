//! The one way the AI changes the game: commands through its seat (`clippy.toml` enforces it).

use f4x_core::player::PlayerId;
use f4x_core::world::{Command, Event};
use f4x_master::Seat;

#[allow(clippy::disallowed_methods)]
pub(crate) fn send(seat: &mut Seat, player: PlayerId, command: Command) -> Vec<Event> {
    if player == seat.player() {
        seat.send(command)
    } else {
        seat.game_mut().apply(player, command)
    }
}
