//! The neutral player of a race, owning all its independent cities.

use crate::player::{PlayerId, PlayerKind, MONSTERS};
use crate::rules::RaceId;
use crate::world::World;

pub const FIRST_RACE_PLAYER: u8 = 100;

pub fn race_player_id(race: RaceId) -> PlayerId {
    PlayerId(
        FIRST_RACE_PLAYER
            .saturating_add(race.num() as u8)
            .min(MONSTERS.0 - 1),
    )
}

impl World {
    pub fn race_of_player(&self, id: PlayerId) -> Option<RaceId> {
        match self.player_kind(id)? {
            PlayerKind::Race(race) => Some(race),
            PlayerKind::Wizard { .. } | PlayerKind::Monsters => None,
        }
    }

    pub fn is_dormant(&self, id: PlayerId) -> bool {
        self.race_of_player(id).is_some()
            && self.economy().city_count(id) == 0
            && self.units().player_units(id).is_empty()
    }

    pub fn add_race_players(&mut self) {
        let races: Vec<RaceId> = self.content.rules.races.iter().map(|(id, _)| id).collect();
        let gold = self.settings.wizards.starting_gold.of(false);
        for race in races {
            let id = race_player_id(race);
            if self.has_player(id) {
                continue;
            }
            self.add_race_player(race);
            if let Some(t) = self.treasury_mut(id) {
                t.gold = f4x_def::half_int::HalfInt::from_int(gold);
            }
        }
    }

    pub(crate) fn race_player(&self, race: RaceId) -> PlayerId {
        let id = race_player_id(race);
        debug_assert!(self.has_player(id), "the game has no player for {race:?}");
        id
    }
}
