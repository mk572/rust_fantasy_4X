//! Tactical battles, as records built from the world and played on their own.

pub(crate) use f4x_battle::attack;
pub(crate) use f4x_battle::battle::*;
pub(crate) use f4x_battle::battle::{content_ref, load};
pub(crate) use f4x_battle::battlemagic::field;
pub(crate) use f4x_battle::{
    Fate, Headquarters, HeroSheet, ItemCharge, Sheet, Side, Status, UnitCasting, WizardSheet,
};

mod facts;
pub mod forecast;
mod immunity;
pub mod info;
pub mod save;
pub mod spell;
pub mod spoils;
pub mod world;
