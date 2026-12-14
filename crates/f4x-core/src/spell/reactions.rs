//! What the lasting global spells do when a spell is cast overland: Seismic Mastery, Fairy Ring
//! and Power Link, and the prices Divine Order changes.

use f4x_def::half_int::HalfInt;
use f4x_def::rules::defs::CastContext;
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
    /// What a spell of `caster`, just cast overland, sets off.
    pub(crate) fn cast_reactions(
        &mut self,
        caster: PlayerId,
        spell: SpellId,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        // The listed cost: what books and retorts take off does not count.
        let cost = self.content.rules.spells.get(spell).cost;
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

    /// Seismic Mastery: a big spell of its wizard also shakes the largest city of a wizard they
    /// are at war with.
    pub(crate) fn seismic_mastery_strikes(
        &mut self,
        caster: PlayerId,
        spell: SpellId,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        // The listed cost, as for the other reactions.
        let cost = self.content.rules.spells.get(spell).cost;
        let least = self.content.rules.config.spell_effects.seismic_cast_cost;
        if cost < least || !self.has_global_effect(caster, GlobalEffect::SeismicMastery) {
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

    /// Under `seismic_is_aimed`: the earthquake is a spell paid for and waiting for its wizard's
    /// choice of city, unless the wizard is already casting something.
    fn ready_earthquake(&mut self, caster: PlayerId) -> Vec<Event> {
        let quake = self
            .content
            .rules
            .spells
            .iter()
            .find(|(_, d)| crate::spell::wizard::CityStrike::Earthquake.is_in(d))
            .map(|(id, _)| id);
        let busy = self.wizard(caster).is_none_or(|w| w.casting().is_some());
        let Some(quake) = quake.filter(|&q| !busy && self.spell_has_target(caster, q)) else {
            return Vec::new();
        };
        self.begin_casting_with(caster, quake, 0, 0);
        vec![Event::SpellReady {
            player: caster,
            spell: quake,
        }]
    }

    /// Fairy Ring: a dear spell of another wizard brings `owner` a creature they know how to
    /// summon, at their summoning circle. The more casting skill, the likelier a great one.
    fn fairy_ring_summons(&mut self, owner: PlayerId, cost: u32, rng: &mut GameRng) -> Vec<Event> {
        if cost < self.content.rules.config.spell_effects.fairy_ring_cast_cost {
            return Vec::new();
        }
        let Some(at) = self.summon_point(owner) else {
            return Vec::new();
        };
        let Some(wizard) = self.wizard(owner) else {
            return Vec::new();
        };
        let skill = wizard.casting_skill(&self.content.rules).max(0) as u32;
        let creatures: Vec<(u32, UnitId)> = wizard
            .known()
            .into_iter()
            .filter_map(|s| {
                let def = self.content.rules.spells.get(s);
                if !def.contexts.contains(&CastContext::Overland) {
                    return None;
                }
                def.effects.iter().find_map(|r| match r.effect {
                    Effect::Summon { unit, .. } => Some((def.cost.min(skill) + 1, unit)),
                    _ => None,
                })
            })
            .collect();
        let total: u32 = creatures.iter().map(|&(w, _)| w).sum();
        if total == 0 {
            return Vec::new();
        }
        let mut roll = rng.roll(total) - 1;
        for (weight, unit) in creatures {
            if roll < weight {
                let made = self.spawn_unit(owner, at, unit);
                return vec![Event::UnitCreated {
                    unit: made,
                    pos: at,
                }];
            }
            roll -= weight;
        }
        Vec::new()
    }

    /// Power Link: a cheap spell of another wizard feeds the link's owner.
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
        if let Some(t) = self.treasury_mut(owner) {
            t.mana += HalfInt::from_int(gain.min(i32::MAX as u32 / 4) as i32);
        }
    }

    /// Whether a wizard other than `caster` keeps Power Link, which turns Drain Power and Spell
    /// Blast aside.
    pub(crate) fn power_link_counters(&self, caster: PlayerId) -> bool {
        self.player_ids()
            .into_iter()
            .any(|p| p != caster && self.has_global_effect(p, GlobalEffect::PowerLink))
    }

    /// Whether the wizard sees the whole world (Nature Awareness, Seismic Mastery).
    pub fn sees_all(&self, player: PlayerId) -> bool {
        self.has_global_effect(player, GlobalEffect::NatureAwareness)
            || self.has_global_effect(player, GlobalEffect::SeismicMastery)
    }

    /// `cost` of `def` as the Divine Orders in force change it for `player`: the first counts in
    /// full (the caster's own, or one of another wizard), each further one by half.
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
