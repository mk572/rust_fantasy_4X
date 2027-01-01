//! What the units of a side give one another by standing on the field, gathered in one pass.

use std::cell::RefCell;
use std::marker::PhantomData;
use std::rc::Rc;

use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::{Ability, Pox, RaceId, SideSkill};

use crate::battle::Battle;
use crate::side::Side;
use crate::unit::{BattleUnit, FieldBonus};

#[derive(Debug, Default)]
pub(crate) struct Auras {
    pub lucky_star: bool,
    pub jinx: bool,
    pub hero: bool,
    pub weathers_hurricane: bool,
    pub holy: i32,
    pub resist_all: i32,
    pub leadership: i32,
    pub beacon: i32,
    pub barrier: i32,
    pub linker: i32,
    /// Armor for a side that defends outside a city.
    pub defense_afield: i32,
    pub side_skills: Vec<SideSkill>,
    /// The most a horde of the race gives in percent.
    pub hordes: Vec<(RaceId, i32)>,
    pub hero_values: Vec<(Ability, i32)>,
    /// The plagues this side's units carry; they weaken both sides.
    pub poxes: Vec<(Option<RaceId>, Pox)>,
}

/// The highest of the values; 0 where there is none, but a lone negative one counts.
#[derive(Default)]
struct Highest(Option<i32>);

impl Highest {
    fn see(&mut self, value: i32) {
        self.0 = Some(self.0.map_or(value, |v| v.max(value)));
    }

    fn get(&self) -> i32 {
        self.0.unwrap_or(0)
    }
}

impl Auras {
    pub(crate) fn of(battle: &Battle, side: Side) -> Auras {
        let rules = &battle.content.rules;
        let holy_bonus = Ability::new(27 /* holy_bonus */);
        let to_all = Ability::new(55 /* resist_all */);
        let mut out = Auras::default();
        let [mut holy, mut resist_all, mut prayer, mut leadership, mut beacon, mut barrier, mut linker, mut afield] =
            std::array::from_fn(|_| Highest::default());
        for u in battle.active_units(side) {
            let effects = u.effects(rules);
            out.lucky_star |= effects.contains(UnitEffect::LuckyStar);
            out.hero |= u.is_hero(rules);
            out.jinx |= effects.contains(UnitEffect::Jinx);
            prayer.see(u.prayermaster);
            leadership.see(u.leadership);
            beacon.see(u.beacon);
            barrier.see(u.barrier);
            linker.see(u.linker);
            for &a in &u.abilities {
                if a == holy_bonus {
                    holy.see(u.special_level);
                }
                if a == to_all {
                    resist_all.see(u.special_level);
                }
                let Some(def) = rules.abilities.try_get(a) else {
                    continue;
                };
                out.weathers_hurricane |= def.weathers_hurricane;
                resist_all.see(def.side_resistance);
                afield.see(def.side_defense_afield);
                out.side_skills.extend(def.side_skill);
                if let Some(pox) = def.pox {
                    out.poxes.push((u.race(), pox));
                }
                if let (Some(horde), Some(race)) = (def.horde, u.race()) {
                    let many = battle
                        .active_units(side)
                        // Budded units are not counted (their help text).
                        .filter(|y| y.race() == Some(race) && !y.is_reinforcement())
                        .count() as i32;
                    let percent = (many * horde.percent_per_unit).min(horde.most_percent);
                    match out.hordes.iter_mut().find(|h| h.0 == race) {
                        Some(known) => known.1 = known.1.max(percent),
                        None => out.hordes.push((race, percent)),
                    }
                }
            }
            for &(a, v) in &u.hero_values {
                match out.hero_values.iter_mut().find(|(b, _)| *b == a) {
                    Some(known) => known.1 = known.1.max(v),
                    None => out.hero_values.push((a, v)),
                }
            }
        }
        out.holy = holy.get();
        out.resist_all = resist_all.get().max(prayer.get());
        out.leadership = leadership.get();
        out.beacon = beacon.get();
        out.barrier = barrier.get();
        out.linker = linker.get();
        out.defense_afield = afield.get();
        out
    }
}

#[derive(Default)]
struct Held {
    battle: usize,
    auras: [Option<Rc<Auras>>; 2],
    bonuses: Vec<Option<FieldBonus>>,
    worths: Vec<Option<f32>>,
}

thread_local! {
    static HELD: RefCell<Option<Held>> = const { RefCell::new(None) };
}

