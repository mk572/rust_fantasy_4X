//! The static definitions of the game, read from `content/*.ron`.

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
pub mod testdir;
pub mod text;
