//! Magic nodes: generation, ownership by melding, and the power they yield.
//!
//! A node's power is the number of squares its aura covers (5-10 on Arcanus, 10-20 on
//! Myrror). Each owned node gives `(power + power_add) * percent / 100` mana power, doubled by the
//! owner's mastery of its realm and again by Node Mastery; a warped node costs five instead.
//! `percent` is the game's magic power level (`RulesConfig::magic_levels`), `power_add` a rule of
//! the nodes (`NodeRules`).
//! Tests: `tests/it/c9_feature.rs` (melding and node power).

use crate::rules::{Ability, Realm};
use crate::world::rng::GameRng;
use serde::{Deserialize, Serialize};

use crate::feature::entity::NodeInfo;
use crate::player::PlayerId;

use crate::world::{Event, World};

/// A magic node: a component of the feature entity on the node's square, with an aura of squares
/// around it. A wizard who melds a spirit into it owns it (the entity's `Owner`) and draws power
/// from it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Node {
    /// The realm of the node's magic: "sorcery", "nature" or "chaos".
    pub realm: Realm,
    /// Strength: how many squares the aura covers, and so the power the node yields.
    pub power: u8,
    /// The squares of the aura, the node's own tile first.
    pub aura: Vec<(u32, u32)>,
    /// A Guardian Spirit holds the node: rivals who meld there only succeed one time in four.
    #[serde(default)]
    pub guardian: bool,
    /// A warped node drains its owner of five power instead of giving any.
    #[serde(default)]
    pub warped: bool,
    /// Who warped it, to whom a share of its power goes under `warp_node_share`.
    #[serde(default)]
    pub warper: Option<crate::player::PlayerId>,
}

/// Why a meld did not happen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MeldError {
    /// No units, or they are not all one player's on one tile.
    BadSelection,
    /// There is no node here.
    NoNode,
    /// None of the units can meld.
    NoMelder,
    /// The node is warped and cannot be melded with.
    Warped,
    /// The player owns the node and already guards it (`Unit_Action_Special_Meld` gives no
    /// meld there).
    AlreadyGuarded,
}

impl MeldError {
    /// The key of its sentence in `content/text`.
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
    /// The level of the mineral setting this game is played at (`rules.mineral_amount_percent`).
    pub fn mineral_level(&self) -> u8 {
        self.content
            .rules
            .config
            .mineral_level(self.settings.world.mineral_level)
    }

    /// Power one node yields to its owner this turn.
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
            // Astrologer: more for every step of turns that has passed.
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

    /// Power from all the nodes `player` owns.
    pub fn node_income(&self, player: PlayerId) -> i32 {
        let bonus = if self.has_global_effect(
            player,
            crate::spell::global_enchantment::GlobalEffect::SeismicMastery,
        ) {
            self.content.rules.config.spell_effects.seismic_node_power
        } else {
            0
        };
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

    /// Meld a spirit into the node the stack stands on. The spirit is used up; a Guardian
    /// Spirit is preferred and leaves the node guarded. Against a rival's guarded node the
    /// meld succeeds by `node.rival_guarded_meld_percent`, and the spirit dies either way.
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
                // A rival's guardian is gone with the successful meld; ours stands again.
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
