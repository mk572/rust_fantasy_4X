//! The dice of resistance and dispelling.

use f4x_def::rules::BattleRules;
use rand::{Rng, RngCore};

/// A resistance check: roll the resistance die (`resistance_die`) against the resistance plus the
/// spell's modifier (negative for a spell that is hard to resist). Returns by how much the roll beat
/// the resistance, so 0 means the target resisted.
pub fn resistance_failure(
    rules: &BattleRules,
    resistance: i32,
    modifier: i32,
    rng: &mut dyn RngCore,
) -> i32 {
    let roll = rng.gen_range(1..=rules.resistance_die.max(1));
    (roll - (resistance + modifier)).max(0)
}

/// The chance that [`resistance_failure`] fails: a roll of the resistance die over `resistance`
/// and `modifier`.
pub fn failure_chance(rules: &BattleRules, resistance: i32, modifier: i32) -> f32 {
    let die = rules.resistance_die.max(1);
    (die - (resistance + modifier).clamp(0, die)) as f32 / die as f32
}

/// Whether a dispel of `strength` beats something of `difficulty`: a roll of 1 to `dispel_die` at or
/// under `dispel_die * strength / (strength + difficulty)`.
pub fn dispel_roll(
    rules: &BattleRules,
    strength: u32,
    difficulty: u32,
    rng: &mut dyn RngCore,
) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::GameRng;

    #[test]
    fn the_failure_is_the_margin_by_which_the_roll_beat_the_resistance() {
        let rules = &f4x_def::testdir::shipped().rules.battle;
        let die = rules.resistance_die;
        let mut rng = GameRng::new(3);
        for resistance in 0..die {
            for _ in 0..200 {
                let failure = resistance_failure(rules, resistance, 0, &mut rng);
                assert!((0..=die - resistance).contains(&failure), "{failure}");
            }
        }
        assert_eq!(resistance_failure(rules, die, 0, &mut rng), 0);
        assert_eq!(resistance_failure(rules, 0, -die / 2, &mut rng).min(1), 1);
    }
}
