//! Sets the game up from the player's own copy of the original (`docs/installer-design.md`).
//! Nothing from the original is uploaded or copied outside the player's data folder.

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

pub mod flow;
pub mod install;
pub mod original;
pub mod roms;
pub mod say;
pub mod sound;
