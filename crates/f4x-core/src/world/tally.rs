//! The round's tally (task 873): what every city makes and how strong every player is, worked
//! out once at the start of the round for all players at once ([`World::start_round`]) and kept
//! in the save, so that a game loaded within a round goes on with the same figures.
//!
//! A player's strength (its army, its cities and what they make, its military and its turns to
//! the Spell of Mastery, task 880) is the all-seeing aggregate the diplomacy weighs a wizard by, the same for every observer whatever it has explored (the user,
//! 4 December 2026; as the Astrologer shows it, `design.md` section 8). A city's own output is
//! read by its owner only (`PlayerView::my_city_output`).
//!
//! Tests: `tests/it/c9_turn.rs`.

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

/// How strong a player was as the round began.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Strength {
    /// What its units on the map are worth in a fight, in tenths of spearmen
    /// (`diplomacy::army_strength`).
    army_tenths: i32,
    /// Its cities.
    pub cities: u32,
    /// What its cities make in a turn, every resource alike, in halves.
    made_halves: i32,
    /// Its military strength, in tenths of spearmen: the army and what its cities make in
    /// `war_turns` at `gold_per_rating` a spearman (task 880).
    military_tenths: i32,
    /// How many turns it would take to complete the Spell of Mastery
    /// (`World::mastery_turns`); `None` when it never would.
    pub mastery_turns: Option<u32>,
}

impl Strength {
    /// The army, in spearmen.
    pub fn army(&self) -> f32 {
        self.army_tenths as f32 / 10.0
    }

    /// What its cities make in a turn, every resource alike.
    pub fn made(&self) -> f32 {
        self.made_halves as f32 / 2.0
    }

    /// Its military strength, in spearmen: the army and what its cities can raise while a war
    /// lasts (`war_turns`).
    pub fn military(&self) -> f32 {
        self.military_tenths as f32 / 10.0
    }
}

/// The tally of the round `round`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoundTally {
    pub round: u32,
    /// Every city, by its square.
    cities: Vec<(Position, CityOutput)>,
    /// Every player, in the order of their ids.
    players: Vec<(PlayerId, Strength)>,
}

impl RoundTally {
    /// The output of the city on `at`, if it stood there when the round began.
    pub fn city_at(&self, at: Position) -> Option<&CityOutput> {
        self.cities.iter().find(|(p, _)| *p == at).map(|(_, o)| o)
    }

    /// How strong `player` was as the round began; nothing for a player that was not there.
    pub fn strength(&self, player: PlayerId) -> Strength {
        self.players
            .iter()
            .find(|(p, _)| *p == player)
            .map_or_else(Strength::default, |&(_, s)| s)
    }
}

impl World {
    /// The tally of this round, the same for every player.
    pub fn tally(&self) -> &RoundTally {
        &self.tally
    }

    /// Work out the tally now, for the round `round`.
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
