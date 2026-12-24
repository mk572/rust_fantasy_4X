//! What the world knows about the end of a game, and what a game was worth (the rules are in
//! `docs/game-flow.md` 14).
//!
//! The world keeps the facts: who is defeated and by whom, and who has completed the Spell of
//! Mastery. Whether the game is over, and who won, is the game's to say (`f4x-master`). A defeated
//! wizard's belongings are cleared away here (`aftermath`).
//! Tests: `tests/it/c9_conquest.rs` (defeat, the end of the game and the score).

use serde::{Deserialize, Serialize};

use crate::player::PlayerId;
use crate::world::{Event, World};

/// The neutral player and monsters are not wizards.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EndKind {
    /// The winner took the last rival's last city, or the human wizard was defeated.
    Conquest,
    /// The winner finished casting the Spell of Mastery.
    SpellOfMastery,
}

/// A wizard's final score and where it came from (`End_Of_Game_Score_Draw`). The total is scaled
/// by the game's score percent (the original's difficulty scale: 50% on Intro to 300%).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Score {
    /// Spells known, 1 point each.
    pub spells: i32,
    /// Citizens in the wizard's cities, half a point each (in thousands, as the cities count).
    pub townsfolk: i32,
    /// The citizens themselves, before they are halved into points (the score screen names them).
    pub people: i32,
    /// Wizards defeated, 50 points each.
    pub conquests: i32,
    /// Fame, 2 points each.
    pub fame: i32,
    /// `2000 - 2 * turn` while the fortress stands (can be negative late in the game).
    pub time: i32,
    /// 250 for casting the Spell of Mastery.
    pub mastery: i32,
    /// The scale of the total, in percent (the game's `scoring.score_percent`).
    pub percent: i32,
}

impl Default for Score {
    fn default() -> Self {
        Self {
            spells: 0,
            townsfolk: 0,
            people: 0,
            conquests: 0,
            fame: 0,
            time: 0,
            mastery: 0,
            percent: 100,
        }
    }
}

impl Score {
    pub fn total(&self) -> i32 {
        let sum =
            self.spells + self.townsfolk + self.conquests + self.fame + self.time + self.mastery;
        sum * self.percent / 100
    }
}

impl World {
    /// Wizards that have not been defeated.
    pub fn living_wizards(&self) -> Vec<PlayerId> {
        self.player_ids()
            .into_iter()
            .filter(|&id| self.is_wizard(id) && !self.player(id).is_some_and(|p| p.is_defeated()))
            .collect()
    }

    /// The final score of `player` as the game stands.
    /// The wizards `player` has beaten: those it defeated and, once it has cast the Spell of
    /// Mastery, every wizard still standing, who count as banished too.
    pub fn banished_wizards(&self, player: PlayerId) -> Vec<PlayerId> {
        let mastery = self.mastery == Some(player);
        self.player_ids()
            .into_iter()
            .filter(|&id| {
                self.player(id).and_then(|p| p.defeated_by()) == Some(player)
                    || (mastery
                        && self.is_wizard(id)
                        && id != player
                        && !self.player(id).is_some_and(|p| p.is_defeated()))
            })
            .collect()
    }

    pub fn score(&self, player: PlayerId, round: u32) -> Score {
        if !self.has_player(player) {
            return Score::default();
        }
        let mastery_by = self.mastery;
        let townsfolk: u32 = self
            .economy()
            .cities()
            .iter()
            .filter(|(_, c, _)| c.owner == player)
            .map(|(e, ..)| {
                self.ecs
                    .get::<&crate::city::economy::Population>(*e)
                    .map_or(0, |pop| pop.figures)
            })
            .sum();
        let conquests = self.banished_wizards(player).len();
        let score = self.content.rules.config.score;
        let time = if self
            .wizard(player)
            .is_some_and(|wizard| wizard.fortress().is_some())
            && mastery_by.is_none_or(|id| id == player)
        {
            score.time_from - round as i32 * score.time_per_turn
        } else {
            0
        };
        Score {
            spells: self.wizard(player).map_or(0, |wizard| wizard.known().len()) as i32,
            townsfolk: (townsfolk / score.townsfolk_per_point.max(1)) as i32,
            people: townsfolk as i32,
            conquests: conquests as i32 * score.conquest,
            fame: self.fame(player) * score.fame_points,
            time,
            mastery: if mastery_by == Some(player) {
                score.mastery
            } else {
                0
            },
            percent: i32::from(self.settings.scoring.score_percent),
        }
    }

