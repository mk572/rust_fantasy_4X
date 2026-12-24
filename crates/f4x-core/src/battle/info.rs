//! The combat information window (`Combat_Information_Window` in ReMoM `Combat.c`).

pub use f4x_battle::battle::info::*;

use super::Battle;
use crate::player::PlayerId;
use crate::world::World;

impl World {
    pub fn battle_info(&self, battle: &Battle, viewer: PlayerId) -> Option<BattleInfo> {
        let opponent = if battle.attacker == viewer {
            battle.defender
        } else {
            battle.attacker
        };
        let wizard = |p: PlayerId| {
            if !self.is_wizard(p) {
                return None;
            }
            let name = self.wizard(p)?.name();
            Some((
                name,
                WizardSpells {
                    crusade: self.has_global_effect(
                        p,
                        crate::spell::global_enchantment::GlobalEffect::Crusade,
                    ),
                    holy_arms: self.has_global_effect(
                        p,
                        crate::spell::global_enchantment::GlobalEffect::HolyArms,
                    ),
                    charm_of_life: self.has_global_effect(
                        p,
                        crate::spell::global_enchantment::GlobalEffect::CharmOfLife,
                    ),
                    zombie_mastery: self.has_global_effect(
                        p,
                        crate::spell::global_enchantment::GlobalEffect::ZombieMastery,
                    ),
                },
            ))
        };
        let city = battle
            .site
            .and_then(|s| self.economy().city_at(s))
            .filter(|&c| self.economy().city_owner(c) != Some(viewer));
        let on_city = |effect: crate::spell::city::CityEffect| {
            city.is_some_and(|c| self.economy().city_has_effect(c, effect))
        };
        Some(build(InfoFacts {
            node_site: battle.node_site,
            node_aura: battle.node_aura,
            cloud_of_shadow: on_city(crate::spell::city::CityEffect::CloudOfShadow),
            heavenly_light: on_city(crate::spell::city::CityEffect::HeavenlyLight),
            chaos_surge: self
                .any_global_effect(crate::spell::global_enchantment::GlobalEffect::ChaosSurge),
            eternal_night: self
                .any_global_effect(crate::spell::global_enchantment::GlobalEffect::EternalNight),
            evil_omens: self
                .any_global_effect(crate::spell::global_enchantment::GlobalEffect::EvilOmens),
            opponent: wizard(opponent),
            viewer: wizard(viewer),
        }))
    }
}
