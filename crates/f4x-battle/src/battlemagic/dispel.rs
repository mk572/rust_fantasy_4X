//! A Dispel inside the battle.

use f4x_def::id::PlayerId;
use f4x_def::rules::hook_name::WALL;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::SpellDef;
use f4x_def::rules::SpellId;

use super::field::Field;
use super::spell_type::{warp_mods, SpellType};
use crate::battle::{Battle, BattleEvent};
use crate::side::Side;
use crate::unit::{BattleUnit, Lasting, Sheet};
use f4x_def::rules::resistance::dispel_roll;

#[derive(Debug, Clone)]
struct Met {
    spell: SpellId,
    caster: PlayerId,
    difficulty: u32,
    lock_difficulty: u32,
}

impl Battle {
    pub fn dispel_difficulty_of(&self, spell: SpellId, caster: PlayerId) -> u32 {
        // A building may raise a spell the version switched off (True Light under Warlord).
        let def = self.content.rules.spells.get(spell);
        let base = if def.dispel_difficulty > 0 {
            def.dispel_difficulty
        } else {
            def.cost
        };
        base * self
            .side_of(caster)
            .map_or(100, |s| self.dispel_percent_of(s, def.realm))
            / 100
    }

    fn met(&self, spell: SpellId, caster: PlayerId) -> Met {
        let lock = UnitEffect::SpellLock.spell_in(&self.content.rules);
        let lock_difficulty = if Some(spell) == lock {
            self.content
                .rules
                .config
                .spell_effects
                .spell_lock_difficulty
                * self
                    .side_of(caster)
                    .map_or(100, |s| self.dispel_percent_of(s, Realm::Sorcery))
                / 100
        } else {
            0
        };
        Met {
            spell,
            caster,
            difficulty: self.dispel_difficulty_of(spell, caster),
            lock_difficulty,
        }
    }

    fn dispel_list(&mut self, list: Vec<Met>, strength: u32, by: PlayerId) -> (Vec<Met>, Vec<Met>) {
        let lock = UnitEffect::SpellLock.spell_in(&self.content.rules);
        if let Some(l) = list
            .iter()
            .find(|m| Some(m.spell) == lock && m.caster != by)
        {
            let difficulty = l.lock_difficulty;
            if dispel_roll(
                &self.content.rules.battle,
                strength,
                difficulty,
                &mut self.rng,
            ) {
                return list.into_iter().partition(|m| Some(m.spell) != lock);
            }
            return (list, Vec::new());
        }
        let mut kept = Vec::new();
        let mut removed = Vec::new();
        let fixed = self.content.rules.battle.changes.taken_undispellable;
        for m in list {
            let def = self.content.rules.spells.get(m.spell);
            let held = fixed
                && (UnitEffect::CreatureBinding.is_in(def) || UnitEffect::Possession.is_in(def));
            if !held
                && m.caster != by
                && dispel_roll(
                    &self.content.rules.battle,
                    strength,
                    m.difficulty,
                    &mut self.rng,
                )
            {
                removed.push(m);
            } else {
                kept.push(m);
            }
        }
        (kept, removed)
    }

    pub fn dispel_unit(&mut self, target: usize, strength: u32, by: PlayerId) -> Vec<BattleEvent> {
        // Binding: nothing comes off the units of its bearer's side.
        if self.side_has(self.units[target].side, |a| a.binds_enchantments) {
            return Vec::new();
        }
        let unit = self.units[target].clone();
        let fixed = |s: SpellId, c: PlayerId| {
            self.is_surge(s)
                || self.content.rules.spells.get(s).undispellable
                || self.lasts_for_good(s, c)
                || (unit.sheet().curses.iter()).any(|k| k.curse.spell == s && k.curse.caster == c)
        };
        let mut untouched = unit.lasting().to_vec();
        untouched.retain(|l| fixed(l.spell, l.caster));
        let combat: Vec<Met> = unit
            .combat_spells()
            .into_iter()
            .filter(|&(s, c)| !fixed(s, c))
            .map(|(s, c)| self.met(s, c))
            .collect();
        let (kept, gone) = self.dispel_list(combat, strength, by);
        let mut removed = gone.len() as u32;
        let mut spells: Vec<(SpellId, PlayerId)> =
            gone.iter().map(|m| (m.spell, m.caster)).collect();
        let overland = unit.source.and_then(|s| self.overland.get(&s)).cloned();
        let mut taken = Vec::new();
        if let Some(o) = &overland {
            let live: Vec<Met> = o
                .spells
                .iter()
                .filter(|s| !unit.dispelled.contains(&(s.spell, s.caster)))
                .map(|s| Met {
                    spell: s.spell,
                    caster: s.caster,
                    difficulty: s.difficulty,
                    lock_difficulty: s.lock_difficulty,
                })
                .collect();
            let (_, off) = self.dispel_list(live, strength, by);
            taken = off.iter().map(|m| (m.spell, m.caster)).collect();
            removed += taken.len() as u32;
            spells.extend(taken.iter().copied());
        }
        let event = BattleEvent::SpellDispelled {
            unit: target,
            removed,
            spells,
        };
        if removed == 0 {
            return vec![event];
        }
        self.units[target].dispelled.extend(taken.iter().copied());
        let mut base: Sheet = unit.sheet().clone();
        if let (Some(o), false) = (&overland, taken.is_empty()) {
            let all = &self.units[target].dispelled;
            let mask = o
                .spells
                .iter()
                .enumerate()
                .filter(|(_, s)| all.contains(&(s.spell, s.caster)))
                .fold(0u32, |m, (i, _)| m | 1 << i);
            let Some(without) = o.without.get(&mask) else {
                return vec![event];
            };
            base = without.clone();
            if let Some(m) = unit.mutation {
                self.mutate_sheet(&mut base, m);
            }
        }
        let mut kept: Vec<(SpellId, PlayerId)> = kept.iter().map(|m| (m.spell, m.caster)).collect();
        let mut lasting = self.lasting_for(&unit, &kept, &base, target);
        kept.extend(untouched.iter().map(|l| (l.spell, l.caster)));
        lasting.splice(0..0, untouched);
        let spells = &self.content.rules.spells;
        let warped = kept
            .iter()
            .any(|&(s, _)| UnitEffect::WarpCreature.is_in(spells.get(s)));
        let bound = lasting
            .iter()
            .any(|l| UnitEffect::CreatureBinding.is_in(spells.get(l.spell)));
        self.rebuild_unit(target, base, lasting);
        self.units[target].warp = unit.warp.filter(|_| warped);
        if unit
            .effects(&self.content.rules)
            .contains(UnitEffect::CreatureBinding)
            && !bound
        {
            self.return_unit(target);
        }
        self.note_invisibility();
        let mut events = vec![event];
        if !self.units[target].is_active() {
            events.push(BattleEvent::UnitDied { unit: target });
        }
        events
    }

