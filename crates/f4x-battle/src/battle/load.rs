//! Checks on a battle read back from a save.

use f4x_def::id::Serial;
use f4x_def::rules::{Rules, SpellId};

use super::Battle;
use crate::unit::BattleUnit;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BattleLoadError {
    UnknownSpell(u16),
    OnePlayerOnBothSides,
    UnitsOutOfOrder,
}

impl Battle {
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

    pub fn check_shape(&self) -> Result<(), BattleLoadError> {
        if self.attacker == self.defender {
            return Err(BattleLoadError::OnePlayerOnBothSides);
        }
        if self.units.iter().enumerate().any(|(i, u)| u.id != i) {
            return Err(BattleLoadError::UnitsOutOfOrder);
        }
        Ok(())
    }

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
