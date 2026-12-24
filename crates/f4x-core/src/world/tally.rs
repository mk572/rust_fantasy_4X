//! The round's tally of city output and player strength, saved.

use crate::map::Position;
use crate::player::PlayerId;
use crate::world::World;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CityOutput {
    pub owner: PlayerId,
    pub figures: u32,
    made_halves: i32,
    pub growth_tens: i32,
}

impl CityOutput {
    pub fn made(&self) -> f32 {
        self.made_halves as f32 / 2.0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Strength {
    army_tenths: i32,
    pub cities: u32,
    made_halves: i32,
    military_tenths: i32,
    pub mastery_turns: Option<u32>,
}

impl Strength {
    pub fn army(&self) -> f32 {
        self.army_tenths as f32 / 10.0
    }

    pub fn made(&self) -> f32 {
        self.made_halves as f32 / 2.0
    }

    pub fn military(&self) -> f32 {
        self.military_tenths as f32 / 10.0
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundTally {
    pub round: u32,
    cities: Vec<(Position, CityOutput)>,
    players: Vec<(PlayerId, Strength)>,
}

impl RoundTally {
    pub fn city_at(&self, at: Position) -> Option<&CityOutput> {
        self.cities.iter().find(|(p, _)| *p == at).map(|(_, o)| o)
    }

    pub fn strength(&self, player: PlayerId) -> Strength {
        self.players
            .iter()
            .find(|(p, _)| *p == player)
            .map_or_else(Strength::default, |&(_, s)| s)
    }
}

impl World {
    pub fn tally(&self) -> &RoundTally {
        &self.tally
    }

    pub(crate) fn reckon_tally(&mut self, round: u32) {
        let economy = self.economy();
        let cities: Vec<(Position, CityOutput)> = economy
            .cities()
            .into_iter()
            .filter_map(|(city, info, at)| {
                let e = economy.city_economy(city)?;
                let made = e.food + e.production + (e.gold - e.gold_upkeep) + e.mana;
                Some((
                    at,
                    CityOutput {
                        owner: info.owner,
                        figures: e.figures,
                        made_halves: made.raw() + 2 * e.research,
                        growth_tens: e.growth_tens,
                    },
                ))
            })
            .collect();
        let mut ids = self.player_ids();
        ids.sort();
        let config = &self.content.rules.config;
        let raised = config.war_turns as f32 / config.trade.gold_per_rating.max(1) as f32;
        let players = ids
            .into_iter()
            .map(|p| {
                let own = cities.iter().filter(|(_, o)| o.owner == p);
                let army = crate::diplomacy::army_strength(self, p);
                let made_halves: i32 = own.clone().map(|(_, o)| o.made_halves).sum();
                let military = army + made_halves as f32 / 2.0 * raised;
                (
                    p,
                    Strength {
                        army_tenths: (army * 10.0).round() as i32,
                        cities: own.count() as u32,
                        made_halves,
                        military_tenths: (military * 10.0).round() as i32,
                        mastery_turns: self.mastery_turns(p),
                    },
                )
            })
            .collect();
        self.tally = RoundTally {
            round,
            cities,
            players,
        };
    }
}