/// While this lives the battle is borrowed, so no unit of it can change, and what was worked out of its units
/// serves again.
#[must_use]
pub struct Hold<'a> {
    before: Option<Option<Held>>,
    battle: PhantomData<&'a Battle>,
}

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        if let Some(before) = self.before.take() {
            HELD.with(|h| *h.borrow_mut() = before);
        }
    }
}

fn address(battle: &Battle) -> usize {
    std::ptr::from_ref(battle) as usize
}

impl Battle {
    /// For a look at many units at once, such as the choice of an order.
    pub fn hold(&self) -> Hold<'_> {
        let before = HELD.with(|h| {
            let mut held = h.borrow_mut();
            if held.as_ref().is_some_and(|k| k.battle == address(self)) {
                return None;
            }
            Some(held.replace(Held {
                battle: address(self),
                auras: [None, None],
                bonuses: vec![None; self.units.len()],
                worths: vec![None; self.units.len()],
            }))
        });
        Hold {
            before,
            battle: PhantomData,
        }
    }

    fn held<R>(&self, read: impl FnOnce(&mut Held) -> R) -> Option<R> {
        HELD.with(|h| {
            let mut held = h.borrow_mut();
            held.as_mut()
                .filter(|k| k.battle == address(self))
                .map(read)
        })
    }

    pub(crate) fn auras(&self, side: Side) -> Rc<Auras> {
        if let Some(known) = self.held(|k| k.auras[side.index()].clone()).flatten() {
            return known;
        }
        let auras = Rc::new(Auras::of(self, side));
        self.held(|k| k.auras[side.index()] = Some(auras.clone()));
        auras
    }

    /// What was worked out for the unit since the hold began, or what is worked out now.
    fn kept<T: Copy>(
        &self,
        u: &BattleUnit,
        list: impl Fn(&mut Held) -> &mut Vec<Option<T>>,
        work_out: impl FnOnce() -> T,
    ) -> T {
        // A changed copy of a unit is not the one that was worked out.
        let own = self.units.get(u.id).is_some_and(|o| std::ptr::eq(o, u));
        if !own {
            return work_out();
        }
        let known = self.held(|k| list(k).get(u.id).copied().flatten());
        if let Some(known) = known.flatten() {
            return known;
        }
        let value = work_out();
        self.held(|k| {
            if let Some(slot) = list(k).get_mut(u.id) {
                *slot = Some(value);
            }
        });
        value
    }

    /// What the field and the other units give the unit now.
    pub fn field_bonus_for(&self, u: &BattleUnit) -> FieldBonus {
        self.kept(u, |k| &mut k.bonuses, || self.work_out_field_bonus(u))
    }

    pub fn unit_worth(&self, u: &BattleUnit) -> f32 {
        self.kept(u, |k| &mut k.worths, || self.work_out_worth(u))
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testutil::{battle_of, every_unit};

    fn everyone() -> Battle {
        let list: Vec<_> = every_unit()
            .into_iter()
            .enumerate()
            .map(|(i, number)| (number, ((i % 10) as i32, (i / 10 % 20) as i32)))
            .collect();
        let (ours, theirs) = list.split_at(list.len() / 2);
        battle_of(ours, theirs, 1)
    }

    fn now(b: &Battle) -> Vec<(FieldBonus, f32)> {
        let units = b.units.iter();
        units
            .map(|u| (b.field_bonus_for(u), b.unit_worth(u)))
            .collect()
    }

    #[test]
    fn a_held_battle_answers_as_one_that_is_not_held() {
        let b = everyone();
        let plain = now(&b);
        let _held = b.hold();
        assert_eq!(now(&b), plain, "worked out");
        assert_eq!(now(&b), plain, "kept");
    }

    #[test]
    fn a_hold_ends_with_its_guard_and_a_copy_of_the_battle_has_none() {
        let mut b = everyone();
        let before = {
            let _held = b.hold();
            let before = now(&b);
            let mut copy = b.clone();
            copy.units[0].kill();
            assert_ne!(copy.unit_worth(&copy.units[0]), before[0].1);
            {
                let _inner = copy.hold();
                assert_eq!(now(&copy).len(), before.len());
            }
            assert_eq!(now(&b), before, "the outer hold goes on");
            before
        };
        b.units[0].kill();
        assert_ne!(b.unit_worth(&b.units[0]), before[0].1);
    }
}
