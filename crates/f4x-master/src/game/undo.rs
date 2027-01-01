//! Undo within a turn. A command that explored, drew random numbers or started a battle cannot be
//! taken back, nor anything before it: no unfair look or second try.

use f4x_core::world::save::Snapshot;
use f4x_core::world::{Command, Event};

use super::save::GameState;
use super::Game;

const DEPTH: usize = 32;

struct Entry {
    state: GameState,
    snapshot: Snapshot,
    label: String,
    recorded: usize,
}

#[derive(Default)]
pub(super) struct History {
    on: bool,
    entries: Vec<Entry>,
    grouped: bool,
    cut: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UndoError {
    NothingToUndo,
    Failed,
}

fn label_of(command: &Command) -> String {
    let text = format!("{command:?}");
    text.split(|c: char| !c.is_alphanumeric())
        .next()
        .unwrap_or("command")
        .to_string()
}

fn refused(events: &[Event]) -> bool {
    events.iter().any(|e| matches!(e, Event::Rejected(_)))
}

impl Game {
    pub fn set_undo(&mut self, on: bool) {
        self.history.on = on;
        if !on {
            self.history.entries.clear();
        }
    }

    pub fn undo_enabled(&self) -> bool {
        self.history.on
    }

    pub fn can_undo(&self) -> bool {
        !self.history.entries.is_empty()
    }

    pub(super) fn forget_history(&mut self) {
        self.history.entries.clear();
        self.history.cut = true;
    }

    pub fn as_one_step<R>(&mut self, run: impl FnOnce(&mut Self) -> R) -> R {
        if self.history.grouped {
            return run(self);
        }
        let before = std::mem::take(&mut self.history.entries);
        self.history.grouped = true;
        self.history.cut = false;
        let result = run(self);
        self.history.grouped = false;
        let first = std::mem::replace(&mut self.history.entries, before)
            .into_iter()
            .next();
        if self.history.cut {
            self.history.entries.clear();
        } else if let Some(entry) = first {
            self.history.entries.push(entry);
            self.trim_history();
        }
        result
    }

    fn trim_history(&mut self) {
        if self.history.entries.len() > DEPTH {
            self.history.entries.remove(0);
        }
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.history.entries.last().map(|e| e.label.as_str())
    }

    pub(super) fn run_undoable(&mut self, command: Command) -> Vec<Event> {
        // A saved location stays when a command is taken back, so it is no step of its own.
        let lasting = matches!(command, Command::SaveLocation { .. });
        if !self.history.on || self.battle.is_some() || lasting {
            return self
                .world
                .apply_in(&mut self.battle, command, &mut self.state.rng);
        }
        let ends_history = matches!(command, Command::Battle(_) | Command::EnterSite { .. });
        let label = label_of(&command);
        let state = self.state.clone();
        let snapshot = (!ends_history).then(|| self.world.snapshot());
        let (draws, explored) = (self.draws(), self.world.explored_total());
        let events = self
            .world
            .apply_in(&mut self.battle, command, &mut self.state.rng);
        if refused(&events) {
            return events;
        }
        let irreversible = ends_history
            || self.draws() != draws
            || self.world.explored_total() != explored
            || self.battle.is_some()
            || events
                .iter()
                .any(|e| matches!(e, Event::BattleStarted { .. }));
        if irreversible {
            self.forget_history();
        } else if let Some(snapshot) = snapshot {
            let recorded = self.recorded().saturating_sub(1);
            self.history.entries.push(Entry {
                state,
                snapshot,
                label,
                recorded,
            });
            if !self.history.grouped {
                self.trim_history();
            }
        }
        events
    }

    /// Units and cities are rebuilt with new `hecs` entities: find them by creation number.
    pub fn undo(&mut self) -> Result<String, UndoError> {
        let entry = self.history.entries.pop().ok_or(UndoError::NothingToUndo)?;
        let content = self.world.shared_content();
        match entry.snapshot.clone().restore(content) {
            Ok(mut world) => {
                // A save carries no name lists, so they are kept.
                world.set_names(self.world.names().clone());
                world.keep_locations_of(&self.world);
                self.world = world;
                self.state = entry.state;
                self.forget_commands_after(entry.recorded);
                Ok(entry.label)
            }
            Err(_) => {
                self.history.entries.push(entry);
                Err(UndoError::Failed)
            }
        }
    }
}
