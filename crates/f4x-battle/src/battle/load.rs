//! Checks on a battle read back from a save: the spells it holds must be in the rules in force, its
//! two sides must be two players and its units numbered in order, and its item charges get their
//! entities back. Nothing here needs the world.
//!
//! The spell ids inside a battle are the spells' numbers, which stay the same from one version of
//! `spells.ron` to the next; loading only refuses a battle that holds a number the rules lack.
//!
//! The battle holds the overland items its fighters carry (`ItemCharge`) by creation number only;
//! [`Battle::bind_items`] puts the entities back once the world is loaded.
//!
//! Tests: `tests/it/c6_persist.rs`.

use f4x_def::id::Serial;
use f4x_def::rules::{Rules, SpellId};

use super::Battle;
use crate::unit::BattleUnit;

/// Why a saved battle could not be loaded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BattleLoadError {
    /// The battle holds a spell number the rules do not have.
    UnknownSpell(u16),
    /// The same player is on both sides.
    OnePlayerOnBothSides,
    /// The units are not numbered 0, 1, 2 ... in the order they stand in the list.
    UnitsOutOfOrder,
}

impl Battle {
    /// Check that every spell the battle holds is in the rules in force. Items still need
    /// [`Battle::bind_items`].
    pub fn check_spells(&self, rules: &Rules) -> Result<(), BattleLoadError> {
        let mut check = |spell: SpellId| -> Result<SpellId, BattleLoadError> {
            rules
                .spells
                .id_numbered(spell.num())
                .ok_or(BattleLoadError::UnknownSpell(spell.num()))
        };
        for side in &self.fields {
            for &(_, spell) in side {
                check(spell)?;
            }
        }
        for unit in &self.units {
            check_unit_spells(unit, &mut check)?;
        }
        Ok(())
    }

    /// Check that the battle is a battle: two different players, and every unit numbered by its
    /// place in the list (the rest of the battle reads the number as the place).
    pub fn check_shape(&self) -> Result<(), BattleLoadError> {
        if self.attacker == self.defender {
            return Err(BattleLoadError::OnePlayerOnBothSides);
        }
        if self.units.iter().enumerate().any(|(i, u)| u.id != i) {
            return Err(BattleLoadError::UnitsOutOfOrder);
        }
        Ok(())
    }

    /// Give each item charge its entity back, by creation number. An item that is gone is an
    /// `Err` with its number.
    pub fn bind_items(
        &mut self,
        entity_of: impl Fn(Serial) -> Option<hecs::Entity>,
    ) -> Result<(), Serial> {
        for unit in &mut self.units {
            for c in &mut unit.casting.item_charges {
                c.item = entity_of(c.serial).ok_or(c.serial)?;
            }
        }
        Ok(())
    }
}

/// Check every spell number a unit holds, and the one it was before its lasting spells.
fn check_unit_spells(
    unit: &BattleUnit,
    check: &mut impl FnMut(SpellId) -> Result<SpellId, BattleLoadError>,
) -> Result<(), BattleLoadError> {
    let casting = &unit.casting;
    for &spell in casting
        .innate
        .iter()
        .chain(casting.abilities.iter().map(|a| &a.spell))
    {
        check(spell)?;
    }
    for c in &casting.item_charges {
        check(c.spell)?;
    }
    for l in unit.lasting() {
        check(l.spell)?;
    }
    for &spell in &unit.sheet().enchantments {
        check(spell)?;
    }
    Ok(())
}
