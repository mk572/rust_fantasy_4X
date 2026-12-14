//! What the world keeps for behaviour a rule set switches on (`spell_effects.changes`): saved with
//! the game, empty in a game that switches none of it on.
//!
//! Tests: `f4x-ai`'s `mod_caster_of_magic.rs`.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::map::Position;
use crate::player::PlayerId;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extras {
    /// Outposts a strike ruined: each goes as its owner's turn begins.
    #[serde(default)]
    pub struck_outposts: Vec<Position>,
    /// What Time Stop's upkeep has grown by since it was cast.
    #[serde(default)]
    pub time_stop_upkeep: i32,
    /// For each wizard who has used Spell Binding: how often, and in which round last.
    #[serde(default)]
    pub bindings: BTreeMap<PlayerId, (u32, u32)>,
}
