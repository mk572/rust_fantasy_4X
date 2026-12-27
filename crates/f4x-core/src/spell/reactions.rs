//! What global spells do when a spell is cast.

use f4x_def::half_int::HalfInt;
use f4x_def::rules::defs::{CastContext, Rarity};
use f4x_def::rules::effects::Effect;
use f4x_def::rules::{Duration, SpellDef, SpellTarget, UnitId};

use crate::city::economy::Population;
use crate::diplomacy::Treaty;
use crate::player::PlayerId;
use crate::rules::SpellId;
use crate::spell::global_enchantment::{GlobalEffect, GLOBAL_EFFECT};
use crate::world::rng::GameRng;
use crate::world::{Event, World};

impl World {
    fn listed_overland_price(&self, spell: SpellId) -> u32 {
        let rules = &self.content.rules;
        let def = rules.spells.get(spell);
        def.overland_price(&rules.config)
    }

    pub(crate) fn cast_reactions(
        &mut self,
        caster: PlayerId,
        spell: SpellId,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        if self.time_stopper().is_some() {
            self.extras.time_stop_casts += 1;
        }
        let cost = self.listed_overland_price(spell);
        let mut events = Vec::new();
        let others: Vec<PlayerId> = self
            .player_ids()
            .into_iter()
            .filter(|&p| p != caster)
            .collect();
        for &other in &others {
            if self.has_global_effect(other, GlobalEffect::FairyRing) {
                events.extend(self.fairy_ring_summons(other, cost, rng));
            }
            if self.has_global_effect(other, GlobalEffect::PowerLink) {
                self.power_link_gains(other, cost);
            }
        }
        events
    }

    pub(crate) fn seismic_mastery_strikes(
        &mut self,
        caster: PlayerId,
        spell: SpellId,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let cost = self.listed_overland_price(spell);
        let least = self.content.rules.config.spell_effects.seismic_cast_cost;
        // Not for its own casting (the changelog of Caster of Magic, and `Spells.pas`).
        let itself = GlobalEffect::SeismicMastery.is_in(self.content.rules.spells.get(spell));
        if itself || cost < least || !self.has_global_effect(caster, GlobalEffect::SeismicMastery) {
            return Vec::new();
        }
        if self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .seismic_is_aimed
        {
            return self.ready_earthquake(caster);
        }
        let economy = self.economy();
        let target = economy
            .cities()
            .into_iter()
            .filter(|(_, info, _)| {
                info.owner != caster && self.diplomacy.treaty(caster, info.owner) == Treaty::War
            })
            .max_by_key(|&(city, _, _)| self.ecs.get::<&Population>(city).map_or(0, |p| p.figures))
            .map(|(city, _, _)| city);
        target
            .and_then(|city| self.earthquake(city, rng).ok())
            .into_iter()
            .collect()
    }

    fn ready_earthquake(&mut self, caster: PlayerId) -> Vec<Event> {
        let quake = self
            .content
            .rules
            .spells
            .iter()
            .find(|(_, d)| crate::spell::wizard::CityStrike::Earthquake.is_in(d))
            .map(|(id, _)| id);
        quake.map_or_else(Vec::new, |quake| self.ready_for_nothing(caster, quake))
    }

    /// The spell a kept one earns its wizard for a great spell, to aim at once (`Spells.pas`, "Seismic Mastery EQ").
    pub(crate) fn follow_up_to(&mut self, caster: PlayerId, great: SpellId) -> Vec<Event> {
        let rules = &self.content.rules;
        let cost = rules.spells.get(great).cost;
        let kept = self.wizard(caster).map(|w| w.global()).unwrap_or_default();
        let earned = kept
            .into_iter()
            .filter(|&s| s != great)
            .filter_map(|s| rules.spells.get(s).follow_up)
            .find(|f| cost >= f.cost_at_least);
        earned.map_or_else(Vec::new, |f| self.ready_for_nothing(caster, f.spell))
    }

    fn ready_for_nothing(&mut self, caster: PlayerId, spell: SpellId) -> Vec<Event> {
        let busy = self.wizard(caster).is_none_or(|w| w.casting().is_some());
        if busy || !self.spell_has_target(caster, spell) {
            return Vec::new();
        }
        self.begin_casting_with(caster, spell, 0, 0);
        vec![Event::SpellReady {
            player: caster,
            spell,
        }]
    }

