//! The vocabulary abilities, buildings, spells and items use to say what they do.
//! These are plain data (no scripting).
//! References to other definitions are string ids, checked when content loads.
//!
//! Tests: none, because it only declares the effect types; `rules/exec.rs` runs them and has the tests.

use serde::{Deserialize, Serialize};

use super::damage_type::{DamageType, DamageTypes};
use super::ids::Id;
use super::stats::{ModOp, Stat};
use super::{AbilityDef, Realm};
use crate::half_int::HalfInt;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Condition {
    Always,
    RealmIs(Realm),
    /// The subject is a unit of this kind (normal units, heroes, creatures).
    KindIs(crate::rules::UnitKind),
    /// The spell in question is of this kind (for a wizard's retorts: what a spell costs and how
    /// fast it is researched).
    SpellIs(SpellTag),
    /// The spell in question is this one (by number): what a retort cuts for one spell alone
    /// (Warlord's Outlander casts the Tree of Knowledge for nothing).
    Spell(crate::rules::SpellId),
    /// The spell in question is cast in a battle (`Not(InBattle)`: on the map). Only a wizard's
    /// casting cost knows it; everything else asks from outside a battle.
    InBattle,
    /// The wizard whose rule it is fights this side of the battle in question (a reform of
    /// Warlord's Guardian). Never true outside a battle.
    Fights(CombatRole),
    /// The subject is a unit of the home race of the wizard whose rule it is.
    OfHomeRace,
    /// The battle is at a city of the home race of the wizard whose rule it is.
    AtCityOfHomeRace,
    /// The battle is at a city of the home race of the wizard whose rule it is, or of a race the
    /// wizard has a city of.
    AtCityOfHeldRace,
    /// The unit the effect is on has reached this experience level (Discipline). Read where a unit's
    /// stats are worked out, from the spell on it (`SpellDef::level_modifiers`), so a level gained
    /// in a battle counts at once.
    LevelAtLeast(usize),
    Not(Box<Condition>),
    All(Vec<Condition>),
}

/// A side of a battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CombatRole {
    Attacker,
    Defender,
}

/// A kind of spell a retort's rule can single out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpellTag {
    /// A spell that summons a creature.
    Summoning,
    /// Enchant Item and Create Artifact.
    Crafting,
    /// An enchantment or a curse: a spell that stays until it is dispelled.
    Enchantment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TargetSel {
    This,
    Owner,
    AllOwnUnits,
    AllEnemyUnits,
    Tile,
    /// The target picked when casting.
    Chosen,
    /// Every unit on the square of the chosen target (a square, a unit or a city), whoever
    /// owns it, a city's garrison included. For spells that rain on a whole square.
    UnitsOnChosenSquare,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trigger {
    /// Applies continuously while the source exists.
    Passive,
    OnCast,
}

/// How a damage spell is dealt in a battle. None of it matters overland, where the damage is a flat
/// number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[serde(deny_unknown_fields)]
pub struct DamageTraits {
    /// Halves the target's defence.
    pub armor_piercing: bool,
    /// Every figure of the target is hit on its own, none losing more than one figure.
    pub area: bool,
    /// A chain of bolts, each one die weaker than the last.
    pub decaying: bool,
    /// Mana beyond the cost that buys one more point of strength; 0 if extra mana does nothing.
    pub mana_per_point: u32,
}

/// Which units a [`Effect::Slay`] spell can destroy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SlayOnly {
    #[default]
    Any,
    /// Creatures of a realm (summoned and fantastic units), not the races' units.
    Fantastic,
    /// Creatures of the chaos or death realm.
    ChaosOrDeath,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Effect {
    /// `types`: what an added amount of an attack stat is made of (Flame Blade adds fire dice);
    /// a defender immune to one of them loses those dice.
    Modify {
        stat: Stat,
        op: ModOp,
        value: HalfInt,
        #[serde(default)]
        types: DamageTypes,
    },
    GrantAbility(Id<AbilityDef>),
    /// `types`: what the damage is made of; a target immune to one of them takes nothing
    /// (`damage_type.rs`). `resistible`: the target gets a resistance check, against the realm
    /// among the types, with `resist_modifier` added to its resistance (negative for a spell
    /// that is hard to resist).
    Damage {
        amount: i32,
        types: Vec<super::damage_type::DamageType>,
        resistible: bool,
        #[serde(default)]
        resist_modifier: i32,
        #[serde(default)]
        traits: DamageTraits,
    },
    Heal(i32),
    /// Battle only: a healing whose surplus becomes extra hit points of the figures.
    Exalt(i32),
    /// Battle only: each figure of the target must resist (a check against `realm` with
    /// `modifier` added to the resistance) or is destroyed. A target immune to one of the `types`
    /// takes no harm. `below`: the target is destroyed outright if its resistance
    /// plus `modifier` is under this (Disintegrate) instead. `mana_per_step`: each this much
    /// mana beyond the cost lowers the resistance by one more (Banish).
    Slay {
        realm: Realm,
        modifier: i32,
        #[serde(default)]
        types: Vec<DamageType>,
        #[serde(default)]
        only: SlayOnly,
        #[serde(default)]
        below: Option<i32>,
        #[serde(default)]
        mana_per_step: u32,
        /// Added to the modifier against the undead.
        #[serde(default)]
        undead_modifier: i32,
        /// Added to the modifier against fantastic creatures.
        #[serde(default)]
        fantastic_modifier: i32,
    },
    Summon {
        unit: super::UnitId,
        count: u8,
    },
    /// A named hook implemented in Rust and shared by several spells. The name is a plain tag
    /// the content gives, with the arguments that tell the spells sharing it apart (`Custom(name:
    /// "wall", args: ["fire"])`); the game code that implements it checks both (`f4x_core::hook`).
    Custom {
        name: String,
        #[serde(default)]
        args: Vec<String>,
    },
}

impl Effect {
    /// A hook with no arguments.
    pub fn hook(name: &str) -> Effect {
        Effect::Custom {
            name: name.to_string(),
            args: Vec::new(),
        }
    }

    /// The hook's name and arguments, if this is a `Custom` effect.
    pub fn as_hook(&self) -> Option<(&str, &[String])> {
        match self {
            Effect::Custom { name, args } => Some((name, args)),
            _ => None,
        }
    }
}

fn always() -> Condition {
    Condition::Always
}
fn passive() -> Trigger {
    Trigger::Passive
}
fn this() -> TargetSel {
    TargetSel::This
}

/// One thing a definition does: when, under what condition, to whom, and what.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EffectRule {
    #[serde(default = "passive")]
    pub when: Trigger,
    #[serde(default = "always")]
    pub condition: Condition,
    #[serde(default = "this")]
    pub target: TargetSel,
    pub effect: Effect,
}
