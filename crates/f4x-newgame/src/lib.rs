//! Makes a new game, through `f4x-core`'s public API: map, sites, cities, wizards and their start.

pub mod computer_wizard;
pub mod coupling;
pub mod error;
pub mod island;
pub mod lair;
pub mod main_realm_spell;
pub mod mapgen;
pub mod neutral;
pub mod node;
pub mod outlander;
pub mod place;
pub mod setup;
pub mod temperament;
#[cfg(feature = "testutil")]
pub mod testutil;
