//! Command logs and replays: a saved game plus every command and turn step since. Units and cities
//! are written as creation numbers (`f4x_core::world::stable_ref`).

use std::sync::Arc;

use serde::{Deserialize, Serialize};

use f4x_core::player::PlayerId;
use f4x_core::world::save::{check_versions, ContentCheck, LoadError, SAVE_VERSION};
use f4x_core::world::{Command, Event};
use f4x_def::content::Content;

use super::save::SaveFile;
use super::step::Step;
use super::Game;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Replay {
    pub version: u32,
    pub start: SaveFile,
    pub entries: Vec<Entry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Entry {
    Command(PlayerId, String),
    Step(Step),
}

impl Entry {
    fn is_saved_location(&self) -> bool {
        // A command is kept as its text, which begins with its name.
        matches!(self, Self::Command(_, text) if text.starts_with("SaveLocation"))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayError {
    NotRecording,
    Load(String),
    Unresolved(usize),
}

pub(super) struct Recording {
    start: SaveFile,
    entries: Vec<Entry>,
}

/// The header structs carry the names of the ones they stand for, which RON checks.
mod header {
    use serde::Deserialize;

    #[derive(Deserialize)]
    pub struct Start {
        #[serde(default)]
        pub game_version: String,
    }

    #[derive(Deserialize)]
    pub struct Replay {
        pub version: u32,
        pub start: Start,
    }
}

impl Game {
    pub fn start_recording(&mut self) {
        self.recording = Some(Recording {
            start: self.save_file(Vec::new()),
            entries: Vec::new(),
        });
    }

    pub fn is_recording(&self) -> bool {
        self.recording.is_some()
    }

    pub fn stop_recording(&mut self) -> Option<Replay> {
        let r = self.recording.take()?;
        Some(Replay {
            version: SAVE_VERSION,
            start: r.start,
            entries: r.entries,
        })
    }

    pub fn replay_so_far(&self) -> Result<Replay, ReplayError> {
        let r = self.recording.as_ref().ok_or(ReplayError::NotRecording)?;
        Ok(Replay {
            version: SAVE_VERSION,
            start: r.start.clone(),
            entries: r.entries.clone(),
        })
    }

    /// Written before it runs: it names entities that may not survive it.
    pub(super) fn record_command(&mut self, player: PlayerId, command: &Command) {
        let Some(recording) = self.recording.as_mut() else {
            return;
        };
        match self.world.command_to_text(command) {
            Some(text) => recording.entries.push(Entry::Command(player, text)),
            None => self.recording = None,
        }
    }

    pub(super) fn record_step(&mut self, step: Step) {
        if let Some(recording) = self.recording.as_mut() {
            recording.entries.push(Entry::Step(step));
        }
    }

    pub(super) fn recorded(&self) -> usize {
        self.recording.as_ref().map_or(0, |r| r.entries.len())
    }

    #[cfg(feature = "testutil")]
    pub fn recorded_entries(&self) -> usize {
        self.recorded()
    }

    #[cfg(feature = "testutil")]
    pub fn recorded_since(&self, from: usize) -> &[Entry] {
        self.recording
            .as_ref()
            .map_or(&[], |r| r.entries.get(from..).unwrap_or(&[]))
    }

    /// The saved locations since stay in the log, as they stay in the game.
    pub(super) fn forget_commands_after(&mut self, kept: usize) {
        if let Some(r) = self.recording.as_mut() {
            let taken_back = r.entries.split_off(kept.min(r.entries.len()));
            r.entries
                .extend(taken_back.into_iter().filter(Entry::is_saved_location));
        }
    }

    pub(super) fn forget_last_command(&mut self) {
        if let Some(r) = self.recording.as_mut() {
            r.entries.pop();
        }
    }
}

impl Replay {
    pub fn to_text(&self) -> Result<String, LoadError> {
        let body =
            ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default().depth_limit(8))
                .map_err(|e| LoadError::Parse(e.to_string()))?;
        Ok(format!("// f4x replay, version {}\n{body}\n", self.version))
    }

    pub fn from_text(text: &str) -> Result<Self, ReplayError> {
        let load = |e: String| ReplayError::Load(e);
        let h: header::Replay =
            ron::from_str(text).map_err(|e| load(LoadError::Parse(e.to_string()).to_string()))?;
        check_versions(h.version, &h.start.game_version).map_err(|e| load(e.to_string()))?;
        ron::from_str(text).map_err(|e| load(e.to_string()))
    }

    pub fn play(
        &self,
        content: impl Into<Arc<Content>>,
        count: usize,
    ) -> Result<(Game, Vec<Vec<Event>>), ReplayError> {
        let mut game = self
            .start
            .clone()
            .restore(content, ContentCheck::Strict)
            .map_err(|e| ReplayError::Load(format!("{e:?}")))?
            .game;
        game.start_recording();
        game.replaying = true;
        let mut all = Vec::new();
        for (i, entry) in self.entries.iter().take(count).enumerate() {
            let (player, text) = match entry {
                Entry::Command(player, text) => (*player, text),
                Entry::Step(step) => {
                    all.push(game.take(*step));
                    continue;
                }
            };
            let command = game
                .world
                .command_from_text(text)
                .ok_or(ReplayError::Unresolved(i))?;
            all.push(game.apply(player, command));
        }
        game.replaying = false;
        Ok((game, all))
    }
}
