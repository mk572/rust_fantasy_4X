//! Stats are computed from base and modifiers, never stored; integer math in a fixed order.

use serde::{Deserialize, Serialize};
use strum::EnumIter;

use super::defs::{AbilityDef, BuildingDef, RaceDef, SpellDef};
use super::effects::{Condition, Effect, EffectRule, Trigger};
use super::ids::Id;
use crate::half_int::HalfInt;

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, EnumIter,
)]
pub enum Stat {
    Melee,
    Ranged,
    Defense,
    Resistance,
    MaxHp,
    Figures,
    Moves,
    Sight,
    ToHit,
    ToBlock,
    MeleeToHit,
    RangedToHit,
    Ammo,
    SpecialLevel,
    Poison,
    /// To-hit of shots alone, not of thrown weapons and breath.
    ShotToHit,
    Thrown,
    ThrownSecond,
    Gaze,
    Charges,
    CasterMana,
    Construction,
    Transport,
    ManaIncome,
    ResearchIncome,
    CastingSkill,
    SpellCostPercent,
    SpellUpkeepPercent,
    UnitManaUpkeepPercent,
    StartingSkill,
    SkillGainPercent,
    DispelMultiplier,
    DispelPower,
    NodeImmunity,
    CastingDistance,
    UnitLevels,
    AlchemyPercent,
    StartingWeapons,
    StartingFame,
    DiplomacyGainPercent,
    DiplomacyLossPercent,
    HireCostPercent,
    OfferChancePercent,
    OfferLevels,
    NodePowerDoublings,
    ReligiousPercent,
    ReligiousPacifyPercent,
    RemotePenaltyPercent,
    DispelResistPercent,
    SealsEnchantments,
    CityFood,
    CityFoodFlat,
    FarmerFood,
    CityUnrestPercent,
    StartingXp,
    CityProduction,
    CityGold,
    CityMana,
    CityResearch,
    CityGrowthPercent,
    CityGrowth,
    CityUnrest,
    UnitCostPercent,
    CitySight,
    CityMaxSize,
    OverlandSkill,
    Fame,
    CombatSkillPool,
    CityFoodEaten,
    CityLandSizePercent,
    CityShrinkPercent,
    BuildingDiscountPercent,
    /// Percent of the food lost to overfarming that a city makes after all.
    OverfarmingReturnPercent,
    /// Percent added to a city's food after the overfarming penalty.
    CityFoodAfterPercent,
    /// Percent of what the land gives, wild game and all, before the buildings add to it.
    CityFoodLandPercent,
    /// Percent of all the food of a city.
    CityFoodTotalPercent,
    /// People a turn, for outposts only.
    OutpostGrowth,
    /// Saving rolls against spells beyond the first; every one must succeed.
    SaveRolls,
    /// Above 0, the city's race bears no grudge against the capital's.
    NoRacialUnrest,
    /// Growth a city gets for each food it makes beyond what its people eat.
    GrowthPerSurplusFood,
    TradeGoldPercent,
    RemotePenaltyCap,
    OutpostGrowthPercent,
    PowerDrainPercent,
    PowerDrainLeast,
    ReligiousPowerPercent,
    BuildingResearchPercent,
    PoliceAtLeast,
    FixedGrowth,
    /// Strength of the counter magic that guards the city in battle.
    CityCounterMagic,
    ThrownToHit,
    ThrownByFigures,
    ResolveDivisor,
    DrainByResistance,
    MineralBonusPercent,
    MineralPowerPercent,
    MinersGuildPercent,
    SharesMinerals,
    ProductionToPowerPercent,
    ProductionPerPower,
    /// Hit points of the whole unit, shared evenly among its figures: each figure gets at least one.
    UnitHits,
}