    fn lasting_for(
        &self,
        unit: &BattleUnit,
        kept: &[(SpellId, PlayerId)],
        base: &Sheet,
        target: usize,
    ) -> Vec<Lasting> {
        let mut lasting: Vec<Lasting> = kept
            .iter()
            .filter_map(|&(spell, caster)| {
                let def = self.content.rules.spells.get(spell);
                let as_cast =
                    || (unit.lasting().iter()).find(|l| l.spell == spell && l.caster == caster);
                let Some(kind) = SpellType::of(spell, def) else {
                    return as_cast().cloned();
                };
                let (mods, grants) = match kind {
                    SpellType::Enchant { mods, grants, .. } => (mods, grants),
                    SpellType::Turn { bind: true, .. } => (Vec::new(), Vec::new()),
                    SpellType::Warp { .. } => (
                        warp_mods(unit.warp?, spell, &self.content.rules.battle),
                        Vec::new(),
                    ),
                    // What the casting itself rolled, such as Rust.
                    _ => return as_cast().cloned(),
                };
                Some(Lasting {
                    spell,
                    caster,
                    mods,
                    grants,
                })
            })
            .collect();
        let mut present = base.enchantments.clone();
        present.extend(lasting.iter().map(|l| l.spell));
        for l in &mut lasting {
            l.mods
                .extend(self.extra_mods_over(l.spell, &present, target));
        }
        lasting
    }

    pub(crate) fn dispel_fields(&mut self, side: Side, strength: u32) -> Vec<BattleEvent> {
        let theirs = side.other();
        let victim = self.player_of(theirs);
        let up: Vec<(Field, SpellId)> = self.fields[theirs.index()].clone();
        let mut events = Vec::new();
        for (field, spell) in up {
            let difficulty = self.dispel_difficulty_of(spell, victim);
            if !dispel_roll(
                &self.content.rules.battle,
                strength,
                difficulty,
                &mut self.rng,
            ) {
                continue;
            }
            if let Some(spell) = self.take_down_field(theirs, field) {
                events.push(BattleEvent::FieldDispelled {
                    side: theirs,
                    spell,
                });
            }
        }
        // City walls of fire and darkness are dispelled like battlefield spells (1.50 note 742).
        if theirs == Side::Defender {
            for (raises, wall) in [("fire", true), ("darkness", false)] {
                let up = if wall {
                    self.wall_of_fire
                } else {
                    self.wall_of_darkness
                };
                let raised = |d: &SpellDef| d.has_hook_arg(WALL, raises);
                let spells = &self.content.rules.spells;
                let Some((spell, _)) = spells.iter().find(|(_, d)| raised(d)) else {
                    continue;
                };
                if !up {
                    continue;
                }
                let of_city = if wall {
                    self.wall_of_fire_of_city
                } else {
                    self.wall_of_darkness_of_city
                };
                let mut difficulty = self.dispel_difficulty_of(spell, victim);
                if of_city
                    && self
                        .content
                        .rules
                        .battle
                        .changes
                        .city_walls_resist_as_overland
                {
                    let def = self.content.rules.spells.get(spell);
                    if def.overland_x5 {
                        difficulty *= def
                            .overland_factor
                            .unwrap_or(self.content.rules.config.wizard.overland_cost_factor)
                            as u32;
                    }
                }
                if !dispel_roll(
                    &self.content.rules.battle,
                    strength,
                    difficulty,
                    &mut self.rng,
                ) {
                    continue;
                }
                if wall {
                    self.wall_of_fire = false;
                    self.wall_of_fire_of_city = false;
                } else {
                    self.wall_of_darkness = false;
                    self.wall_of_darkness_of_city = false;
                }
                events.push(BattleEvent::FieldDispelled {
                    side: theirs,
                    spell,
                });
            }
        }
        events
    }
}
