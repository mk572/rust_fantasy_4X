//! Facts about a unit that its abilities set (`flags` in `abilities.ron`).

use serde::{Deserialize, Serialize};
use strum::EnumIter;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, EnumIter,
)]
pub enum UnitFlag {
    FirstStrike,
    NegatesFirstStrike,
    LongRange,
    MagicalWeapon,
    Flies,
    Grounds,
    NonCorporeal,
    Teleports,
    WaterWalking,
    Pathfinding,
    Forester,
    Mountaineer,
    WindWalking,
    PlanarTravel,
}

impl UnitFlag {
    fn bit(self) -> u16 {
        1 << self as u16
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct UnitFlags(u16);

impl UnitFlags {
    pub const NONE: UnitFlags = UnitFlags(0);

    pub fn of(flags: &[UnitFlag]) -> UnitFlags {
        flags.iter().fold(UnitFlags::NONE, |s, &f| s.with(f))
    }

    pub fn with(self, f: UnitFlag) -> UnitFlags {
        UnitFlags(self.0 | f.bit())
    }

    pub fn without(self, f: UnitFlag) -> UnitFlags {
        UnitFlags(self.0 & !f.bit())
    }

    pub fn contains(self, f: UnitFlag) -> bool {
        self.0 & f.bit() != 0
    }

    pub fn insert(&mut self, f: UnitFlag) {
        *self = self.with(f);
    }

    pub fn union(&mut self, other: UnitFlags) {
        self.0 |= other.0;
    }
}
