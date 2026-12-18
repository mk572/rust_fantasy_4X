//! Giving out what a battle won: the experience and the fame worked out by
//! [`f4x_battle::battle::spoils`] (the rules of them are described there).
//!
//! Tests: in battle/tests.rs (`the_winners_survivors_gain_experience_and_fame_for_four_kills` and the tests after it).

use crate::world::{Event, World};
use f4x_battle::battle::outcome::BattleOutcome;
pub use f4x_battle::battle::spoils::Spoils;

impl World {
    /// Give out what the outcome's spoils say. `survivors` are the winner's units
    /// still on their feet.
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
        // A computer wizard's heroes learn by its difficulty (`AiSettings::hero_xp_percent`).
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
