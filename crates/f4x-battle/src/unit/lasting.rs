//! The lasting spells cast on a unit in a battle.

use f4x_def::id::PlayerId;
use f4x_def::rules::stats::Modifier;
use f4x_def::rules::{Ability, SpellId};

use super::BattleUnit;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Lasting {
    pub spell: SpellId,
    pub caster: PlayerId,
    pub mods: Vec<Modifier>,
    pub grants: Vec<Ability>,
}

/// A curse that outlasts the battle it was cast in and is met again in the next.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LastingCurse {
    pub curse: Lasting,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warps: Vec<super::WarpKind>,
}

impl BattleUnit {
    pub fn web_closes(&mut self, web_hits: i32) {
        self.web_hits = web_hits;
        self.end_moves();
        self.attacked = true;
    }

    pub fn combat_spells(&self) -> Vec<(SpellId, PlayerId)> {
        self.lasting.iter().map(|l| (l.spell, l.caster)).collect()
    }
}
