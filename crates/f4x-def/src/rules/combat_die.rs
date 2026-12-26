//! The die of blows and blocks. What makes a hit or a block likelier is counted in percent points.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CombatDie {
    pub sides: i32,
    pub success_from: i32,
    /// The percent points of one "+1 To Hit", as the player reads it.
    pub plus_percent: i32,
    /// A blow never hits less often than this, whatever takes from it. A block has no such least chance.
    pub least_hit_percent: i32,
}

impl CombatDie {
    /// The lowest roll that hits with this many percent points more.
    pub fn lowest_hit(&self, percent: i32) -> i32 {
        let least = self.sides_of_percent(self.least_hit_percent);
        self.lowest_block(percent)
            .min((self.sides + 1 - least).max(1))
    }

    /// The lowest roll that blocks with this many percent points more; above the die's sides none does.
    pub fn lowest_block(&self, percent: i32) -> i32 {
        self.success_from
            .saturating_sub(self.sides_of_percent(percent))
            .clamp(1, self.sides + 1)
    }

    fn sides_of_percent(&self, percent: i32) -> i32 {
        (i64::from(percent) * i64::from(self.sides) + 50)
            .div_euclid(100)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32
    }

    pub fn hit_odds(&self, percent: i32) -> f32 {
        self.share_from(self.lowest_hit(percent))
    }

    pub fn block_odds(&self, percent: i32) -> f32 {
        self.share_from(self.lowest_block(percent))
    }

    fn share_from(&self, lowest: i32) -> f32 {
        (self.sides - lowest + 1).max(0) as f32 / self.sides.max(1) as f32
    }

    /// The pluses these percent points are, if they are whole ones.
    pub fn whole_pluses(&self, percent: i32) -> Option<i32> {
        (self.plus_percent > 0 && percent % self.plus_percent == 0)
            .then(|| percent / self.plus_percent)
    }
}
