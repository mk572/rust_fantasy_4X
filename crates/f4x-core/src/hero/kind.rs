//! Hero types: level, price, rolls and offers (`Init_Heroes`).

use crate::hero::{Hero, HeroAbilities, HeroState};
use crate::rules::Ability;
use crate::rules::{HeroClass, HeroTemplate, PickGain, Realm, Rules, UnitId};
use crate::world::rng::GameRng;
use f4x_def::names::NameBundle;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Any,
    Hero,
    Champion,
}

impl Class {
    fn takes(self, class: HeroClass) -> bool {
        match self {
            Class::Any => matches!(class, HeroClass::Hero | HeroClass::Champion),
            Class::Hero => class == HeroClass::Hero,
            Class::Champion => class == HeroClass::Champion,
        }
    }
}

pub fn kinds_of(rules: &Rules, class: Class) -> Vec<usize> {
    rules
        .hero_templates
        .iter()
        .enumerate()
        .filter(|(_, t)| class.takes(t.class))
        .map(|(k, _)| k)
        .collect()
}

pub fn kind_of(rules: &Rules, unit: UnitId) -> Option<usize> {
    rules.hero_templates.iter().position(|t| t.unit == unit)
}

pub fn unit_of(rules: &Rules, kind: usize) -> Option<UnitId> {
    let unit = rules.hero_templates.get(kind)?.unit;
    rules.units.try_get(unit).map(|_| unit)
}

pub fn level_of(rules: &Rules, unit: UnitId, xp: u32) -> usize {
    rules.xp_level(rules.units.get(unit), xp)
}

pub fn hire_cost(rules: &Rules, cost: i32, level: usize, percent: i32) -> i32 {
    let per_level = rules.config.offer.hero_level_percent;
    (cost + level as i32 * cost * per_level / 100) * percent / 100
}

/// Draws are made in the original's order, so a seed gives the same result.
pub fn roll(rng: &mut GameRng, rules: &Rules, names: &NameBundle) -> Vec<Hero> {
    rules
        .hero_templates
        .iter()
        .enumerate()
        .map(|(kind, t)| roll_one(rng, rules, names, kind, t))
        .collect()
}

pub fn roll_one(
    rng: &mut GameRng,
    rules: &Rules,
    names: &NameBundle,
    kind: usize,
    t: &HeroTemplate,
) -> Hero {
    let def = rules.units.get(t.unit);
    let has = |ability: Ability| def.abilities.contains(&ability);
    let magic_ranged = rules.config.abilities.magic_ranged.iter().any(|&n| has(n));
    let missile_ranged = f4x_def::rules::weapon::ranged_kind_of(&def.abilities, rules)
        == f4x_def::rules::damage_type::RangedKind::Missile;
    let rows = &rules.config.hero_picks;
    let mut abilities = HeroAbilities::from_ids(&t.abilities);
    let mut skill = t.casting_skill as i32;
    let mut left = t.picks;
    while left > 0 {
        let row = &rows[rng.roll(rows.len() as u32) as usize - 1];
        if !row.needs.iter().all(|p| t.paths.contains(p))
            || (row.magic_ranged_only && !magic_ranged)
            || (row.missile_ranged_only && !missile_ranged)
            || row.not_with.is_some_and(has)
        {
            continue;
        }
        let spent = match row.gain {
            PickGain::Skill => {
                skill += 1;
                true
            }
            PickGain::Ability(a) => abilities.grant(a),
        };
        if spent {
            left -= 1;
        }
    }
    let unit = rules.units.get(t.unit);
    let name = names.hero(unit.num, &unit.id);
    Hero {
        kind,
        name,
        of: None,
        shape: Default::default(),
        abilities,
        casting_skill: skill.clamp(0, i32::from(u8::MAX)) as u8,
        spells: t.spells.clone(),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Standing {
    pub fame: i32,
    pub unknown_reject: u32,
    pub books: [i32; Realm::ALL.len()],
}

impl Standing {
    pub fn books_in(&self, realm: Realm) -> i32 {
        self.books[realm.index()]
    }
}

pub fn can_offer(rules: &Rules, states: &[HeroState], kind: usize, standing: &Standing) -> bool {
    let (Some(state), Some(unit)) = (states.get(kind), unit_of(rules, kind)) else {
        return false;
    };
    if *state != HeroState::Free {
        return false;
    }
    let def = rules.units.get(unit);
    let needs = rules
        .hero_templates
        .get(kind)
        .map_or(&[][..], |t| &t.books[..]);
    if needs.iter().any(|&realm| standing.books_in(realm) <= 0) {
        return false;
    }
    fame_asked(rules, def.cost) < standing.fame
}

fn fame_asked(rules: &Rules, cost: u32) -> i32 {
    let offer = &rules.config.offer;
    (cost as i32 - offer.hero_fame_base) / offer.hero_fame_per.max(1)
}

fn keeps(rng: &mut GameRng, rules: &Rules, standing: &Standing, kind: usize) -> bool {
    let Some(unit) = unit_of(rules, kind) else {
        return false;
    };
    let asked = fame_asked(rules, rules.units.get(unit).cost);
    let weight = rules.config.offer.hero_fame_weight;
    if asked <= 0 {
        standing.unknown_reject == 0 || rng.roll(100) > standing.unknown_reject
    } else if weight == 0 {
        true
    } else {
        let lost = 100 - i64::from(standing.fame.max(0)) * i64::from(weight) / i64::from(asked);
        i64::from(rng.roll(100)) > lost
    }
}

/// Any hero who would serve, without the picks' rejections.
pub fn any_of(
    rng: &mut GameRng,
    rules: &Rules,
    states: &[HeroState],
    standing: &Standing,
) -> Option<usize> {
    let found: Vec<usize> = kinds_of(rules, Class::Any)
        .into_iter()
        .filter(|&k| can_offer(rules, states, k, standing))
        .collect();
    (!found.is_empty()).then(|| found[rng.roll(found.len() as u32) as usize - 1])
}

pub fn pick(
    rng: &mut GameRng,
    rules: &Rules,
    states: &[HeroState],
    standing: &Standing,
    zero_cost: bool,
    class: Class,
) -> Option<usize> {
    let standing = &Standing {
        fame: if zero_cost { i32::MAX } else { standing.fame },
        ..*standing
    };
    if zero_cost {
        let eligible = |class| -> Vec<usize> {
            kinds_of(rules, class)
                .into_iter()
                .filter(|&k| can_offer(rules, states, k, standing))
                .collect()
        };
        let mut found = eligible(class);
        if found.is_empty() && class == Class::Champion {
            found = eligible(Class::Any);
        }
        return (!found.is_empty()).then(|| found[rng.roll(found.len() as u32) as usize - 1]);
    }
    let mut class = class;
    let mut attempts = 0;
    loop {
        loop {
            attempts += 1;
            let kinds = kinds_of(rules, class);
            if !kinds.is_empty() {
                let kind = kinds[rng.roll(kinds.len() as u32) as usize - 1];
                if can_offer(rules, states, kind, standing) && keeps(rng, rules, standing, kind) {
                    return Some(kind);
                }
            }
            if attempts >= rules.config.offer.hero_tries {
                break;
            }
        }
        if class == Class::Champion {
            class = Class::Any;
        } else {
            return None;
        }
    }
}
