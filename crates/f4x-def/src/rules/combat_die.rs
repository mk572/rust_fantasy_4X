//! The die of blows and blocks.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CombatDie {
    pub sides: i32,
    pub success_from: i32,
    pub plus_sides: i32,
}

impl CombatDie {
    pub fn lowest_success(&self, pluses: i32) -> i32 {
        self.lowest_success_by(pluses.saturating_mul(self.plus_sides))
    }

    pub fn lowest_success_by(&self, sides: i32) -> i32 {
        self.success_from
            .saturating_sub(sides)
            .min(self.sides)
            .max(1)
    }

    pub fn sides_of_percent(&self, percent: i32) -> i32 {
        (percent * self.sides + 50).div_euclid(100)
    }

    pub fn odds(&self, pluses: i32) -> f32 {
        self.odds_by(pluses.saturating_mul(self.plus_sides))
    }

    pub fn odds_by(&self, sides: i32) -> f32 {
        let good = self.sides - self.lowest_success_by(sides) + 1;
        good.max(0) as f32 / self.sides.max(1) as f32
    }
}
