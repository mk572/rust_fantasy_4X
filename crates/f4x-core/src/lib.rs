//! Deterministic game simulation without I/O: all changes go through [`world::World::apply`].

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

pub use hecs::Entity;

pub mod battle;
#[cfg(any(test, feature = "testutil"))]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::let_underscore_must_use
)]
pub mod check;
pub mod city;
pub mod diplomacy;
pub mod fast;
pub mod feature;
pub mod hero;
pub mod hook;
pub mod item;
pub mod map;
pub mod path_grid;
pub mod player;
pub mod rules;
pub mod spell;
pub mod threat;
pub mod turn;
pub mod unit;
pub mod wizard;
pub mod world;
pub mod world_event;
