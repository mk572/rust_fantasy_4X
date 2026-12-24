//! The dice of resistance and dispelling.

use crate::rules::BattleRules;
use rand::{Rng, RngExt};

pub fn resistance_failure(
    rules: &BattleRules,
    resistance: i32,
    modifier: i32,
    rng: &mut dyn Rng,
) -> i32 {
    let roll = rng.random_range(1..=rules.resistance_die.max(1));
    roll.saturating_sub(resistance.saturating_add(modifier))
        .max(0)
}

pub fn failure_chance(rules: &BattleRules, resistance: i32, modifier: i32) -> f32 {
    rules.resistance_failure_chance(resistance, modifier)
}

pub fn mean_failure(rules: &BattleRules, resistance: i32, modifier: i32) -> f32 {
    let die = rules.resistance_die.max(1);
    let against = resistance.saturating_add(modifier);
    (1..=die)
        .map(|roll| roll.saturating_sub(against).max(0) as f32)
        .sum::<f32>()
        / die as f32
}

pub fn dispel_roll(rules: &BattleRules, strength: u32, difficulty: u32, rng: &mut dyn Rng) -> bool {
    if strength == 0 {
        return false;
    }
    let die = u64::from(rules.dispel_die.max(1));
    rng.next_u64() % die < dispel_threshold(rules, strength, difficulty)
}

fn dispel_threshold(rules: &BattleRules, strength: u32, difficulty: u32) -> u64 {
    let die = u64::from(rules.dispel_die.max(1));
    die * u64::from(strength) / u64::from(strength + difficulty).max(1)
}

pub fn dispel_chance(rules: &BattleRules, strength: u32, difficulty: u32) -> f32 {
    if strength == 0 {
        return 0.0;
    }
    dispel_threshold(rules, strength, difficulty) as f32 / rules.dispel_die.max(1) as f32
}
