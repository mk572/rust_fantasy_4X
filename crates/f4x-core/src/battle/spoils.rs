//! Gives out the experience and fame a battle won.

use crate::world::{Event, World};
use f4x_battle::battle::outcome::BattleOutcome;
pub use f4x_battle::battle::spoils::Spoils;

impl World {
    pub(super) fn give_spoils(
        &mut self,
        outcome: &BattleOutcome,
        survivors: &[hecs::Entity],
    ) -> Vec<Event> {
        let Some(winner) = outcome.winner else {
            return Vec::new();
        };
        let spoils = &outcome.spoils;
        let (won, lost) = (outcome.player_of(winner), outcome.player_of(winner.other()));
        let loser_fame = spoils.loser_fame;
        if spoils.experience == 0 && spoils.winner_fame == 0 && loser_fame == 0 {
            return Vec::new();
        }
        let hero_percent = crate::player::component::<crate::player::Bonus>(&self.ecs, won)
            .map_or(100, |b| b.hero_xp);
        for &unit in survivors {
            let hero = self
                .units()
                .unit_def(unit)
                .is_some_and(|d| d.kind == f4x_def::rules::UnitKind::Hero);
            let amount = if hero {
                u32::try_from(crate::player::Bonus::of(
                    hero_percent,
                    i32::try_from(spoils.experience).unwrap_or(i32::MAX),
                ))
                .unwrap_or(0)
            } else {
                spoils.experience
            };
            self.gain_xp(unit, amount);
        }
        self.add_fame(won, spoils.winner_fame);
        self.add_fame(lost, loser_fame);
        vec![Event::BattleSpoils {
            player: won,
            experience: spoils.experience,
            fame: spoils.winner_fame,
            loser_fame,
        }]
    }
}
