//! The saved game: game state, world and computer players' plans (`docs/turn-structure.md` 10.8).

use std::path::Path;
use std::sync::Arc;

use f4x_core::player::PlayerId;
use f4x_core::world::rng::GameRng;
use f4x_core::world::save::file::{read_text, with_content_fallback, write_text};
use f4x_core::world::save::{
    check_versions, read_save_body, signed, with_setting_fallback, ContentCheck, Integrity,
    LoadError, SaveError, Snapshot, GAME_VERSION, SAVE_VERSION,
};
use f4x_def::content::Content;
use f4x_def::load::ContentIssue;
use serde::{Deserialize, Serialize};

use super::attack::HeldAttack;
use super::end::GameOver;
use super::reaction::Reaction;
use super::Game;
use crate::{convert, turn_players, Phase};

pub type Plans = Vec<(PlayerId, String)>;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameState {
    pub rng: GameRng,
    pub round: u32,
    #[serde(default)]
    pub phase: Option<Phase>,
    #[serde(default)]
    pub game_over: Option<GameOver>,
    #[serde(default)]
    pub players: Vec<PlayerId>,
    #[serde(default)]
    pub reactions: Vec<Reaction>,
    #[serde(default)]
    pub attacks: Vec<HeldAttack>,
}

impl GameState {
    pub fn first_round(rng: GameRng, players: Vec<PlayerId>) -> Self {
        Self {
            rng,
            round: f4x_core::world::FIRST_ROUND,
            phase: None,
            game_over: None,
            players,
            reactions: Vec::new(),
            attacks: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveFile {
    pub version: u32,
    pub game_version: String,
    pub game: GameState,
    pub world: Snapshot,
    #[serde(default)]
    pub plans: Plans,
}

pub struct Restored {
    pub game: Game,
    pub plans: Plans,
    pub notes: Vec<ContentIssue>,
}

impl std::fmt::Debug for Restored {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Restored")
            .field("state", &self.game.state)
            .field("notes", &self.notes)
            .finish_non_exhaustive()
    }
}

#[derive(Deserialize)]
pub(crate) struct Header {
    pub version: u32,
    #[serde(default)]
    pub game_version: String,
}

fn parse_error(e: impl std::fmt::Display) -> LoadError {
    LoadError::Parse(e.to_string())
}

impl SaveFile {
    pub fn to_text(&self) -> Result<String, LoadError> {
        let body = ron::ser::to_string_pretty(
            self,
            ron::ser::PrettyConfig::default()
                .depth_limit(3)
                .compact_arrays(true),
        )
        .map_err(parse_error)?;
        Ok(signed(&body))
    }

    pub fn from_text(text: &str) -> Result<Self, LoadError> {
        let header: Header = ron::from_str(text).map_err(|e| parse_error(e.code))?;
        with_setting_fallback(|| {
            if convert::is_old(header.version) {
                return read_save_body(header.version, || {
                    convert::from_old(text, &header.game_version)
                });
            }
            check_versions(header.version, &header.game_version)?;
            read_save_body(header.version, || ron::from_str(text).map_err(parse_error))
        })
    }

    pub fn restore(
        self,
        content: impl Into<Arc<Content>>,
        check: ContentCheck,
    ) -> Result<Restored, LoadError> {
        let (mut world, battle, notes) = self.world.restore_with_battle(content, check)?;
        let mut state = self.game;
        if state.players.is_empty() {
            // A converted save: older games kept no list of players and made race players only when needed.
            world.add_race_players();
            state.players = turn_players(&world);
        }
        let mut game = Game::new(world, state.rng.clone());
        game.world.set_round(state.round);
        game.state = state;
        game.battle = battle;
        Ok(Restored {
            game,
            plans: self.plans,
            notes,
        })
    }
}

impl Game {
    pub fn save_file(&self, plans: Plans) -> SaveFile {
        SaveFile {
            version: SAVE_VERSION,
            game_version: GAME_VERSION.to_string(),
            game: self.state.clone(),
            world: self.world.snapshot_in(self.battle.as_ref()),
            plans,
        }
    }
}

/// A crash while saving never leaves a half-written save over a good one.
pub fn save_game(path: &Path, game: &Game, plans: Plans) -> Result<(), SaveError> {
    let text = game.save_file(plans).to_text().map_err(SaveError::Load)?;
    write_text(path, &text)
}

#[derive(Debug)]
pub struct Loaded {
    pub game: Game,
    pub plans: Plans,
    pub integrity: Integrity,
    pub notes: Vec<ContentIssue>,
}

impl std::fmt::Debug for Game {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Game")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

pub fn load_game(path: &Path, content: Content, check: ContentCheck) -> Result<Loaded, SaveError> {
    let text = read_text(path)?;
    let content = Arc::new(content);
    let restored = with_content_fallback(&content, || {
        SaveFile::from_text(&text)?.restore(content.clone(), check)
    })?;
    Ok(Loaded {
        game: restored.game,
        plans: restored.plans,
        integrity: Snapshot::integrity(&text),
        notes: restored.notes,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveSummary {
    pub wizard: String,
    pub turn: u32,
    pub finished: bool,
}

pub fn saved_mods(path: &Path) -> Result<Vec<f4x_def::modding::ModRecord>, SaveError> {
    let save = SaveFile::from_text(&read_text(path)?).map_err(SaveError::Load)?;
    Ok(save.world.mods)
}

pub fn summarize_save(path: &Path) -> Result<SaveSummary, SaveError> {
    let save = SaveFile::from_text(&read_text(path)?).map_err(SaveError::Load)?;
    let human = save.world.human.unwrap_or(0);
    let wizard = save
        .world
        .wizards
        .iter()
        .find(|w| w.player == human)
        .or_else(|| save.world.wizards.first())
        .map_or_else(String::new, |w| w.name.clone());
    Ok(SaveSummary {
        wizard,
        turn: save.game.round,
        finished: save.game.game_over.is_some(),
    })
}
