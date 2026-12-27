//! What the game hands a battle about a unit and the wizards: source data only.

use crate::attack::Mode;
use std::collections::BTreeMap;

use f4x_def::half_int::HalfInt;
use f4x_def::hero::HeroAbilities;
use f4x_def::rules::damage_type::RangedKind;
use f4x_def::rules::stats::{Modifier, Stat};
use f4x_def::rules::unit_flag::UnitFlags;
use f4x_def::rules::{Ability, Id, RetortDef, SpellId};

use crate::side::Side;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Sheet {
    pub base: BTreeMap<Stat, HalfInt>,
    pub modifiers: Vec<Modifier>,
    pub abilities: Vec<Ability>,
    pub granted: Vec<Ability>,
    #[serde(default)]
    pub weapon_bound: Vec<WeaponAbility>,
    pub enchantments: Vec<SpellId>,
    #[serde(default)]
    pub items: u32,
    #[serde(default)]
    pub overland_moves: i32,
    pub flags: UnitFlags,
    pub ranged_kind: RangedKind,
    pub xp: u32,
    pub hero: Option<HeroSheet>,
    pub home: Side,
    /// What earlier battles left on the unit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curses: Vec<super::lasting::LastingCurse>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WeaponAbility {
    pub ability: Ability,
    pub melee: bool,
    pub thrown: bool,
    pub ranged: bool,
}

impl WeaponAbility {
    pub fn counts_for(&self, mode: Mode) -> bool {
        match mode {
            Mode::Melee => self.melee,
            Mode::ThrownOrBreath => self.thrown,
            Mode::Ranged => self.ranged,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HeroSheet {
    pub abilities: HeroAbilities,
    pub casting_skill: u8,
    pub mana_base: i32,
    pub item_spell_skill: i32,
}

impl Sheet {
    pub fn plain(home: Side, base: BTreeMap<Stat, HalfInt>) -> Self {
        Self {
            base,
            modifiers: Vec::new(),
            abilities: Vec::new(),
            granted: Vec::new(),
            weapon_bound: Vec::new(),
            enchantments: Vec::new(),
            items: 0,
            overland_moves: 0,
            flags: UnitFlags::NONE,
            ranged_kind: RangedKind::None,
            xp: 0,
            hero: None,
            home,
            curses: Vec::new(),
        }
    }

    pub fn number(&self, stat: Stat) -> i32 {
        self.base.get(&stat).map_or(0, |v| v.floor())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct WizardSheet {
    /// The side is a wizard's.
    #[serde(default)]
    pub is_wizard: bool,
    #[serde(default)]
    pub is_human: bool,
    pub globals: Vec<SpellId>,
    pub retorts: Vec<Id<RetortDef>>,
    #[serde(default)]
    pub known: Vec<SpellId>,
    #[serde(default)]
    pub at_home: bool,
    #[serde(default)]
    pub home_race: Option<f4x_def::rules::RaceId>,
    #[serde(default)]
    pub races: Vec<f4x_def::rules::RaceId>,
    #[serde(default)]
    pub site_race: Option<f4x_def::rules::RaceId>,
    /// The global enchantments of the wizards who have no part in the battle, each once.
    #[serde(default)]
    pub globals_of_bystanders: Vec<SpellId>,
    /// The wizard's fortress city, where a called unit is fitted out from there.
    #[serde(default)]
    pub headquarters: Option<Headquarters>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Headquarters {
    /// What stands in the fortress city.
    pub buildings: Vec<f4x_def::rules::BuildingId>,
    /// That, and what stands in any city sharing its works with it.
    pub works: Vec<f4x_def::rules::BuildingId>,
    pub spells: Vec<SpellId>,
    pub ores: Vec<f4x_def::map::FeatureId>,
    pub weapons: u8,
    pub abilities: Vec<Ability>,
    pub experience: u32,
}
