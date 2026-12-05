//! The one way the AI changes the game: a command sent as a player (task 906, `docs/f4x-ai-test-design.md`,
//! "The boundary comes first"). Nothing else in the crate calls `Game::apply`; `clippy.toml` refuses it
//! elsewhere. When the AI's functions take their player's `Seat`, this becomes `Seat::send`.
//!
//! Three kinds of caller send as another player than the AI's own, until their own tasks:
//! - the battle AI, which gives both sides' orders (`Ai::submit`, task 907);
//! - the answer to a threat, given for the player asked by whoever runs `answer_proposals`
//!   (`diplo_b_talk`), until each AI answers only for its own player (task 906, step 4);
//! - the probes that set a tax rate or a power split to read the forecast, then set the next
//!   (`economy::taxes`, `wizardry`), until `PlayerView` answers such a question itself.
//!
//! Tests: through every test that plays a turn.

use f4x_core::player::PlayerId;
use f4x_core::world::{Command, Event};
use f4x_master::Game;

/// Send `command` as `player`: its events, or the refusal (`Event::Rejected`).
#[allow(clippy::disallowed_methods)]
pub(crate) fn send(game: &mut Game, player: PlayerId, command: Command) -> Vec<Event> {
    game.apply(player, command)
}
