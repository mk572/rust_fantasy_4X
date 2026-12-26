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
    /// Sees the invisible, and through blur and darkness.
    IllusionImmune,
    Invisible,
    /// Moves under the ground in a battle.
    Merges,
    CrushesWalls,
    /// Acts twice.
    Hasted,
    /// Better dice for itself, worse for who attacks it.
    Lucky,
    /// Founds cities.
    Settles,
    /// Takes over nodes.
    Melds,
    /// Cleans corrupted land.
    Purifies,
    /// Heals the units stacked with it.
    Heals,
    /// A hero that brings gold instead of costing it.
    Noble,
    /// Burns who touches it.
    Immolates,
    /// Heals itself in a battle, and fully after it.
    Regenerates,
    /// Strikes as with a magic weapon.
    EldritchWeapon,
    /// Enemies beside it that walk or sail cannot leave their square.
    TanglesFeet,
}

impl UnitFlag {
    fn bit(self) -> u32 {
        1 << self as u32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct UnitFlags(u32);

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
