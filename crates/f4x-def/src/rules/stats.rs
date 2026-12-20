//! Stats and modifiers. A stat is never stored; it is computed from a base value
//! and the modifiers currently applying, so removing a source removes exactly its
//! effect. Integer math only, applied in a fixed order, so results are
//! deterministic and independent of the order modifiers were added.

use serde::{Deserialize, Serialize};
use strum::EnumIter;

use super::defs::{AbilityDef, BuildingDef, RaceDef, SpellDef};
use super::effects::{Condition, Effect, EffectRule, Trigger};
use super::ids::Id;
use crate::half_int::HalfInt;

/// Every numeric attribute the rules know about. Fixed in code: content files
/// may use these but not invent new ones.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, EnumIter,
)]
pub enum Stat {
    // Units and heroes
    Melee,
    Ranged,
    Defense,
    Resistance,
    MaxHp,
    Figures,
    Moves,
    Sight,
    /// Pluses added to the to-hit chance, ten percentage points each (may be negative).
    ToHit,
    /// Pluses added to the to-block chance, ten percentage points each (may be negative); a base
    /// value of a unit's own (the Zombies' minus one in Caster of Magic), where Lucky and a spell
    /// add on top.
    ToBlock,
    /// Pluses to hit that count for the melee attack only (a sword's; see `item::modifiers`).
    MeleeToHit,
    /// Pluses to hit that count for the ranged attack only (a bow's).
    RangedToHit,
    Ammo,
    /// The number that goes with a unit's special attack or ability: the resistance penalty of its
    /// gaze, touch or life steal (only the size counts, so it is kept positive), or the level of a
    /// bonus such as Holy Bonus. Zero when it has none. Poison has its own stat, `Poison`.
    SpecialLevel,
    /// The strength of the unit's poison touch (resistance checks per attacking figure): its own
    /// stat, apart from the `SpecialLevel` of its other special attacks (a gaze does not get
    /// stronger with it). It counts for a unit that has the Poison Touch ability.
    Poison,
    /// Percent added to the chance that a unit blocks, on top of its `ToBlock` (Warlord's to-defend
    /// bonuses are percents).
    BlockPercent,
    /// The strength of the unit's thrown or breath attack, made just before melee, with no ammunition
    /// (a gaze has none of its own). It is the unit's other attack: `Ranged` is its shot (a bow, a
    /// sling, a spell), and a unit may have either or both. Whatever changes `Ranged` changes
    /// `Thrown` too, for a unit that has one (`compute`).
    Thrown,
    /// The strength of the unit's second thrown or breath attack (the Elementalist's lightning breath
    /// beside its fire breath), made after the first, with no ammunition. It is the strength of the
    /// second ability in the unit's list that is a breath or a thrown weapon (`weapon::thrown_slot`).
    ThrownSecond,
    /// The charges of the spell a unit casts on its own (`UnitDef::cast`): the unit's own number
    /// is the base, a percent or an add of a building's gift changes it.
    Charges,
    /// The mana of a unit that casts spells, where it is not what its caster ability gives
    /// (Caster of Magic's Apprentice has 14, the Angel 24, the Djinn 35). Zero: the ability's.
    CasterMana,
    /// Road-building strength: engineers have 1 (some 2); the stack's total divides the
    /// turns a road square takes.
    Construction,
    /// Land units a ship carries.
    Transport,
    // Wizards
    ManaIncome,
    ResearchIncome,
    CastingSkill,
    /// Percent change to spell mana costs.
    SpellCostPercent,
    /// Percent of the mana upkeep of the wizard's lasting spells that is paid (100 normally).
    SpellUpkeepPercent,
    /// Percent of the mana upkeep of the wizard's units that is paid (100 normally); a fraction
    /// of a mana is paid in full (the Conjurer's 75).
    UnitManaUpkeepPercent,
    /// Casting skill a new wizard is made with, on top of twice the books.
    StartingSkill,
    /// Percent of the skill share of the power base that becomes casting skill (100 normally).
    SkillGainPercent,
    /// How many times its cost a spell the wizard casts resists a dispel (1 normally).
    DispelMultiplier,
    /// How many times as strong the dispels the wizard casts are (1 normally; Runemaster 2).
    DispelPower,
    /// Above 0, the wizard's spells are not stopped by the node a battle is fought on.
    NodeImmunity,
    /// The squares from the fortress a battle counts as for the cost of casting in it.
    CastingDistance,
    /// Levels added to every unit of the wizard.
    UnitLevels,
    /// Percent of the gold (or mana) that alchemy returns as mana (or gold); 50 normally.
    AlchemyPercent,
    /// The quality of the weapons new units are made with (0 normal, 1 magic, 2 mithril, 3 adamantine).
    StartingWeapons,
    /// Fame a new wizard starts with.
    StartingFame,
    /// Percent of a good change in other wizards' regard that counts (100 normally).
    DiplomacyGainPercent,
    /// Percent of a bad change in other wizards' regard that counts (100 normally).
    DiplomacyLossPercent,
    /// Percent of the price of a hero's hire, a mercenary company or a merchant's item (100 normally).
    HireCostPercent,
    /// Percent of the chance that a hero, a mercenary company or an item merchant comes to the wizard (100 normally).
    OfferChancePercent,
    /// Levels above their own that the heroes and mercenaries who offer to join come with, at the price of their own level (0 normally).
    OfferLevels,
    /// Times a node the wizard holds doubles its power (0 normally; the condition is the node's realm).
    NodePowerDoublings,
    /// Percent of the power and pacifying of the religious buildings (100 normally).
    ReligiousPercent,
    /// Added to `ReligiousPercent` for the pacifying alone (Caster of Magic's Cult Leader).
    ReligiousPacifyPercent,
    /// Percent more (negative: less) of what a city loses for its distance from the fortress or its
    /// wizard's banishment (0 normally; the Procurator -25).
    RemotePenaltyPercent,
    /// Percent more the wizard's enchantments of the realm in question resist a dispel (a retort's
    /// `dispel_resist_percent` is the same for every realm; this one asks for the realm, Warlord's Masteries).
    DispelResistPercent,
    /// Above 0: the wizard's `sealable` unit enchantments cast on the map stay for good, with no
    /// upkeep, and no dispel reaches them (Warlord's Tattoo Magic).
    SealsEnchantments,
    // Cities
    CityFood,
    /// Food added after the farmland cap is applied (granaries, markets).
    CityFoodFlat,
    /// Extra food each farmer grows.
    FarmerFood,
    /// Percent added to unrest from all sources (famine).
    CityUnrestPercent,
    /// Experience points new units are built with.
    StartingXp,
    CityProduction,
    CityGold,
    CityMana,
    CityResearch,
    CityGrowthPercent,
    /// People gained per turn (a city "figure" is 1000 people); may be negative.
    CityGrowth,
    /// Unrest points; negative values make the city happier. A wizard's retort may give it to every city of the wizard.
    CityUnrest,
    /// Percent change to the cost of units built in the city.
    UnitCostPercent,
    /// How far a city sees (base 2); Oracle, City Walls and Nature's Eye raise the minimum.
    CitySight,
    /// Added to the most citizens a city can have, apart from what its food makes it.
    CityMaxSize,
    /// Casting skill a building adds for spells cast overland (Amplifying Tower).
    OverlandSkill,
    /// Fame a building adds to its wizard's (Colosseum).
    Fame,
    /// Points a building adds to the invested skill that decides the casting skill in battles
    /// (Monument, Linking Towers).
    CombatSkillPool,
    /// Food a city's buildings use up (Brewery), taken off after everything it grows.
    CityFoodEaten,
    /// Percent more room on the city's land (Undercity Hive Network).
    CityLandSizePercent,
    /// Percent change to the people a shrinking city loses; negative loses fewer.
    CityShrinkPercent,
}

