//! A Dispel inside the battle (task 946): the strength it has, the difficulty of each spell it
//! meets, the dice (the battle's own) and what is taken off, the lasting spells on a unit (those
//! cast in the battle and those on its overland unit, which the facts name) and the battlefield
//! spells of the other side. The battle unit is rebuilt without them; the overland spells that
//! went are named in the outcome (`UnitOutcome::dispelled`) and the world takes them off then.
//!
//! Tests: `tests/it/c14_cast.rs`; `f4x-core`'s `c9_battle.rs`.

use f4x_def::id::PlayerId;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::SpellId;

use super::field::Field;
use super::spell_type::{warp_mods, SpellType};
use crate::battle::{Battle, BattleEvent};
use crate::side::Side;
use crate::unit::{BattleUnit, Lasting, Sheet};
use f4x_def::rules::resistance::dispel_roll;

/// A lasting spell a dispel meets, with how hard it is to dispel.
#[derive(Debug, Clone)]
struct Met {
    spell: SpellId,
    caster: PlayerId,
    difficulty: u32,
    /// For a Spell Lock: the difficulty of the lock itself.
    lock_difficulty: u32,
}

impl Battle {
    /// How hard the spell `spell` cast by `caster` is to dispel: its own number (its cost when it
    /// has none) times how many times its cost the caster's retorts make a spell of its realm resist.
    pub fn dispel_difficulty_of(&self, spell: SpellId, caster: PlayerId) -> u32 {
        // A battlefield enchantment a building raises may be of a spell the version has switched
        // off (True Light under Warlord): its row is still the spell's data.
        let def = self.content.rules.spells.try_get(spell).expect("a spell");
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

    /// A lasting spell cast in the battle, as a dispel meets it.
    fn met(&self, spell: SpellId, caster: PlayerId) -> Met {
        let lock = self.content.rules.spells.id_numbered(53) /* spell_lock */;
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

    /// Try each spell of `list` cast by someone other than `by`; returns what is left and what
    /// was removed. A unit under another wizard's Spell Lock can only have the lock attacked.
    fn dispel_list(&mut self, list: Vec<Met>, strength: u32, by: PlayerId) -> (Vec<Met>, Vec<Met>) {
        let lock = self.content.rules.spells.id_numbered(53) /* spell_lock */;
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

    /// A dispel of `strength` by `by` on a unit: the spells cast on it in the battle, and the
    /// lasting spells on the overland unit it was copied from, if another wizard cast them.
    pub fn dispel_unit(&mut self, target: usize, strength: u32, by: PlayerId) -> Vec<BattleEvent> {
        let unit = self.units[target].clone();
        let combat: Vec<Met> = unit
            .combat_spells()
            .into_iter()
            .filter(|&(s, _)| !self.is_surge(s))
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
        // Rebuild the unit: from the overland unit without what is gone, or from its saved numbers.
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
            // What the battle did to the unit besides (Chaos Channels) stays.
            if let Some(m) = unit.mutation {
                self.mutate_sheet(&mut base, m);
            }
        }
        let kept: Vec<(SpellId, PlayerId)> = kept.iter().map(|m| (m.spell, m.caster)).collect();
        let lasting = self.lasting_for(&unit, &kept, &base, target);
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
        // Taking off hit points can leave a unit with none.
        if !self.units[target].is_active() {
            events.push(BattleEvent::UnitDied { unit: target });
        }
        events
    }

    /// The lasting spells a battle unit keeps on top of `base`, for `rebuild_unit`, from the spells
    /// `kept` on it, with what each does to the numbers. `unit` is the unit as it was before.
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
                let (mods, grants) = match SpellType::of(spell, def)? {
                    SpellType::Enchant { mods, grants, .. } => (mods, grants),
                    SpellType::Turn { bind: true, .. } => (Vec::new(), Vec::new()),
                    // The warp it got is kept among the unit's enchantment ids.
                    SpellType::Warp { .. } => (
                        warp_mods(unit.warp?, spell, &self.content.rules.battle),
                        Vec::new(),
                    ),
                    _ => return None,
                };
                Some(Lasting {
                    spell,
                    caster,
                    mods,
                    grants,
                })
            })
            .collect();
        // A spell that gives way to another on the unit stays out of the numbers, as in the cast.
        let mut present = base.enchantments.clone();
        present.extend(lasting.iter().map(|l| l.spell));
        for l in &mut lasting {
            l.mods
                .extend(self.extra_mods_over(l.spell, &present, target));
        }
        lasting
    }

    /// A dispel of `strength` by `side`'s wizard on the battlefield enchantments the other side has
    /// up (`Combat_Cast_Dispel`): each is tried at its spell's difficulty, with the retorts of the
    /// wizard that cast it, and a success takes it down.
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
        // The defender's Wall of Fire and Wall of Darkness, cast in the battle or on the city
        // before it, are battlefield spells too, as hard to dispel as the spells themselves (1.50
        // note 742).
        if theirs == Side::Defender {
            for (number, wall) in [
                (86 /* wall_of_fire */, true),
                (177 /* wall_of_darkness */, false),
            ] {
                let up = if wall {
                    self.wall_of_fire
                } else {
                    self.wall_of_darkness
                };
                let Some(spell) = self.content.rules.spells.id_numbered(number) else {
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
