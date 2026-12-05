//! The one way the AI changes the game: a command sent through its seat (task 906,
//! `docs/f4x-ai-test-design.md`, "The boundary comes first"). Nothing else in the crate calls
//! `Game::apply` or `Seat::game_mut`: `clippy.toml` refuses them.
//!
//! Where the AI still reaches past its seat, until their own steps:
//! - here, the battle AI, which gives both sides' orders, the defender's under its name
//!   (`Ai::submit`, task 907);
//! - `assault.rs`, which runs the battle brains on the game (`next_battle_command`, task 907).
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
/// player it is the seat's [`Seat::send`]; as another, one of the exceptions above.
#[allow(clippy::disallowed_methods)]
pub(crate) fn send(seat: &mut Seat, player: PlayerId, command: Command) -> Vec<Event> {
    if player == seat.player() {
        seat.send(command)
    } else {
        seat.game_mut().apply(player, command)
    }
}

/// The player a battle order of the battle AI is given for: the side whose turn it is, the
/// defender's too (task 907, one of the exceptions above); the seat's own player for any other.
#[allow(clippy::disallowed_methods)]
pub(crate) fn battle_sender(seat: &mut Seat, command: &Command) -> PlayerId {
    let me = seat.player();
    match command {
        Command::Battle(_) => seat.game_mut().command_actor(command).unwrap_or(me),
        _ => me,
    }
}
