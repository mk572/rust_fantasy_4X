//! State for behaviour a rule set switches on.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::map::Position;
use crate::player::PlayerId;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extras {
    #[serde(default)]
    pub struck_outposts: Vec<Position>,
    #[serde(default)]
    pub time_stop_upkeep: i32,
    #[serde(default)]
    pub time_stop_casts: u32,
    #[serde(default)]
    pub time_stop_turns: u32,
    #[serde(default)]
    pub bindings: BTreeMap<PlayerId, (u32, u32)>,
    /// The spells a wizard may cast for nothing, and how often.
    #[serde(default)]
    pub free_casts: BTreeMap<PlayerId, BTreeMap<f4x_def::rules::SpellId, u32>>,
}
