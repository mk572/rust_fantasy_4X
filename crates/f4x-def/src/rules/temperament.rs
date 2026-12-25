//! What a computer wizard is like, and what makes it so.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, strum::EnumIter)]
pub enum Personality {
    Maniacal,
    Ruthless,
    Aggressive,
    #[default]
    Chaotic,
    Lawful,
    Peaceful,
}

impl Personality {
    pub fn all() -> impl Iterator<Item = Personality> {
        <Personality as strum::IntoEnumIterator>::iter()
    }

    pub fn key(self) -> &'static str {
        match self {
            Personality::Maniacal => "personality.maniacal",
            Personality::Ruthless => "personality.ruthless",
            Personality::Aggressive => "personality.aggressive",
            Personality::Chaotic => "personality.chaotic",
            Personality::Lawful => "personality.lawful",
            Personality::Peaceful => "personality.peaceful",
        }
    }

    /// `TBL_AI_PRS_IDK_Mod`.
    pub fn modifier(self) -> i32 {
        self as i32 * 10
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    strum::EnumIter,
)]
pub enum Objective {
    Pragmatist,
    Militarist,
    Theurgist,
    Perfectionist,
    Expansionist,
}

impl Objective {
    pub fn all() -> impl Iterator<Item = Objective> {
        <Objective as strum::IntoEnumIterator>::iter()
    }

    pub fn key(self) -> &'static str {
        match self {
            Objective::Pragmatist => "personality.pragmatist",
            Objective::Militarist => "personality.militarist",
            Objective::Theurgist => "personality.theurgist",
            Objective::Perfectionist => "personality.perfectionist",
            Objective::Expansionist => "personality.expansionist",
        }
    }
}

/// How much a realm or a retort draws its wizard to each personality and objective.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Temperament {
    #[serde(default)]
    pub personality: Vec<(Personality, i32)>,
    #[serde(default)]
    pub objective: Vec<(Objective, i32)>,
    /// Personalities its wizard never has, whatever else draws it to them.
    #[serde(default)]
    pub never: Vec<Personality>,
}
