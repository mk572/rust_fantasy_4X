//! What a controller is handed when the master asks it to play or to answer: one player's place at
//! the game (task 906, `docs/f4x-ai-test-design.md`, "The boundary comes first"). It reads what the
//! player knows ([`Seat::view`]) and changes the game only by the commands the player sends
//! ([`Seat::send`]), as a client of a game server would.
//!
//! A seat does not read the whole game: the AI reads only [`PlayerView`] (task 906).
//! [`Seat::game_mut`] is for hosts that play a player by hand and for the reference AI, which
//! wraps the game in a seat of its own; `crates/f4x-ai/clippy.toml` keeps it out of the AI.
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

    /// The battle being fought, if there is one: a seat plays it when the master asks
    /// ([`crate::Controller::fight`]).
    pub fn battle(&self) -> Option<&f4x_battle::battle::Battle> {
        self.game.battle()
    }

    /// The round being played, as the player's screen shows it.
    pub fn round(&self) -> u32 {
        self.game.round()
    }

    /// How the game ended, if it has.
    pub fn game_over(&self) -> Option<crate::GameOver> {
        self.game.game_over()
    }

    /// The rules and the content the game is played with.
    pub fn content(&self) -> &f4x_def::content::Content {
        self.game.content()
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

    /// Run `turn` with what the player sees, and what its units' stats are made of, kept from
    /// one command to the next (`World::keep_for_turn`): for a controller that changes the game
    /// only by [`Seat::send`], so that every change patches or drops what is kept.
    pub fn kept_turn<R>(&mut self, turn: impl FnOnce(&mut Self) -> R) -> R {
        self.game.keep_for_turn(self.player);
        let out = turn(self);
        self.game.drop_kept();
        out
    }

    /// Run `plan` with the player's budget kept (`World::begin_kept_budget`): while it sets what
    /// its cities build, and sends nothing else.
    pub fn kept_budget<R>(&mut self, plan: impl FnOnce(&mut Self) -> R) -> R {
        self.game.begin_kept_budget();
        let out = plan(self);
        self.game.end_kept_budget();
        out
    }

    /// `command` as text, with creation numbers in place of units and cities, to keep it in a save.
    pub fn command_text(&self, command: &f4x_core::world::Command) -> Option<String> {
        self.game.command_to_text(command)
    }

    /// The command [`Seat::command_text`] wrote, if the units and cities it names are still there.
    pub fn command_from_text(&self, text: &str) -> Option<f4x_core::world::Command> {
        self.game.command_from_text(text)
    }

    /// The game to change by hand: for a host that plays a player itself (a test, a cheat, a
    /// tool's report) and for the reference AI, which is kept as it was before task 906. Not for
    /// the AI.
    pub fn game_mut(&mut self) -> &mut Game {
        self.game
    }
}
