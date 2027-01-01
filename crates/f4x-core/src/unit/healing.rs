//! Healing at the turn change.

use crate::city::economy::Economy;
use crate::unit::{Hurt, UnitView};
use crate::world::rng::GameRng;
use crate::world::World;

pub(crate) fn healing(
    units: &UnitView,
    economy: &Economy,
    rng: &mut GameRng,
) -> Vec<(hecs::Entity, u32)> {
    let all = units.all_units();
    let hurt_of = |unit: hecs::Entity| units.ecs.get::<&Hurt>(unit).map_or(0, |h| h.0);
    let wounded_at: std::collections::HashSet<crate::map::Position> = all
        .iter()
        .filter(|&&u| hurt_of(u) > 0)
        .filter_map(|&u| units.unit_position(u))
        .collect();
    let mut healed_by_healer: Vec<hecs::Entity> = Vec::new();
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
        let unhealing = units.unit_abilities(unit).iter().any(|&a| {
            let abilities = &economy.content.rules.abilities;
            abilities.try_get(a).is_some_and(|d| d.no_healing)
        });
        if unhealing {
            continue;
        }
        let undead = units.unit_is_undead(unit);
        let regenerates = units
            .content
            .rules
            .regenerates(&units.unit_abilities(unit), undead)
            || !units.neutral_healing(unit).is_empty()
            || units
                .content
                .rules
                .regenerates(&units.option_gifts(unit).collect::<Vec<_>>(), false);
        if regenerates {
            out.push((unit, 0));
            continue;
        }
        if in_stream {
            out.push((unit, 0));
            continue;
        }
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
    pub(crate) fn heal_units(&mut self, player: crate::player::PlayerId, rng: &mut GameRng) {
        let units = UnitView::new(&self.ecs, &self.content);
        let economy = Economy::new(&self.ecs, self.map.as_ref(), &self.content);
        let mut plan = healing(&units, &economy, rng);
        if self.time_stopper().is_some_and(|keeper| keeper != player) {
            return;
        }
        plan.retain(|&(u, _)| self.units().unit_owner(u) == Some(player));
        for (unit, hurt) in plan {
            self.put(unit, Hurt(hurt));
        }
        self.mend_unhealing(player);
        self.take_rebel_toll(player);
    }

    fn global_spells_of(&self, player: crate::player::PlayerId) -> Vec<&f4x_def::rules::SpellDef> {
        self.wizard(player).map_or_else(Vec::new, |w| {
            w.global()
                .into_iter()
                .map(|s| self.content.rules.spells.get(s))
                .collect()
        })
    }

    fn mend_unhealing(&mut self, player: crate::player::PlayerId) {
        let heals: u32 = self
            .global_spells_of(player)
            .iter()
            .map(|d| d.mends_unhealing)
            .sum();
        if heals == 0 {
            return;
        }
        let units = self.units();
        let mended: Vec<(hecs::Entity, u32)> = units
            .all_units()
            .into_iter()
            .filter(|&u| units.unit_owner(u) == Some(player) && units.unit_is_death(u))
            .filter_map(|u| {
                let hurt = self.ecs.get::<&Hurt>(u).ok()?.0;
                (hurt > 0).then(|| (u, hurt.saturating_sub(heals)))
            })
            .collect();
        for (unit, hurt) in mended {
            self.put(unit, Hurt(hurt));
        }
    }

    fn take_rebel_toll(&mut self, player: crate::player::PlayerId) {
        if !self.global_spells_of(player).iter().any(|d| d.rebel_toll) {
            return;
        }
        let cities: Vec<(hecs::Entity, crate::player::PlayerId, crate::map::Position)> = self
            .economy()
            .cities()
            .into_iter()
            .map(|(e, c, p)| (e, c.owner, p))
            .collect();
        for (city, owner, at) in cities {
            if owner == player || self.global_spells_of(owner).iter().any(|d| d.rebel_toll) {
                continue;
            }
            let rebels = self.economy().city_economy(city).map_or(0, |e| e.rebels);
            let damage = rebels.div_ceil(2);
            if damage == 0 {
                continue;
            }
            for unit in self.units().units_at(at) {
                let had = self.ecs.get::<&Hurt>(unit).map_or(0, |h| h.0);
                self.put(unit, Hurt(had + damage));
            }
        }
    }
}

impl World {
    /// The original left such units alive at zero or less (1.50 note row 138).
    /// In the order of their serials.
    pub(crate) fn units_without_hit_points(&self) -> Vec<hecs::Entity> {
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
        hurt.retain(|&unit| self.units().unit_hits(unit).0 == 0);
        self.units().sort_by_serial(&mut hurt);
        hurt
    }

    pub(crate) fn remove_the_dead(&mut self, dead: Vec<hecs::Entity>) -> Vec<crate::world::Event> {
        let mut events = Vec::new();
        for unit in dead {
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
