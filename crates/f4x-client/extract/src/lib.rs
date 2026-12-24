//! Reads the original game's files and writes the client's local assets.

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
pub mod wizard_art;
