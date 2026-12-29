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

/// What a battle gave a unit for good.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Kept {
    Weapons(u8),
    Armor(Ability),
    Change(f4x_def::rules::mutation::Mutation),
    Enchant(SpellId, PlayerId),
}

impl BattleUnit {
    /// What it takes home of the gifts of the battle: an enchantment only if nothing took it off again.
    pub fn takes_home(&self) -> Vec<Kept> {
        let mut kept = self.keeps.clone();
        kept.retain(|k| !matches!(k, Kept::Enchant(s, _) if !self.enchantments.contains(s)));
        kept
    }

    pub fn web_closes(&mut self, web_hits: i32) {
        self.web_hits = web_hits;
        self.end_moves();
        self.attacked = true;
    }

    pub fn combat_spells(&self) -> Vec<(SpellId, PlayerId)> {
        self.lasting.iter().map(|l| (l.spell, l.caster)).collect()
    }
}
