//! Reads the original game's files and writes the client's local assets.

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

#[cfg(feature = "extract")]
pub mod accent;
#[cfg(feature = "extract")]
pub mod art;
#[cfg(feature = "extract")]
pub mod audio;
#[cfg(feature = "extract")]
pub mod bdf;
#[cfg(feature = "extract")]
pub mod font_tool;
#[cfg(feature = "extract")]
pub mod fonts;
#[cfg(feature = "extract")]
pub mod image;
pub mod layer;
#[cfg(feature = "extract")]
pub mod lbx;
#[cfg(feature = "extract")]
pub mod map_art;
#[cfg(feature = "extract")]
pub mod mod_art;
#[cfg(feature = "extract")]
mod mod_picture;
#[cfg(feature = "extract")]
mod mod_wizard;
#[cfg(feature = "extract")]
pub mod ogg;
pub mod pack;
#[cfg(feature = "extract")]
pub mod pack_build;
pub mod paths;
#[cfg(feature = "extract")]
pub mod refile;
#[cfg(feature = "extract")]
pub mod screens;
pub mod sound;
pub mod spell_art;
pub mod symbol_font;
#[cfg(test)]
mod testutil;
pub mod unit_art;
#[cfg(feature = "extract")]
pub mod windows_sound;
pub mod wizard_art;
