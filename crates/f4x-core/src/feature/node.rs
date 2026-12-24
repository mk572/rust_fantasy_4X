//! Magic nodes: generation, melding and power.

use crate::rules::{Ability, Realm};
use crate::world::rng::GameRng;
use serde::{Deserialize, Serialize};

use crate::feature::entity::NodeInfo;
use crate::player::PlayerId;

use crate::world::{Event, World};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    pub realm: Realm,
    pub power: u8,
    pub aura: Vec<(u32, u32)>,
    #[serde(default)]
    pub guardian: bool,
    #[serde(default)]
    pub warped: bool,
    #[serde(default)]
    pub warper: Option<crate::player::PlayerId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeldError {
    BadSelection,
    NoNode,
    NoMelder,
    Warped,
    AlreadyGuarded,
}

impl MeldError {
    pub fn key(self) -> &'static str {
        match self {
            Self::BadSelection => "refuse_map.meld_error_bad_selection",
            Self::NoNode => "refuse_map.meld_error_no_node",
            Self::NoMelder => "refuse_map.meld_error_no_melder",
            Self::Warped => "refuse_map.meld_error_warped",
            Self::AlreadyGuarded => "refuse_map.meld_error_already_guarded",
        }
    }
}

impl World {
    pub fn mineral_level(&self) -> u8 {
        self.content
            .rules
            .config
            .mineral_level(self.settings.world.mineral_level)
    }

    pub fn node_power(&self, node: &NodeInfo) -> i32 {
        let share = self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .warp_node_share;
        if node.warped && share.is_none() {
            return self.content.rules.config.node.warped_power;
        }
        let config = &self.content.rules.config;
        let mut power = (i32::from(node.power) + config.node.power_add)
            * i32::try_from(config.magic_percent(self.settings.basic.magic_strength))
                .unwrap_or(i32::MAX)
            / 100;
        power = self.events.node_power(node.realm, power);
        let Some(owner) = node.owner else {
            return 0;
        };
        if let Some(m) = self.wizard(owner) {
            let facts = crate::rules::exec::Facts {
                realm: Some(node.realm),
                ..Default::default()
            };
            let doublings = crate::wizard::retort::stat_with(
                &self.content.rules,
                &m.retorts(),
                &m.known(),
                crate::rules::Stat::NodePowerDoublings,
                0,
                &facts,
            );
            power <<= doublings.clamp(0, 8);
            let per_step: i32 = m
                .retorts()
                .iter()
                .filter_map(|&r| self.content.rules.retorts.try_get(r))
                .map(|d| d.node_power_per_step)
                .sum();
            let turns = self.content.rules.config.node.node_power_step.max(1);
            let steps = self.tally.round.saturating_sub(1) / turns;
            power += per_step * i32::try_from(steps).unwrap_or(0);
        }
        power
    }

    pub fn node_income(&self, player: PlayerId) -> i32 {
        let bonus = if self.has_global_effect(
            player,
            crate::spell::global_enchantment::GlobalEffect::SeismicMastery,
        ) {
            self.content.rules.config.spell_effects.seismic_node_power
        } else {
            0
        };
        let bonus = bonus
            + self.wizard(player).map_or(0, |w| {
                w.global()
                    .into_iter()
                    .map(|s| self.content.rules.spells.get(s).node_power)
                    .sum::<i32>()
            });
        self.economy()
            .nodes()
            .iter()
            .map(|n| {
                let changes = &self.content.rules.config.spell_effects.changes;
                let theirs = match changes.warp_node_share {
                    Some(share) if n.warped => self.node_power(n) * share / 100,
                    _ => 0,
                };
                let mut mine = 0;
                if n.owner == Some(player) {
                    let guarded = if n.guardian {
                        changes.guardian_node_power
                    } else {
                        0
                    };
                    mine = self.node_power(n) + bonus + guarded - theirs;
                }
                if n.warper == Some(player) && n.owner.is_some() {
                    mine += theirs;
                }
                mine
            })
            .sum()
    }

    pub fn meld(
        &mut self,
        units: &[hecs::Entity],
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, MeldError> {
        let first = *units.first().ok_or(MeldError::BadSelection)?;
        let at = self
            .units()
            .unit_position(first)
            .ok_or(MeldError::BadSelection)?;
        let owner = self
            .units()
            .unit_owner(first)
            .ok_or(MeldError::BadSelection)?;
        if units.iter().any(|&u| {
            self.units().unit_position(u) != Some(at) || self.units().unit_owner(u) != Some(owner)
        }) {
            return Err(MeldError::BadSelection);
        }
        let node = self.economy().node_at(at).ok_or(MeldError::NoNode)?;
        if node.warped {
            return Err(MeldError::Warped);
        }
        if node.owner == Some(owner) && node.guardian {
            return Err(MeldError::AlreadyGuarded);
        }
        let melders: Vec<hecs::Entity> = units
            .iter()
            .copied()
            .filter(|&u| {
                self.units()
                    .unit_has_ability(u, Ability::new(41 /* meld */))
            })
            .collect();
        let guardian = melders.iter().copied().find(|&u| {
            self.units()
                .unit_def(u)
                .is_some_and(|d| d.num == 176 /* guardian_spirit */)
        });
        let melder = guardian
            .or(melders.last().copied())
            .ok_or(MeldError::NoMelder)?;
        let taken = match node.owner {
            None => true,
            Some(o) if o == owner => true,
            Some(_) if !node.guardian => true,
            Some(_) => rng.roll(100) <= self.content.rules.config.node.rival_guarded_meld_percent,
        };
        crate::unit::ledger::record(&self.ecs, melder, crate::unit::ledger::Departure::UsedUp);
        self.despawn_with_spells(melder);
        let mut events = Vec::new();
        if taken {
            if let Some(player) = self.player_entity(owner) {
                self.put(node.entity, crate::player::Owner(player));
            }
            if let Ok(mut n) = self.ecs.get::<&mut Node>(node.entity) {
                n.guardian = guardian.is_some();
            }
            events.push(Event::NodeMelded {
                player: owner,
                pos: at,
            });
        } else {
            events.push(Event::MeldFailed {
                player: owner,
                pos: at,
            });
        }
        Ok(events)
    }
}
