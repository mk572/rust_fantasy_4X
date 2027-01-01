//! The end of a game and its score (`docs/game-flow.md` 14).

use serde::{Deserialize, Serialize};

use crate::map::Plane;
use crate::player::PlayerId;
use crate::world::{Event, World};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum EndKind {
    Conquest,
    SpellOfMastery,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Score {
    pub spells: i32,
    pub townsfolk: i32,
    pub people: i32,
    pub conquests: i32,
    pub fame: i32,
    pub time: i32,
    pub mastery: i32,
    pub percent: i32,
    /// Where the rules count none of the above (`FlatScore`).
    pub flat: Option<FlatTotal>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FlatTotal {
    pub base: i32,
    pub size_percent: i32,
    /// Only for who has lost.
    pub lost_percent: Option<i32>,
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
            flat: None,
        }
    }
}

impl Score {
    pub fn total(&self) -> i32 {
        if let Some(flat) = self.flat {
            let of = |n: i32, percent: i32| n * percent / 100;
            let kept = of(flat.base, flat.lost_percent.unwrap_or(100));
            return of(of(kept, flat.size_percent), self.percent);
        }
        let sum =
            self.spells + self.townsfolk + self.conquests + self.fame + self.time + self.mastery;
        sum * self.percent / 100
    }
}

impl World {
    pub fn living_wizards(&self) -> Vec<PlayerId> {
        self.player_ids()
            .into_iter()
            .filter(|&id| self.is_wizard(id) && !self.player(id).is_some_and(|p| p.is_defeated()))
            .collect()
    }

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

    pub fn score(&self, player: PlayerId) -> Score {
        let round = self.round();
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
            percent: self.content.settings.score_percent(&self.settings),
            flat: score.flat.map(|flat| {
                let squares: u32 = self.map().map_or(0, |m| {
                    [Plane::Arcanus, Plane::Myrror]
                        .into_iter()
                        .map(|p| m.plane(p).width() * m.plane(p).height())
                        .sum()
                });
                let lost = self.player(player).is_some_and(|p| p.is_defeated())
                    || mastery_by.is_some_and(|by| by != player);
                FlatTotal {
                    base: flat.base,
                    size_percent: (squares * 100 / flat.squares.max(1)) as i32,
                    lost_percent: lost.then(|| {
                        (round / flat.lost_turns_per_percent.max(1)).min(flat.lost_most) as i32
                    }),
                }
            }),
        }
    }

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

    pub fn mastery_open_to(&self, player: PlayerId) -> bool {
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

    pub fn return_open_to(&self, player: PlayerId) -> bool {
        self.settings()
            .rules
            .spell_of_return
            .allows(self.human() == Some(player))
    }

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

    pub fn complete_mastery(&mut self, caster: PlayerId) {
        self.mastery.get_or_insert(caster);
    }

    pub fn mastered_by(&self) -> Option<PlayerId> {
        self.mastery
    }

    pub(crate) fn aftermath(&mut self, loser: PlayerId) {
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
