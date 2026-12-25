//! The static definitions of the game, read from `content/*.ron`.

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

pub const SHIPPED_CONTENT: &str = "crates/f4x-def/content";

pub const SHIPPED_MODS: &str = "mods";

pub mod content;
pub mod content_hash;
pub mod effect_enum;
pub mod feature;
pub mod half_int;
pub mod help;
pub mod hero;
pub mod id;
pub mod issue;
pub mod load;
pub mod map;
pub mod modding;
pub mod names;
pub mod quarter_int;
pub mod rng;
pub mod rules;
pub mod settings;
pub mod table;
#[cfg(any(test, feature = "testutil"))]
#[allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::let_underscore_must_use
)]
pub mod testdir;
pub mod text;
