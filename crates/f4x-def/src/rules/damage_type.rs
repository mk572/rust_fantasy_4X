//! Damage types and the defence rules that key on them.

use serde::{Deserialize, Serialize};
use strum::EnumIter;

/// `Death` is the kind `death_immunity` stops, not the death realm.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, EnumIter,
)]
pub enum DamageType {
    MundaneWeapon,
    Missile,
    Magic,
    Fire,
    Cold,
    Lightning,
    Poison,
    Stoning,
    Death,
    Illusion,
    Melee,
    Ranged,
    NatureRealm,
    SorceryRealm,
    ChaosRealm,
    LifeRealm,
    DeathRealm,
    ArcaneRealm,
    Doom,
    Breath,
}

impl DamageType {
    fn bit(self) -> u32 {
        1 << self as u32
    }

    pub fn of_realm(num: u16) -> Option<DamageType> {
        Some(match num {
            0 => DamageType::NatureRealm,
            1 => DamageType::SorceryRealm,
            2 => DamageType::ChaosRealm,
            3 => DamageType::LifeRealm,
            4 => DamageType::DeathRealm,
            5 => DamageType::ArcaneRealm,
            _ => return None,
        })
    }

    pub fn realm_num(self) -> Option<u16> {
        Some(match self {
            DamageType::NatureRealm => 0,
            DamageType::SorceryRealm => 1,
            DamageType::ChaosRealm => 2,
            DamageType::LifeRealm => 3,
            DamageType::DeathRealm => 4,
            DamageType::ArcaneRealm => 5,
            DamageType::MundaneWeapon
            | DamageType::Missile
            | DamageType::Magic
            | DamageType::Fire
            | DamageType::Cold
            | DamageType::Lightning
            | DamageType::Poison
            | DamageType::Stoning
            | DamageType::Death
            | DamageType::Illusion
            | DamageType::Melee
            | DamageType::Ranged
            | DamageType::Doom
            | DamageType::Breath => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(from = "Vec<DamageType>", into = "Vec<DamageType>")]
pub struct DamageTypes(u32);

impl From<Vec<DamageType>> for DamageTypes {
    fn from(types: Vec<DamageType>) -> Self {
        DamageTypes::of(&types)
    }
}

impl From<DamageTypes> for Vec<DamageType> {
    fn from(set: DamageTypes) -> Self {
        set.iter().collect()
    }
}

impl DamageTypes {
    pub const NONE: DamageTypes = DamageTypes(0);

    pub fn of(types: &[DamageType]) -> DamageTypes {
        types.iter().fold(DamageTypes::NONE, |set, &t| set.with(t))
    }

    pub fn with(self, t: DamageType) -> DamageTypes {
        DamageTypes(self.0 | t.bit())
    }

    pub fn without(self, t: DamageType) -> DamageTypes {
        DamageTypes(self.0 & !t.bit())
    }

    /// Without what makes it magic: the blow of an element, or a bare blow.
    pub fn mundane(self) -> DamageTypes {
        [
            DamageType::Magic,
            DamageType::NatureRealm,
            DamageType::SorceryRealm,
            DamageType::ChaosRealm,
            DamageType::LifeRealm,
            DamageType::DeathRealm,
            DamageType::ArcaneRealm,
        ]
        .into_iter()
        .fold(self, DamageTypes::without)
    }

    /// Whether a blow of these types has one without magic in it (`SpellDef::physical_echo`).
    pub fn is_partly_mundane(self) -> bool {
        let elemental = [
            DamageType::Fire,
            DamageType::Lightning,
            DamageType::Cold,
            DamageType::Poison,
        ];
        elemental.iter().any(|&t| self.contains(t)) || !self.contains(DamageType::Magic)
    }

    pub fn minus(self, other: DamageTypes) -> DamageTypes {
        DamageTypes(self.0 & !other.0)
    }

    pub fn both(self, other: DamageTypes) -> DamageTypes {
        DamageTypes(self.0 & other.0)
    }

    pub fn insert(&mut self, t: DamageType) {
        *self = self.with(t);
    }

    pub fn union(&mut self, other: DamageTypes) {
        self.0 |= other.0;
    }

    pub fn contains(self, t: DamageType) -> bool {
        self.0 & t.bit() != 0
    }

    pub fn iter(self) -> impl Iterator<Item = DamageType> {
        use strum::IntoEnumIterator;
        DamageType::iter().filter(move |&t| self.contains(t))
    }

    pub fn contains_all(self, other: DamageTypes) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn intersects(self, other: DamageTypes) -> bool {
        self.0 & other.0 != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn realm_num(self) -> Option<u16> {
        self.iter().find_map(DamageType::realm_num)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DefenceEffect {
    Immune,
    SeeThrough,
    DefenceFloor(i32),
    DefenceBonus(i32),
    ResistanceBonus(i32),
    Unpierced,
    BecomesDoom(DamageTypes),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DefenceRule {
    #[serde(default)]
    pub against: DamageTypes,
    #[serde(default)]
    pub with: DamageTypes,
    #[serde(default)]
    pub without: DamageTypes,
    pub effect: DefenceEffect,
}

impl DefenceRule {
    pub fn matches(&self, attack: DamageTypes) -> bool {
        (self.against.is_empty() || self.against.intersects(attack))
            && attack.contains_all(self.with)
            && !attack.intersects(self.without)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Delivery {
    #[default]
    Any,
    Ranged,
    Melee,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RangedKind {
    #[default]
    None,
    Missile,
    Magic,
}

/// What a unit shoots, as its sheet names and draws it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Ammo {
    Arrow,
    Bullet,
    Rock,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[serde(deny_unknown_fields)]
pub struct AbilityAttack {
    pub delivery: Delivery,
    pub kind: RangedKind,
    pub ammo: Option<Ammo>,
    pub bodily: bool,
    pub types: Vec<DamageType>,
    pub armor_piercing: bool,
    pub magic_immunity_exception: bool,
    /// A gaze: an attack of its own strength (`Stat::Gaze`), beside any thrown or breath attack.
    pub gaze: bool,
}
