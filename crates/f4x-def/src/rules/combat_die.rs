//! The die a blow and a block roll (`combat_die` of `battle.ron`).
//!
//! Tests: at the end of this file.

use serde::{Deserialize, Serialize};

/// The die a blow and a block roll.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CombatDie {
    /// The sides, numbered from 1.
    pub sides: i32,
    /// The lowest side that succeeds without a plus.
    pub success_from: i32,
    /// The sides one plus moves: a plus is 10 percentage points, so on a die of a hundred sides
    /// it is ten sides. Finer bonuses (Warlord's percents) are counted in sides.
    pub plus_sides: i32,
}

impl CombatDie {
    /// The lowest side that succeeds with `pluses`: each lowers it by one, and the highest side
    /// always succeeds.
    pub fn lowest_success(&self, pluses: i32) -> i32 {
        self.lowest_success_by(pluses.saturating_mul(self.plus_sides))
    }

    /// The same, for a bonus counted in sides of the die.
    pub fn lowest_success_by(&self, sides: i32) -> i32 {
        self.success_from
            .saturating_sub(sides)
            .min(self.sides)
            .max(1)
    }

    /// The sides a percent is worth (rounded to the nearest).
    pub fn sides_of_percent(&self, percent: i32) -> i32 {
        (percent * self.sides + 50).div_euclid(100)
    }

    /// The odds that one die succeeds with `pluses`.
    pub fn odds(&self, pluses: i32) -> f32 {
        self.odds_by(pluses.saturating_mul(self.plus_sides))
    }

    /// The same, for a bonus counted in sides of the die.
    pub fn odds_by(&self, sides: i32) -> f32 {
        let good = self.sides - self.lowest_success_by(sides) + 1;
        good.max(0) as f32 / self.sides.max(1) as f32
    }
}
