//! The tactical battle, below the world simulation (`docs/design.md` section 2).

pub mod attack;
pub mod battle;
pub mod battlemagic;
pub mod map;
pub mod preview;
pub mod side;
pub mod special;
#[cfg(any(test, feature = "testutil"))]
pub mod testutil;
pub mod unit;

pub use side::Side;
pub use unit::{
    BattleUnit, Confusion, Fate, FieldBonus, Headquarters, HeroSheet, ItemCharge, Lasting,
    Resurrection, Sheet, Stats, Status, UnitCasting, UnitNow, WarpKind, WizardSheet,
};
