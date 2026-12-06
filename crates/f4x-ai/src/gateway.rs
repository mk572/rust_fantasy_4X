//! The one way the AI changes the game: a command sent through its seat (task 906,
//! `docs/f4x-ai-test-design.md`, "The boundary comes first"). Nothing else in the crate calls
//! `Game::apply` or `Seat::game_mut`: `clippy.toml` refuses them.
//!
//! A seat plays its own battle commands (`Controller::fight`, `battle::play_side`), as its own
//! player. Where the AI still reaches past its seat, until their own steps: the answers of
//! `diplo_b_talk.rs`, given as the player judged.
//!
//! A proposal is answered by the AI of the player asked, when the master asks it
//! (`Controller::react`); a resold item by the host's AI of each player in turn
//! (`answer_resales`), at that player's seat.
//!
//! Tests: through every test that plays a turn.

use f4x_core::player::PlayerId;
use f4x_core::world::{Command, Event};
use f4x_master::Seat;

/// Send `command` as `player`: its events, or the refusal (`Event::Rejected`). As the seat's own
/// player it is the seat's [`Seat::send`]; as another, the exception above.
#[allow(clippy::disallowed_methods)]
pub(crate) fn send(seat: &mut Seat, player: PlayerId, command: Command) -> Vec<Event> {
    if player == seat.player() {
        seat.send(command)
    } else {
        seat.game_mut().apply(player, command)
    }
}
