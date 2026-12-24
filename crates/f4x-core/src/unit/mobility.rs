//! How quickly a unit gets to a target.

use crate::rules::{Ability, AbilityRules, MovementType, Stat, UnitDef};

pub fn unit_mobility(
    moves: i32,
    movement: MovementType,
    has: impl Fn(Ability) -> bool,
    rules: &AbilityRules,
) -> f32 {
    let rate = moves.max(0) as f32;
    let percent = |p: u32| p as f32 / 100.0;
    let by_ability = rules
        .mobility
        .iter()
        .filter(|&&(n, _)| has(n))
        .map(|&(_, p)| percent(p));
    let by_movement = match movement {
        MovementType::Flying => Some(percent(rules.flying_movement_pct)),
        MovementType::Swimming => Some(percent(rules.swimming_movement_pct)),
        _ => None,
    };
    rate * by_ability.chain(by_movement).fold(1.0, f32::max)
}

pub fn def_mobility(d: &UnitDef, rules: &AbilityRules) -> f32 {
    unit_mobility(
        d.stats.get(&Stat::Moves).map_or(0, |v| v.floor()),
        d.movement,
        |a| d.abilities.contains(&a),
        rules,
    )
}

pub fn party_mobility(members: &[(f32, i32)], carried: bool, flying: f32) -> f32 {
    let slowest = members
        .iter()
        .map(|&(m, _)| m)
        .fold(f32::INFINITY, f32::min);
    if members.is_empty() {
        return 0.0;
    }
    if !carried {
        return slowest;
    }
    let lifted = members
        .iter()
        .map(|&(m, rate)| m.max(flying * rate.max(0) as f32))
        .fold(f32::INFINITY, f32::min);
    lifted.max(slowest)
}

pub fn carries_stack(has: impl Fn(Ability) -> bool, rules: &AbilityRules) -> bool {
    rules.stack_carriers.iter().any(|&n| has(n))
}
