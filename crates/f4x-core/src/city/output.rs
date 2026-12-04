//! What every city makes, worked out once a round for all players at once (task 873): the
//! measure the AI weighs a city by (`f4x-ai` `city_value.rs`), kept so that it is reckoned once
//! and every player reads the same figures. Filled at the start of the round
//! ([`World::start_round`]) and kept in the save, so a game loaded within a round goes on with
//! the same figures. A player reads its own cities' outputs and the citizens of the cities it
//! has explored (`PlayerView`, `design.md` section 8).
//!
//! Tests: `tests/it/c9_city.rs`.

use crate::map::Position;
use crate::player::PlayerId;
use crate::world::World;
use serde::{Deserialize, Serialize};

/// What one city makes in a turn as the round began.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CityOutput {
    pub owner: PlayerId,
    /// Citizens.
    pub figures: u32,
    /// Every resource alike (food, production, gold less its upkeep, research, power), as the
    /// costs count them, in halves.
    made_halves: i32,
    /// Tens of people it grows by a turn (`CityEconomy::growth_tens`).
    pub growth_tens: i32,
}

impl CityOutput {
    /// What the city makes in a turn, every resource alike.
    pub fn made(&self) -> f32 {
        self.made_halves as f32 / 2.0
    }
}

/// The outputs of every city as the round `round` began, by the city's square.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CityOutputs {
    pub round: u32,
    cities: Vec<(Position, CityOutput)>,
}

impl CityOutputs {
    /// The output of the city on `at`, if it stood there when the round began.
    pub fn at(&self, at: Position) -> Option<&CityOutput> {
        self.cities.iter().find(|(p, _)| *p == at).map(|(_, o)| o)
    }

    /// What a citizen of `player` makes in a turn, over all its cities; nothing for a player with
    /// no citizen.
    pub fn made_per_citizen(&self, player: PlayerId) -> f32 {
        let (made, citizens) = self
            .cities
            .iter()
            .filter(|(_, o)| o.owner == player)
            .fold((0.0, 0u32), |(m, c), (_, o)| (m + o.made(), c + o.figures));
        if citizens == 0 {
            0.0
        } else {
            made / citizens as f32
        }
    }
}

impl World {
    /// The outputs of every city as this round began.
    pub fn city_outputs(&self) -> &CityOutputs {
        &self.city_outputs
    }

    /// Work out what every city makes now, for the round `round`.
    pub(crate) fn reckon_city_outputs(&mut self, round: u32) {
        let economy = self.economy();
        let cities = economy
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
        self.city_outputs = CityOutputs { round, cities };
    }
}
