//! The tactical battle, below the world simulation (`docs/design.md` section 2).

// `docs/rust_coding_rules.md`, "Safe coding". Tests may.
#![cfg_attr(
    not(test),
    warn(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::let_underscore_must_use,
        clippy::unused_result_ok
    )
)]

pub mod attack;
pub mod battle;
pub mod battlemagic;
pub mod map;
pub mod odds;
pub mod preview;
pub mod side;
pub mod special;
#[cfg(any(test, feature = "testutil"))]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::let_underscore_must_use
)]
pub mod testutil;
pub mod unit;

pub use side::Side;
pub use unit::{
    BattleUnit, Confusion, Fate, FieldBonus, Headquarters, HeroSheet, ItemCharge, Lasting,
    Resurrection, Sheet, Stats, Status, UnitCasting, UnitNow, WarpKind, WizardSheet,
};
