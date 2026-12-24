//! What the crates below the client share about text.

use serde::{Deserialize, Serialize};

pub const FALLBACK_LANGUAGE: &str = "en";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Gender {
    Masculine,
    Feminine,
    #[default]
    Neuter,
}
