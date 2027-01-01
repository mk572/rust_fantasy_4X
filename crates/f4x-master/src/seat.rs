//! One player's place at the game: reads what the player knows, changes it only by commands.
//! [`Seat::game_mut`] is for hosts and the reference AI; `crates/f4x-ai/clippy.toml` bars the AI.

use crate::Game;
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::world::{Command, Event};

pub struct Seat<'g> {
    game: &'g mut Game,
    player: PlayerId,
}

impl<'g> Seat<'g> {
    pub fn new(game: &'g mut Game, player: PlayerId) -> Self {
        Self { game, player }
    }

    pub fn player(&self) -> PlayerId {
        self.player
    }

    pub fn battle(&self) -> Option<&f4x_battle::battle::Battle> {
        self.game.battle()
    }

    pub fn fight_is_open(&self) -> bool {
        self.game.fight_is_open()
    }

    pub fn game_over(&self) -> Option<crate::GameOver> {
        self.game.game_over()
    }

    pub fn content(&self) -> &std::sync::Arc<f4x_def::content::Content> {
        self.game.content()
    }

    pub fn view(&self) -> PlayerView<'_> {
        PlayerView::new(self.game, self.player)
    }

    pub fn send(&mut self, command: Command) -> Vec<Event> {
        self.game.apply(self.player, command)
    }

    /// Whether the side whose turn it is casts no more spells in this battle.
    pub fn spells_given_up(&self) -> bool {
        self.game.spells_given_up()
    }

    /// The side whose turn it is had a spell refused. False if it had given up already.
    pub fn give_up_spells(&mut self) -> bool {
        self.game.give_up_spells()
    }

    pub fn kept_turn<R>(&mut self, turn: impl FnOnce(&mut Self) -> R) -> R {
        self.game.keep_for_turn(self.player);
        let out = turn(self);
        self.game.drop_kept();
        out
    }

    pub fn kept_budget<R>(&mut self, plan: impl FnOnce(&mut Self) -> R) -> R {
        self.game.begin_kept_budget();
        let out = plan(self);
        self.game.end_kept_budget();
        out
    }

    pub fn command_text(&self, command: &f4x_core::world::Command) -> Option<String> {
        self.game.command_to_text(command)
    }

    pub fn command_from_text(&self, text: &str) -> Option<f4x_core::world::Command> {
        self.game.command_from_text(text)
    }

    pub fn game_mut(&mut self) -> &mut Game {
        self.game
    }
}
