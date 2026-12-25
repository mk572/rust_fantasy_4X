//! The player-facing words, shared by all clients: messages by key, names of rule things and name
//! lists (`docs/text.md`).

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

pub const LANG_CONTENT: &str = "crates/f4x-lang/content";

pub mod names;
pub mod symbol;
pub mod text;