    /// The announcement that `player` has started casting `spell`, if it is the Spell of
    /// Mastery.
    pub(crate) fn mastery_announcement(
        &self,
        player: PlayerId,
        spell: crate::rules::SpellId,
    ) -> Vec<Event> {
        if self.spell_has_hook(spell, crate::spell::special::SPELL_OF_MASTERY) {
            vec![Event::MasteryStarted { caster: player }]
        } else {
            Vec::new()
        }
    }

    /// Whether the Spell of Mastery is open to the wizard (`RuleSettings::spell_of_mastery`):
    /// to research it and to cast it.
    pub fn mastery_open_to(&self, player: PlayerId) -> bool {
        // A retort may ask for books first (Warlord's Outlander: four).
        let books_needed = self.wizard(player).map_or(0, |w| {
            w.retorts()
                .iter()
                .filter_map(|&r| self.content.rules.retorts.try_get(r))
                .map(|d| i32::from(d.mastery_books))
                .max()
                .unwrap_or(0)
        });
        self.settings()
            .rules
            .spell_of_mastery
            .allows(self.human() == Some(player))
            && self
                .wizard(player)
                .is_none_or(|w| w.total_books() >= books_needed)
    }

    /// Whether the wizard may cast the Spell of Return when banished
    /// (`RuleSettings::spell_of_return`); if not, banishment defeats them.
    pub fn return_open_to(&self, player: PlayerId) -> bool {
        self.settings()
            .rules
            .spell_of_return
            .allows(self.human() == Some(player))
    }

    /// The wizards now casting the Spell of Mastery and the mana each still has to pay. Every
    /// wizard is told when one starts, so this is public knowledge.
    pub fn mastery_casters(&self) -> Vec<(PlayerId, i32)> {
        self.player_ids()
            .into_iter()
            .filter_map(|id| {
                let c = self.wizard(id)?.casting()?;
                self.spell_has_hook(c.spell, crate::spell::special::SPELL_OF_MASTERY)
                    .then_some((id, c.remaining))
            })
            .collect()
    }

    /// Note that `caster` has completed the Spell of Mastery. The first to do so keeps it.
    pub fn complete_mastery(&mut self, caster: PlayerId) {
        self.mastery.get_or_insert(caster);
    }

    /// Who has completed the Spell of Mastery.
    pub fn mastered_by(&self) -> Option<PlayerId> {
        self.mastery
    }

    /// Clear away a defeated wizard's holdings: their heroes, creatures and remaining
    /// units go, their enchantments come off every city and unit, their spells stop, their
    /// nodes are freed, and (the conqueror's loot is `World::take_loot`, taken in `defeat`).
    pub(crate) fn aftermath(&mut self, loser: PlayerId) {
        // A defeated wizard has no city left, so none of their units is garrisoned: they are all
        // dismissed. A hero that served them is free again, with its experience, for the others to
        // hire.
        for u in self.units().player_units(loser) {
            self.remove_unit(u, crate::hero::Fate::Released);
        }
        for node in self.economy().nodes() {
            if node.owner == Some(loser) {
                self.strip::<crate::player::Owner>(node.entity);
                if let Ok(mut n) = self.ecs.get::<&mut crate::feature::node::Node>(node.entity) {
                    n.guardian = false;
                }
            }
        }
        if let Some(wizard) = self.wizard(loser).map(|w| w.entity()) {
            self.despawn_spells_of(wizard);
        }
    }
}
