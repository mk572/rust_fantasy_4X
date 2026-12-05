//! What a controller is handed when the master asks it to play or to answer: one player's place at
//! the game (task 906, `docs/f4x-ai-test-design.md`, "The boundary comes first"). It reads what the
//! player knows ([`Seat::view`]) and changes the game only by the commands the player sends
//! ([`Seat::send`]), as a client of a game server would.
//!
//! Until the AI reads only [`PlayerView`], a seat also reads the whole game (`Deref` to [`Game`],
//! never `DerefMut`). [`Seat::game_mut`] is for hosts that play a player by hand and for the
//! reference AI; `crates/f4x-ai/clippy.toml` keeps it out of the AI.
//!
//! Tests: through the master's tests (`tests/it`), which play every turn through a seat.

use crate::Game;
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::world::{Command, Event};

/// One player's place at the game, for one call of its controller.
pub struct Seat<'g> {
    game: &'g mut Game,
    player: PlayerId,
}

impl<'g> Seat<'g> {
    /// The seat of `player` at `game`: made by the master, and by tests and tools that play a
    /// player's turn themselves.
    pub fn new(game: &'g mut Game, player: PlayerId) -> Self {
        Self { game, player }
    }

    /// The player whose seat this is.
    pub fn player(&self) -> PlayerId {
        self.player
    }

    /// What the player knows of the game.
    pub fn view(&self) -> PlayerView<'_> {
        PlayerView::new(self.game, self.player)
    }

    /// Send `command` as the player ([`Game::apply`]): its events, or the refusal
    /// (`Event::Rejected`).
    pub fn send(&mut self, command: Command) -> Vec<Event> {
        self.game.apply(self.player, command)
    }

    /// The game to change by hand: for a host that plays a player itself (a test, a cheat) and
    /// for the reference AI, which is kept as it was before task 906. Not for the AI.
    pub fn game_mut(&mut self) -> &mut Game {
        self.game
    }
}

/// Reading the whole game, until the AI reads only what its player knows (task 906).
impl std::ops::Deref for Seat<'_> {
    type Target = Game;

    fn deref(&self) -> &Game {
        self.game
    }
}