    fn fairy_ring_summons(&mut self, owner: PlayerId, cost: u32, rng: &mut GameRng) -> Vec<Event> {
        let numbers = &self.content.rules.config.spell_effects;
        if cost < numbers.fairy_ring_cast_cost {
            return Vec::new();
        }
        let (per_roll, percent) = (
            numbers.fairy_ring_skill_per_roll.max(1),
            numbers.fairy_ring_roll_percent,
        );
        let Some(at) = self.summon_point(owner) else {
            return Vec::new();
        };
        let Some(wizard) = self.wizard(owner) else {
            return Vec::new();
        };
        let skill = wizard.casting_skill(&self.content.rules).max(0) as u32;
        let creatures: Vec<(Rarity, UnitId)> = wizard
            .known()
            .into_iter()
            .filter_map(|s| {
                let def = self.content.rules.spells.get(s);
                if !def.contexts.contains(&CastContext::Overland) {
                    return None;
                }
                def.effects.iter().find_map(|r| match r.effect {
                    Effect::Summon { unit, .. } => Some((def.rarity, unit)),
                    _ => None,
                })
            })
            .collect();
        if creatures.is_empty() {
            return Vec::new();
        }
        let successes = (0..skill / per_roll)
            .filter(|_| rng.roll(100) <= percent)
            .count();
        let wanted = successes.clamp(1, Rarity::VeryRare as usize);
        let found = creatures
            .iter()
            .map(|&(r, _)| r as usize)
            .filter(|&r| r <= wanted)
            .max()
            .or_else(|| creatures.iter().map(|&(r, _)| r as usize).max());
        let pool: Vec<UnitId> = creatures
            .into_iter()
            .filter(|&(r, _)| Some(r as usize) == found)
            .map(|(_, unit)| unit)
            .collect();
        let unit = pool[rng.roll(pool.len() as u32) as usize - 1];
        let made = self.spawn_unit(owner, at, unit);
        vec![Event::UnitCreated {
            unit: made,
            pos: at,
        }]
    }

    fn power_link_gains(&mut self, owner: PlayerId, cost: u32) {
        let numbers = self.content.rules.config.spell_effects.power_link;
        if self.time_stopper().is_some() {
            return;
        }
        let gain = if cost < numbers.cheap_below {
            cost * numbers.cheap_times
        } else {
            numbers.up_to.saturating_sub(cost)
        };
        let gain = gain.min(i32::MAX as u32 / 4) as i32;
        if let Some(pool) = numbers.pool {
            if let Some((mut w, _)) = self.wizard_mut_with_rules(owner) {
                let mut store = w.get_mut::<crate::wizard::sheet::PowerStores>();
                store.link = (store.link + gain).min(pool.most);
            }
        } else if let Some(t) = self.treasury_mut(owner) {
            t.mana += HalfInt::from_int(gain);
        }
    }

    /// The power the pool of a wizard's link gives this turn.
    pub(crate) fn link_power(&self, player: PlayerId) -> i32 {
        let Some(pool) = self.content.rules.config.spell_effects.power_link.pool else {
            return 0;
        };
        match self.wizard(player) {
            Some(w) if self.has_global_effect(player, GlobalEffect::PowerLink) => {
                w.link_store() * pool.percent / 100
            }
            _ => 0,
        }
    }

    /// Takes `drawn` out of the pool; all of it when it is gone with the link.
    pub(crate) fn drain_link(&mut self, player: PlayerId, drawn: i32) {
        let Some(pool) = self.content.rules.config.spell_effects.power_link.pool else {
            return;
        };
        let gone = pool.lost_with_link && !self.has_global_effect(player, GlobalEffect::PowerLink);
        if let Some((mut w, _)) = self.wizard_mut_with_rules(player) {
            let mut store = w.get_mut::<crate::wizard::sheet::PowerStores>();
            store.link = if gone { 0 } else { store.link - drawn };
        }
    }

    pub(crate) fn power_link_counters(&self, caster: PlayerId) -> bool {
        let numbers = &self.content.rules.config.spell_effects.power_link;
        if numbers.pool.is_some() {
            return false;
        }
        self.player_ids()
            .into_iter()
            .any(|p| p != caster && self.has_global_effect(p, GlobalEffect::PowerLink))
    }

    pub(crate) fn rune_array_counters(&self, caster: PlayerId) -> bool {
        self.player_ids()
            .into_iter()
            .any(|p| p != caster && self.has_global_effect(p, GlobalEffect::RuneArray))
    }

    pub fn sees_all(&self, player: PlayerId) -> bool {
        self.has_global_effect(player, GlobalEffect::NatureAwareness)
            || self.has_global_effect(player, GlobalEffect::SeismicMastery)
            || self.has_global_effect(player, GlobalEffect::Clairvoyance)
    }

    pub(crate) fn divine_order_cost(&self, def: &SpellDef, cost: i32, in_battle: bool) -> i32 {
        let kept = self
            .player_ids()
            .into_iter()
            .filter(|&p| self.has_global_effect(p, GlobalEffect::DivineOrder))
            .count();
        if kept == 0 || def.fixed_cost {
            return cost;
        }
        let numbers = self.content.rules.config.spell_effects.divine_order;
        let summons = def
            .effects
            .iter()
            .any(|r| matches!(r.effect, Effect::Summon { .. }));
        let on_city_or_unit = matches!(
            def.target,
            SpellTarget::OwnCity
                | SpellTarget::EnemyCity
                | SpellTarget::OwnUnit
                | SpellTarget::EnemyUnit
                | SpellTarget::AnyUnit
        );
        let percent = if in_battle {
            numbers.combat_percent
        } else if summons {
            numbers.summon_percent
        } else if def.duration != Duration::Instant && on_city_or_unit {
            numbers.city_and_unit_percent
        } else if def.duration != Duration::Instant && def.hook_args(GLOBAL_EFFECT).is_some() {
            numbers.global_percent
        } else {
            0
        };
        (0..kept).fold(cost, |cost, copy| {
            let percent = if copy == 0 { percent } else { percent / 2 };
            cost + cost * percent / 100
        })
    }
}
