//! The static definitions of the game: races, units, abilities, buildings, spells, items, realms,
//! terrains, features and the registries that hold them. They are data read from `crates/f4x-def/content/*.ron`;
//! this crate imports nothing of the game, and `f4x-core` builds on it.
//!
//! Tests: `tests/it/`, by the five failure classes of `docs/f4x-def-test-design.md`.

/// The game's own rules files, from the root of the repository (the folder the game and its tools
/// run from). A mod's folder is layered over it (`load::load_content_layers`).
pub const SHIPPED_CONTENT: &str = "crates/f4x-def/content";

/// The mods the game ships, from the root of the repository: one folder for each (`docs/modding.md`).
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
pub mod testdir;
pub mod text;
