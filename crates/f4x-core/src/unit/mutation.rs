//! Chaos mutations.

use crate::rules::{ModOp, Modifier, MovementType, Source, Stat, UnitKind};
use crate::spell::target_error::TargetError;
use crate::unit::UnitView;
use crate::world::rng::GameRng;
use crate::world::World;

pub use f4x_def::rules::mutation::Mutation;

impl UnitView<'_> {
    pub fn unit_is_mutated(&self, unit: hecs::Entity) -> bool {
        self.unit_has_ability(unit, self.content.rules.config.abilities.mutation.mutated)
    }
}

impl World {
    pub fn check_mutate(&self, unit: hecs::Entity) -> Result<(), TargetError> {
        let units = self.units();
        let def = units.unit_def(unit).ok_or(TargetError::WrongTarget)?;
        if !(def.kind.is_normal() || def.kind == UnitKind::Hero) {
            return Err(TargetError::NotNormalUnit);
        }
        if units.unit_counts_as_undead(unit) {
            return Err(TargetError::Undead);
        }
        if units.unit_is_mutated(unit) {
            return Err(TargetError::AlreadyMutated);
        }
        Ok(())
    }

    fn mutations_for(&self, unit: hecs::Entity) -> Vec<Mutation> {
        let units = self.units();
        let mut options = vec![Mutation::Armor];
        let rules = &self.content.rules.config.abilities.mutation;
        let flies = units
            .unit_def(unit)
            .is_some_and(|d| matches!(d.movement, MovementType::Flying | MovementType::Sailing))
            || units.unit_has_ability(unit, rules.wings_ability);
        if !flies {
            options.push(Mutation::Wings);
        }
        let thrown = units.unit_stat(unit, Stat::Thrown);
        if units.unit_stat(unit, Stat::Ranged) <= 0
            && (thrown <= 0
                || (units.unit_has_ability(unit, rules.thrown_ability)
                    && thrown <= rules.thrown_most))
        {
            options.push(Mutation::Breath);
        }
        options
    }

    pub(crate) fn mutate(&mut self, unit: hecs::Entity, rng: &mut GameRng) -> Option<Mutation> {
        if self.check_mutate(unit).is_err() {
            return None;
        }
        let options = self.mutations_for(unit);
        let pick = options[rng.roll(options.len() as u32) as usize - 1];
        self.apply_mutation(unit, pick)?;
        Some(pick)
    }

    pub(crate) fn apply_mutation(&mut self, unit: hecs::Entity, pick: Mutation) -> Option<()> {
        let channels =
            crate::spell::unit_effect::UnitEffect::ChaosChannels.spell_in(&self.content.rules)?;
        let source = Source::Spell(channels);
        let rules = self.content.rules.config.abilities.mutation.clone();
        let who = crate::rules::exec::Target::Unit(unit);
        match pick {
            Mutation::Armor => self.add_temp_modifier(
                who,
                Modifier::new(Stat::Defense, ModOp::Add, rules.armor_defense, source),
            ),
            Mutation::Wings => {
                self.grant_temp_ability(who, rules.wings_ability);
                self.add_temp_modifier(
                    who,
                    Modifier::new(Stat::Moves, ModOp::Min, rules.wings_moves, source),
                );
            }
            Mutation::Breath => {
                self.grant_temp_ability(who, rules.breath_ability);
                self.add_temp_modifier(
                    who,
                    Modifier::new(Stat::Thrown, ModOp::Set, rules.breath_strength, source),
                );
            }
        }
        self.grant_temp_ability(who, rules.mutated);
        self.grant_temp_ability(who, pick.marker(&rules));
        Some(())
    }

    pub(crate) fn doom_mastery_mutates(
        &mut self,
        unit: hecs::Entity,
        owner: crate::player::PlayerId,
        rng: &mut GameRng,
    ) {
        if !self.has_global_effect(
            owner,
            crate::spell::global_enchantment::GlobalEffect::DoomMastery,
        ) || self.check_mutate(unit).is_err()
        {
            return;
        }
        self.mutate(unit, rng);
    }
}
