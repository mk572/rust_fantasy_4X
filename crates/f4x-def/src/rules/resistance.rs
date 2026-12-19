//! The dice of resistance and dispelling.

use crate::rules::BattleRules;
use rand::{Rng, RngExt};

/// A resistance check: roll the resistance die (`resistance_die`) against the resistance plus the
/// spell's modifier (negative for a spell that is hard to resist). Returns by how much the roll beat
/// the resistance, so 0 means the target resisted.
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

/// The chance that [`resistance_failure`] fails (`BattleRules::resistance_failure_chance`, which
/// the unit estimate of `f4x-def` reads too).
pub fn failure_chance(rules: &BattleRules, resistance: i32, modifier: i32) -> f32 {
    rules.resistance_failure_chance(resistance, modifier)
}

/// How far [`resistance_failure`] fails on average: the mean of the roll's excess over the resistance (what a life steal
/// takes), worked out from the same die.
pub fn mean_failure(rules: &BattleRules, resistance: i32, modifier: i32) -> f32 {
    let die = rules.resistance_die.max(1);
    let against = resistance.saturating_add(modifier);
    (1..=die)
        .map(|roll| roll.saturating_sub(against).max(0) as f32)
        .sum::<f32>()
        / die as f32
}

/// Whether a dispel of `strength` beats something of `difficulty`: a roll of 1 to `dispel_die` at or
/// under `dispel_die * strength / (strength + difficulty)`.
pub fn dispel_roll(rules: &BattleRules, strength: u32, difficulty: u32, rng: &mut dyn Rng) -> bool {
    if strength == 0 {
        return false;
    }
    let die = u64::from(rules.dispel_die.max(1));
    rng.next_u64() % die < dispel_threshold(rules, strength, difficulty)
}

/// The rolls of the die at or under which a dispel works.
fn dispel_threshold(rules: &BattleRules, strength: u32, difficulty: u32) -> u64 {
    let die = u64::from(rules.dispel_die.max(1));
    die * u64::from(strength) / u64::from(strength + difficulty).max(1)
}

/// The chance (0 to 1) that a dispel of `strength` beats something of `difficulty`
/// ([`dispel_roll`]).
pub fn dispel_chance(rules: &BattleRules, strength: u32, difficulty: u32) -> f32 {
    if strength == 0 {
        return 0.0;
    }
    dispel_threshold(rules, strength, difficulty) as f32 / rules.dispel_die.max(1) as f32
}
