//! Astrologer scores and power history (`Record_History`, `Astrologer_*`).

use f4x_def::half_int::HalfInt;
use std::collections::BTreeMap;

use crate::player::PlayerId;
use crate::rules::{Realm, SpellId};
use crate::world::World;

pub const HISTORY_TURNS: usize = 288;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Astrology {
    pub power: i32,
    pub strength: i32,
    pub research: i32,
}

/// What the chart shows of a number: at most 200.
fn share(v: i32, max: i32) -> i32 {
    if max > 200 {
        v * 200 / max
    } else {
        v
    }
}

impl World {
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

    /// The four shares of every wizard, of power, armies, research and people, added up: 200 for the best of all.
    pub(crate) fn standing(&self) -> Vec<(PlayerId, i32)> {
        let table = self.astrology_table();
        let people = |id: PlayerId| self.people_of(id) / 10;
        let most = table.iter().map(|r| people(r.0)).max().unwrap_or(0);
        (table.iter())
            .map(|&(id, a, _)| {
                let people = share(people(id), most);
                (id, a.power + a.strength + a.research + people)
            })
            .collect()
    }

    fn people_of(&self, id: PlayerId) -> i32 {
        (self.economy().cities().iter())
            .filter(|(_, c, _)| c.owner == id)
            .map(|(e, ..)| {
                self.ecs
                    .get::<&crate::city::economy::Population>(*e)
                    .map_or(0, |p| p.figures as i32)
            })
            .sum()
    }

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
                let pops = self.people_of(id) / 10;
                (id, a, a.power + a.strength + a.research + pops)
            })
            .collect();
        let top = |f: fn(&Astrology) -> i32| rows.iter().map(|r| f(&r.1)).max().unwrap_or(0);
        let (max_power, max_strength, max_research) =
            (top(|a| a.power), top(|a| a.strength), top(|a| a.research));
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
                        power: share(a.power, max_power),
                        strength: share(a.strength, max_strength),
                        research: share(a.research, max_research),
                    },
                    power.clamp(0, 255) as u8,
                )
            })
            .collect()
    }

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

fn ceil_div(a: i32, b: i32) -> i32 {
    (a + b - 1) / b
}
