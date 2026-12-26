//! Makes a new game, through `f4x-core`'s public API: map, sites, cities, wizards and their start.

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

pub mod computer_wizard;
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
mod start_lair;
pub mod temperament;
#[cfg(feature = "testutil")]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::let_underscore_must_use
)]
pub mod testutil;
mod treasure;
