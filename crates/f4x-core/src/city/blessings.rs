//! Income of Altar of Peace and Uranus' Blessing.

use crate::diplomacy::Treaty;
use crate::player::PlayerId;
use crate::rules::BuildingTag;
use crate::spell::city::CityEffect;
use crate::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BlessedYield {
    pub power: i32,
    pub research: i32,
    pub skill: i32,
}

impl World {
    pub fn altar_research(&self, player: PlayerId) -> i32 {
        let numbers = self.content.rules.config.spell_effects.altar_of_peace;
        let standings: Vec<i32> = self
            .player_ids()
            .into_iter()
            .filter(|&p| {
                p != player && self.wizard(p).is_some() && self.diplomacy.have_met(player, p)
            })
            .map(|p| match self.diplomacy.treaty(player, p) {
                Treaty::War => numbers.war,
                Treaty::None => numbers.no_treaty,
                Treaty::Pact => numbers.pact,
                Treaty::Alliance => numbers.alliance,
            })
            .collect();
        let average = match standings.len() {
            0 => numbers.no_treaty,
            n => standings.iter().sum::<i32>() / n as i32,
        };
        (numbers.base + average * numbers.percent / 100).clamp(0, numbers.most)
    }

    pub fn blessed_yield(&self, player: PlayerId) -> BlessedYield {
        let uranus = &self.content.rules.config.spell_effects.uranus;
        let economy = self.economy();
        let mut out = BlessedYield::default();
        for (city, info, _) in economy.cities() {
            if info.owner != player {
                continue;
            }
            if economy.city_has_effect(city, CityEffect::AltarOfPeace) {
                out.research += self.altar_research(player);
            }
            if economy.city_has_effect(city, CityEffect::UranusBlessing) {
                for (b, def) in self.content.rules.buildings.iter() {
                    if !economy.city_has_building(city, b) {
                        continue;
                    }
                    if def.tags.contains(&BuildingTag::UranusPower) {
                        out.power += uranus.power;
                    }
                    if def.tags.contains(&BuildingTag::UranusSkill) {
                        out.skill += uranus.skill;
                    }
                }
            }
        }
        out
    }
}
