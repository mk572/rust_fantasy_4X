//! The game's side of the casts of battle units (`f4x_battle::battlemagic::unit_cast` has the
//! rules: what a unit may cast, what it costs, the demon): Evil Omens, the enemy's Counter Magic
//! and the node, the wizard's retorts and the spell's effect on the world.
//!
//! Tests: in battle/tests.rs (`a_hero_casts_an_innate_spell_...`, `the_legal_unit_casts_...` and the demon tests).

use super::*;
use crate::world::rng::GameRng;
pub use f4x_battle::battlemagic::unit_cast::{SpellSource, UnitSpell};

impl World {
    /// The spells a battle unit can cast, in the order of its sources. Those the battle cannot
    /// play are left out. While it is the unit's side to play, `castable` says whether it can
    /// cast each now.
    pub fn battle_unit_spells(&self, unit: usize) -> Vec<UnitSpell> {
        self.battle().map_or_else(Vec::new, |b| b.unit_spells(unit))
    }

    /// The casts the units of the side to play may make now: for each unit and spell it could
    /// cast, every aim the spell accepts and the mana that may go in. Like
    /// [`World::legal_battle_casts`], for the AI and the console.
    pub fn legal_unit_casts(&self) -> Vec<(usize, LegalCast)> {
        self.battle()
            .map_or_else(Vec::new, |b| b.legal_unit_casts())
    }

    /// Whether a unit can summon a demon now (for the AI and the menus).
    pub fn can_summon_demon(&self, unit: usize) -> bool {
        self.battle().is_some_and(|b| b.demon_squares(unit).is_ok())
    }

    /// A unit with Creature Summoning calls a demon (`Battle::summon_demon`).
    pub(in crate::battle) fn battle_summon_demon(
        &mut self,
        unit: usize,
    ) -> Result<Vec<Event>, BattleError> {
        let active = self.battle.as_mut().ok_or(BattleError::Over)?;
        let event = active.battle.summon_demon(unit)?;
        Ok(vec![Event::Battle(event)])
    }

    /// A unit casts a spell of its own.
    pub(in crate::battle) fn battle_unit_cast(
        &mut self,
        unit: usize,
        spell: SpellId,
        aim: SpellAim,
        mana: u32,
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, BattleError> {
        let battle = &mut self.battle.as_mut().ok_or(BattleError::Over)?.battle;
        let casting = battle.unit_cast(unit, spell, aim, mana)?;
        Ok(self.finish_battle_cast(casting, rng))
    }
}
