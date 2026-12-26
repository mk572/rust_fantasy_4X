//! Undead units.

use crate::unit::{Unit, UnitView};
use crate::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Undead;

pub const DEATH: crate::rules::Realm = crate::rules::Realm::Death;

impl UnitView<'_> {
    pub fn unit_is_undead(&self, unit: hecs::Entity) -> bool {
        self.ecs.get::<&Undead>(unit).is_ok() || super::bare::made_undead(unit)
    }

    pub fn unit_is_black_channeled(&self, unit: hecs::Entity) -> bool {
        self.unit_effects(unit)
            .contains(crate::spell::unit_effect::UnitEffect::BlackChannels)
    }

    pub fn unit_counts_as_undead(&self, unit: hecs::Entity) -> bool {
        self.unit_is_undead(unit) || self.unit_is_black_channeled(unit)
    }

    pub fn unit_realm(&self, unit: hecs::Entity) -> Option<crate::rules::Realm> {
        self.unit_realm_with(unit, self.unit_is_mutated(unit))
    }

    pub(crate) fn unit_realm_with(
        &self,
        unit: hecs::Entity,
        mutated: bool,
    ) -> Option<crate::rules::Realm> {
        if self.unit_counts_as_undead(unit) {
            return Some(DEATH);
        }
        if mutated {
            return Some(crate::rules::Realm::Chaos);
        }
        self.enchanted_realm(unit)
            .or_else(|| self.items().hero_realm(unit))
            .or_else(|| self.unit_def(unit).and_then(|d| d.realm))
    }

    /// The realm an enchantment makes the unit a creature of.
    fn enchanted_realm(&self, unit: hecs::Entity) -> Option<crate::rules::Realm> {
        let def = self.unit_def(unit)?;
        let spells = &self.content.rules.spells;
        let on: Vec<_> = self.unit_enchantments(unit);
        let summoned = def.kind == crate::rules::UnitKind::Summoned;
        on.iter()
            .find_map(|&(s, _)| spells.get(s).turns_into)
            .or_else(|| {
                on.iter()
                    .filter(|_| summoned)
                    .find_map(|&(s, _)| spells.get(s).turns_summoned_into)
            })
    }

    pub fn unit_is_death(&self, unit: hecs::Entity) -> bool {
        self.unit_realm(unit) == Some(DEATH)
    }
}

pub(crate) fn make_undead(ecs: &mut hecs::World, unit: hecs::Entity) -> bool {
    if ecs.get::<&Unit>(unit).is_err() {
        return false;
    }
    crate::world::put_in(ecs, unit, Undead);
    crate::spell::instance::remove_on(
        ecs,
        crate::spell::instance::SpellTarget::Unit(unit),
        |_, _| true,
    );
    true
}

impl World {
    pub fn make_undead(&mut self, unit: hecs::Entity) -> bool {
        make_undead(&mut self.ecs, unit)
    }
}