impl Stat {
    /// Lowest value the stat can take, or `None` if it may go negative.
    pub fn floor(self) -> Option<i32> {
        match self {
            Stat::ToHit
            | Stat::ToBlock
            | Stat::MeleeToHit
            | Stat::RangedToHit
            | Stat::CityUnrest
            | Stat::CityGrowth
            | Stat::CityMaxSize
            | Stat::CityUnrestPercent
            | Stat::SpellCostPercent
            | Stat::SpellUpkeepPercent
            | Stat::UnitManaUpkeepPercent
            | Stat::UnitCostPercent
            | Stat::CityShrinkPercent
            | Stat::RemotePenaltyPercent
            | Stat::DispelResistPercent
            | Stat::SealsEnchantments => None,
            _ => Some(0),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ModOp {
    /// Added to the base.
    Add,
    /// Percent of the (base + adds) total, summed: `+50` is x1.5, `-25` is x0.75.
    Percent,
    /// The result is at least this.
    Min,
    /// The result is at most this.
    Max,
    /// The result is exactly this. If several apply, the lowest wins.
    Set,
}

/// What produced a modifier, so the UI can show "+2 from Iron Armour" and so a
/// source can be removed cleanly.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Source {
    Race(Id<RaceDef>),
    Ability(Id<AbilityDef>),
    Building(Id<BuildingDef>),
    Spell(Id<SpellDef>),
    Retort(Id<super::RetortDef>),
    /// The item in this slot of a hero (0 to 2); crafted items have no id of their own.
    Item(u8),
    /// Experience level reached, 0-based.
    Level(u8),
    /// One of a hero's abilities (Might, Agility, ...; `hero/mod.rs`).
    Hero,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modifier {
    pub stat: Stat,
    pub op: ModOp,
    /// The amount: whole for every stat but the ones counted in halves (food), where it may be
    /// 0.5. A percent is a whole number.
    pub value: HalfInt,
    pub source: Source,
    /// What the added amount is made of, for the attack stats: the dice a Flame Blade adds are
    /// fire. Empty for an ordinary amount.
    #[serde(default)]
    pub types: super::damage_type::DamageTypes,
}

impl Modifier {
    pub fn new(stat: Stat, op: ModOp, value: i32, source: Source) -> Self {
        Self::amount(stat, op, HalfInt::from_int(value), source)
    }

    /// A modifier of an amount that may be a half.
    pub fn amount(stat: Stat, op: ModOp, value: HalfInt, source: Source) -> Self {
        Self {
            stat,
            op,
            value,
            source,
            types: super::damage_type::DamageTypes::NONE,
        }
    }

    /// The same modifier, its amount made of these damage types.
    pub fn of_types(self, types: super::damage_type::DamageTypes) -> Self {
        Self { types, ..self }
    }
}

/// The modifiers for the unit's thrown or breath attack (`stat` is `Thrown` or `ThrownSecond`): its own, and those of its ranged attack, which
/// change both of its attacks. A unit with no thrown attack (a base of 0 and nothing that gives one) has
/// only its own.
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

/// Compute `stat` from its `base` and `mods` (modifiers for other stats are ignored).
///
/// Order: `base + Σ Add`, then `× (100 + Σ Percent) / 100` (rounded toward negative
/// infinity), then `Min`/`Max` bounds, then `Set` overrides everything, then the
/// stat's own floor. Moves are the exception: a `Min` (Flight, Wind Walking, wings) raises the
/// unit's own moves first and the bonuses (Endurance, items) come on top, as in the original
/// (a flier with Endurance has 3 + 1).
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
    // A stat counted in whole numbers has whole modifiers (the loader checks the content).
    let adds: i64 = of(ModOp::Add).map(|v| i64::from(v.floor())).sum();
    let percent: i64 = of(ModOp::Percent).map(|v| i64::from(v.floor())).sum();
    let mut v = (base as i64 + adds) * (100 + percent).max(0) / 100;
    // `/` truncates toward zero; the doc promises floor, so fix up negatives.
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

/// [`compute`] for a stat that is counted in halves (the food stats, sight and moves): the same
/// order, with the base and the result as [`HalfInt`] and the percent rounded down to a half.
pub fn compute_half(stat: Stat, base: HalfInt, mods: &[Modifier]) -> HalfInt {
    let of = |op: ModOp| {
        mods.iter()
            .filter(move |m| m.stat == stat && m.op == op)
            .map(|m| m.value)
    };
    // As in `compute`, a Min on the moves raises the unit's own moves before the bonuses.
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

/// Stat modifiers from the always-on, unconditional rules in `effects`, tagged with
/// `source`. Rules with a condition, a trigger other than `Passive`, or any other
/// effect are the executor's job (they need game context).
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
