//! Chaos mutations.

use crate::rules::{ModOp, Modifier, Source, Stat, UnitKind};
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
        let all = units
            .unit_owner(unit)
            .is_some_and(|o| self.gets_every_change(o));
        let full = !all || self.missing_changes(unit).is_empty();
        if units.unit_is_mutated(unit) && full {
            return Err(TargetError::AlreadyMutated);
        }
        Ok(())
    }

    /// Whether the player keeps the enchantment under which channels give every change.
    pub(crate) fn gets_every_change(&self, player: crate::player::PlayerId) -> bool {
        let mutation = &self.content.rules.config.abilities.mutation;
        (mutation.every_change_under).is_some_and(|spell| self.has_global(player, spell))
    }

    fn missing_changes(&self, unit: hecs::Entity) -> Vec<Mutation> {
        let rules = &self.content.rules.config.abilities.mutation;
        [Mutation::Armor, Mutation::Wings, Mutation::Breath]
            .into_iter()
            .filter(|m| !self.units().unit_has_ability(unit, m.marker(rules)))
            .collect()
    }

    fn mutations_for(&self, unit: hecs::Entity) -> Vec<Mutation> {
        let units = self.units();
        Mutation::open_to(
            &self.content.rules.config.abilities.mutation,
            units.unit_def(unit).map(|d| d.movement),
            |a| units.unit_has_ability(unit, a),
            units.unit_stat(unit, Stat::Ranged),
            units.unit_stat(unit, Stat::Thrown),
        )
    }

    /// The changes the unit gets: one, or all it lacks for a caster with every change.
    pub(crate) fn channel_into(
        &mut self,
        unit: hecs::Entity,
        caster: crate::player::PlayerId,
        rng: &mut GameRng,
    ) -> Vec<Mutation> {
        if self.gets_every_change(caster) && self.check_mutate(unit).is_ok() {
            let missing = self.missing_changes(unit);
            for &change in &missing {
                self.apply_mutation(unit, change);
            }
            return missing;
        }
        self.mutate(unit, rng).into_iter().collect()
    }

    /// The changes of chaos the heroes' own abilities have brought them to.
    fn grow_into_changes(&mut self, player: crate::player::PlayerId) {
        for unit in self.units().player_units(player) {
            let grants = self.items().hero_grants(unit);
            if grants.iter().all(|(_, g)| g.mutation.is_none()) {
                continue;
            }
            let missing = self.missing_changes(unit);
            for change in grants.into_iter().filter_map(|(_, g)| g.mutation) {
                if missing.contains(&change) {
                    self.apply_mutation(unit, change);
                }
            }
        }
    }

    /// Heroes with one of the changes get the others under the enchantment that gives them all.
    pub(crate) fn complete_changes(&mut self, player: crate::player::PlayerId) {
        self.grow_into_changes(player);
        if !self.gets_every_change(player) {
            return;
        }
        for unit in self.units().player_units(player) {
            let units = self.units();
            let hero = units
                .unit_def(unit)
                .is_some_and(|d| d.kind == UnitKind::Hero);
            if hero && units.unit_is_mutated(unit) {
                for change in self.missing_changes(unit) {
                    self.apply_mutation(unit, change);
                }
            }
        }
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