impl Stat {
    pub fn floor(self) -> Option<i32> {
        match self {
            Stat::ToHit
            | Stat::ToBlock
            | Stat::MeleeToHit
            | Stat::RangedToHit
            | Stat::ShotToHit
            | Stat::ThrownToHit
            | Stat::CityUnrest
            | Stat::CityGrowth
            | Stat::CityMaxSize
            | Stat::CityUnrestPercent
            | Stat::SpellCostPercent
            | Stat::SpellUpkeepPercent
            | Stat::UnitManaUpkeepPercent
            | Stat::UnitCostPercent
            | Stat::CityShrinkPercent
            | Stat::CityGrowthPercent
            | Stat::CityFoodAfterPercent
            | Stat::CityFoodLandPercent
            | Stat::CityFoodTotalPercent
            | Stat::ReligiousPowerPercent
            | Stat::ReligiousPacifyPercent
            | Stat::BuildingResearchPercent
            | Stat::RemotePenaltyPercent
            | Stat::DispelResistPercent
            | Stat::SealsEnchantments => None,
            _ => Some(0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModOp {
    Add,
    Percent,
    Min,
    Max,
    Set,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Race(Id<RaceDef>),
    Ability(Id<AbilityDef>),
    Building(Id<BuildingDef>),
    Spell(Id<SpellDef>),
    Retort(Id<super::RetortDef>),
    Item(u8),
    Level(u8),
    Hero,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Modifier {
    pub stat: Stat,
    pub op: ModOp,
    pub value: HalfInt,
    pub source: Source,
    #[serde(default)]
    pub types: super::damage_type::DamageTypes,
}

impl Modifier {
    pub fn new(stat: Stat, op: ModOp, value: i32, source: Source) -> Self {
        Self::amount(stat, op, HalfInt::from_int(value), source)
    }

    pub fn amount(stat: Stat, op: ModOp, value: HalfInt, source: Source) -> Self {
        Self {
            stat,
            op,
            value,
            source,
            types: super::damage_type::DamageTypes::NONE,
        }
    }

    pub fn of_types(self, types: super::damage_type::DamageTypes) -> Self {
        Self { types, ..self }
    }
}

pub fn thrown_modifiers(stat: Stat, base: i32, mods: &[Modifier]) -> Vec<Modifier> {
    let given = |m: &Modifier| {
        m.stat == stat && matches!(m.op, ModOp::Add | ModOp::Set) && m.value > HalfInt::ZERO
    };
    let has = base > 0 || mods.iter().any(given);
    mods.iter()
        .filter(|m| m.stat == stat || (has && m.stat == Stat::Ranged))
        .map(|m| Modifier { stat, ..*m })
        .collect()
}

/// Order: add, then percent (rounded down), then min/max.
pub fn compute(stat: Stat, base: i32, mods: &[Modifier]) -> i32 {
    let of = |op: ModOp| {
        mods.iter()
            .filter(move |m| m.stat == stat && m.op == op)
            .map(|m| m.value)
    };
    let base = match (stat, of(ModOp::Min).max()) {
        (Stat::Moves, Some(min)) => base.max(min.floor()),
        _ => base,
    };
    let adds: i64 = of(ModOp::Add).map(|v| i64::from(v.floor())).sum();
    let percent: i64 = of(ModOp::Percent).map(|v| i64::from(v.floor())).sum();
    let mut v = (base as i64 + adds) * (100 + percent).max(0) / 100;
    if (base as i64 + adds) * (100 + percent).max(0) % 100 < 0 {
        v -= 1;
    }
    let mut v = v.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
    if let (Some(min), false) = (of(ModOp::Min).max(), stat == Stat::Moves) {
        v = v.max(min.floor());
    }
    if let Some(max) = of(ModOp::Max).min() {
        v = v.min(max.floor());
    }
    if let Some(set) = of(ModOp::Set).min() {
        v = set.floor();
    }
    match stat.floor() {
        Some(floor) => v.max(floor),
        None => v,
    }
}

/// The hit points a figure gets from what is given to the whole unit; each giver is shared out by itself.
pub fn shared_hits(mods: &[Modifier], figures: i32) -> i32 {
    mods.iter()
        .filter(|m| m.stat == Stat::UnitHits && m.op == ModOp::Add)
        .map(|m| (m.value.floor() / figures.max(1)).max(1))
        .sum()
}

pub fn compute_half(stat: Stat, base: HalfInt, mods: &[Modifier]) -> HalfInt {
    let of = |op: ModOp| {
        mods.iter()
            .filter(move |m| m.stat == stat && m.op == op)
            .map(|m| m.value)
    };
    let base = match (stat, of(ModOp::Min).max()) {
        (Stat::Moves, Some(min)) => base.max(min),
        _ => base,
    };
    let adds: i64 = of(ModOp::Add).map(|v| i64::from(v.raw())).sum();
    let percent: i64 = of(ModOp::Percent).map(|v| i64::from(v.floor())).sum();
    let halves = (i64::from(base.raw()) + adds) * (100 + percent).max(0);
    let mut v = HalfInt::from_raw(
        halves
            .div_euclid(100)
            .clamp(i32::MIN as i64, i32::MAX as i64) as i32,
    );
    if let (Some(min), false) = (of(ModOp::Min).max(), stat == Stat::Moves) {
        v = v.max(min);
    }
    if let Some(max) = of(ModOp::Max).min() {
        v = v.min(max);
    }
    if let Some(set) = of(ModOp::Set).min() {
        v = set;
    }
    match stat.floor() {
        Some(floor) => v.max(HalfInt::from_int(floor)),
        None => v,
    }
}

pub fn passive_modifiers(effects: &[EffectRule], source: Source) -> Vec<Modifier> {
    effects
        .iter()
        .filter(|r| r.when == Trigger::Passive && r.condition == Condition::Always)
        .filter_map(|r| match r.effect {
            Effect::Modify {
                stat,
                op,
                value,
                types,
            } => Some(Modifier::amount(stat, op, value, source).of_types(types)),
            _ => None,
        })
        .collect()
}
