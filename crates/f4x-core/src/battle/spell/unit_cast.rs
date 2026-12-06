//! The game's side of the casts of battle units (`f4x_battle::battlemagic::unit_cast` has the
//! rules: what a unit may cast, what it costs, the demon): Evil Omens, the enemy's Counter Magic
//! and the node, the wizard's retorts and the spell's effect on the world.
//!
//! Tests: in battle/tests.rs (`a_hero_casts_an_innate_spell_...`, `the_legal_unit_casts_...` and the demon tests).

use super::*;
use crate::battle::world::ActiveBattle;
use crate::world::rng::GameRng;
pub use f4x_battle::battlemagic::unit_cast::{SpellSource, UnitSpell};

impl World {
    /// A unit with Creature Summoning calls a demon (`Battle::summon_demon`).
    pub(in crate::battle) fn battle_summon_demon(
        &mut self,
        slot: &mut Option<ActiveBattle>,
        unit: usize,
    ) -> Result<Vec<Event>, BattleError> {
        let active = slot.as_mut().ok_or(BattleError::Over)?;
        let event = active.battle.summon_demon(unit)?;
        Ok(vec![Event::Battle(event)])
    }

    /// A unit casts a spell of its own.
    pub(in crate::battle) fn battle_unit_cast(
        &mut self,
        slot: &mut Option<ActiveBattle>,
        unit: usize,
        spell: SpellId,
        aim: SpellAim,
        mana: u32,
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, BattleError> {
        let battle = &mut slot.as_mut().ok_or(BattleError::Over)?.battle;
        let casting = battle.unit_cast(unit, spell, aim, mana)?;
        Ok(self.finish_battle_cast(slot, casting, rng))
    }
}
