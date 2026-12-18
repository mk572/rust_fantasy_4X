//! Healing at the turn change: wounded units mend, slowly in the field, faster in a city, with
//! healers helping. `healing` works out who mends by how much from the unit and city rules and
//! the generator; `World::heal_units` applies it.
//!
//! Tests: `tests/it/c9_unit.rs` (in a city, in the field, with a healer), `tests/it/c9_spell_unit.rs` and `tests/it/c9_spell_global.rs` (the healing spells).

use crate::city::economy::Economy;
use crate::rules::Ability;
use crate::unit::{Hurt, UnitView};
use crate::world::rng::GameRng;
use crate::world::World;

/// The wounds each hurt unit has afterwards, in the order the units are visited. The draws from
/// `rng` are one per hurt unit that mends by the city's or the field's rate.
pub(crate) fn healing(
    units: &UnitView,
    economy: &Economy,
    rng: &mut GameRng,
) -> Vec<(hecs::Entity, u32)> {
    let all = units.all_units();
    let hurt_of = |unit: hecs::Entity| units.ecs.get::<&Hurt>(unit).map_or(0, |h| h.0);
    // Only the squares with a wounded unit on them can have a healer that matters: the
    // (costly) test for the ability is made for the units on those squares only.
    let wounded_at: std::collections::HashSet<crate::map::Position> = all
        .iter()
        .filter(|&&u| hurt_of(u) > 0)
        .filter_map(|&u| units.unit_position(u))
        .collect();
    let mut healed_by_healer: Vec<hecs::Entity> = Vec::new();
    // Stacks that contain a healer get an extra share (`heal_healer`) of their hit points back.
    for &unit in &all {
        let Some(at) = units.unit_position(unit).filter(|p| wounded_at.contains(p)) else {
            continue;
        };
        if units.unit_is_healer(unit) {
            for other in units.units_at(at) {
                if units.unit_owner(other) == units.unit_owner(unit)
                    && !healed_by_healer.contains(&other)
                {
                    healed_by_healer.push(other);
                }
            }
        }
    }
    let mut out = Vec::new();
    for unit in all {
        let hurt = hurt_of(unit);
        if hurt == 0 {
            continue;
        }
        let (_, max) = units.unit_hits(unit);
        let owner = units.unit_owner(unit);
        let city = units
            .unit_position(unit)
            .and_then(|p| economy.city_at(p))
            .filter(|&c| economy.city_owner(c) == owner);
        let in_stream = city.is_some_and(|c| {
            economy.city_has_effect(c, crate::spell::city::CityEffect::StreamOfLife)
        });
        // A creature of Death does not mend, unless the rules let a Stream of Life heal those of
        // them that were not made undead (`stream_heals_death`).
        let stream_heals_death = economy
            .content
            .rules
            .config
            .spell_effects
            .stream_heals_death;
        if units.unit_is_death(unit)
            && !(in_stream && stream_heals_death && !units.unit_is_undead(unit))
        {
            continue;
        }
        let regeneration = Ability::new(54 /* regeneration */);
        let lost = units.unit_is_undead(unit)
            && units
                .content
                .rules
                .abilities
                .by_num(54 /* regeneration */)
                .is_some_and(|a| a.lost_by_raised);
        if units.unit_has_ability(unit, regeneration) && !lost {
            out.push((unit, 0));
            continue;
        }
        // Stream of Life: every unit in the city heals completely each turn.
        if in_stream {
            out.push((unit, 0));
            continue;
        }
        // The field's rate, a city's, or the best of the city's healing buildings (`city` of
        // `rules.ron`).
        let rules = &economy.content.rules.config.city;
        let divisor = match city {
            Some(c) => economy
                .content
                .rules
                .buildings
                .iter()
                .filter(|&(b, d)| d.heal_divisor > 0 && economy.city_has_building(c, b))
                .map(|(_, d)| d.heal_divisor)
                .min()
                .unwrap_or(rules.heal_city),
            None => rules.heal_field,
        }
        .max(1);
        let mut heal = max / divisor;
        if rng.roll(divisor) <= max % divisor {
            heal += 1;
        }
        if healed_by_healer.contains(&unit) {
            heal += max / rules.heal_healer.max(1);
        }
        out.push((unit, hurt.saturating_sub(heal.max(1))));
    }
    out
}

impl World {
    /// Wounded units mend (see [`healing`]).
    pub(crate) fn heal_units(&mut self, player: crate::player::PlayerId, rng: &mut GameRng) {
        let units = UnitView::new(&self.ecs, &self.content);
        let economy = Economy::new(&self.ecs, self.map.as_ref(), &self.content);
        let mut plan = healing(&units, &economy, rng);
        // Only `player`'s units heal; while Time Stop lasts, only its wizard's.
        if self.time_stopper().is_some_and(|keeper| keeper != player) {
            return;
        }
        plan.retain(|&(u, _)| self.units().unit_owner(u) == Some(player));
        for (unit, hurt) in plan {
            self.put(unit, Hurt(hurt));
        }
    }
}

impl World {
    /// A unit with no hit points left is dead, whatever took them: damage past what a spell that
    /// gave hit points leaves once it is dispelled or lapses, Charm of Life ending, an item put
    /// down. The original left such units alive at zero or less (row 138 of the 1.50 notes, which
    /// patches only the crash by setting them to one point on entering a battle). Run after every
    /// command, so no other rule has to account for a unit at zero; not during a battle, whose
    /// units are written back when it ends.
    pub(crate) fn remove_units_without_hit_points(&mut self) -> Vec<crate::world::Event> {
        if self.battle_between.is_some() {
            return Vec::new();
        }
        let mut hurt: Vec<hecs::Entity> = self
            .ecs
            .query::<(hecs::Entity, (&crate::unit::Unit, &Hurt))>()
            .iter()
            .filter(|(_, (_, h))| h.0 > 0)
            .map(|(e, _)| e)
            .collect();
        self.units().sort_by_serial(&mut hurt);
        let mut events = Vec::new();
        for unit in hurt {
            if self.units().unit_hits(unit).0 > 0 {
                continue;
            }
            let (owner, kind) = (
                self.units().unit_owner(unit),
                self.units().unit_kind_id(unit),
            );
            self.remove_unit(unit, crate::hero::Fate::Slain);
            if let (Some(player), Some(unit)) = (owner, kind) {
                events.push(crate::world::Event::UnitLost {
                    player,
                    unit,
                    cause: crate::world::LossCause::Wounds,
                });
            }
        }
        events
    }
}
