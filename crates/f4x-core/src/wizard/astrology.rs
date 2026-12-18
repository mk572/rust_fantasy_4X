//! The astrologer's comparison of the wizards and the history of their power: the
//! original's `Record_History` and `Astrologer_*` in `CITYCALC.c`. The Astrologer screen shows
//! the three scores, the History screen the power over the turns.
//!
//! Tests: `tests/it/c9_magic.rs`, `tests/it/c9_knowledge.rs` (who sees the table).

use f4x_def::half_int::HalfInt;
use std::collections::BTreeMap;

use crate::player::PlayerId;
use crate::rules::{Realm, SpellId};
use crate::world::World;

/// Turns the history keeps; the oldest drop off after that.
pub const HISTORY_TURNS: usize = 288;

/// The three scores of the Astrologer screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Astrology {
    /// Magic power drawn each turn, less ten.
    pub power: i32,
    /// The army: gold upkeep plus twice the mana upkeep of the units, over five.
    pub strength: i32,
    /// The spells known, each worth its place in its realm, over eight.
    pub research: i32,
}

impl World {
    /// How many turns `player` would take to complete the Spell of Mastery as things stand (task
    /// 880): the research left before it (every spell its books still allow, the one being
    /// researched by what is left of it) and on it (its cost, `Sheet::research_cost`, less half of
    /// each of those spells, as each spell gained takes that off) at its research a turn, then its
    /// casting cost at its casting skill and the mana it has and gains. `None` when it never would:
    /// the spell is not open to it, or its research, skill or mana does not move.
    pub fn mastery_turns(&self, player: PlayerId) -> Option<u32> {
        let content = &self.content;
        let rules = &content.rules;
        let som = rules
            .spells
            .iter()
            .find(|(_, d)| d.has_hook(crate::spell::special::SPELL_OF_MASTERY))
            .map(|(id, _)| id)?;
        if !self.mastery_open_to(player) {
            return None;
        }
        let w = self.wizard(player)?;
        let income = self.income(player);
        let research_turns = if w.knows(som) {
            0
        } else {
            let current = w.researching();
            let before: Vec<SpellId> = w
                .researchable()
                .into_iter()
                .filter(|&s| s != som && rules.spells.is_on(s.num()))
                .collect();
            let full: i32 = before.iter().map(|&s| w.research_cost(content, s)).sum();
            let left_before: i32 = before
                .iter()
                .map(|&s| {
                    if current == Some(s) {
                        w.research_remaining()
                    } else {
                        w.research_cost(content, s)
                    }
                })
                .sum();
            let on_mastery = if current == Some(som) {
                w.research_remaining()
            } else {
                (w.research_cost(content, som) - full / 2).max(0)
            };
            let left = left_before + on_mastery;
            if left > 0 && income.research <= 0 {
                return None;
            }
            ceil_div(left, income.research.max(1))
        };
        let cost = match w.casting() {
            Some(c) if c.spell == som => c.remaining,
            _ => self.casting_cost(player, som, false),
        };
        let skill = w.casting_skill(rules);
        let stored = self.player(player)?.treasury().mana.floor();
        let gained = (income.split.mana - income.mana_upkeep).floor();
        if cost > 0 && (skill <= 0 || (cost > stored && gained <= 0)) {
            return None;
        }
        let by_skill = ceil_div(cost, skill.max(1));
        let by_mana = ceil_div((cost - stored).max(0), gained.max(1));
        Some((research_turns + by_skill.max(by_mana)) as u32)
    }

    /// The raw scores of one wizard.
    pub fn astrology(&self, player: PlayerId) -> Astrology {
        let upkeep: HalfInt = self
            .units()
            .player_units(player)
            .into_iter()
            .map(|u| {
                let mana = self.units().unit_def(u).map_or(0, |d| d.upkeep.mana as i32);
                self.units().unit_gold_upkeep(u) + 2 * mana
            })
            .sum();
        let rules = &self.content.rules;
        let mut seen: BTreeMap<Realm, i32> = BTreeMap::new();
        let mut rank = BTreeMap::new();
        for (id, def) in rules.spells.iter() {
            let n = seen.entry(def.realm).or_insert(0);
            *n += 1;
            rank.insert(id, *n);
        }
        let research: i32 = self
            .wizard(player)
            .map_or(0, |m| m.known().iter().filter_map(|s| rank.get(s)).sum());
        Astrology {
            power: (self.income(player).power_base.floor() - 10).max(0),
            strength: upkeep.floor() / 5,
            research: research / 8,
        }
    }

    /// Every wizard's scores, each column cut back so its highest is 200 at most (what the
    /// Astrologer screen draws), and the power for the history: the three scores and the
    /// population over seven, the highest cut to 160.
    pub fn astrology_table(&self) -> Vec<(PlayerId, Astrology, u8)> {
        let wizards: Vec<PlayerId> = self
            .player_ids()
            .into_iter()
            .filter(|&id| self.is_wizard(id))
            .collect();
        let rows: Vec<(PlayerId, Astrology, i32)> = wizards
            .iter()
            .map(|&id| {
                let a = self.astrology(id);
                let pops: i32 = self
                    .economy()
                    .cities()
                    .iter()
                    .filter(|(_, c, _)| c.owner == id)
                    .map(|(e, ..)| {
                        self.ecs
                            .get::<&crate::city::economy::Population>(*e)
                            .map_or(0, |p| p.figures as i32)
                    })
                    .sum::<i32>()
                    / 10;
                (id, a, a.power + a.strength + a.research + pops)
            })
            .collect();
        let top = |f: fn(&Astrology) -> i32| rows.iter().map(|r| f(&r.1)).max().unwrap_or(0);
        let (max_power, max_strength, max_research) =
            (top(|a| a.power), top(|a| a.strength), top(|a| a.research));
        let cut = |v: i32, max: i32| if max > 200 { v * 200 / max } else { v };
        let max_total = rows.iter().map(|r| r.2).max().unwrap_or(0) / 7;
        rows.iter()
            .map(|&(id, a, total)| {
                let mut power = total / 7;
                if max_total > 160 {
                    power = power * 160 / max_total;
                }
                (
                    id,
                    Astrology {
                        power: cut(a.power, max_power),
                        strength: cut(a.strength, max_strength),
                        research: cut(a.research, max_research),
                    },
                    power.clamp(0, 255) as u8,
                )
            })
            .collect()
    }

    /// Add this turn's power to every wizard's history.
    pub(crate) fn record_history(&mut self) {
        for (id, _, power) in self.astrology_table() {
            if let Some(h) = self.player_component_mut::<crate::player::History>(id) {
                if h.0.len() >= HISTORY_TURNS {
                    h.0.remove(0);
                }
                h.0.push(power);
            }
        }
    }
}

/// `a / b` rounded up, for `a` at least 0 and `b` above 0.
fn ceil_div(a: i32, b: i32) -> i32 {
    (a + b - 1) / b
}
