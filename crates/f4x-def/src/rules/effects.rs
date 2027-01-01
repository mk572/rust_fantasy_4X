//! The data vocabulary of what abilities, buildings, spells and items do.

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
    KindIs(crate::rules::UnitKind),
    SpellIs(SpellTag),
    Spell(crate::rules::SpellId),
    InBattle,
    /// The enchantment was cast in the battle that is fought, not overland.
    CastInBattle,
    Fights(CombatRole),
    OfHomeRace,
    AtCityOfHomeRace,
    AtCityOfHeldRace,
    LevelAtLeast(usize),
    Has(super::Ability),
    /// The unit is a ship.
    Sails,
    /// The unit swims.
    Swims,
    /// The unit founds cities or builds roads.
    Works,
    /// An enchantment made the unit sentient (`sentient` of the spell).
    Sentient,
    /// The unit is a wizard's, not a raider's or a race player's.
    OfWizard,
    /// The unit's wizard keeps this global enchantment.
    OwnerKeeps(crate::rules::SpellId),
    Any(Vec<Condition>),
    Not(Box<Condition>),
    All(Vec<Condition>),
}

impl Condition {
    /// Whether it asks only for the unit's level and where the enchantment was cast.
    pub fn is_of_cast(&self) -> bool {
        match self {
            Self::CastInBattle | Self::LevelAtLeast(_) => true,
            Self::Not(c) => **c == Self::CastInBattle,
            Self::All(all) => all.iter().all(Self::is_of_cast),
            _ => false,
        }
    }

    /// Whether it asks for a cast on the map, not in the battle, and a unit of this level fulfils the rest.
    pub fn holds_of_map_cast(&self, level: usize) -> bool {
        let on_map = |c: &Self| matches!(c, Self::Not(c) if **c == Self::CastInBattle);
        match self {
            Self::All(all) => {
                all.iter().any(on_map)
                    && all.iter().all(|c| match c {
                        Self::LevelAtLeast(n) => level >= *n,
                        c => on_map(c),
                    })
            }
            c => on_map(c),
        }
    }

    /// Whether it asks for a cast in the battle and a unit of this level fulfils the rest.
    pub fn holds_of_battle_cast(&self, level: usize) -> bool {
        match self {
            Self::CastInBattle => true,
            Self::All(all) => {
                all.contains(&Self::CastInBattle)
                    && all.iter().all(|c| match c {
                        Self::CastInBattle => true,
                        Self::LevelAtLeast(n) => level >= *n,
                        _ => false,
                    })
            }
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CombatRole {
    Attacker,
    Defender,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, strum::EnumIter)]
pub enum SpellTag {
    Summoning,
    Crafting,
    /// Never written in `tags`: every spell of `duration: Permanent` is one.
    Enchantment,
    /// Never written in `tags`: every spell cast on a city is one.
    OnCity,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum TargetSel {
    This,
    Owner,
    AllOwnUnits,
    /// The units of the others; in a battle, those that fight the wizard.
    AllEnemyUnits,
    /// The units of everyone else, also in a battle the wizard has no part in.
    AllOtherUnits,
    Tile,
    Chosen,
    UnitsOnChosenSquare,
    /// For a global enchantment or a reform: every city of its wizard.
    AllOwnCities,
    /// Every city of the other wizards.
    AllEnemyCities,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Trigger {
    Passive,
    OnCast,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[serde(deny_unknown_fields)]
pub struct DamageTraits {
    pub armor_piercing: bool,
    pub area: bool,
    /// A blow on an area falls on each unit once, not on each of its figures.
    pub once_a_unit: bool,
    pub decaying: bool,
    pub mana_per_point: u32,
    /// Added to the to-hit of the blows, in percent points.
    pub to_hit: i32,
    /// The damage is never healed and the figures it kills stay dead.
    pub for_good: bool,
    /// After the target, this many more of its side are struck, the nearest first.
    pub chain: u8,
    /// Then the target and every unit next to it are struck again, without the magic of the first blow.
    pub burst: bool,
    /// A unit with this ability that it strikes is destroyed for good.
    pub destroys: Option<Id<AbilityDef>>,
    /// The chance in a hundred that a unit it strikes freezes for its next turn.
    pub freeze_percent: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum SlayOnly {
    #[default]
    Any,
    Fantastic,
    ChaosOrDeath,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Effect {
    Modify {
        stat: Stat,
        op: ModOp,
        value: HalfInt,
        #[serde(default)]
        types: DamageTypes,
    },
    GrantAbility(Id<AbilityDef>),
    /// Takes an ability away for as long as the enchantment is on the unit (battle).
    RevokeAbility(Id<AbilityDef>),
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
    Exalt(i32),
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
        #[serde(default)]
        undead_modifier: i32,
        #[serde(default)]
        fantastic_modifier: i32,
    },
    Summon {
        unit: super::UnitId,
        count: u8,
    },
    Custom {
        name: String,
        #[serde(default)]
        args: Vec<String>,
    },
}

impl Effect {
    pub fn hook(name: &str) -> Effect {
        Effect::Custom {
            name: name.to_string(),
            args: Vec::new(),
        }
    }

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
