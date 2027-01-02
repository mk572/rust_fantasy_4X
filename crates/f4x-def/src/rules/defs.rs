//! Static content definitions of races, units, buildings, spells.

use super::battle_number::{
    BattleSpellRules, FieldRules, FleeRules, LuckyRules, MovementRules, ToHitRules, TouchRules,
};
use super::combat_die::CombatDie;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::damage_type::DamageType;
use super::effects::SpellTag;
use super::effects::{Condition, Effect, EffectRule, Trigger};
use super::ids::Id;
use super::registry::{Def, Registry};
use super::stats::{ModOp, Modifier, Source, Stat};
use super::temperament::Temperament;
use super::unit_flag::{UnitFlag, UnitFlags};
use super::{Ability, BuildingId, Realm, SpellId};
use crate::half_int::HalfInt;
use crate::map::TerrainClass;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaneWeight {
    pub arcanus: u32,
    pub myrror: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundGift {
    #[serde(default)]
    pub sea: bool,
    #[serde(default)]
    pub node: Option<Realm>,
    /// On any ground, for a bearer with one of these.
    #[serde(default)]
    pub with: Vec<Id<AbilityDef>>,
    /// On any ground, for a bearer whose wizard keeps this global enchantment.
    #[serde(default)]
    pub under: Option<SpellId>,
    /// Where the gift does not reach, the unit's shot is a thrown attack of this kind, without ammunition.
    #[serde(default)]
    pub shots_need_it: Option<Id<AbilityDef>>,
    pub effects: Vec<EffectRule>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RoomBonus {
    pub percent: u32,
    pub least: u32,
}

/// Fixed on purpose, no setting: growth, prices and the AI's plans are made for it.

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RaceDef {
    pub num: u16,
    pub id: String,
    #[serde(default)]
    pub help: Option<u16>,
    pub units: Vec<Id<UnitDef>>,
    #[serde(default)]
    pub start_army: Vec<Id<UnitDef>>,
    pub buildings: Vec<Id<BuildingDef>>,
    /// Buildings the race may build besides those whose own `races` name it: the race of a mod names them here, so that
    /// it need not change the rows of the buildings. Loading puts the race into their `races`.
    #[serde(default)]
    pub builds: Vec<Id<BuildingDef>>,
    /// Units every race builds that this one does not.
    #[serde(default)]
    pub without: Vec<Id<UnitDef>>,
    /// The unrest between this race and others where `racial_unrest` has none: loading fills it in there. A race that
    /// is in neither is at ease with this one.
    #[serde(default)]
    pub unrest: Vec<RaceUnrest>,
    #[serde(default)]
    pub neutral_buildings: Vec<(u32, Id<BuildingDef>)>,
    #[serde(default)]
    pub home_terrain: Vec<TerrainClass>,
    #[serde(default)]
    pub neutral_weight: PlaneWeight,
    #[serde(default)]
    pub effects: Vec<EffectRule>,
    /// What a city of the race gets for each of something it has.
    #[serde(default)]
    pub scaled: Vec<Scaled>,
    #[serde(default)]
    pub farmer_food: Option<HalfInt>,
    #[serde(default)]
    pub worker_production: Option<HalfInt>,
    #[serde(default)]
    pub mana_per_citizen: HalfInt,
    #[serde(default)]
    pub double_mining: bool,
    #[serde(default)]
    pub tax_percent: Option<i32>,
    #[serde(default)]
    pub tax_cut_percent: i32,
    #[serde(default)]
    pub generic_gifts: Vec<GenericGift>,
    #[serde(default)]
    pub research_per_citizen: i32,
    #[serde(default)]
    pub trade_percent: i32,
    /// So many percent more for each building in a city of the race.
    #[serde(default)]
    pub building_cost_percent: i32,
    /// Eighths of a citizen a square.
    #[serde(default)]
    pub room_per_terrain: Vec<(crate::map::TerrainClass, u32)>,
    #[serde(default)]
    pub room_bonus: Option<RoomBonus>,
    pub outpost_growth: i32,
    #[serde(default)]
    pub house_type: u8,
    #[serde(default)]
    pub myrror: bool,
}

/// The unrest between a race and another, in tens of percent as in `racial_unrest`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RaceUnrest {
    pub race: Id<RaceDef>,
    /// In the other race's cities, with this race in the capital.
    #[serde(default)]
    pub under_us: i8,
    /// In this race's cities, with the other race in the capital.
    #[serde(default)]
    pub under_them: i8,
}

impl RaceDef {
    pub fn tax_percent_for(&self, home: bool) -> i32 {
        self.tax_percent() - if home { 0 } else { self.tax_cut_percent }
    }

    pub fn tax_percent(&self) -> i32 {
        self.tax_percent
            .unwrap_or(if self.double_mining { 200 } else { 100 })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitKind {
    Normal,
    Construct,
    Ship,
    Hero,
    Summoned,
    Undead,
}

impl UnitKind {
    pub fn is(self, other: UnitKind) -> bool {
        self == other
            || matches!(
                (self, other),
                (UnitKind::Construct, UnitKind::Normal)
                    | (UnitKind::Ship, UnitKind::Construct | UnitKind::Normal)
            )
    }

    pub fn is_normal(self) -> bool {
        self.is(UnitKind::Normal)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MovementType {
    Walking,
    Flying,
    Swimming,
    Sailing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Upkeep {
    #[serde(default)]
    pub gold: HalfInt,
    #[serde(default)]
    pub food: HalfInt,
    #[serde(default)]
    pub mana: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemSlot {
    Weapon,
    Armor,
    Misc,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HeroKind {
    Warrior,
    Bow,
    SwordOrStaff,
    Mage,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SlotKind {
    Sword,
    Bow,
    SwordOrStaff,
    Staff,
    Armor,
    Misc,
}

impl HeroKind {
    pub fn slots(self) -> [SlotKind; 3] {
        match self {
            Self::Warrior => [SlotKind::Sword, SlotKind::Armor, SlotKind::Misc],
            Self::Bow => [SlotKind::Bow, SlotKind::Armor, SlotKind::Misc],
            Self::SwordOrStaff => [SlotKind::SwordOrStaff, SlotKind::Armor, SlotKind::Misc],
            Self::Mage => [SlotKind::Staff, SlotKind::Misc, SlotKind::Misc],
        }
    }
}

impl SlotKind {
    pub fn fits(self, item: ItemKind) -> bool {
        use ItemKind as K;
        let sword = matches!(item, K::Sword | K::Mace | K::Axe);
        let staff = matches!(item, K::Staff | K::Wand);
        match self {
            Self::Sword => sword,
            Self::Bow => sword || item == K::Bow,
            Self::SwordOrStaff => sword || staff,
            Self::Staff => staff,
            Self::Armor => matches!(item, K::Shield | K::Chainmail | K::Platemail),
            Self::Misc => item == K::Misc,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeroDef {
    pub kind: HeroKind,
    pub hire_cost: u32,
    #[serde(default)]
    pub slots: Option<[SlotKind; 3]>,
}

impl HeroDef {
    pub fn slots(&self) -> [SlotKind; 3] {
        self.slots.unwrap_or_else(|| self.kind.slots())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeroPath {
    Warrior,
    Mage,
    Leader,
}

/// What sets a creature apart when the guards of a lair are drawn in pairs (`LairRules::guard_pairs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct GuardTraits {
    /// In no lair at all, whichever way the guards are drawn.
    #[serde(default)]
    pub never: bool,
    /// Not without another beside it.
    #[serde(default)]
    pub not_alone: bool,
    /// Does not count as company for such a one.
    #[serde(default)]
    pub no_company: bool,
    /// Not among the monsters that leave their lairs.
    #[serde(default)]
    pub never_roams: bool,
    /// Outside towers only where the budget is at least this.
    #[serde(default)]
    pub least_budget: i32,
    /// As the dearer of the two drawn it stays only this percent of the time.
    #[serde(default)]
    pub kept_percent: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PickGain {
    Ability(Id<AbilityDef>),
    Skill,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickRow {
    pub gain: PickGain,
    #[serde(default)]
    pub needs: Vec<HeroPath>,
    #[serde(default)]
    pub magic_ranged_only: bool,
    #[serde(default)]
    pub missile_ranged_only: bool,
    /// Only for a hero who casts spells.
    #[serde(default)]
    pub casters_only: bool,
    #[serde(default)]
    pub not_with: Option<Id<AbilityDef>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeroTemplate {
    pub unit: super::UnitId,
    pub picks: u32,
    pub paths: Vec<HeroPath>,
    pub abilities: Vec<Id<AbilityDef>>,
    pub casting_skill: u32,
    #[serde(default)]
    pub mana_base: i32,
    pub spells: Vec<Id<SpellDef>>,
    #[serde(default)]
    pub gender: crate::text::Gender,
    pub class: HeroClass,
    #[serde(default)]
    pub books: Vec<Realm>,
    /// What the hero takes from the wizard it serves (only a hero of class `Each`).
    #[serde(default)]
    pub maker: Option<Maker>,
}

impl HeroTemplate {
    /// The class summonings and offers list the hero under.
    pub fn listed_class(&self) -> HeroClass {
        self.maker
            .as_ref()
            .and_then(|m| m.strayed.as_ref())
            .map_or(self.class, |s| s.summoned_as)
    }
}

/// A hero shaped by its wizard (Warlord's Wanderer, `UnitCalcPre.CAS`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Maker {
    /// One of the stat for each so many of the wizard's casting skill.
    #[serde(default)]
    pub per_skill: Vec<(Stat, i32)>,
    /// The hero casts its spell `charge_base` times a battle, and once more for each `books_per_charge` books of
    /// the primary realm; once at least.
    #[serde(default)]
    pub charge_base: u32,
    pub books_per_charge: u32,
    /// The base once the wizard knows the technology.
    #[serde(default)]
    pub ascension: Option<(Id<SpellDef>, u32)>,
    /// The help entry whose title is a line of the hero's sheet, and that of one that has ascended.
    #[serde(default)]
    pub note: Option<u16>,
    #[serde(default)]
    pub ascended_note: Option<u16>,
    /// Each row whose needs are all met gives; a later spell replaces an earlier one.
    #[serde(default)]
    pub gifts: Vec<MakerGift>,
    /// What the hero is for a wizard who did not make it.
    #[serde(default)]
    pub strayed: Option<Strayed>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strayed {
    /// A wizard without this retort gets the hero as a strayed one.
    pub without: Id<super::RetortDef>,
    /// The summonings that may bring the hero to a wizard, as if it were of this class.
    pub summoned_as: HeroClass,
    /// The line of its sheet, in place of the maker's.
    #[serde(default)]
    pub note: Option<u16>,
    /// What a strayed one gets, in place of the maker's gifts.
    #[serde(default)]
    pub gifts: Vec<MakerGift>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MakerGift {
    #[serde(default)]
    pub needs: Vec<MakerNeed>,
    pub give: MakerGive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MakerNeed {
    /// The realm the wizard has most books of.
    Primary(Realm),
    Books(Realm, u8),
    Retort(Id<super::RetortDef>),
    Knows(Id<SpellDef>),
    Lacks(Id<SpellDef>),
    /// The wizard has this global enchantment in play.
    Global(Id<SpellDef>),
    /// The building stands in the fortress city.
    FortressBuilding(super::BuildingId),
    /// It stands in the fortress city, or in any city of a wizard whose cities share their works.
    WorksBuilding(super::BuildingId),
    /// The city enchantment is on the fortress city.
    FortressSpell(Id<SpellDef>),
    /// The ore lies within reach of the fortress city, or of a city sharing with it.
    FortressOre(crate::map::FeatureId),
    /// So many times in a hundred.
    Chance(u32),
    /// The unit is called to a battle square of this kind.
    Ground(BattleGround),
    /// The ore lies on the square of the map the battle is fought on.
    SiteOre(crate::map::FeatureId),
}

/// What a square of the battlefield is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumIter, Serialize, Deserialize)]
pub enum BattleGround {
    Grass,
    Water,
    Ice,
    Woods,
    Rocks,
    Sand,
    Swamp,
    /// The clouds under a flying fortress.
    Air,
}

/// What a spell cast on a square of the map makes of its land. A river stays as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandTurn {
    pub on: Vec<crate::map::TerrainClass>,
    pub becomes: crate::map::TerrainClass,
    /// Cast on a city, only the squares next to it; otherwise all its land.
    #[serde(default)]
    pub next_to_city: bool,
    /// Only where nothing lies.
    #[serde(default)]
    pub bare: bool,
    /// What the changed land may bring to light, where nothing lies yet, and how many times in a hundred.
    #[serde(default)]
    pub deposit: Option<(crate::map::FeatureId, u32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MakerGive {
    /// An ability, or a hero's ability.
    Ability(Id<AbilityDef>),
    Stat(Stat, i32),
    /// The spell the hero casts in battle.
    Cast(Id<SpellDef>),
    /// A lasting unit enchantment.
    Enchant(Id<SpellDef>),
    /// A change of a value by percent.
    Percent(Stat, i32),
    /// The weapons a unit trained in the fortress city would carry, with what its ores give.
    FortressArms,
    /// The level on this path of a unit trained in the fortress city.
    FortressTraining(Id<super::LevelPathDef>),
    /// Casting mana: one for each so many of the wizard's casting skill.
    SkillMana(i32),
    /// Makes the unit undead.
    Undead,
    /// One of the three chaos channels, at random.
    Channel,
    /// All three of them.
    ChannelAll,
    /// Weapons and armor at least this fine (1 magic, 2 mithril, ...).
    Weapons(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeroClass {
    Hero,
    Champion,
    Unique,
    /// Every wizard has its own, brought only by its spell.
    Each,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitDef {
    pub num: u16,
    /// Its number in the unit table of the original mod, for comparing (`scripts/mod_sources.py`); no rule reads it.
    #[serde(default)]
    pub source: Option<u16>,
    #[serde(default)]
    pub founding_leaves: Option<u16>,
    pub id: String,
    pub kind: UnitKind,
    /// The original's `Generate_Mercenaries` leaves out the Draconian engineers.
    pub hireable: bool,
    #[serde(default)]
    pub race: Option<Id<RaceDef>>,
    #[serde(default)]
    pub realm: Option<Realm>,
    #[serde(default)]
    pub terrain: Vec<TerrainClass>,
    #[serde(default)]
    pub or_river: bool,
    #[serde(default)]
    pub min_citizens: u32,
    pub cost: u32,
    /// What it takes of the budget of a lair's guards, when that is not its cost.
    #[serde(default)]
    pub lair_cost: Option<u32>,
    #[serde(default)]
    pub guard: GuardTraits,
    #[serde(default)]
    pub cuts: Vec<UnitCut>,
    #[serde(default)]
    pub ore_left: Vec<OreLeft>,
    #[serde(default)]
    pub upkeep: Upkeep,
    pub stats: BTreeMap<Stat, HalfInt>,
    pub movement: MovementType,
    #[serde(default)]
    pub abilities: Vec<Ability>,
    #[serde(default)]
    pub requires: Vec<BuildingId>,
    #[serde(default)]
    pub never_built: bool,
    #[serde(default)]
    pub level_path: Option<Id<LevelPathDef>>,
    #[serde(default)]
    pub hero: Option<HeroDef>,
    #[serde(default)]
    pub deck: Option<(u8, u8)>,
    #[serde(default)]
    pub cast: Option<UnitCast>,
    /// Those of its abilities, filled in by the loader.
    #[serde(skip)]
    pub flags: UnitFlags,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitCast {
    pub spell: Id<SpellDef>,
    pub charges: u32,
    #[serde(default)]
    pub recharge: u32,
}

impl UnitDef {
    pub fn can_meld(&self) -> bool {
        self.flags.contains(UnitFlag::Melds)
    }

    pub fn innate_magical_weapon(&self) -> bool {
        !self.kind.is_normal() || self.flags.contains(UnitFlag::MagicalWeapon)
    }

    pub fn stat(&self, stat: Stat) -> f32 {
        self.stats.get(&stat).map_or(0.0, |v| v.as_f32())
    }

    pub fn has_attack(&self, stat: Stat) -> bool {
        match stat {
            Stat::Ranged => [Stat::Ranged, Stat::Thrown, Stat::Gaze]
                .into_iter()
                .any(|s| self.stat(s) > 0.0),
            _ => self.stat(stat) > 0.0,
        }
    }

    pub fn is_settler(&self) -> bool {
        self.flags.contains(UnitFlag::Settles)
    }

    pub fn founds_or_paves(&self) -> bool {
        self.is_settler() || self.stat(Stat::Construction) > 0.0
    }

    pub fn is_worker(&self) -> bool {
        self.founds_or_paves() || self.can_meld()
    }

    pub fn is_fighter(&self) -> bool {
        self.stat(Stat::Melee).max(self.stat(Stat::Ranged)) > 0.0
            && !self.is_worker()
            && self.movement != MovementType::Sailing
    }
}

/// What those who live by spoils are paid for. Several of them on a side get no more than one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Booty {
    /// Up to so much gold, by one roll, for each enemy ship lost.
    Ships(u32),
    /// So much gold for each level of a killed enemy hero.
    HeroLevels(u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbilityDef {
    /// Taken off the saves against a spell of persuasion its bearer casts.
    #[serde(default)]
    pub persuasion: i32,
    #[serde(default)]
    pub regeneration_heals: Option<i32>,
    /// Its bearer cannot be healed in a battle.
    #[serde(default)]
    pub no_healing: bool,
    /// Abilities every unit of the bearer's side has in its battles.
    #[serde(default)]
    pub side_grants: Vec<Id<AbilityDef>>,
    /// Abilities every unit of the other side has in battles against the bearer.
    #[serde(default)]
    pub enemy_grants: Vec<Id<AbilityDef>>,
    /// A hurricane does not trouble the bearer's side.
    #[serde(default)]
    pub weathers_hurricane: bool,
    /// Its bearer cannot leave its square in a battle unless it flies.
    #[serde(default)]
    pub rooted: bool,
    /// Its bearer throws this much more if something would let it fly.
    #[serde(default)]
    pub lifted_throw: i32,
    /// Its bearer's shots destroy, the save lowered by one for each of so many percent to hit.
    #[serde(default)]
    pub shots_destroy_per: Option<i32>,
    /// The squares more its bearer moves on the map, and not in battle.
    #[serde(default)]
    pub map_moves: HalfInt,
    /// Its bearer takes the units that travel with it to the other plane.
    #[serde(default)]
    pub carries_between_planes: bool,
    /// The bearer begins each battle whole.
    #[serde(default)]
    pub starts_whole: bool,
    /// The bearer loses this many hit points as each of its turns begins.
    #[serde(default)]
    pub turn_wound: u32,
    /// The percent chance that it loses them, each turn anew; always when not given.
    #[serde(default)]
    pub turn_wound_percent: Option<u32>,
    /// That wound is of the kind that raises the dead: a unit it kills may come back as undead for the winner.
    #[serde(default)]
    pub turn_wound_drains: bool,
    /// The enchantments on the bearer's side cannot be dispelled.
    #[serde(default)]
    pub binds_enchantments: bool,
    /// The bearer's weapons count as plain ones, whatever they are made of.
    #[serde(default)]
    pub blunts_weapons: bool,
    /// Added to the save against the bearer's Dispel Evil, as a penalty.
    #[serde(default)]
    pub dispel_penalty: i32,
    /// Battlefield spells that stand in every battle of a unit with the ability.
    #[serde(default)]
    pub war_spells: Vec<Id<SpellDef>>,
    /// Percent more experience a unit with the ability gets.
    #[serde(default)]
    pub xp_percent: u32,
    pub num: u16,
    pub id: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub help: Option<u16>,
    #[serde(default)]
    pub per_level: Option<PerLevel>,
    #[serde(default)]
    pub defence: Vec<super::damage_type::DefenceRule>,
    #[serde(default)]
    pub attack: Option<super::damage_type::AbilityAttack>,
    #[serde(default)]
    pub thrown_attack: Option<super::damage_type::AbilityAttack>,
    #[serde(default)]
    pub caster_mana: i32,
    #[serde(default)]
    pub caster_mana_bonus: i32,
    #[serde(default)]
    pub magic_ranged_bonus: i32,
    #[serde(default)]
    pub summons_per_battle: u32,
    /// The battle spell the bearer casts once in each battle.
    #[serde(default)]
    pub casts: Option<SpellId>,
    #[serde(default)]
    pub ranged_percent: i32,
    #[serde(default)]
    pub miss_percent: i32,
    #[serde(default)]
    pub wound: Option<Wound>,
    #[serde(default)]
    pub side_healing: i32,
    /// Resistance for every unit of its side, like Resistance to All, without the level that other abilities share.
    #[serde(default)]
    pub side_resistance: i32,
    /// The gold its wizard gets when a battle is won in which the bearer lives to the end.
    #[serde(default)]
    pub booty: Option<Booty>,
    /// Armor for every unit of the bearer's side while it defends outside a city; only the highest counts.
    #[serde(default)]
    pub side_defense_afield: i32,
    #[serde(default)]
    pub amplifies_spells: bool,
    #[serde(default)]
    pub side_skill: Option<SideSkill>,
    #[serde(default)]
    pub hero_aura: Option<HeroAura>,
    #[serde(default)]
    pub rampage: Option<Rampage>,
    #[serde(default)]
    pub charge: i32,
    #[serde(default)]
    pub grants_by_level: Vec<LevelGrant>,
    #[serde(default)]
    pub horde: Option<Horde>,
    #[serde(default)]
    pub pox: Option<Pox>,
    #[serde(default)]
    pub night_vision: i32,
    #[serde(default)]
    pub rage: bool,
    /// While the bearer is wounded, its own melee and ranged attack count twice.
    #[serde(default)]
    pub wounded_fury: bool,
    #[serde(default)]
    pub repair: Option<Repair>,
    #[serde(default)]
    pub sheet_line: Option<u16>,
    #[serde(default)]
    pub ignores_pact: bool,
    #[serde(default)]
    pub uncounterable: bool,
    #[serde(default)]
    pub trap_immune: bool,
    #[serde(default)]
    pub on_ground: Option<GroundGift>,
    #[serde(default)]
    pub unseen_overland: bool,
    #[serde(default)]
    pub hero_xp_most: u32,
    #[serde(default)]
    pub full_move_step: bool,
    #[serde(default)]
    pub first_blow_most: i32,
    #[serde(default)]
    pub ignored_by_heroes: bool,
    #[serde(default)]
    pub spares_sleepers: bool,
    #[serde(default)]
    pub lost_by_raised: bool,
    #[serde(default)]
    pub least_damage: Option<LeastDamage>,
    #[serde(default)]
    pub raised_only_with_skill: i32,
    #[serde(default)]
    pub cast_moves: i32,
    #[serde(default)]
    pub no_range_penalty: bool,
    #[serde(default)]
    pub army_ammo: i32,
    #[serde(default)]
    pub own_ammo: bool,
    #[serde(default)]
    pub thrown_percent: i32,
    /// What it adds to the thrown attack is for a bearer that has a thrown weapon already.
    #[serde(default)]
    pub throwers_only: bool,
    #[serde(default)]
    pub raises_own_per_level: i32,
    #[serde(default)]
    pub summon_budgets: Vec<i32>,
    #[serde(default)]
    pub power: i32,
    #[serde(default)]
    pub summon_surcharge: i32,
    #[serde(default)]
    pub unmeasured: bool,
    #[serde(default)]
    pub flags: Vec<super::unit_flag::UnitFlag>,
    pub effects: Vec<EffectRule>,
}

impl AbilityDef {
    /// It does nothing but wound its bearer.
    pub fn is_curse(&self) -> bool {
        self.turn_wound > 0 && self.effects.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wound {
    pub damage: i32,
    pub heals: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Horde {
    pub percent_per_unit: i32,
    pub most_percent: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoxLoss {
    #[serde(default)]
    pub attack: i32,
    #[serde(default)]
    pub defense: i32,
    #[serde(default)]
    pub resistance: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pox {
    pub own: PoxLoss,
    pub others: PoxLoss,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Repair {
    pub mark: Id<AbilityDef>,
    pub below_percent: i32,
    pub heals: i32,
    /// Mends only the unit that has it, not every marked one of its side.
    #[serde(default)]
    pub own: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeroAura {
    #[serde(default)]
    pub mark: Option<Id<AbilityDef>>,
    #[serde(default)]
    pub realm: Option<super::Realm>,
    #[serde(default)]
    pub to_hit: i32,
    #[serde(default)]
    pub to_block: i32,
    #[serde(default)]
    pub resistance_div: i32,
    #[serde(default)]
    pub hits_div: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rampage {
    pub base: i32,
    pub least: i32,
    #[serde(default)]
    pub breath: Option<RampageBreath>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RampageBreath {
    pub from: Id<AbilityDef>,
    pub to: Id<AbilityDef>,
    pub above_percent: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelGrant {
    pub at: i32,
    #[serde(default)]
    pub spell: Option<SpellId>,
    #[serde(default)]
    pub ability: Option<Id<AbilityDef>>,
    /// The hero becomes a creature of this realm.
    #[serde(default)]
    pub realm: Option<Realm>,
    /// A change of chaos the hero undergoes for good.
    #[serde(default)]
    pub mutation: Option<super::mutation::Mutation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SideSkill {
    pub mark: Id<AbilityDef>,
    #[serde(default)]
    pub to_hit: i32,
    #[serde(default)]
    pub to_block: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeastDamage {
    pub from: i32,
    pub less: i32,
    pub divisor: i32,
    /// This share of the hits, rounded, in place of the numbers above.
    #[serde(default)]
    pub percent: Option<i32>,
}

impl LeastDamage {
    pub fn of(self, hits: i32) -> i32 {
        if let Some(percent) = self.percent {
            return (hits.max(0) * percent + 50) / 100;
        }
        if hits < self.from {
            0
        } else {
            (hits - self.less).max(0) / self.divisor.max(1)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerLevel {
    pub numerator: i32,
    pub denominator: i32,
    pub level_offset: i32,
    /// What each whole step counts for, if not one.
    #[serde(default)]
    pub step: Option<i32>,
}

impl PerLevel {
    pub fn at(self, level: usize) -> i32 {
        (level as i32)
            .saturating_add(self.level_offset)
            .saturating_mul(self.numerator)
            .checked_div(self.denominator.max(1))
            .unwrap_or(0)
            .saturating_mul(self.step.unwrap_or(1))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildingDef {
    #[serde(default)]
    pub not_before_turn: u32,
    pub num: u16,
    pub id: String,
    #[serde(default)]
    pub help: Option<u16>,
    pub cost: u32,
    #[serde(default)]
    pub upkeep_gold: u32,
    #[serde(default)]
    pub requires: Vec<BuildingId>,
    #[serde(default)]
    pub replaces: Option<BuildingId>,
    #[serde(default)]
    pub races: Vec<Id<RaceDef>>,
    #[serde(default)]
    pub effects: Vec<EffectRule>,
    #[serde(default)]
    pub shape: u8,
    #[serde(default)]
    pub coastal: bool,
    /// Any one of these in the city's land.
    #[serde(default)]
    pub terrain: Vec<crate::map::TerrainClass>,
    /// Every one of these in the city's land.
    #[serde(default)]
    pub all_terrain: Vec<crate::map::TerrainClass>,
    #[serde(default)]
    pub river: bool,
    #[serde(default)]
    pub needs_building_tree: bool,
    #[serde(default)]
    pub discounts: Vec<Discount>,
    #[serde(default)]
    pub scaled: Vec<Scaled>,
    #[serde(default)]
    pub trade_again: bool,
    #[serde(default)]
    pub garrison_hall: Option<GarrisonHall>,
    #[serde(default)]
    pub trained: Vec<UnitGift>,
    /// The percent of the unrest that is left which stays, in a city of its wizard's home race.
    #[serde(default)]
    pub home_unrest_percent: Option<i32>,
    /// The regular units in its city get what it gives new ones as a turn passes.
    #[serde(default)]
    pub trains_garrison: bool,
    /// The regular units in its city get the weapons and armor of new ones as a turn passes.
    #[serde(default)]
    pub arms_garrison: bool,
    /// Gifts that a reform which rearms, with shared minerals, hands to units already serving
    /// that lack them, wherever the building stands.
    #[serde(default)]
    pub retrains: Vec<UnitGift>,
    #[serde(default)]
    pub reformed: Vec<ReformEffects>,
    #[serde(default)]
    pub siege_spells: Vec<Id<SpellDef>>,
    /// A spell for each defender of its city that has no charge of a spell.
    #[serde(default)]
    pub defenders_cast: Option<UnitCast>,
    /// The curses the attackers of its city may come under as a battle begins.
    #[serde(default)]
    pub siege_curses: Option<super::battle_ground::SiegeCurses>,
    /// Nothing but the end of its city takes it down.
    #[serde(default)]
    pub lasts: bool,
    #[serde(default)]
    pub cover: Vec<SiegeCover>,
    #[serde(default)]
    pub ground: Vec<CityGround>,
    /// What the building does for each focus of the auto-builder (`autobuild::Focus`, in its order).
    #[serde(default)]
    pub focus: [u8; 7],
    #[serde(default)]
    pub tags: Vec<BuildingTag>,
    #[serde(default)]
    pub housing_percent: i32,
    #[serde(default)]
    pub heal_divisor: u32,
    /// Experience its wizard's units in the city gain each turn, above what every unit gains.
    #[serde(default)]
    pub garrison_xp: u32,
    #[serde(default)]
    pub neutral_from: Option<u32>,
    #[serde(default)]
    pub autobuild_rank: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReformEffects {
    pub reform: Id<SpellDef>,
    #[serde(default)]
    pub effects: Vec<EffectRule>,
    #[serde(default)]
    pub scaled: Vec<Scaled>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildingTag {
    UranusPower,
    UranusSkill,
    Religious,
    Nightshade,
    CapitalStart,
    /// Gives the units trained in its city magic weapons, or those of the best ore near the city.
    Weapons,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CityCount {
    Farmers,
    Workers,
    Citizens,
    NonFarmers,
    MaxSize,
    Mineral(u16),
    /// Squares of the sea, river mouths among them, but no lakes.
    WaterSquares,
    /// Those of them that touch land and are no river mouth.
    ShoreSquares,
    /// One for the city itself.
    City,
    /// 1 if the city has the building.
    Building(BuildingId),
    /// The squares of the city's land of that kind.
    Terrain(crate::map::TerrainClass),
    /// The volcanoes in the city's land.
    Volcanoes,
    /// The citizens, for a wizard with that retort.
    RetortCitizens(Id<RetortDef>),
    /// The unhappy citizens. Only what is counted after them can use it (mana, not food or unrest).
    Rebels,
    ReligiousBuildings,
    /// Power of the religious buildings beyond this much.
    ReligiousPower(u32),
    /// Rebels the religious buildings calm.
    ReligiousCalm,
    /// Food the city makes beyond what its people eat.
    SurplusFood,
}

impl CityCount {
    /// Land is counted in halves of a square: one that two cities work counts half for each.
    pub fn in_half_squares(self) -> bool {
        matches!(
            self,
            Self::Mineral(_)
                | Self::WaterSquares
                | Self::ShoreSquares
                | Self::Terrain(_)
                | Self::Volcanoes
        )
    }
}

/// The standing of a wizard is the average over those met: these numbers by treaty, from -100 to 100.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ByRelations {
    pub war: i32,
    pub no_treaty: i32,
    pub pact: i32,
    pub alliance: i32,
    /// For a standing of nothing or better: the stat, what it is at nothing and what 100 adds.
    pub friendly: (Stat, i32, i32),
    /// For a standing of nothing or worse, what 100 adds counted from the other side.
    pub hostile: (Stat, i32, i32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scaled {
    pub stat: Stat,
    pub per: CityCount,
    #[serde(default)]
    pub times: Option<i32>,
    #[serde(default)]
    pub ratio: Option<(u32, u32)>,
    #[serde(default)]
    pub up: bool,
    #[serde(default)]
    pub needs: Option<BuildingId>,
    #[serde(default)]
    pub better_with: Option<(BuildingId, u32, u32)>,
    /// The most that is counted.
    #[serde(default)]
    pub cap: Option<u32>,
    /// The gain is so many halves, not wholes.
    #[serde(default)]
    pub halves: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Discount {
    Race(Id<RaceDef>, u32),
    Retort(Id<RetortDef>, u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitCut {
    Race(Id<RaceDef>, i32),
    Building(BuildingId, i32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OreLeft {
    pub ores: Vec<crate::map::FeatureId>,
    pub percent: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiegeCover {
    pub grant: Id<AbilityDef>,
    #[serde(default)]
    pub instead: Option<(Id<AbilityDef>, Id<AbilityDef>)>,
    #[serde(default)]
    pub inside: bool,
    /// A unit with this ability does not get it.
    #[serde(default)]
    pub unless: Option<Id<AbilityDef>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityGround {
    pub kind: GroundKind,
    pub shape: GroundShape,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GroundKind {
    Cliff,
    Water,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum GroundShape {
    Ring { layer: u8, gaps: Vec<RingGap> },
    Inside,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RingGap {
    Gate,
    Opposite,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum UnitGift {
    /// Weapons at least this fine (1 magic, 2 mithril, ...).
    Weapons(u8),
    /// So much of the stat for each religious building of the city.
    PerReligiousBuilding {
        stat: Stat,
        value: i32,
    },
    /// The gift, for a unit trained in the city of its wizard's fortress.
    AtFortress(Box<UnitGift>),
    /// The gift, for these units only.
    Only {
        units: Vec<Id<UnitDef>>,
        gift: Box<UnitGift>,
    },
    /// The gift, for every unit but these.
    Except {
        units: Vec<Id<UnitDef>>,
        gift: Box<UnitGift>,
    },
    /// The gift, for a unit that does not sail.
    Ashore(Box<UnitGift>),
    /// The gift, in a city with a vein of each of these in reach.
    WithOres {
        ores: Vec<crate::map::FeatureId>,
        gift: Box<UnitGift>,
    },
    /// As much more of the stat as the unit starts with of another.
    PerStat {
        stat: Stat,
        from: Stat,
    },
    /// So many percent more of the stat than the unit starts with, or less if below zero. What is added or taken off is
    /// rounded toward zero, and is no lower than `least`.
    Share {
        stat: Stat,
        percent: i32,
        #[serde(default)]
        least: Option<i32>,
    },
    /// The gift, in a city that has the building.
    WithBuilding {
        building: BuildingId,
        gift: Box<UnitGift>,
    },
    /// The gift, for that many of a hundred new units.
    Chance {
        percent: u32,
        gift: Box<UnitGift>,
    },
    /// The gifts of one of these, each as likely as the others.
    OneOf(Vec<Vec<UnitGift>>),
    /// The city smiths the weapons of the finest ore in reach, as an alchemists' guild does.
    OreWeapons,
    /// Weapons this much finer than the unit would start with.
    BetterWeapons(u8),
    /// The gift, for a unit that is undead.
    IfUndead(Box<UnitGift>),
    /// Every gift of the wizard's reforms that the unit has not had.
    Rearm,
    /// The new unit is undead.
    Undead,
    /// The new unit is changed by one of the Chaos channels.
    Channel,
    /// The gift, for a unit that sails.
    Afloat(Box<UnitGift>),
    /// The gift, for a unit whose kind has nothing of the stat.
    Lacks {
        stat: Stat,
        gift: Box<UnitGift>,
    },
    /// The unit starts so many levels higher.
    Levels(u32),
    /// The unit starts at the first level, whatever the city taught it.
    FirstLevel,
    /// The unit enchantment, on the new unit.
    Enchant(Id<SpellDef>),
    /// The gift, for a unit the condition holds for.
    When {
        condition: super::effects::Condition,
        gift: Box<UnitGift>,
    },
    Modify {
        stat: Stat,
        op: ModOp,
        value: HalfInt,
        #[serde(default)]
        needs: Option<Stat>,
    },
    Grant(Id<AbilityDef>),
    Revoke(Id<AbilityDef>),
    Cast {
        spell: Id<SpellDef>,
        charges: i32,
    },
    /// So much of the stat for each of something the city has.
    PerCount {
        stat: Stat,
        per: CityCount,
        value: i32,
        #[serde(default)]
        needs: Option<Stat>,
    },
    ByOre {
        stat: Stat,
        op: ModOp,
        per: Vec<(crate::map::FeatureId, i32)>,
        divide: i32,
    },
}

/// `CreateUnit.CAS`, "Convert generic units to racial units".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenericGift {
    pub gift: UnitGift,
    #[serde(default)]
    pub only: Vec<Id<UnitDef>>,
    #[serde(default)]
    pub except: Vec<Id<UnitDef>>,
    #[serde(default)]
    pub kinds: Vec<UnitKind>,
    #[serde(default)]
    pub needs: Option<Stat>,
    #[serde(default)]
    pub with: Option<Id<AbilityDef>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GarrisonHall {
    pub share: u32,
    #[serde(default)]
    pub races: Vec<Id<RaceDef>>,
    #[serde(default)]
    pub retorts: Vec<Id<RetortDef>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RealmDef {
    pub realm: Realm,
    #[serde(default)]
    pub help: Option<u16>,
    pub color: (u8, u8, u8),
    #[serde(default)]
    pub default_spells: Vec<Id<SpellDef>>,
    /// Of a computer wizard with the most books in the realm.
    #[serde(default)]
    pub temperament: Temperament,
}

pub const BOOK_REALMS: &[Realm] = &Realm::BOOKS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RetortNeed {
    Books(Realm, u8),
    Realms(u8, u8),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetortDef {
    /// Taken off the saves against a spell of persuasion its wizard casts.
    #[serde(default)]
    pub persuasion: i32,
    #[serde(default)]
    pub needs_heroes: bool,
    pub num: u16,
    pub id: String,
    #[serde(default)]
    pub help: Option<u16>,
    pub cost: u8,
    /// The realm it makes its wizard a master of. A computer wizard picks among those by its books.
    #[serde(default)]
    pub mastery: Option<Realm>,
    /// Added to that of the realm.
    #[serde(default)]
    pub temperament: Temperament,
    #[serde(default)]
    pub requires: Vec<RetortNeed>,
    #[serde(default)]
    pub effects: Vec<super::effects::EffectRule>,
    #[serde(default)]
    pub excludes: Vec<u16>,
    #[serde(default)]
    pub battle: Vec<RetortBattle>,
    #[serde(default)]
    pub tactics: Option<super::battle_ground::Tactics>,
    #[serde(default)]
    pub home_race_size: u32,
    #[serde(default)]
    pub primary_realm: Option<PrimaryRealm>,
    #[serde(default)]
    pub per_book: Option<PerBook>,
    #[serde(default)]
    pub node_power_per_step: i32,
    #[serde(default)]
    pub overland_cost_cut: i32,
    #[serde(default)]
    pub research_per_turn: i32,
    #[serde(default)]
    pub dispel_resist_percent: u32,
    #[serde(default)]
    pub mercenary_percent: Option<u32>,
    /// Heroes of no renown come to it as readily as any; others turn some of them down
    /// (`OfferRules::unknown_hero_reject_percent`).
    #[serde(default)]
    pub takes_unknown_heroes: bool,
    /// Of the heroes of no renown so many more turn this wizard down.
    #[serde(default)]
    pub unknown_hero_reject_percent: u32,
    /// Levels above the first at which every hero stands before this wizard has hired it.
    #[serde(default)]
    pub hero_base_levels: u32,
    #[serde(default)]
    pub hero_growth: Option<HeroGrowth>,
    #[serde(default)]
    pub library_favors: Option<LibraryFavor>,
    /// Spells its wizard can research whatever its library, and always has among the ones to choose from.
    #[serde(default)]
    pub always_offered: Vec<SpellId>,
    #[serde(default)]
    pub trained: Vec<GenericGift>,
    #[serde(default)]
    pub granted: bool,
    /// Counts towards the sum by which a computer wizard becomes an Outlander (`OutlanderOdds` of a score option).
    #[serde(default)]
    pub outlander_odds: u32,
    #[serde(default)]
    pub closed_library: bool,
    #[serde(default)]
    pub opens_with_books: Vec<BookOpening>,
    #[serde(default)]
    pub mastery_books: u8,
    #[serde(default)]
    pub skill_books: u8,
    /// Heroes and mercenaries ask no more for their level.
    #[serde(default)]
    pub hire_level_free: bool,
    #[serde(default)]
    pub sure_offers: Option<SureOffers>,
    #[serde(default)]
    pub admin_skill: Option<AdminRetort>,
}

/// Offers that come without a roll in the named months (1 to 12), once offers of the kind come at all. Gold and room
/// still decide.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SureOffers {
    #[serde(default)]
    pub hero: Vec<u8>,
    #[serde(default)]
    pub item: Vec<u8>,
    #[serde(default)]
    pub mercenaries: Vec<u8>,
}

/// What a retort makes of the administrative skill (`CityRules::admin_skill`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminRetort {
    pub times: i32,
    /// Realms whose bonus counts once more.
    #[serde(default)]
    pub again: Vec<Realm>,
    /// The realm whose percent also raises the combat casting skill that cities give.
    #[serde(default)]
    pub casting: Option<Realm>,
}

/// Every wizard's bonus to its cities by its books: in each realm it has books of, those and
/// `extra_books` more, in percent of the named stat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdminSkill {
    pub extra_books: i32,
    pub gives: Vec<(Realm, Stat)>,
    /// The realm whose percent raises growth, by at least that number.
    pub growth: Realm,
    /// The realm whose half books give room, in quarters of a citizen.
    pub room: Realm,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpellNeed {
    Known(Id<SpellDef>),
    BooksIn(Realm, u8),
    Books(u8),
}

impl SpellNeed {
    pub fn holds(
        &self,
        books: &std::collections::BTreeMap<Realm, u8>,
        known: &std::collections::BTreeSet<Id<SpellDef>>,
    ) -> bool {
        match self {
            SpellNeed::Known(spell) => known.contains(spell),
            SpellNeed::BooksIn(realm, min) => books.get(realm).copied().unwrap_or(0) >= *min,
            SpellNeed::Books(min) => {
                books.values().map(|&n| u32::from(n)).sum::<u32>() >= u32::from(*min)
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookOpening {
    pub books: u8,
    pub spells: Vec<Id<SpellDef>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeroGrowth {
    pub roll_min: u32,
    pub roll_max: u32,
    pub cap_base: u32,
    pub cap_turns: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryFavor {
    pub spells: FavoredSpells,
    pub weight: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FavoredSpells {
    CombatOnly,
    GlobalEnchantments,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RetortUnits {
    #[default]
    All,
    Heroes,
    NotHeroes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct RetortBattle {
    pub units: RetortUnits,
    pub at_home: bool,
    pub melee: i32,
    pub ranged: i32,
    pub defense: i32,
    pub resistance: i32,
    pub to_hit: i32,
    pub to_block: i32,
    /// Hit points of each figure.
    pub max_hp: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrimaryRealm {
    pub cost_cut: i32,
    pub research_percent: i32,
    pub dispel_resist_percent: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerBook {
    pub first_percent: i32,
    pub more_tenths: i32,
    pub first_people: u32,
    pub more_quarters: u32,
}

impl PerBook {
    pub fn percent(&self, books: i32) -> i32 {
        if books <= 0 {
            0
        } else {
            self.first_percent + self.more_tenths * (books - 1) / 10
        }
    }

    pub fn people(&self, books: i32) -> u32 {
        u32::try_from(books).map_or(0, |n| {
            if n == 0 {
                0
            } else {
                self.first_people + self.more_quarters * (n - 1) / 4
            }
        })
    }
}

pub fn primary_realm(books: impl Fn(Realm) -> u32) -> Option<Realm> {
    let most = BOOK_REALMS.iter().map(|&r| books(r)).max()?;
    BOOK_REALMS
        .iter()
        .copied()
        .find(|&r| most > 0 && books(r) == most)
}

impl RetortDef {
    pub fn available(&self, books: &std::collections::BTreeMap<Realm, u8>) -> bool {
        !self.granted
            && self.requires.iter().all(|need| match need {
                RetortNeed::Books(realm, min) => books.get(realm).copied().unwrap_or(0) >= *min,
                RetortNeed::Realms(count, min) => {
                    books.values().filter(|&&n| n >= *min).count() >= usize::from(*count)
                }
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WizardDef {
    pub num: u16,
    pub id: String,
    pub help: u16,
    #[serde(default)]
    pub gender: crate::text::Gender,
    pub books: Vec<(Realm, u8)>,
    pub retorts: Vec<Id<RetortDef>>,
    #[serde(default)]
    pub without_heroes: Option<WizardLoadout>,
}

pub type Books = [(Realm, u8)];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WizardLoadout {
    pub books: Vec<(Realm, u8)>,
    pub retorts: Vec<Id<RetortDef>>,
}

impl WizardDef {
    pub fn loadout(&self, heroes: bool) -> (&Books, &[Id<RetortDef>]) {
        match &self.without_heroes {
            Some(other) if !heroes => (&other.books, &other.retorts),
            _ => (&self.books, &self.retorts),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ScratchWizardRules {
    pub focused_percent: u8,
    pub focused: ScratchShape,
    pub paired: ScratchShape,
    pub top_up_realms: Vec<Realm>,
    pub top_up_books_percent: u8,
    pub books_only_from: u8,
    pub top_up_most_books: u8,
    pub lottery: Vec<Id<RetortDef>>,
    #[serde(default)]
    pub rank_steps: Vec<ScratchRankStep>,
    #[serde(default)]
    pub two_pick_only: Vec<Id<RetortDef>>,
    #[serde(default)]
    pub vetoes: Vec<ScratchVeto>,
    #[serde(default)]
    pub finish: Option<ScratchFinish>,
    #[serde(default)]
    pub myrran: Vec<ScratchMyrran>,
    /// The share of `myrran` holds for the ready-made wizards too: wizards are made Myrran, or ordinary, until it
    /// fits, where without this the whole set is drawn again.
    #[serde(default)]
    pub myrran_by_change: bool,
    pub retort_points: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ScratchShape {
    pub books: (u8, u8),
    #[serde(default)]
    pub lead: Option<ScratchLead>,
    pub first_percent: u8,
    pub second_percent: u8,
    pub options: Vec<ScratchOption>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScratchLead {
    pub retort: Id<RetortDef>,
    pub percent: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScratchOption {
    pub realms: Vec<Realm>,
    #[serde(default)]
    pub first: Option<Id<RetortDef>>,
    #[serde(default)]
    pub second: Option<Id<RetortDef>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScratchRankStep {
    pub over: u8,
    #[serde(default)]
    pub lead_percent_more: u8,
    #[serde(default)]
    pub lottery_more: Vec<Id<RetortDef>>,
}

/// A last look at each wizard made from nothing on the ranks above `over`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScratchFinish {
    pub over: u8,
    /// A wizard of one realm (`focused`) with this retort is made again.
    #[serde(default)]
    pub never_focused: Vec<(Id<RetortDef>, Realm)>,
    #[serde(default)]
    pub focused_retort: Option<FocusedRetort>,
    #[serde(default)]
    pub many_realms: Option<ManyRealmsRetort>,
}

/// The retort of the wizards of one realm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FocusedRetort {
    pub retort: Id<RetortDef>,
    /// Who has more books than this, all of one realm, gets it for one of them.
    pub books_over: u8,
    /// Who has it and more books than this of other realms, or is made of two realms, is made again.
    pub other_books: u8,
}

/// The retort of the wizards of many realms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ManyRealmsRetort {
    pub retort: Id<RetortDef>,
    pub realms: u8,
    /// The chance, for each realm it has books of, to get it for a book of its main realm.
    pub percent_a_realm: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScratchVeto {
    pub retort: Id<RetortDef>,
    #[serde(default)]
    pub holding: Vec<Id<RetortDef>>,
    #[serde(default)]
    pub books: Vec<(Realm, u8)>,
    #[serde(default)]
    pub fewer_realms_than: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScratchMyrran {
    pub wizards: u8,
    pub human_not: (u8, u8),
    pub human: (u8, u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Rarity {
    Common,
    Uncommon,
    Rare,
    VeryRare,
}

impl Rarity {
    pub const ALL: [Rarity; 4] = [Self::Common, Self::Uncommon, Self::Rare, Self::VeryRare];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CastContext {
    Overland,
    Battle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpellTarget {
    None,
    OwnUnit,
    EnemyUnit,
    AnyUnit,
    OwnCity,
    EnemyCity,
    Tile,
    Battlefield,
    Wizard,
    EnemyWizard,
    GlobalEnchantment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Duration {
    Instant,
    Permanent,
}

/// A chance each turn for a square of a city's land to change, or to get a deposit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandWork {
    /// The cities of the wizard who keeps the spell, and otherwise those of every wizard who does not.
    pub own: bool,
    /// The kinds of land it works on.
    #[serde(default)]
    pub on: Vec<crate::map::TerrainClass>,
    /// Works on squares with a river, and on no kind of land.
    #[serde(default)]
    pub river: bool,
    pub per_mille: u32,
    /// The chance is as many times as high as there are wizards who keep the spell.
    #[serde(default)]
    pub per_copy: bool,
    #[serde(default)]
    pub becomes: Option<crate::map::TerrainClass>,
    /// Only where nothing lies yet.
    #[serde(default)]
    pub deposit: Option<crate::map::FeatureId>,
}

/// The wild and a wizard: no monster goes after their cities or units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wild {
    /// The chance for each monster to stay out when the wizard attacks its site.
    pub abstain_percent: u32,
    /// The chance each turn that a node the wizard does not hold sends monsters out.
    pub node_raid_percent: u32,
}

/// While its wizard keeps the spell, casting a great spell lets them aim another at once, for nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FollowUp {
    /// A spell of at least this base cost earns it.
    pub cost_at_least: u32,
    pub spell: super::SpellId,
}

/// What falls on the other side in every battle of the wizard who keeps the spell: `count` strikes of `bolt`, on
/// turns drawn between the two given.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Meteors {
    pub count: u32,
    pub first_turn: u32,
    pub last_turn: u32,
    pub bolt: super::SpellId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SecondStrike {
    pub spells: Vec<super::SpellId>,
    /// Of the first strike's strength.
    pub percent: u32,
}

/// A mission in another wizard's city: power for its caster, and the city's defenders fight the caster worse for
/// each unhappy citizen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mission {
    pub power: i32,
    /// To-hit the defenders lose for each unhappy citizen.
    pub hit_percent: i32,
    /// Resistance they lose for each unhappy citizen, in tenths.
    pub resist_tenths: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellDef {
    #[serde(default)]
    pub needs_heroes: bool,
    #[serde(default)]
    pub retorts: Vec<Id<RetortDef>>,
    #[serde(default)]
    pub of_units: bool,
    /// Cast on a unit in battle, it gives the armor, the wings and the breath of the chaos channels together.
    #[serde(default)]
    pub channels_all: bool,
    #[serde(default)]
    pub primary_only: bool,
    #[serde(default)]
    pub needs: Vec<SpellNeed>,
    /// The battle spells this one casts together: on its target, on the field, or (for one aimed
    /// at a unit, cast on none) on every unit of the caster, or every enemy it may be cast on
    /// that `unit_only` of this one names. An ability its row
    /// takes away is then taken from every unit of the other side.
    #[serde(default)]
    pub casts: Vec<Id<SpellDef>>,
    #[serde(default)]
    pub reform: bool,
    /// A wizard of its retort knows it as soon as what it needs is known; it is never researched.
    #[serde(default)]
    pub known_when_ready: bool,
    #[serde(default)]
    pub sealable: bool,
    pub num: u16,
    #[serde(default)]
    pub trained: Vec<UnitGift>,
    pub id: String,
    #[serde(default)]
    pub tags: Vec<SpellTag>,
    /// While a wizard keeps it, the overland spells of these realms that the others cast may fail.
    #[serde(default)]
    pub suppresses: Vec<Realm>,
    #[serde(default)]
    pub help: Option<u16>,
    pub realm: Realm,
    pub rarity: Rarity,
    pub cost: u32,
    pub research_cost: u32,
    pub contexts: Vec<CastContext>,
    #[serde(default)]
    pub overland_x5: bool,
    #[serde(default)]
    pub overland_factor: Option<i32>,
    pub target: SpellTarget,
    pub duration: Duration,
    #[serde(default)]
    pub upkeep: u32,
    #[serde(default)]
    pub save: Option<SpellSave>,
    #[serde(default)]
    pub harm_types: super::damage_type::DamageTypes,
    /// The original ignores the immunity to its death type; `death_immunity_exceptions` brings that back.
    #[serde(default)]
    pub death_immunity_exception: bool,
    /// The original lets some through magic immunity; `magic_immunity_exceptions` brings that back.
    #[serde(default)]
    pub magic_immunity_exception: bool,
    #[serde(default)]
    pub only_against: Vec<Realm>,
    #[serde(default)]
    pub not_with: Vec<Id<SpellDef>>,
    #[serde(default)]
    pub already_able: Vec<Id<AbilityDef>>,
    #[serde(default)]
    pub unit_only: Vec<UnitKind>,
    #[serde(default)]
    pub arms_only: bool,
    /// A unit it is cast on is Undead for good.
    #[serde(default)]
    pub makes_undead: bool,
    /// A unit with the enchantment is a creature of the realm.
    #[serde(default)]
    pub turns_into: Option<Realm>,
    /// The same for a summoned creature only, unless another enchantment turns it.
    #[serde(default)]
    pub turns_summoned_into: Option<Realm>,
    /// The enchanted unit has no level and gains none.
    #[serde(default)]
    pub ends_experience: bool,
    /// The save against it is one harder for each so many fantastic creatures of the caster's side.
    #[serde(default)]
    pub save_per_fantastic: u32,
    /// As a battle begins, each fantastic creature of the other side saves at this modifier or is confused.
    #[serde(default)]
    pub confuses_fantastic: Option<i32>,
    /// While any wizard holds it, battles are fought on frozen land.
    #[serde(default)]
    pub freezes_land: bool,
    /// The undead who would cast this spell on their own cast that one.
    #[serde(default)]
    pub undead_cast: Option<Id<SpellDef>>,
    /// As a battle its wizard attacks begins, each defender saves at this modifier or is in stasis.
    #[serde(default)]
    pub stops_defenders: Option<i32>,
    /// The caster's skill in this battle grows by this much for each unit it takes hold of.
    #[serde(default)]
    pub caster_skill: i32,
    /// What a unit that fails against it (Rust) loses for good.
    #[serde(default)]
    pub strips_for_good: Vec<Id<SpellDef>>,
    /// That percent of the unit's thrown or breath attack is added to its melee, and the attack left is at most one.
    #[serde(default)]
    pub thrown_to_melee_percent: i32,
    /// The least weapon quality of a unit it is cast on, for good.
    #[serde(default)]
    pub weapons: u8,
    /// A building the city it is cast on gets at once.
    #[serde(default)]
    pub builds: Option<Id<BuildingDef>>,
    /// A building of the city it is on that costs no upkeep.
    #[serde(default)]
    pub keeps_up: Option<Id<BuildingDef>>,
    /// Cannot be cast while the caster has a unit it summons.
    #[serde(default)]
    pub only_one: bool,
    /// Power more from each node, for the wizard it is on.
    #[serde(default)]
    pub node_power: i32,
    /// Hit points a turn that its wizard's units which never heal get back.
    #[serde(default)]
    pub mends_unhealing: u32,
    /// Each turn the units in other wizards' cities are hurt, by half of one more than the
    /// city's rebels; a wizard with such a spell is spared.
    #[serde(default)]
    pub rebel_toll: bool,
    /// What a city under it gets by how its wizard stands with the others.
    #[serde(default)]
    pub by_relations: Option<ByRelations>,
    /// What a city enchantment on another wizard's city does for its caster.
    #[serde(default)]
    pub mission: Option<Mission>,
    /// The most extra mana it takes, in times of its cost, if not once. Only a spell that takes extra mana reads it.
    #[serde(default)]
    pub extra_times: Option<u32>,
    #[serde(default)]
    pub meteors: Option<Meteors>,
    /// What a unit this spell calls into a battle gets for what its wizard knows and is.
    #[serde(default)]
    pub summon_gifts: Vec<MakerGift>,
    #[serde(default)]
    pub follow_up: Option<FollowUp>,
    /// A creature this spell turned, alive after a won battle, teaches its summoning spell to a wizard with this
    /// many books of its realm for each step of that spell's rarity.
    #[serde(default)]
    pub pact_tier_books: Option<u32>,
    /// The books that learning it that way takes, where its rarity does not say.
    #[serde(default)]
    pub pact_books: Option<u32>,
    /// It is only in a game whose score options say so (`OptionRules::optional_spells`).
    #[serde(default)]
    pub optional: bool,
    /// Nobody researches it: a creature turned by a pact teaches it (`pact_tier_books`).
    #[serde(default)]
    pub by_pact: bool,
    /// Where its wizard knows it, those aboard a ship with this ability are not seen.
    #[serde(default)]
    pub hides_passengers: Option<crate::rules::Ability>,
    /// The percent of its price its resistance to a dispel starts from, where that is not all of it.
    #[serde(default)]
    pub dispel_percent: Option<u32>,
    /// How much this global enchantment, while it is kept, wears the resistance of every global
    /// enchantment to a dispel: in full for its wizard's own, shared out among the rivals for the others'.
    #[serde(default)]
    pub wears_globals: u32,
    /// What a Subversion by this spell takes off the target's relations, where it is not the usual.
    #[serde(default)]
    pub relation_penalty: Option<i32>,
    /// What a Subversion by this spell takes off the lasting regard for the target.
    #[serde(default)]
    pub reputation_penalty: Option<i32>,
    /// Makes the roaming monsters leave its wizard alone.
    #[serde(default)]
    pub wild: Option<Wild>,
    /// What the cities of the wizards who do not keep the spell get for each of something they have.
    #[serde(default)]
    pub enemy_scaled: Vec<Scaled>,
    /// What the spell does to the land around cities as the turns pass.
    #[serde(default)]
    pub land_work: Vec<LandWork>,
    #[serde(default)]
    pub turns_land: Option<LandTurn>,
    /// The chance each turn that everybody in the city it lies on rebels until the next.
    #[serde(default)]
    pub riot_percent: u32,
    /// What it takes off the feelings of all other wizards for the one whose fortress is in the city it is cast on.
    #[serde(default)]
    pub fortress_scorn: Option<i32>,
    /// Gives a unit that does not shoot a ranged attack drawn by lot.
    #[serde(default)]
    pub random_shot: Option<RandomShot>,
    /// The casters who defend the city it lies on have 1 more mana for each so many turns of the game.
    #[serde(default)]
    pub garrison_mana_turns: Option<u32>,
    /// Cast by a wizard who keeps this global enchantment, the harm stays on the unit for good: a Stasis
    /// never ends, a curse outlasts its battle, and neither can be dispelled.
    #[serde(default)]
    pub lasting_under: Option<Id<SpellDef>>,
    /// When it ends, its wizard's units over the sea keep this ability until they reach land.
    #[serde(default)]
    pub hovers_after: Option<Ability>,
    /// While its wizard keeps it, these damage spells of theirs strike their target a second time.
    #[serde(default)]
    pub second_strike: Option<SecondStrike>,
    /// A direct damage spell of its wizard that burns, shocks, freezes or poisons, or is no magic, also strikes its
    /// primary target without magic, at this percent of its strength.
    #[serde(default)]
    pub physical_echo: Option<u32>,
    /// The blow without magic of `physical_echo` falls on each unit once, not on each of its figures.
    #[serde(default)]
    pub echo_once_a_unit: bool,
    /// The unit it is on is no fantastic creature to what aims at one, and a creature learns on this path; a unit
    /// that is none still has what its wizard gives creatures.
    #[serde(default)]
    pub sentient: Option<Id<super::LevelPathDef>>,
    /// No dispel takes it off a unit.
    #[serde(default)]
    pub undispellable: bool,
    #[serde(default)]
    pub fixed_cost: bool,
    #[serde(default)]
    pub ai_cost_exempt: bool,
    #[serde(default)]
    pub defence: Vec<super::damage_type::DefenceRule>,
    pub effects: Vec<EffectRule>,
    /// What a city gets by what it holds: from a city enchantment its city, from a global
    /// enchantment or reform every city of its wizard.
    #[serde(default)]
    pub scaled: Vec<Scaled>,
    /// Effects that come once however many wizards keep the global enchantment.
    #[serde(default)]
    pub once: Vec<EffectRule>,
    /// Battle spells that guard the city the enchantment lies on.
    #[serde(default)]
    pub siege_spells: Vec<Id<SpellDef>>,
    /// What a city enchantment does to the units of the city's owner that defend it in battle.
    #[serde(default)]
    pub garrison: Vec<EffectRule>,
    /// Battlefield spells that stand for the enchantment's wizard as each of their battles begins.
    #[serde(default)]
    pub war_spells: Vec<Id<SpellDef>>,
    /// Its gifts reach new units even where Evil Presence keeps the others away.
    #[serde(default)]
    pub trains_in_evil: bool,
    /// Gifts that a reform which rearms, with shared minerals, hands to units already serving
    /// that lack them.
    #[serde(default)]
    pub retrains: Vec<UnitGift>,
    /// Gifts every unit of the reform's wizard gets as a turn passes.
    #[serde(default)]
    pub each_turn: Vec<UnitGift>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellSave {
    pub modifier: i32,
    /// The part of its resistance the unit saves with, in percent; all of it when not said.
    #[serde(default)]
    pub resist_percent: Option<i32>,
    /// The part an undead unit saves with, where it differs.
    #[serde(default)]
    pub undead_resist_percent: Option<i32>,
    #[serde(default)]
    pub types: Vec<DamageType>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemDef {
    pub num: u16,
    pub id: String,
    pub slot: ItemSlot,
    pub kind: ItemKind,
    pub cost: u32,
    pub effects: Vec<EffectRule>,
    #[serde(default)]
    pub spell_skill: i32,
    #[serde(default)]
    pub spell_save: i32,
    #[serde(default)]
    pub powers: Vec<Id<ItemPowerDef>>,
    #[serde(default)]
    pub charges: Option<(Id<SpellDef>, u32)>,
    #[serde(default)]
    pub flag: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ItemKind {
    Sword,
    Mace,
    Axe,
    Bow,
    Staff,
    Wand,
    Misc,
    Shield,
    Chainmail,
    Platemail,
    /// Teaches a hero an ability; nobody carries it.
    Vial,
}

impl ItemKind {
    pub fn slot(self) -> ItemSlot {
        match self {
            Self::Sword | Self::Mace | Self::Axe | Self::Bow | Self::Staff | Self::Wand => {
                ItemSlot::Weapon
            }
            Self::Misc | Self::Vial => ItemSlot::Misc,
            Self::Shield | Self::Chainmail | Self::Platemail => ItemSlot::Armor,
        }
    }

    pub fn icon_range(self) -> (u16, u16) {
        match self {
            Self::Sword => (0, 8),
            Self::Mace => (9, 19),
            Self::Axe => (20, 28),
            Self::Bow => (29, 37),
            Self::Staff => (38, 46),
            Self::Chainmail => (47, 54),
            Self::Platemail => (55, 61),
            Self::Shield => (62, 71),
            Self::Misc | Self::Vial => (72, 106),
            Self::Wand => (107, 115),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemPowerDef {
    pub num: u16,
    pub id: String,
    pub group: u8,
    pub cost: u32,
    pub kinds: Vec<ItemKind>,
    #[serde(default)]
    pub realm: Option<Realm>,
    #[serde(default)]
    pub books: u32,
    #[serde(default)]
    pub artifact_only: bool,
    #[serde(default)]
    pub found_only: bool,
    #[serde(default)]
    pub bonus: Option<(PowerBonus, i32)>,
    #[serde(default)]
    pub spell: Option<Id<SpellDef>>,
    #[serde(default)]
    pub attack: Option<Id<AbilityDef>>,
    #[serde(default)]
    pub abilities: Vec<Id<AbilityDef>>,
    #[serde(default)]
    pub melee_bonus: i32,
    #[serde(default)]
    pub bonus_types: Vec<DamageType>,
    #[serde(default)]
    pub ranged_bonus: i32,
    #[serde(default)]
    pub ranged_kinds: Vec<ItemKind>,
    #[serde(default)]
    pub holds_spell: bool,
    /// How often `item.rolled` draws it for a found item.
    #[serde(default)]
    pub draws: ItemPowerDraws,
    /// Never on one item with these.
    #[serde(default)]
    pub clashes: Vec<Id<ItemPowerDef>>,
}

/// The weights of a power in the draw of a found item: the game's early turns or later, a dear item's first powers or any other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemPowerDraws {
    #[serde(default)]
    pub early: u32,
    #[serde(default)]
    pub later: u32,
    #[serde(default)]
    pub early_dear: u32,
    #[serde(default)]
    pub later_dear: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PowerBonus {
    Attack,
    ToHit,
    Defense,
    Moves,
    Resistance,
    SpellSkill,
    SpellSave,
    Health,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelDef {
    pub xp: u32,
    pub effects: Vec<EffectRule>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelPathDef {
    pub num: u16,
    pub id: String,
    pub levels: Vec<LevelDef>,
    #[serde(default)]
    pub bonus: Vec<BonusLevelDef>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BonusLevelDef {
    pub effects: Vec<EffectRule>,
}

impl LevelPathDef {
    pub fn level_count(&self) -> usize {
        self.levels.len() + self.bonus.len()
    }

    pub fn level(&self, index: usize) -> Option<&[EffectRule]> {
        match self.levels.get(index) {
            Some(l) => Some(&l.effects),
            None => self
                .bonus
                .get(index - self.levels.len())
                .map(|b| &b.effects[..]),
        }
    }

    /// What the levels change of a unit's values. Attack comes only on top of an attack it has.
    pub fn modifiers(&self, def: &UnitDef, levels: std::ops::Range<usize>) -> Vec<super::Modifier> {
        let mut mods = Vec::new();
        for i in levels {
            let given = self.level(i).unwrap_or_default();
            let given = super::stats::passive_modifiers(given, super::Source::Level(i as u8));
            mods.extend(given.into_iter().filter(|m| {
                !matches!(m.stat, Stat::Melee | Stat::Ranged) || def.has_attack(m.stat)
            }));
        }
        mods
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MineralBonus {
    pub feature: u16,
    pub terrain: Vec<TerrainClass>,
    pub planes: Vec<crate::map::Plane>,
    pub one_in: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OreBlocks {
    pub block: u32,
    pub rolls: Vec<Vec<u32>>,
    pub wild_game: u16,
    pub wild_game_percent: u32,
    /// Wild game in percent of the tundra, but for so many rows from each edge of the map.
    #[serde(default)]
    pub tundra_game: Option<(u32, u32)>,
    pub nightshade: u16,
    pub nightshade_percent: u32,
    pub grassland: Vec<(TerrainClass, u32)>,
    pub bare: Vec<(TerrainClass, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Climate {
    /// Its name is the text `custom.climate_` and this.
    pub id: String,
    pub desert_percent: u32,
    pub swamp_percent: u32,
    pub river_percent: u32,
    /// So many percent more hills and mountains.
    #[serde(default)]
    pub more_hills_percent: u32,
    #[serde(default)]
    pub more_mountains_percent: u32,
    /// How many of the mountains of a new world are volcanoes nobody owns.
    #[serde(default)]
    pub volcano_percent: u32,
    /// How far tundra reaches from each edge of the map, in percent of its height, on top of what every map has.
    #[serde(default)]
    pub tundra_reach_percent: u32,
    /// `tundra_game` in this climate, in percent of what it is.
    #[serde(default)]
    pub tundra_game_percent: Option<u32>,
    /// The lands of battles are under ice, as in an Ice Age.
    #[serde(default)]
    pub frozen: bool,
}

impl Climate {
    pub fn normal() -> Climate {
        Climate {
            id: "normal".into(),
            desert_percent: 100,
            swamp_percent: 100,
            river_percent: 100,
            more_hills_percent: 0,
            more_mountains_percent: 0,
            volcano_percent: 0,
            tundra_reach_percent: 0,
            tundra_game_percent: None,
            frozen: false,
        }
    }
}

/// A chance each turn for every square of the world that fits.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandChange {
    pub on: Vec<crate::map::TerrainClass>,
    /// Only corrupted land.
    #[serde(default)]
    pub corrupted: bool,
    /// Only volcanoes, and otherwise only land without one.
    #[serde(default)]
    pub volcano: bool,
    /// In these climates, or while anyone keeps the spell; with neither, always.
    #[serde(default)]
    pub climates: Vec<u8>,
    #[serde(default)]
    pub or_spell: Option<super::SpellId>,
    pub per_mille: u32,
    pub becomes: LandResult,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LandResult {
    Land(crate::map::TerrainClass),
    /// A volcano nobody owns.
    Volcano,
    /// The volcano goes out.
    Cold,
}

/// What makes the spells of wizards dearer or cheaper: the price grows or shrinks by the share
/// for each step the cause counts. The prices multiply; units and monsters' own spells pay none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellPrice {
    pub cause: PriceCause,
    /// Any of these; empty for every spell.
    #[serde(default)]
    pub spells: Vec<PricedSpell>,
    #[serde(default)]
    pub except: Vec<super::SpellId>,
    /// Only in a battle, or only outside of one.
    #[serde(default)]
    pub in_battle: Option<bool>,
    /// A fraction: the part of the price, and what divides it.
    pub share: (i32, i32),
    /// Steps on top of what the cause counts, once it counts any.
    #[serde(default)]
    pub steps_more: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PriceCause {
    /// Every copy of a global enchantment, for these wizards.
    Kept(super::SpellId, KeptBy),
    /// While the event lasts: one step.
    Event(super::event::EventKind),
    /// The spells cast since time stopped.
    TimeStopCasts,
    /// One more than the marks of land (percent) the world reaches, times the opponents beyond
    /// this many (at least one); nothing when both are one.
    World {
        land_from: Vec<u8>,
        opponents_over: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum KeptBy {
    Anyone,
    /// The wizard who pays keeps one.
    Payer,
    /// Others keep it and the wizard who pays does not.
    Others,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PricedSpell {
    Spell(super::SpellId),
    Realm(Realm),
    Kind(PricedKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum PricedKind {
    Summon,
    UnitEnchantment,
    UnitCurse,
    CityEnchantment,
    CityCurse,
    Global,
    /// A lasting spell on a whole battle.
    Battlefield,
    /// Works at once on an enemy in a battle.
    Strike,
    /// Any other that works at once.
    Instant,
}

impl PricedKind {
    pub fn of(def: &SpellDef) -> Option<Self> {
        let summons = def
            .effects
            .iter()
            .any(|r| matches!(r.effect, super::effects::Effect::Summon { .. }));
        if summons || def.is(SpellTag::Summoning) {
            return Some(PricedKind::Summon);
        }
        let battle = def.contexts.contains(&CastContext::Battle);
        match (def.duration, def.target) {
            (Duration::Instant, SpellTarget::EnemyUnit) if battle => Some(PricedKind::Strike),
            (Duration::Instant, _) => Some(PricedKind::Instant),
            (_, SpellTarget::OwnUnit | SpellTarget::AnyUnit) => Some(PricedKind::UnitEnchantment),
            (_, SpellTarget::EnemyUnit) => Some(PricedKind::UnitCurse),
            (_, SpellTarget::OwnCity) => Some(PricedKind::CityEnchantment),
            (_, SpellTarget::EnemyCity) => Some(PricedKind::CityCurse),
            (_, SpellTarget::None | SpellTarget::Battlefield) => {
                if def.contexts.contains(&CastContext::Overland) {
                    Some(PricedKind::Global)
                } else if battle {
                    Some(PricedKind::Battlefield)
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

impl SpellPrice {
    pub fn holds_for(&self, spell: super::SpellId, def: &SpellDef, in_battle: bool) -> bool {
        self.in_battle.is_none_or(|b| b == in_battle)
            && !self.except.contains(&spell)
            && (self.spells.is_empty()
                || self.spells.iter().any(|s| match *s {
                    PricedSpell::Spell(id) => id == spell,
                    PricedSpell::Realm(realm) => def.realm == realm,
                    PricedSpell::Kind(kind) => PricedKind::of(def) == Some(kind),
                }))
    }

    /// The price after so many steps of the cause.
    pub fn of(&self, cost: i32, steps: i32) -> i32 {
        if steps == 0 {
            return cost;
        }
        let (part, of) = (i64::from(self.share.0), i64::from(self.share.1.max(1)));
        let whole = of + part * i64::from(steps + self.steps_more);
        let cost = i64::from(cost) * whole.max(0);
        i32::try_from((cost + of / 2) / of).unwrap_or(i32::MAX)
    }
}

impl RulesConfig {
    /// The price after so many casts since time stopped.
    pub fn time_stopped_price(
        &self,
        spell: super::SpellId,
        def: &SpellDef,
        in_battle: bool,
        cost: i32,
        casts: u32,
    ) -> i32 {
        if def.fixed_cost {
            return cost;
        }
        self.spell_prices
            .iter()
            .filter(|p| p.cause == PriceCause::TimeStopCasts)
            .filter(|p| p.holds_for(spell, def, in_battle))
            .fold(cost, |cost, price| price.of(cost, casts as i32))
    }
}

/// A curse that comes and goes by itself with the climate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClimateCurse {
    pub climates: Vec<u8>,
    pub from_turn: u32,
    pub spell: super::SpellId,
    /// The chance each turn in percent, for so many squares of this land around a wizard's city.
    pub land: crate::map::TerrainClass,
    pub squares: u32,
    pub ends_percent: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MagicLevel {
    pub id: String,
    pub percent: u32,
}

/// What a step costs over open ground and along a road.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct StepCosts {
    pub open: HalfInt,
    pub road: HalfInt,
    /// Along an enchanted road, and along every road of Myrror.
    pub enchanted_road: HalfInt,
    /// Who flies or has no body goes along a road at the road's price, not over it.
    #[serde(default)]
    pub fliers_use_roads: bool,
}

/// How units are taken over the sea.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct VoyageRules {
    /// Boarding squares that get a path search, per group.
    pub candidates: usize,
    /// How far from a unit a boarding square is looked for.
    pub shore_range: i32,
    /// How many turns longer than the best a unit may walk and still be taken aboard.
    pub straggler_turns: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RulesConfig {
    /// The year of the first turn, a January.
    pub first_year: u32,
    pub months_per_year: u32,
    pub step: StepCosts,
    pub voyage: VoyageRules,
    pub tax_unrest_percent: Vec<u8>,
    pub tax_gold_quarters: Vec<u32>,
    pub racial_unrest: BTreeMap<u16, BTreeMap<u16, i8>>,
    pub casting_range: CastingRange,
    pub trade: TradeRules,
    pub upkeep_turns: u32,
    pub war_turns: u32,
    pub forecast: ForecastRules,
    pub diplomacy: DiplomacyRules,
    pub offer: OfferRules,
    pub outpost: OutpostRules,
    pub city: CityRules,
    pub work: WorkRules,
    pub node: NodeRules,
    pub events: EventRules,
    pub score: ScoreRules,
    pub threat: ThreatRules,
    pub garrison_minimum: Vec<(u32, u32)>,
    pub autobuild: AutoBuildRules,
    pub map: MapRules,
    pub city_size_from: Vec<u32>,
    /// What a computer wizard is by turns when no ready-made one is left for it.
    pub fallback_wizards: Vec<PlainWizard>,
    pub limited_ai_races: Vec<Id<RaceDef>>,
    pub limited_ai_races_from: u8,
    /// ReMoM `Consolidate_Spell_Book_Realms`, `INITGAME.c`.
    pub mergeable_realms: Vec<(Realm, Realm)>,
    #[serde(default)]
    pub scratch_wizards: ScratchWizardRules,
    pub event_ores: Vec<u16>,
    #[serde(default)]
    pub mineral_amount_percent: Vec<u32>,
    #[serde(default)]
    pub mineral_bonus: Vec<MineralBonus>,
    #[serde(default)]
    pub ore_blocks: Option<OreBlocks>,
    #[serde(default)]
    pub climates: Vec<Climate>,
    #[serde(default)]
    pub land_changes: Vec<LandChange>,
    #[serde(default)]
    pub climate_curses: Vec<ClimateCurse>,
    #[serde(default)]
    pub spell_prices: Vec<SpellPrice>,
    #[serde(default)]
    pub magic_levels: Vec<MagicLevel>,
    pub wizard: WizardRules,
    pub item: ItemRules,
    pub abilities: AbilityRules,
    pub spell_effects: SpellEffectRules,
    pub renown: RenownRules,
    pub hero_picks: Vec<PickRow>,
    pub targets: SettingTargets,
}

impl RulesConfig {
    pub fn mineral_level_count(&self) -> usize {
        self.mineral_amount_percent.len().max(1)
    }

    pub fn mineral_level(&self, set: u8) -> u8 {
        set.min(u8::try_from(self.mineral_level_count() - 1).unwrap_or(u8::MAX))
    }

    pub fn mineral_amount(&self, set: u8) -> u32 {
        self.mineral_amount_percent
            .get(usize::from(self.mineral_level(set)))
            .copied()
            .unwrap_or(100)
    }

    pub fn magic_level_count(&self) -> usize {
        self.magic_levels.len().max(1)
    }

    pub fn magic_level(&self, set: u8) -> u8 {
        set.min(u8::try_from(self.magic_level_count() - 1).unwrap_or(u8::MAX))
    }

    pub fn magic_percent(&self, set: u8) -> u32 {
        self.magic_levels
            .get(usize::from(self.magic_level(set)))
            .map_or(100, |l| l.percent)
    }

    pub fn magic_keys(&self) -> Vec<String> {
        self.magic_levels
            .iter()
            .map(|l| format!("options.magic_{}", l.id))
            .collect()
    }

    pub fn climate_level_count(&self) -> usize {
        self.climates.len().max(1)
    }

    pub fn climate(&self, set: u8) -> Climate {
        let last = self.climate_level_count() - 1;
        self.climates
            .get(usize::from(set).min(last))
            .cloned()
            .unwrap_or_else(Climate::normal)
    }

    pub fn climate_keys(&self) -> Vec<String> {
        (0..self.climate_level_count())
            .map(|i| format!("custom.climate_{}", self.climate(i as u8).id))
            .collect()
    }

    pub fn unrest_between(&self, capital: u16, city: u16) -> Option<i8> {
        self.racial_unrest.get(&capital)?.get(&city).copied()
    }
}

/// A fissure that buries: the chance for each point of defense, and the rolls for lasting damage of each unit over
/// it, with more for one that is buried. The buried cannot move or act for the rest of the battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Burial {
    pub percent_per_defense: u32,
    pub rolls: u32,
    pub buried_rolls: u32,
    pub roll_percent: u32,
    pub points: i32,
    pub block_percent: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub struct BattleChanges {
    pub blessed_defenders: i32,
    pub ward_weakens: Option<(i32, i32, i32)>,
    pub fortress_lifts_defenders: bool,
    pub web_melee_only: bool,
    /// Thrown weapons and fire breath tear a web too, if stronger than the melee, and immolation adds this much.
    pub web_burn: Option<i32>,
    /// A node stops a spell as a reserve of Counter Magic does: the cost over its strength is the chance to get through.
    pub node_counters_as_reserve: bool,
    /// Only a spell it stops takes from the reserve of Counter Magic.
    pub counter_magic_tires_on_stops: bool,
    /// Added to the resistance of the checks against poison.
    pub poison_modifier: i32,
    pub fissure_damage: Option<(i32, u32)>,
    /// Buries who stands over it, in place of `fissure_one_in`.
    pub burial: Option<Burial>,
    pub herb_mastery_heals: i32,
    pub confused_desert: bool,
    pub haste_counters_once: bool,
    pub stasis_in_battle: Option<i32>,
    pub taken_undispellable: bool,
    pub holy_armor: Option<(i32, i32)>,
    pub raise_dead_health_percent: Option<u32>,
    pub animate_bonus: Option<i32>,
    pub animate_foes: bool,
    pub animate_death_creatures: bool,
    pub garrison_defense: i32,
    pub block_bonus_dice: Option<i32>,
    #[serde(default)]
    pub city_walls_resist_as_overland: bool,
    pub wall_of_darkness_both_ways: bool,
    pub cloud_of_shadow_fields: Vec<String>,
    pub mastery_is_uncounterable: bool,
    pub warp_never_repeats: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct TrapRules {
    pub strength_per_move: i32,
    pub least_strength: i32,
    pub hit_percent_more: i32,
    pub trapped_turns: u32,
}

/// Warlord's `COSpell.CAS`, Disrupt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SappingRules {
    pub strength: i32,
    pub hit_percent_more: i32,
}

/// Warlord's `UnitCalc.CAS`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RetreatRules {
    pub at_least_lost_percent: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SelfDestructRules {
    pub damage_per_figure: i32,
    pub at_most_percent: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct BattleRules {
    /// Those of the game's score options (`World::option_rules`), no part of the file.
    #[serde(skip)]
    pub options: super::battle_ground::BattleOptions,
    #[serde(default)]
    pub changes: BattleChanges,
    pub immolation_strength: i32,
    pub invulnerability_block: i32,
    pub mana_leak_drain: i32,
    pub wall_defence: i32,
    pub city_defence: i32,
    pub call_lightning_strength: i32,
    /// Hit points a turn lost by a unit that stands in water it cannot cross.
    #[serde(default)]
    pub flooded_wound: u32,
    pub wall_of_fire_strength: i32,
    pub node_counter_strength: u32,
    pub node_aura_bonus: i32,
    pub counter_magic_drain: u32,
    #[serde(default)]
    pub counter_magic_pool: Option<u32>,
    pub shot_mana: i32,
    pub web_hits: i32,
    pub turn_limit: u32,
    pub power_drain_min: i32,
    pub power_drain_max: i32,
    pub freeing_modifier: i32,
    pub vortex_random_moves: usize,
    pub vortex_crush_damage: i32,
    pub vortex_bolt_strength: i32,
    pub vortex_city_damage: u32,
    pub trap: TrapRules,
    pub sapping: SappingRules,
    pub self_destruct: SelfDestructRules,
    pub retreat: RetreatRules,
    pub scenery: SceneryRules,
    pub movement: MovementRules,
    pub city_wall: CityWallRules,
    pub deployment: DeploymentRules,
    pub combat_die: CombatDie,
    pub armor_piercing_defense_percent: i32,
    pub fissure_one_in: u32,
    #[serde(default)]
    pub ground: super::battle_ground::GroundRules,
    pub resistance_die: i32,
    pub dispel_die: u32,
    pub to_hit: ToHitRules,
    pub weapon_material_bonus: Vec<i32>,
    /// The ability a new unit has whose weapons would be finer than the finest.
    #[serde(default)]
    pub armor_beyond_weapons: Option<Id<AbilityDef>>,
    pub lucky: LuckyRules,
    pub fields: FieldRules,
    pub touches: TouchRules,
    pub spells: BattleSpellRules,
    pub vortex_most: usize,
    pub vortex_bolt_one_in: u32,
    pub regeneration_heals: i32,
    pub fear_modifier: i32,
    pub shot_moves: crate::half_int::HalfInt,
    pub demon_squares: usize,
    pub flee: FleeRules,
    pub background_mana_percent: u32,
}

impl BattleRules {
    pub fn resistance_failure_chance(&self, resistance: i32, modifier: i32) -> f32 {
        let die = self.resistance_die.max(1);
        (die - resistance.saturating_add(modifier).clamp(0, die)) as f32 / die as f32
    }

    pub fn pierced(&self, defense: i32) -> i32 {
        defense.saturating_mul(self.armor_piercing_defense_percent) / 100
    }

    pub fn weapon_bonus(&self, quality: u8) -> i32 {
        usize::from(quality)
            .checked_sub(1)
            .and_then(|i| self.weapon_material_bonus.get(i))
            .copied()
            .unwrap_or(0)
    }

    pub fn fissure_odds(&self) -> f32 {
        1.0 / self.fissure_one_in.max(1) as f32
    }

    /// What does not go together; what each number may be by itself is in `limits.ron`.
    pub fn problems(&self) -> Vec<crate::issue::ContentIssue> {
        const F: &str = "battle.ron";
        let mut p = crate::issue::Issues::new();
        let die = self.combat_die;
        if die.success_from > die.sides {
            p.out_of_range(
                F,
                "combat_die",
                "success_from",
                die.success_from,
                "a side of the die",
            );
        }
        let lightning = self.fields.call_lightning;
        if lightning.least_bolts > lightning.most_bolts {
            p.out_of_range(
                F,
                "call_lightning",
                "least_bolts",
                lightning.least_bolts,
                "at most most_bolts",
            );
        }
        p.into_vec()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct DeployBlock {
    pub columns: Vec<i32>,
    pub rows: Vec<i32>,
}

impl DeployBlock {
    pub fn squares(&self) -> Vec<(i32, i32)> {
        self.columns
            .iter()
            .flat_map(|&x| self.rows.iter().map(move |&y| (x, y)))
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct DeploymentRules {
    pub shooters_move_above: usize,
    pub front_units: usize,
    pub attacker: DeployBlock,
    pub defender: DeployBlock,
    pub city_attacker: DeployBlock,
    pub city_defender: DeployBlock,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CityWallRules {
    pub ring: u8,
    pub tower_enterable: bool,
    /// Who flies may be over a tower, though nobody else may enter it.
    pub flyers_over_towers: bool,
    pub section_enterable: bool,
    pub passers_cross: bool,
    pub gate_enterable: bool,
    pub gate: (i32, i32),
    pub crush_melee_percent: u32,
    pub crush_ranged_percent: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RenownRules {
    /// That of the game's score options, no part of the file.
    #[serde(skip)]
    pub book_prize: Option<crate::settings::score_option::BookPrize>,
    pub hero_levels_per_fame: i32,
    pub xp_per_kill: u32,
    pub xp_per_turn: u32,
    pub fame_kills: usize,
    pub rare_foe_cost: u32,
    pub just_cause_fame: i32,
    pub fortress_prize_fame: i32,
    pub heroism_level: usize,
    pub charmed_resistance: i32,
    /// Experience and fame by what the fallen cost, in place of `xp_per_kill`, `fame_kills` and `rare_foe_cost`.
    #[serde(default)]
    pub by_cost: Option<SpoilsByCost>,
}

/// One of these ranged attacks, each as likely as the others, with a strength from 1 to the most.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RandomShot {
    pub kinds: Vec<Id<AbilityDef>>,
    pub most: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpoilsByCost {
    /// Each fallen foe gives this much experience, and a point for each so much of its cost.
    pub xp_each: u32,
    pub cost_per_xp: u32,
    /// What the fallen of the neutral player give is divided by this; a point at least.
    pub neutral_divisor: u32,
    /// A battle worth this much experience gives a point of fame and takes one from the loser.
    pub fame_from_xp: u32,
    /// So does the fall of a unit that cost this much, on either side.
    pub dear_unit_cost: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LycanthropyClears {
    pub spells: Vec<SpellId>,
    pub abilities: Vec<Ability>,
    pub weapon_quality: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FocusNumbers {
    pub ranged: i32,
    pub least: i32,
    pub ammo: i32,
    pub bolt: Option<Ability>,
    pub casting: Option<Ability>,
    /// The bearer's Stoning and Death Touch go with its blows only.
    #[serde(default)]
    pub touches_in_melee_only: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AltarNumbers {
    pub base: i32,
    pub percent: i32,
    pub most: i32,
    pub war: i32,
    pub no_treaty: i32,
    pub pact: i32,
    pub alliance: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UranusNumbers {
    pub power: i32,
    pub skill: i32,
    pub counter_magic: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PowerLinkNumbers {
    pub cheap_below: u32,
    pub cheap_times: u32,
    pub up_to: u32,
    /// The gain goes into a pool, not into the mana; the link then turns no spell away.
    #[serde(default)]
    pub pool: Option<LinkPool>,
}

/// A power link's pool: how much it holds, the percent of it that is power each turn, and whether it is gone with
/// the link or waits for the next one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LinkPool {
    pub most: i32,
    pub percent: i32,
    pub lost_with_link: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DivineOrderNumbers {
    pub city_and_unit_percent: i32,
    pub global_percent: i32,
    pub summon_percent: i32,
    pub combat_percent: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DispelSquare {
    Own,
    Foreign,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub struct OverlandChanges {
    pub gaia_size_percent: Option<u32>,
    pub gaia_forest_factor: u32,
    pub stream_calms: Option<i32>,
    pub life_force_power_a_citizen: i32,
    pub volcano_power: i32,
    pub strikes_end_outposts: bool,
    pub earthquake_spares_floating: bool,
    pub volcano_collapse_percent: u32,
    pub no_volcano_on_rivers: bool,
    pub drain: Option<(i32, u32)>,
    pub warp_node_share: Option<i32>,
    pub disjunction_percent: Option<u32>,
    /// The percent left of the dispel resistance of a banished wizard's city curses.
    pub banished_curse_percent: Option<u32>,
    /// The percent of its religious power another's Eternal Night leaves a city.
    pub eternal_night: Option<u32>,
    pub evil_presence_calm: bool,
    pub consecration_purifies: bool,
    pub heavenly_light_power: i32,
    pub area_dispel_curses_only: bool,
    pub earth_lore_shows_guards: bool,
    pub dispel_squares: Vec<(SpellId, DispelSquare)>,
    pub holy_arms_ends_holy_weapons: bool,
    pub earthquake_ignores_wards: bool,
    /// A second chance of a mineral for a volcano raised near a city of its caster.
    pub volcano_near_city: Option<VolcanoOres>,
    pub meteor_spares_own: bool,
    pub evil_omens_spares_keeper: bool,
    pub guardian_node_power: i32,
    pub time_stop_growth: Option<(i32, i32)>,
    /// Percent of the skill on the map the keeper of Time Stop loses each turn, and the most it loses.
    pub time_stop_skill_loss: Option<(i32, i32)>,
    pub seismic_is_aimed: bool,
    pub binding_copies: Option<(u32, u32, u32)>,
}

/// One draw of a mineral: a number below `out_of`, and how many of them bring each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VolcanoOres {
    pub squares: u32,
    pub out_of: u32,
    pub ores: Vec<(crate::map::FeatureId, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SpellEffectRules {
    #[serde(default)]
    pub changes: OverlandChanges,
    pub wind_mastery_own_percent: i32,
    pub wind_mastery_other_percent: i32,
    pub suppress_magic_die: u32,
    pub unminding_die: u32,
    pub void_radius: i32,
    pub gaia_purify_die: u32,
    pub gaia_desert_die: u32,
    pub gaia_volcano_die: u32,
    pub gaia_volcano_becomes: crate::map::TerrainClass,
    /// The die on which a swamp changes, and into what.
    #[serde(default)]
    pub gaia_swamp: Option<(u32, crate::map::TerrainClass)>,
    pub charm_of_life_percent: i32,
    pub crusade_levels: usize,
    pub collapse_percent: u32,
    pub mineral_percent: u32,
    pub cool_per_mille: u32,
    pub armageddon_city_percent: u32,
    pub corruption_fade_percent: u32,
    pub armageddon_unrest: i32,
    pub wasting_unrest: i32,
    pub chaos_rift_bolts: u32,
    pub chaos_rift_strength: i32,
    pub chaos_rift_building_percent: u32,
    pub meteor_strength: i32,
    pub meteor_building_percent: u32,
    pub void_building_percent: u32,
    pub void_unit_damage: u32,
    pub void_corrupt_percent: u32,
    pub void_citizen_percent: u32,
    pub wrath_unit_percent: u32,
    pub wrath_building_percent: u32,
    pub safe_distance: i32,
    pub min_squares: u32,
    pub square_spread: u32,
    pub scatter_tries: u32,
    pub stream_heals_death: bool,
    pub armageddon_per_land_size: u32,
    /// Squares a turn that Roots of Genesis turns to forest: this many, and one more for each
    /// `roots_width_divisor` columns of the two planes together.
    #[serde(default)]
    pub roots_squares: u32,
    #[serde(default)]
    pub roots_width_divisor: u32,
    /// Power its caster has from each forest square of the world.
    #[serde(default)]
    pub roots_forest_power: i32,
    /// What a rune array stores of another's overland spell: the base cost times `rune_per_cost`,
    /// no more than `rune_cost_cap` less the cost, up to `rune_most` in all. A `rune_share`th of
    /// the store is its wizard's power each turn.
    #[serde(default)]
    pub rune_per_cost: i32,
    #[serde(default)]
    pub rune_cost_cap: i32,
    #[serde(default)]
    pub rune_most: i32,
    #[serde(default)]
    pub rune_share: i32,
    pub doomsday_per_land_size: u32,
    pub sea_percent: u32,
    pub sanctify_power: i32,
    /// A sanctified unit fights as one of the realm of Life.
    #[serde(default)]
    pub sanctified_are_of_life: bool,
    /// Sanctified clergy cast: the ability, and the mana for each point of resistance.
    #[serde(default)]
    pub sanctified_clergy: Option<(Ability, i32)>,
    pub drought_size_penalty: u32,
    pub drought_shrink: i32,
    pub dark_ritual_percent: i32,
    pub enlightenment_research: i32,
    /// What Aether Binding and Power Link add to its wizard's dispels.
    pub aether_dispel_percent: u32,
    #[serde(default)]
    pub power_link_dispel_percent: u32,
    /// These and a retort's part add up on the spell's own strength, and do not multiply.
    #[serde(default)]
    pub dispel_bonuses_add: bool,
    pub seismic_cast_cost: u32,
    pub seismic_node_power: i32,
    pub fairy_ring_cast_cost: u32,
    pub fairy_ring_skill_per_roll: u32,
    pub fairy_ring_roll_percent: u32,
    pub power_link: PowerLinkNumbers,
    pub divine_order: DivineOrderNumbers,
    pub altar_of_peace: AltarNumbers,
    pub uranus: UranusNumbers,
    pub focus_magic: FocusNumbers,
    pub blood_lust_percent: i32,
    pub enlightenment_hero_xp: u32,
    pub doomsday_min_squares: u32,
    pub doomsday_square_spread: u32,
    pub doomsday_unrest: i32,
    pub doomsday_shrink: i32,
    pub werewolves: Id<UnitDef>,
    #[serde(default)]
    pub lycanthropy_clears: LycanthropyClears,
    pub black_wind_modifier: i32,
    pub unsummoning_modifier: i32,
    /// The save of each unit against a divine judgement.
    #[serde(default)]
    pub judgement_modifier: i32,
    pub unsummoning_strikes_own: bool,
    pub drain_rolls: u32,
    pub drain_die: u32,
    pub earthquake_building_percent: u32,
    pub earthquake_unit_percent: u32,
    pub spell_lock_difficulty: u32,
    pub suppress_magic_strength: u32,
    pub consecration_realms: Vec<Realm>,
    pub city_walls: Id<BuildingDef>,
    pub nightshade_strength: u32,
    pub earth_lore_width: u32,
    pub earth_lore_height: u32,
    pub enchant_road_radius: u32,
    pub floating_island: Id<UnitDef>,
    pub evil_omens_realms: Vec<Realm>,
    pub natures_wrath_realms: Vec<Realm>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SettingTargets {
    pub alchemy_retort: Id<RetortDef>,
    pub myrran_retort: Id<RetortDef>,
    /// The price of Alchemy in picks with the setting `adamant_alchemy`.
    pub adamant_alchemy_cost: u8,
    /// The price of Myrran in picks with the setting `two_pick_myrran`.
    pub cheap_myrran_cost: u8,
    pub trireme_unit: Id<UnitDef>,
    pub galley_unit: Id<UnitDef>,
    pub miners_guild: Id<BuildingDef>,
}

impl SettingTargets {
    /// The price in picks a setting of the game gives the retort instead of its own.
    pub fn set_price(
        &self,
        settings: &crate::settings::RuleSettings,
        retort: Id<RetortDef>,
    ) -> Option<u8> {
        if settings.adamant_alchemy && retort == self.alchemy_retort {
            return Some(self.adamant_alchemy_cost);
        }
        (settings.two_pick_myrran && retort == self.myrran_retort).then_some(self.cheap_myrran_cost)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct AbilityRules {
    pub mobility: Vec<(Id<AbilityDef>, u32)>,
    pub flying_movement_pct: u32,
    pub swimming_movement_pct: u32,
    pub stack_carriers: Vec<Id<AbilityDef>>,
    pub undead_immunities: Vec<Id<AbilityDef>>,
    pub magic_ranged: Vec<Id<AbilityDef>>,
    pub armsmaster: Id<AbilityDef>,
    pub super_armsmaster: Id<AbilityDef>,
    pub mutation: MutationRules,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct MutationRules {
    pub mutated: Id<AbilityDef>,
    pub armor_marker: Id<AbilityDef>,
    pub wings_marker: Id<AbilityDef>,
    pub breath_marker: Id<AbilityDef>,
    pub wings_ability: Id<AbilityDef>,
    pub breath_ability: Id<AbilityDef>,
    pub thrown_ability: Id<AbilityDef>,
    pub thrown_most: i32,
    pub armor_defense: i32,
    pub wings_moves: i32,
    pub breath_strength: i32,
    /// The global enchantment whose keeper's channels and warped creatures get every change.
    #[serde(default)]
    pub every_change_under: Option<SpellId>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ItemRules {
    pub base_cost: Vec<(ItemKind, u32)>,
    pub kind_defense: Vec<(ItemKind, i32)>,
    pub max_powers: usize,
    pub max_charges: u32,
    pub free_group: u8,
    pub enchant_max_power_cost: u32,
    pub transfer_mana: i32,
    pub random_value_base: u32,
    pub random_value_step: u32,
    pub random_value_steps: u32,
    pub random_max_power_cost: u32,
    pub enchant_random_powers: usize,
    pub many_random_powers: usize,
    pub other_random_powers: usize,
    pub many_power_kinds: Vec<ItemKind>,
    pub misc_plain_factor: u32,
    pub charge_cost_factor: u32,
    pub anvil_percent: u32,
    pub prefab_least_percent: u32,
    pub search_tries: u32,
    #[serde(default)]
    pub vials: Option<VialRules>,
    /// Where given, found items get any power by its `draws`, and prefab ones are only a part of them.
    #[serde(default)]
    pub rolled: Option<RolledItems>,
    /// Where given, making an item costs, and melting it is worth, not its value but this curve over it.
    #[serde(default)]
    pub worth_curve: Option<WorthCurve>,
}

/// What the powers and the first charge of an item cost, `v`: up to `turn` it is `low_percent` of v and v * v / `low_per`,
/// above it v and v * (v - `turn`) / `high_per`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorthCurve {
    pub low_percent: u32,
    pub low_per: u32,
    pub turn: u32,
    pub high_per: u32,
}

impl WorthCurve {
    pub fn of(&self, value: u32) -> u32 {
        let v = u64::from(value);
        let turn = u64::from(self.turn);
        let worth = if v <= turn {
            v * u64::from(self.low_percent) / 100 + v * v / u64::from(self.low_per.max(1))
        } else {
            v + v * (v - turn) / u64::from(self.high_per.max(1))
        };
        u32::try_from(worth).unwrap_or(u32::MAX)
    }
}

/// How an item for a value is drawn: powers one by one until it is worth at least `prefab_least_percent` of the value and
/// at most all of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RolledItems {
    /// How often an item is a prefab one, if there is one for the value.
    pub prefab_percent: u32,
    pub kinds: Vec<(ItemKind, u32)>,
    /// Below this value the first kind becomes the second.
    pub cheap_kind: Option<(u32, ItemKind, ItemKind)>,
    /// Turns before this one are early.
    pub early_until: u32,
    /// From this value on the first two powers (later: the first one) are drawn as a dear item's.
    pub dear_from: u32,
    /// From this value on the second one is too, later in the game.
    pub very_dear_from: u32,
    /// No prefab item with one of these is found early.
    pub late_powers: Vec<Id<ItemPowerDef>>,
    /// Draws of a power for one item, and items thrown away.
    pub power_tries: u32,
    pub item_tries: u32,
}

/// Vials found in lairs, each of which teaches a hero one of these abilities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VialRules {
    pub icon: u16,
    pub cost: u32,
    pub teach: Vec<VialRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VialRow {
    pub ability: Id<AbilityDef>,
    /// The first and the last round it is found in.
    #[serde(default)]
    pub from_round: Option<u32>,
    #[serde(default)]
    pub until_round: Option<u32>,
    /// What a hero must have to learn it.
    #[serde(default)]
    pub needs: Vec<VialNeed>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VialNeed {
    Ammo,
    Mana,
    MagicShots,
    NoMagicShots,
}

impl WizardRules {
    pub fn hero_mana(&self, skill: i32, level: i32, mana_base: i32) -> i32 {
        if skill <= 0 {
            return 0;
        }
        let of_skill = (skill + self.hero_mana_skill_add)
            * (level + self.hero_mana_level_add)
            * self.hero_mana_percent
            / 100;
        (of_skill + mana_base).max(0)
    }
}

impl ItemRules {
    pub fn base_cost(&self, kind: ItemKind) -> u32 {
        self.base_cost
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(0, |&(_, c)| c)
    }

    pub fn kind_defense(&self, kind: ItemKind) -> i32 {
        self.kind_defense
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(0, |&(_, d)| d)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct WizardRules {
    pub start_tax_rate: u8,
    pub start_gold: i32,
    pub min_start_size: u32,
    #[serde(default)]
    pub start_food: Vec<u32>,
    #[serde(default)]
    pub start_ore_max: Option<u32>,
    /// How far the starting cities lie from each other, and from lairs and other cities: first the distance wished
    /// for, then the least that will do.
    pub start_apart: (u32, u32),
    pub start_clear: (u32, u32),
    pub mastery_gained_percent: i32,
    pub skill_per_book: i32,
    /// The skill a wizard starts with, where it is not so much for each book.
    #[serde(default)]
    pub skill_start: Option<SkillStart>,
    /// So many books take a point off the casting skill on the map.
    #[serde(default)]
    pub books_per_overland_skill_lost: Option<i32>,
    pub undead_upkeep_percent: i32,
    pub noble_hero_gold: i32,
    pub food_per_gold: i32,
    pub capital_figures: u32,
    pub capital_farmers: u32,
    pub start_spirit: Id<UnitDef>,
    pub start_ship: Id<UnitDef>,
    pub max_retorts: usize,
    pub max_chosen_retorts: usize,
    pub creation_picks: u8,
    pub cost_cuts_multiply: bool,
    pub research_slots: usize,
    pub resign_below_skill: i32,
    pub overland_cost_factor: i32,
    pub alchemy_percent: i32,
    pub evil_omens_percent: i32,
    pub book_steps_from: i32,
    pub book_step_percent: i32,
    /// The same for research: the books beyond so many each speed up research in their realm by so many percent; the
    /// numbers of the prices where not set.
    #[serde(default)]
    pub book_research: Option<(i32, i32)>,
    pub mastery_discount_books: i32,
    pub mastery_discount: i32,
    pub hero_mana_percent: i32,
    pub hero_mana_skill_add: i32,
    pub hero_mana_level_add: i32,
    pub fortress_half_per_book: i32,
    pub fortress_books_full: i32,
    pub fortress_half_per_extra_book: i32,
    /// Power of a fortress without books.
    #[serde(default)]
    pub fortress_flat: i32,
    /// Only so many percent of what the books and the base give, rounded down.
    #[serde(default)]
    pub fortress_percent: Option<u16>,
    /// Only the books of realms with at least so many count.
    #[serde(default)]
    pub fortress_realm_least: i32,
    /// Books beyond the first number, squared, give power, the second number of them one point.
    #[serde(default)]
    pub fortress_square: Option<(i32, i32)>,
    pub hero_fortress_share: i32,
    #[serde(default)]
    pub outlander: Option<Id<RetortDef>>,
}

/// The skill points a wizard starts with: the square of a base and the books of the realms with enough of them, and
/// a number for each other book.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SkillStart {
    pub base: i32,
    pub realm_books: i32,
    pub points_per_other_book: i32,
    /// Only so many percent of what is squared.
    #[serde(default)]
    pub root_percent: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct TradeRules {
    pub unit_level_percent: i32,
    pub spell_book_pct: i32,
    pub spell_book_cap: i32,
    pub item_free_slot_pct: i32,
    pub item_taken_slot_pct: i32,
    pub item_no_user_pct: i32,
    pub unit_at_war_pct: i32,
    #[serde(default)]
    pub gold_per_rating: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ForecastRules {
    pub bands_pct: [u32; 3],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct DiplomacyRules {
    pub land_size_from: Vec<u8>,
    pub subversion_penalty: i32,
    pub cities_per_land: i32,
    pub max_rounds: u8,
    pub pact_relation: i32,
    pub alliance_relation: i32,
    pub trespass_distance: i32,
    /// Units in a tower are no trespassers.
    #[serde(default)]
    pub trespass_spares_towers: bool,
    pub trespass_warnings: u8,
    pub trade_cap_percent: i32,
    pub trade_pact_cap_percent: i32,
    pub trade_pact_percent: i32,
    pub research_pact_percent: i32,
    pub research_pact_book_percent: i32,
    /// See ReMoM `DIPLOMAC.c`, `Declare_Peace`.
    pub peace_turns: (u32, u32),
    pub threat_peace_turns: (u32, u32),
}

/// So much for each turn up to a turn; after it `base` and a random number below a random number below `bonus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemOfferValue {
    pub per_turn: u32,
    pub until_turn: u32,
    pub base: u32,
    pub bonus: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct OfferRules {
    /// The first turn mercenaries come; heroes and merchants have their own.
    pub first_turn: u32,
    #[serde(default)]
    pub hero_first_turn: u32,
    #[serde(default)]
    pub item_first_turn: u32,
    /// What a merchant's item may cost, where it goes by the turn.
    #[serde(default)]
    pub item_value: Option<ItemOfferValue>,
    #[serde(default)]
    pub unknown_hero_reject_percent: u32,
    /// What the merchant's chance is out of; 0 means a hundred.
    #[serde(default)]
    pub item_out_of: u32,
    /// The computer's bonus to the chance of mercenaries counts under their cap, not over it.
    #[serde(default)]
    pub bonus_before_cap: bool,
    /// No hero calls on a wizard with this many; 0 means no limit.
    #[serde(default)]
    pub hero_most: u32,
    /// A hero who asks more than the purse holds does not call, and waits a level higher, up to this level.
    #[serde(default)]
    pub unpaid_hero_waits_to_level: Option<u32>,
    /// A company too dear for the purse comes with as many as it pays for.
    #[serde(default)]
    pub mercenaries_to_purse: bool,
    pub max_chance: i32,
    pub ai_bonus: i32,
    pub item_price_markup: u32,
    pub item_chance: OfferChance,
    pub mercenary_chance: OfferChance,
    pub hero_chance: OfferChance,
    pub hero_one_in: Vec<u32>,
    pub hero_fame_weight: u32,
    pub mercenary_level_from: Vec<i32>,
    pub mercenary_count_from: Vec<i32>,
    pub mercenary_price_percent: i32,
    pub mercenary_level_percent: i32,
    pub hero_level_percent: i32,
    pub hero_fame_base: i32,
    pub hero_fame_per: i32,
    pub hero_tries: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct OfferChance {
    pub base: i32,
    /// What fame counts for before it is divided; 0 means once.
    #[serde(default)]
    pub fame_times: i32,
    pub fame_per: i32,
    #[serde(default)]
    pub max: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SceneryRules {
    pub forest_trees_percent: u32,
    pub mountain_rocks_percent: u32,
    /// Lands whose fields are laid out by these rows and not as the original does.
    #[serde(default)]
    pub lands: Vec<super::battle_ground::LandScenery>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct OutpostRules {
    pub start_tens: u32,
    pub city_tens: u32,
    pub raceless_growth: i32,
    pub spell_growth: Vec<(Id<SpellDef>, i32)>,
    /// People a turn, for outposts that grow steadily.
    #[serde(default)]
    pub spell_people: Vec<(Id<SpellDef>, i32)>,
    pub shrink_percent: i32,
    pub curse_shrink: Vec<(Id<SpellDef>, i32)>,
    pub gain_die: u32,
    pub loss_die: u32,
    #[serde(default)]
    pub steady: Option<SteadyOutpost>,
    /// Those of the game's score options, no part of the file.
    #[serde(skip)]
    pub race_land: Vec<crate::settings::score_option::RaceLand>,
    #[serde(default)]
    pub buildings: Vec<Id<BuildingDef>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SteadyOutpost {
    pub extra_size: i32,
    pub factor: i32,
    pub shrink_from: i32,
    pub shrink_tens: u32,
    /// The lower the roll that made it shrink, the more it loses: the chance over the roll, times the growth rate.
    #[serde(default)]
    pub shrink_by_roll: bool,
    /// The least people a turn for an outpost that is not a human's, before minerals and curses.
    #[serde(default)]
    pub least_people: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct DamageChance {
    pub base: i32,
    pub per_damage: i32,
    pub most: i32,
}

impl DamageChance {
    pub fn percent(self, damage: i32) -> i32 {
        (damage * self.per_damage + self.base).min(self.most)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct HousingFormula {
    pub scale: u32,
    pub offset: u32,
    pub divisor: u32,
    pub full: u32,
    pub full_divisor: u32,
    pub floor: u32,
}

impl HousingFormula {
    pub fn tens(&self, land: u32, race_tens: i32, figures: u32, workers: u32) -> i32 {
        if figures == 0 {
            return 0;
        }
        let room = (i64::from(land) + i64::from(race_tens) - i64::from(self.offset)).max(0);
        let base = room * i64::from(self.scale) / i64::from(self.divisor.max(1));
        let young = i64::from(self.full.saturating_sub(figures));
        let people = (base * young / i64::from(self.full_divisor.max(1))).max(self.floor.into());
        (people * i64::from(workers) / i64::from(figures) / 10) as i32
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DistancePenalty {
    pub cap: i32,
    pub banished: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VolcanoProduction {
    pub owner: i32,
    pub other: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HungryRecruits {
    /// Short is less food than this for each citizen.
    pub food_per_citizen: u32,
    pub gifts: Vec<UnitGift>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CityRules {
    /// Units that hold a city take up the weapons it makes, if those are better than their own.
    #[serde(default)]
    pub arms_victors: bool,
    /// Those of the game's score options (`World::option_rules`), no part of the file.
    #[serde(skip)]
    pub fortress_gifts: Vec<crate::settings::score_option::FortressGift>,
    /// A city works the squares up to so far away, without the corners.
    pub area_radius: u32,
    pub sight: HalfInt,
    pub farmer_food: HalfInt,
    pub worker_production: HalfInt,
    /// The share of a city's research that is gold while its wizard researches nothing.
    #[serde(default)]
    pub idle_research_gold_percent: i32,
    /// Each neighbouring square with an enemy's units takes one share in this many of a city's
    /// food and gold, and of the production its land adds.
    #[serde(default)]
    pub siege_squares: Option<u32>,
    /// What a unit gets that is trained while its city's food is short.
    #[serde(default)]
    pub hungry_recruits: Option<HungryRecruits>,
    /// A machine or a ship is of the race of the city that trained it.
    #[serde(default)]
    pub generic_units_take_race: bool,
    #[serde(default)]
    pub polar_rows: u32,
    #[serde(default)]
    pub miners_guild_half_ore: bool,
    pub buy_factor: [u32; 3],
    pub sale_divisor: u32,
    pub walls_sale_divisor: u32,
    pub unit_cost_floor_percent: i32,
    pub unit_cost_floor_ai_percent: i32,
    pub unit_cost_least_percent: i32,
    pub settler_cut_per_city_percent: i32,
    #[serde(default)]
    pub distance_penalty: Option<DistancePenalty>,
    #[serde(default)]
    pub admin_skill: Option<AdminSkill>,
    #[serde(default)]
    pub volcano_production: Option<VolcanoProduction>,
    pub housing_one_citizen: i32,
    pub housing_formula: Option<HousingFormula>,
    pub food_buildings_raise_size: bool,
    /// Overfarming and housing go by the greatest size of the city, not by the food of its land alone.
    #[serde(default)]
    pub by_full_size: bool,
    /// What a race adds to trade comes on top of what the citizens allow.
    #[serde(default)]
    pub race_trade_over_cap: bool,
    /// Each thing that adds a percent to growth works on what the others left, instead of on the same number.
    #[serde(default)]
    pub growth_percents_multiply: bool,
    pub shore_trade: i32,
    pub river_trade: i32,
    pub river_mouth_trade: i32,
    pub river_mouth_food: HalfInt,
    pub police_per_rebel: i32,
    pub starve_tens: i64,
    pub pestilence_die: u32,
    pub citizen_toll: DamageChance,
    pub building_toll: DamageChance,
    pub razing_loot_percent: u32,
    pub razing_fame_percent: i32,
    #[serde(default)]
    pub keep_surplus: bool,
    pub kept_fame_less: i32,
    pub heal_field: u32,
    pub heal_city: u32,
    pub heal_healer: u32,
    pub sunk_hero_lands_percent: u32,
    pub sunk_unit_lands_percent: u32,
    pub neutral: NeutralCityRules,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct NeutralCityRules {
    pub base: u32,
    pub die: u32,
    pub big_from_difficulty: u32,
    pub big_chance_die: u32,
    pub big_die: u32,
    pub citizens_per_defender: u32,
    #[serde(default)]
    pub big_base: u32,
    #[serde(default)]
    pub big_level_bonus: u32,
    /// The rank from which `big_level_bonus` is not given; 0: always given.
    #[serde(default)]
    pub big_level_bonus_below: u32,
    #[serde(default)]
    pub big_bonus: u32,
    #[serde(default)]
    pub big_bonus_below: u32,
    #[serde(default)]
    pub garrison: NeutralGarrison,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub enum NeutralGarrison {
    #[default]
    PerCitizens,
    OneKind {
        min: u32,
        max: u32,
    },
    Halves {
        max: u32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct PlainWizard {
    pub books: Vec<(Realm, u8)>,
    pub retorts: Vec<Id<RetortDef>>,
}

/// The numbers of the map generator and of where a new game puts things.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct MapRules {
    /// A river rises above that height (of 255).
    pub river_source_height: i32,
    pub squares_per_lake: u32,
    /// Water inside the land up to that many squares counts as a lake in a world without them.
    pub lake_most_squares: usize,
    pub start_road_range: u32,
    pub shares: LandShares,
    /// Percent of the way from the equator to a pole where deserts gather, and how strongly (in tenths).
    pub desert_belt: i32,
    pub desert_pull: i32,
    pub land_lattice: u32,
    pub tundra_reach: u32,
    pub tower_spacing: u32,
    pub node_spacing: u32,
    pub site_spacing: u32,
    /// Rows at the poles without towers and nodes, sites, and neutral cities.
    pub pole_margin: u32,
    pub site_margin: u32,
    pub city_margin: u32,
    pub node_aura_reach: i32,
    pub neutral_city_least_size: u32,
    pub neutral_city_clearance: Clearance,
    /// Of the original's own generator, which knows no clearance between cities.
    pub original_city_clearance: Clearance,
    /// A wizard's island has at least this much land, and this much of it around the city.
    pub start_land: u32,
    pub start_land_near: u32,
}

/// Of a thousand squares of land; the rest is grassland.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct LandShares {
    pub mountain: u32,
    pub hill: u32,
    pub desert: u32,
    pub swamp: u32,
    pub forest: u32,
}

impl LandShares {
    pub fn total(&self) -> u32 {
        self.mountain + self.hill + self.desert + self.swamp + self.forest
    }
}

/// The least range of a neutral city from what is there before it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Clearance {
    pub fortress: u32,
    pub site: u32,
    #[serde(default)]
    pub city: u32,
}

/// The numbers of the city auto-builder (`docs/game-flow.md` 6.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct AutoBuildRules {
    pub primary_percent: u8,
    pub secondary_percent: u8,
    pub gold_floor: i32,
    pub rival_range: u32,
    pub near_limit: u32,
    pub settle_radius: u32,
    pub max_sites: u32,
    pub max_settlers_wanted: u32,
    pub cheap_unit_percent: u32,
    pub engineer_percent: u8,
    pub cities_per_engineer: u32,
    pub cities_per_engineer_exploring: u32,
    pub cities_per_transport: u32,
    /// As a ratio, `(1, 3)` for a third.
    pub roll_cutoff: (u8, u8),
    pub roll_sharpness: i32,
}

/// A score that counts nothing the wizard has: `base`, times the size of the world, the level of difficulty and the options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct FlatScore {
    pub base: i32,
    /// The squares of both planes that count once.
    pub squares: u32,
    /// Who loses keeps a percent for each so many turns played, and at most `lost_most`.
    pub lost_turns_per_percent: u32,
    pub lost_most: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ScoreRules {
    pub townsfolk_per_point: u32,
    pub conquest: i32,
    pub fame_points: i32,
    pub mastery: i32,
    pub time_from: i32,
    pub time_per_turn: i32,
    /// The score the hall of fame shows as 100%.
    pub best_possible: i32,
    #[serde(default)]
    pub flat: Option<FlatScore>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct EventRules {
    pub pressure_die: u32,
    /// No event is drawn before this turn; the pressure builds up all the same.
    #[serde(default)]
    pub first_turn: u32,
    pub draw_tries: u32,
    pub good_weight_from: i32,
    pub weight_most: i32,
    pub end_die: u32,
    pub end_after: u32,
    pub world_end_less: u32,
    pub piracy_min_gold: i32,
    pub pirates_base: i32,
    pub pirates_die: u32,
    pub donation_base: i32,
    pub donation_die: u32,
    pub donation_step: i32,
    pub plague_die: u32,
    pub plague_least: u32,
    /// The battlefield spell the defenders of a city with the plague fight under.
    #[serde(default)]
    pub plague_siege_spell: Option<Id<SpellDef>>,
    pub table: Vec<crate::rules::event::EventRow>,
    #[serde(default)]
    pub donation_per_turn: bool,
    #[serde(default)]
    pub rebellion_held_on_tie: bool,
    #[serde(default)]
    pub gift_value: u32,
    #[serde(default)]
    pub gift_any_item: bool,
    #[serde(default)]
    pub flux_cost_cut: i32,
    #[serde(default)]
    pub stroke_mastery_research: i32,
    #[serde(default)]
    pub good_moon_enchantment_cut: i32,
    #[serde(default)]
    pub moon_gain_percent: i32,
    #[serde(default)]
    pub moon_loss_percent: i32,
    #[serde(default)]
    pub bad_moon_resistance: i32,
    #[serde(default)]
    pub nature_creature_bonus: i32,
    #[serde(default)]
    pub chaos_damage_percent: i32,
    #[serde(default)]
    pub sorcery_skill_times: i32,
    /// A conjunction doubles the nodes of its realm and halves those of the two others.
    pub conjunction_changes_nodes: bool,
    /// From how many turns on an event may end, and by how many percent more with each turn; `end_die` where not set.
    #[serde(default)]
    pub end_chance: Option<(u32, u32)>,
    #[serde(default)]
    pub running: Vec<RunningEvent>,
    /// What a Monster Invasion brings; none: it cannot happen.
    #[serde(default)]
    pub invasion: Option<InvasionRules>,
    /// What comes with an island from the sea; none: it cannot happen.
    #[serde(default)]
    pub island: Option<IslandRules>,
}

/// One creature appears in stacks on the free land near the wizards' cities.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvasionRules {
    /// The creature costs a guard's price of at most (turn - `turns_less`) * `cost_per_turn`, and at least one part in
    /// `least_part` of that.
    pub turns_less: i32,
    pub cost_per_turn: i32,
    pub least_part: i32,
    /// How far from a wizard's city.
    pub squares: u32,
    /// Each square rolls this die once for a stack.
    pub out_of: u32,
    pub stacks: Vec<InvasionStack>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvasionStack {
    pub chance: u32,
    pub size: crate::rules::lair::Roll,
}

/// Mountains around a volcano, with guarded sites on them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IslandRules {
    /// Squares of land, then of sea, on each side of the volcano; all of it must be sea before.
    pub land: i32,
    pub sea: i32,
    pub site: crate::map::FeatureId,
    pub sites: u32,
    pub guards: crate::rules::lair::Roll,
    pub guard_realms: crate::rules::lair::RealmWeights,
    /// What the first site holds; each other holds one of `hoards`.
    pub first_hoard: IslandHoard,
    pub hoards: Vec<IslandHoard>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IslandHoard {
    #[serde(default)]
    pub mana: Option<crate::rules::lair::Roll>,
    /// The rarity of its spell, 0 for none.
    #[serde(default)]
    pub spell: u8,
    /// The worth of each item.
    #[serde(default)]
    pub items: Vec<crate::rules::lair::Roll>,
}

/// What holds while an event lasts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunningEvent {
    pub event: crate::rules::event::EventKind,
    /// For every unit of these in a battle, of any side; the moves also on the map. Attacks only grow where there is one.
    #[serde(default)]
    pub units: Option<EventUnits>,
    /// Percent added to these yields of every city.
    #[serde(default)]
    pub city_percent: Vec<(Stat, i32)>,
    /// How many times over power turns into mana, research and skill; none for once.
    #[serde(default)]
    pub mana_times: Option<i32>,
    #[serde(default)]
    pub research_times: Option<i32>,
    #[serde(default)]
    pub skill_times: Option<i32>,
    /// Added to how hard every wizard's spells are to dispel.
    #[serde(default)]
    pub dispel_resist_percent: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventUnits {
    /// Summoned creatures, or everyone else.
    pub creatures: bool,
    pub gives: Vec<(Stat, i32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventSky {
    pub resistance_loss: i32,
    pub creature_bonus: i32,
    pub damage_percent: i32,
    pub cost_cut: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct NodeRules {
    pub rival_guarded_meld_percent: u32,
    pub warped_power: i32,
    pub node_power_step: u32,
    pub start_power: [(u8, u8); 2],
    #[serde(default)]
    pub power_add: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct WorkRules {
    pub road_turns: Vec<(crate::map::TerrainClass, u8)>,
    pub bridge_turns: u8,
    /// Turns for a road on a river, whatever the land; else the land's and `bridge_turns`.
    #[serde(default)]
    pub river_turns: Option<u8>,
    pub endurance: Id<SpellDef>,
    pub endurance_construction: u32,
    pub purify_turns: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ThreatRules {
    pub monster_first_turn: u32,
    pub raider_limit: u32,
    pub rampage_damage: u32,
    pub cheapest_monster: i32,
    pub spared_realms: Vec<Realm>,
    pub monster_setting_from_difficulty: u8,
    pub monster_clock_base: u32,
    pub monster_clock_step: u32,
    pub monster_budget_turns: u32,
    pub ai_land_budget_percent: i32,
    pub ruins_die: u32,
    pub ruin_guard_kinds: usize,
    pub no_raider_monster_clock: u32,
    pub fortress_raiders: (u32, u32),
    pub myrror_raider_until: u32,
    pub myrror_raider_divisor: u32,
    pub raider_level_from: Vec<u32>,
    pub revolting_raiders: RevoltingRaiders,
    pub monsters_gone_wild: MonstersGoneWild,
    #[serde(default)]
    pub sea_raid: SeaRaidRules,
    #[serde(default)]
    pub clocks: ClockRules,
}

/// Raids of the setting `revolting_raiders`. Myrror has no smaller ones.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RevoltingRaiders {
    pub more: u32,
    /// Until this turn a party has only its part of the turns.
    pub ramp_turns: u32,
    /// Where the clock starts again after a raid.
    pub clock_from: u32,
}

/// Monsters of the setting `monsters_gone_wild`. Their clock keeps its count until the first turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct MonstersGoneWild {
    pub first_turn: u32,
    /// In place of `monster_budget_turns`, `ai_land_budget_percent` and `cheapest_monster`.
    pub budget_turns: u32,
    pub ai_land_budget_percent: i32,
    pub cheapest_monster: i32,
    pub budget_percent: i32,
}

/// `flat + (turn * turn_percent / 100 - turn_less) * rank * rank_percent / 100`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MonsterCap {
    pub flat: i32,
    pub turn_percent: i32,
    pub turn_less: i32,
    pub rank_percent: i32,
}

impl MonsterCap {
    pub fn at(&self, turn: u32, rank: u32, more_percent: i16) -> i32 {
        let grown =
            i64::from(self.turn_percent) * i64::from(turn) - i64::from(self.turn_less) * 100;
        let cap =
            i64::from(self.flat) * 10_000 + grown * i64::from(rank) * i64::from(self.rank_percent);
        let cap = cap * (100 + i64::from(more_percent)) / 1_000_000;
        i32::try_from(cap.max(0)).unwrap_or(i32::MAX)
    }
}

/// What a node sends out against the others for a wizard friend of the wild.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeParty {
    /// The chance each turn is one in so many.
    pub one_in: u32,
    /// Only a node with a city of another within so many squares stirs.
    pub city_within: u32,
    /// As `monster_budget`.
    pub budget: (i32, i32, i32),
    /// The rank counts so much more in `monster_cap`.
    pub cap_rank_plus: u32,
    /// The share of the budget and of the cap that is used.
    pub share: (i32, i32),
}

/// Goes off at `limit / (cities + cities_plus)`, for a computer wizard at `computer_times` that, when at least
/// `lairs_least` lairs lie within `near` squares of a city of the wizard's on the same land.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WizardClock {
    pub limit: u32,
    pub computer_times: u32,
    pub cities_plus: u32,
    pub near: u32,
    pub lairs_least: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ClockRules {
    #[serde(default)]
    pub monster_roll: Option<(u32, i32)>,
    #[serde(default)]
    pub monster_limit_over_players: Option<u32>,
    /// Every wizard has a clock of monsters of its own, in place of the one for all.
    #[serde(default)]
    pub monster_clock_each: Option<WizardClock>,
    #[serde(default)]
    pub monster_first_turn: Option<u32>,
    #[serde(default)]
    pub raider_first_turn: u32,
    #[serde(default)]
    pub clocks_keep_count: bool,
    #[serde(default)]
    pub monster_lairs_over: u32,
    #[serde(default)]
    pub monster_budget: Option<(i32, i32, i32)>,
    /// How much of the turn counts in `monster_budget`, in percent; none: all of it.
    #[serde(default)]
    pub monster_budget_turn_percent: Option<i32>,
    /// The least a party of `monster_budget` may cost.
    #[serde(default)]
    pub monster_budget_least: i32,
    /// The most a single monster may cost.
    #[serde(default)]
    pub monster_cap: Option<MonsterCap>,
    /// The parties of `Wild`; none: `node_raid_percent` and the parties of lairs.
    #[serde(default)]
    pub node_party: Option<NodeParty>,
    #[serde(default)]
    pub raider_ramp_turns: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SeaRaidRules {
    pub chance_percent: u32,
    pub ships: Vec<(u32, Id<UnitDef>)>,
    pub parties: Vec<(u32, u32, u32, usize)>,
    pub coast_rolls: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CastingRange {
    pub at_fortress: i32,
    pub base: i32,
    pub step: i32,
    pub beyond: Vec<u32>,
    pub far: u32,
    #[serde(default)]
    pub values: Vec<i32>,
    #[serde(default)]
    pub banished: Option<(i32, i32)>,
}

macro_rules! impl_numbered_def {
    ($($t:ty),* $(,)?) => {
        $(impl Def for $t {
            fn id(&self) -> &str {
                &self.id
            }

            fn num(&self) -> u16 {
                self.num
            }
        })*
    };
}

impl Def for RealmDef {
    fn id(&self) -> &str {
        self.realm.alias()
    }

    fn num(&self) -> u16 {
        self.realm.num()
    }
}

impl_numbered_def!(ItemDef, ItemPowerDef, LevelPathDef, WizardDef, RetortDef);

impl Def for UnitDef {
    fn id(&self) -> &str {
        &self.id
    }

    fn num(&self) -> u16 {
        self.num
    }
}

impl Def for RaceDef {
    fn id(&self) -> &str {
        &self.id
    }

    fn num(&self) -> u16 {
        self.num
    }
}

impl Def for AbilityDef {
    fn id(&self) -> &str {
        &self.id
    }

    fn num(&self) -> u16 {
        self.num
    }
}

impl BuildingDef {
    pub fn buildable_by(&self, race: super::RaceId) -> bool {
        self.races.contains(&race)
    }
}

impl Rules {
    /// Whether a race starts and has independent cities on a plane. Where a mod leaves a plane no race of its own,
    /// those of the other plane live there too.
    pub fn race_lives_on(&self, race: &RaceDef, myrror: bool) -> bool {
        race.myrror == myrror || self.races.defs().iter().all(|r| r.myrror != myrror)
    }

    pub fn buildings_tagged(&self, tag: BuildingTag) -> Vec<BuildingId> {
        self.buildings
            .iter()
            .filter(|(_, d)| d.tags.contains(&tag))
            .map(|(b, _)| b)
            .collect()
    }

    pub fn xp_level(&self, unit: &UnitDef, xp: u32) -> usize {
        self.xp_level_on(unit.level_path, xp)
    }

    pub fn xp_level_on(&self, path: Option<super::Id<super::LevelPathDef>>, xp: u32) -> usize {
        path.map(|p| self.level_paths.get(p)).map_or(0, |path| {
            path.levels.iter().rposition(|l| l.xp <= xp).unwrap_or(0)
        })
    }

    pub fn combat_rating(&self, unit: &UnitDef, level: usize) -> Option<f32> {
        let levels = self.worth.get(usize::from(unit.num))?;
        levels.get(level).or_else(|| levels.last()).copied()
    }

    pub fn scan_sight_unmodified(&self) -> bool {
        let mut text = format!(
            "{:?}{:?}{:?}{:?}{:?}{:?}{:?}{:?}{:?}{:?}{:?}{:?}",
            self.config,
            self.races,
            self.abilities,
            self.buildings,
            self.realms,
            self.spells,
            self.items,
            self.item_powers,
            self.level_paths,
            self.wizards,
            self.retorts,
            self.hero_templates,
        );
        for (_, unit) in self.units.iter() {
            text.push_str(&format!("{:?}{:?}", unit.abilities, unit.hero));
        }
        // Names and descriptions are no rows: an ability that tells of "True Sight" changes no sight.
        let text = without_quoted(&text);
        !text.match_indices("Sight").any(|(at, _)| {
            !text[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric())
        })
    }

    pub fn scan_reforms(&self) -> Vec<super::SpellId> {
        let spells = self.spells.iter();
        spells.filter(|(_, d)| d.reform).map(|(s, _)| s).collect()
    }

    pub fn scan_unit_reforms(&self) -> Vec<super::SpellId> {
        let aimed = |s: &super::SpellId| super::standing::is_aimed_at_units(self.spells.get(*s));
        self.scan_reforms().into_iter().filter(aimed).collect()
    }

    /// Whether the spell is one of `unit_reforms`, which are in the order of their numbers.
    pub fn is_unit_reform(&self, spell: super::SpellId) -> bool {
        self.unit_reforms.binary_search(&spell).is_ok()
    }

    /// The path of the first of the unit's enchantments that makes it sentient.
    pub fn sentient_path(
        &self,
        enchantments: impl IntoIterator<Item = super::SpellId>,
    ) -> Option<Id<LevelPathDef>> {
        let mut spells = enchantments.into_iter();
        spells.find_map(|s| self.spells.try_get(s)?.sentient)
    }

    /// The flags of a unit are those of its abilities.
    pub fn resolve_flags(&mut self) {
        let nums = self.units.iter().map(|(id, _)| id.num());
        let nums: Vec<u16> = nums.chain(self.units.off_nums()).collect();
        for num in nums {
            let abilities = self.units.by_num(num).map(|u| u.abilities.clone());
            let flags = self.flags_of(&abilities.unwrap_or_default());
            if let Some(unit) = self.units.by_num_mut(num) {
                unit.flags = flags;
            }
        }
    }

    pub fn flags_of(&self, abilities: &[Ability]) -> UnitFlags {
        let mut flags = UnitFlags::NONE;
        for def in abilities.iter().filter_map(|&a| self.abilities.try_get(a)) {
            for &flag in &def.flags {
                flags.insert(flag);
            }
        }
        flags
    }

    pub fn regenerates(&self, abilities: &[Ability], undead: bool) -> bool {
        let mut defs = abilities.iter().filter_map(|&a| self.abilities.try_get(a));
        defs.any(|d| d.flags.contains(&UnitFlag::Regenerates) && !(undead && d.lost_by_raised))
    }

    pub fn resolve_worth(&mut self) {
        let mut worth: Vec<Vec<f32>> = Vec::new();
        for (_, unit) in self.units.iter() {
            let count = unit
                .level_path
                .and_then(|p| self.level_paths.try_get(p))
                .map_or(1, |p| p.level_count().max(1));
            let mut levels: Vec<f32> = (0..count)
                .map_while(|l| self.estimated_rating(unit, l))
                .collect();
            if unit.kind == UnitKind::Hero {
                for v in &mut levels {
                    *v *= self.estimate.hero_factor;
                }
            }
            let at = usize::from(unit.num);
            if worth.len() <= at {
                worth.resize(at + 1, Vec::new());
            }
            worth[at] = levels;
        }
        self.worth = worth;
    }

    pub fn unit_worth(&self, unit: &UnitDef, level: usize) -> f32 {
        self.combat_rating(unit, level).unwrap_or(0.0)
    }

    pub fn building_refused_to_race_itself(
        &self,
        building: &BuildingDef,
        race: super::RaceId,
    ) -> bool {
        !building.buildable_by(race)
            && building
                .requires
                .iter()
                .all(|&need| self.buildings.get(need).buildable_by(race))
    }
}

impl Def for BuildingDef {
    fn id(&self) -> &str {
        &self.id
    }

    fn num(&self) -> u16 {
        self.num
    }
}

impl SpellDef {
    pub fn is(&self, tag: SpellTag) -> bool {
        match tag {
            SpellTag::Enchantment => self.duration == Duration::Permanent,
            SpellTag::OnCity => {
                matches!(self.target, SpellTarget::OwnCity | SpellTarget::EnemyCity)
            }
            tag => self.tags.contains(&tag),
        }
    }

    /// The price of the spell on the map, before anything cuts it.
    pub fn overland_price(&self, config: &RulesConfig) -> u32 {
        if !self.overland_x5 {
            return self.cost;
        }
        let factor = self.overland_factor;
        self.cost * factor.unwrap_or(config.wizard.overland_cost_factor).max(0) as u32
    }

    /// A global enchantment: it stands for its wizard, on nothing.
    pub fn is_global(&self) -> bool {
        self.duration == Duration::Permanent && self.target == SpellTarget::None && !self.reform
    }

    pub fn is_on_unit(&self) -> bool {
        matches!(
            self.target,
            SpellTarget::OwnUnit | SpellTarget::EnemyUnit | SpellTarget::AnyUnit
        )
    }

    /// What the passive effects with a condition on the unit itself give one of this level and kind.
    pub fn unit_modifiers(
        &self,
        spell: SpellId,
        level: usize,
        kind: Option<UnitKind>,
    ) -> Vec<Modifier> {
        self.effects
            .iter()
            .filter(|r| r.when == Trigger::Passive)
            .filter(|r| match &r.condition {
                Condition::LevelAtLeast(least) => level >= *least,
                Condition::KindIs(k) => kind.is_some_and(|kind| kind.is(*k)),
                _ => false,
            })
            .filter_map(|r| match &r.effect {
                Effect::Modify {
                    stat,
                    op,
                    value,
                    types,
                } => Some(
                    Modifier::amount(*stat, *op, *value, Source::Spell(spell)).of_types(*types),
                ),
                _ => None,
            })
            .collect()
    }

    /// What the enchantment adds when it is cast in the battle.
    pub fn battle_modifiers(&self, spell: SpellId, level: usize) -> Vec<Modifier> {
        self.modifiers_where(spell, |c| c.holds_of_battle_cast(level))
    }

    /// What the enchantment adds when it is cast on the map, and not in a battle.
    pub fn map_modifiers(&self, spell: SpellId, level: usize) -> Vec<Modifier> {
        self.modifiers_where(spell, |c| c.holds_of_map_cast(level))
    }

    fn modifiers_where(&self, spell: SpellId, holds: impl Fn(&Condition) -> bool) -> Vec<Modifier> {
        let mine = self.effects.iter().filter(|r| holds(&r.condition));
        mine.filter_map(|r| match &r.effect {
            Effect::Modify {
                stat, op, value, ..
            } => Some(Modifier::amount(*stat, *op, *value, Source::Spell(spell))),
            _ => None,
        })
        .collect()
    }

    /// The abilities of the enchantment when it is cast in the battle.
    pub fn battle_grants(&self, level: usize) -> Vec<Ability> {
        let mine = self
            .effects
            .iter()
            .filter(|r| r.condition.holds_of_battle_cast(level));
        mine.filter_map(|r| match r.effect {
            Effect::GrantAbility(a) => Some(a),
            _ => None,
        })
        .collect()
    }

    /// `throws`: it has a thrown weapon and draws no bow.
    pub fn fit_to_arms(&self, mods: &mut Vec<Modifier>, melee: bool, shot: bool, throws: bool) {
        if self.arms_only {
            mods.retain(|m| match m.stat {
                Stat::Melee => melee,
                Stat::Ranged => shot,
                Stat::Thrown => throws,
                _ => true,
            });
        }
    }

    pub fn battle_target(&self) -> SpellTarget {
        let dispels = matches!(
            super::counter_effect::CounterEffect::of(self),
            Some((super::counter_effect::CounterEffect::Dispel, _))
        );
        if super::unit_effect::UnitEffect::Stasis.is_in(self) && self.target == SpellTarget::Tile {
            SpellTarget::EnemyUnit
        } else if dispels && self.target == SpellTarget::Tile {
            SpellTarget::Battlefield
        } else {
            self.target
        }
    }

    pub fn harmful_types(
        &self,
        death_exceptions: bool,
        magic_exceptions: bool,
    ) -> super::damage_type::DamageTypes {
        let mut types = self.harm_types;
        if self.death_immunity_exception && death_exceptions {
            types = types.without(super::damage_type::DamageType::Death);
        }
        if self.magic_immunity_exception && magic_exceptions {
            types = types.without(super::damage_type::DamageType::Magic);
        }
        types
    }
    pub fn bonuses_given_up_for(&self, newer: SpellId) -> Vec<Modifier> {
        if !self.not_with.contains(&newer) {
            return Vec::new();
        }
        self.effects
            .iter()
            .filter_map(|r| match (r.when, &r.condition, &r.effect) {
                (
                    Trigger::Passive,
                    Condition::Always,
                    Effect::Modify {
                        stat,
                        op: ModOp::Add,
                        value,
                        types,
                    },
                ) => Some(
                    Modifier::amount(
                        *stat,
                        ModOp::Add,
                        -*value,
                        Source::Spell(SpellId::new(self.num)),
                    )
                    .of_types(*types),
                ),
                _ => None,
            })
            .collect()
    }

    pub fn has_hook(&self, hook: &str) -> bool {
        self.hook_args(hook).is_some()
    }

    pub fn has_hook_arg(&self, hook: &str, arg: &str) -> bool {
        self.hook_args(hook)
            .is_some_and(|a| a.iter().any(|x| x == arg))
    }

    pub fn hook_args(&self, hook: &str) -> Option<&[String]> {
        self.effects.iter().find_map(|r| {
            r.effect
                .as_hook()
                .filter(|(n, _)| *n == hook)
                .map(|(_, a)| a)
        })
    }
}

impl Def for SpellDef {
    fn id(&self) -> &str {
        &self.id
    }

    fn num(&self) -> u16 {
        self.num
    }
}

/// Debug output without its quoted strings.
fn without_quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        match c {
            '\\' if quoted => {
                chars.next();
            }
            '"' => {
                quoted = !quoted;
                out.push(c);
            }
            _ if !quoted => out.push(c),
            _ => {}
        }
    }
    out
}

/// Not `Clone` on purpose, like the [`Content`](crate::content::Content) it is a part of.
#[derive(Debug, PartialEq, Default)]
pub struct Rules {
    pub config: RulesConfig,
    pub races: Registry<RaceDef>,
    pub units: Registry<UnitDef>,
    pub abilities: Registry<AbilityDef>,
    pub buildings: Registry<BuildingDef>,
    pub realms: Registry<RealmDef>,
    pub spells: Registry<SpellDef>,
    pub items: Registry<ItemDef>,
    pub item_powers: Registry<ItemPowerDef>,
    pub level_paths: Registry<LevelPathDef>,
    pub wizards: Registry<WizardDef>,
    pub retorts: Registry<RetortDef>,
    pub hero_templates: Vec<HeroTemplate>,
    pub estimate: super::unit_estimate::UnitEstimate,
    pub worth: Vec<Vec<f32>>,
    pub sight_unmodified: bool,
    /// The spells that are reforms, in the order of their numbers.
    pub reforms: Vec<super::SpellId>,
    /// Those of the reforms that do something to units.
    pub unit_reforms: Vec<super::SpellId>,
    pub degraded: Vec<crate::issue::ContentIssue>,
    pub battle: BattleRules,
    pub lairs: super::lair::LairRules,
}

impl Rules {
    /// A copy of all of it, for one that is then changed.
    pub fn copy_to_change(&self) -> Rules {
        let Rules {
            config,
            races,
            units,
            abilities,
            buildings,
            realms,
            spells,
            items,
            item_powers,
            level_paths,
            wizards,
            retorts,
            hero_templates,
            estimate,
            worth,
            sight_unmodified,
            reforms,
            unit_reforms,
            degraded,
            battle,
            lairs,
        } = self;
        Rules {
            config: config.clone(),
            races: races.clone(),
            units: units.clone(),
            abilities: abilities.clone(),
            buildings: buildings.clone(),
            realms: realms.clone(),
            spells: spells.clone(),
            items: items.clone(),
            item_powers: item_powers.clone(),
            level_paths: level_paths.clone(),
            wizards: wizards.clone(),
            retorts: retorts.clone(),
            hero_templates: hero_templates.clone(),
            estimate: estimate.clone(),
            worth: worth.clone(),
            sight_unmodified: *sight_unmodified,
            reforms: reforms.clone(),
            unit_reforms: unit_reforms.clone(),
            degraded: degraded.clone(),
            battle: battle.clone(),
            lairs: lairs.clone(),
        }
    }
}

impl RulesConfig {
    /// The month (0 is January) and the year of a turn; the first turn is turn 1.
    pub fn date(&self, turn: u32) -> (u32, u32) {
        let passed = turn.saturating_sub(1);
        (
            passed % self.months_per_year.max(1),
            self.first_year + passed / self.months_per_year.max(1),
        )
    }
}
