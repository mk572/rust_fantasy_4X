//! The one way the AI changes the game: a command sent through its seat (task 906,
//! `docs/f4x-ai-test-design.md`, "The boundary comes first"). Nothing else in the crate calls
//! `Game::apply` or `Seat::game_mut`: `clippy.toml` refuses them.
//!
//! Where the AI still reaches past its seat, until their own steps:
//! - here, the battle AI, which gives both sides' orders, the defender's under its name
//!   (`Ai::submit`, task 907);
//! - `assault.rs`, which runs the battle brains on the game (`next_battle_command`, task 907);
//! - `statecraft::propose`, which has the AI asked answer at once (`settle`), and the host
//!   functions `answer_proposals`, `settle` and `answer_resales`, which answer at each asked
//!   player's seat: task 906, step 4;
//! - the probes that set a tax rate or a power split to read the forecast, then set the next
//!   (`economy::taxes`, `wizardry`): they send as the player, but change the game to ask a
//!   question, until `PlayerView` answers it (task 906, step 2).
//!
//! Tests: through every test that plays a turn.

use f4x_core::player::PlayerId;
use f4x_core::world::{Command, Event};
use f4x_master::Seat;

/// Send `command` as `player`: its events, or the refusal (`Event::Rejected`). As the seat's own
/// player it is the seat's [`Seat::send`]; as another, one of the exceptions above.
#[allow(clippy::disallowed_methods)]
pub(crate) fn send(seat: &mut Seat, player: PlayerId, command: Command) -> Vec<Event> {
    if player == seat.player() {
        seat.send(command)
    } else {
        seat.game_mut().apply(player, command)
    }
}
