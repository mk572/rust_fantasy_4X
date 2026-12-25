//! Heroes: entities that outlive their bodies, one per type and wizard.

pub mod kind;
mod shape;
pub(crate) mod world;

use crate::player::PlayerId;
use crate::rules::SpellId;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeroError {
    Unknown,
    NotAvailable,
    NoCircle,
    NoGold,
}

impl HeroError {
    pub fn key(self) -> &'static str {
        match self {
            Self::Unknown => "refuse_wizard.hero_error_unknown",
            Self::NotAvailable => "refuse_wizard.hero_error_not_available",
            Self::NoCircle => "refuse_wizard.hero_error_no_circle",
            Self::NoGold => "refuse_wizard.hero_error_no_gold",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeroState {
    Free,
    Serving,
    Dead,
    Gone,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fate {
    Slain,
    Released,
    Gone,
}

impl Fate {
    pub fn state(self) -> HeroState {
        match self {
            Fate::Slain => HeroState::Dead,
            Fate::Released => HeroState::Free,
            Fate::Gone => HeroState::Gone,
        }
    }
}

pub use f4x_def::hero::*;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hero {
    pub kind: usize,
    pub name: String,
    pub abilities: HeroAbilities,
    pub casting_skill: u8,
    pub spells: Vec<SpellId>,
    /// The wizard whose own this hero is, for a hero of class `Each`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<PlayerId>,
    #[serde(default, skip_serializing_if = "Shape::is_empty")]
    pub shape: Shape,
}

/// What a hero takes from its wizard, beyond its hero abilities.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Shape {
    pub abilities: Vec<crate::rules::Ability>,
    pub stats: Vec<(crate::rules::Stat, i32)>,
    pub cast: Option<(SpellId, u32)>,
    #[serde(default)]
    pub mana: i32,
}

impl Shape {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
