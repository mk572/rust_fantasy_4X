//! What the land a battle is fought on does to the fight (`battle.ron`, `ground`).

use serde::{Deserialize, Serialize};

use super::damage_type::DamageType;
use super::unit_flag::UnitFlag;
use super::{Ability, BattleGround, Realm, SpellId, UnitId};
use crate::map::TerrainClass;

/// The square of the map a battle is fought on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
#[serde(deny_unknown_fields)]
pub struct SiteLand {
    pub class: Option<TerrainClass>,
    pub volcano: bool,
    pub river: bool,
    pub corrupted: bool,
    pub city: bool,
    /// Ice Age holds the world.
    pub frozen: bool,
    /// The owner of the city there is the one who holds it.
    pub frozen_by_owner: bool,
    /// The climate setting of the world.
    pub climate: u8,
}

/// Which battles a rule is about. What is left out does not matter.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SiteIs {
    pub class: Vec<TerrainClass>,
    pub not_class: Vec<TerrainClass>,
    pub volcano: Option<bool>,
    pub river: Option<bool>,
    pub corrupted: Option<bool>,
    pub city: Option<bool>,
    pub frozen: Option<bool>,
    pub frozen_by_owner: Option<bool>,
    pub climate: Vec<u8>,
}

impl SiteIs {
    pub fn holds(&self, land: &SiteLand) -> bool {
        // A battle with no land under it is at sea.
        let class = land.class.unwrap_or(TerrainClass::Ocean);
        let is = |wanted: Option<bool>, has: bool| wanted.is_none_or(|w| w == has);
        (self.class.is_empty() || self.class.contains(&class))
            && !self.not_class.contains(&class)
            && is(self.volcano, land.volcano)
            && is(self.river, land.river)
            && is(self.corrupted, land.corrupted)
            && is(self.city, land.city)
            && is(self.frozen, land.frozen)
            && is(self.frozen_by_owner, land.frozen_by_owner)
            && (self.climate.is_empty() || self.climate.contains(&land.climate))
    }
}

/// What a square of the battlefield is turned into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, strum::EnumIter)]
pub enum Laid {
    /// Wet ground a walker sinks into.
    Bog,
    Rocks,
    Ice,
    /// Open ground under poisonous fumes.
    Fumes,
    /// Dead sand.
    Sand,
    /// A hole only flyers cross.
    Well,
    /// Ice too steep to climb or to fly over.
    Berg,
    /// A mountain, as steep.
    Peak,
}

impl Laid {
    /// Whether only units without a body can cross it.
    pub fn is_steep(self) -> bool {
        matches!(self, Laid::Berg | Laid::Peak)
    }
}

/// What may stand on a square of a field from the start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scenery {
    Woods,
    Rocks,
    Swamp,
    /// Mountains only units without a body can cross; none where the armies start, nor on the row between them.
    Peaks,
}

/// One step of laying out a field. A later one goes over an earlier one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum SceneryLay {
    /// Each square by itself.
    Squares { what: Scenery, percent: u32 },
    /// Blocks of squares. All of a field lie the same way.
    Blocks {
        /// None clears the squares.
        what: Option<Scenery>,
        /// The least and the most of them, on a field of `LandScenery::squares`.
        count: (u32, u32),
        /// The most is drawn first, up to so many more.
        #[serde(default)]
        count_more: u32,
        across: (u32, u32),
        along: (u32, u32),
        /// Each row of a block has a length of its own.
        #[serde(default)]
        ragged: bool,
        /// Of the squares of a block.
        percent: u32,
    },
}

/// How the field of a battle on these lands is laid out; without a step it is bare.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandScenery {
    pub class: Vec<TerrainClass>,
    /// The size of the field the counts of blocks are for: ours gets as many for its own size.
    pub squares: u32,
    pub lays: Vec<SceneryLay>,
}
/// As a battle begins, squares of the open field turn into something else.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundTurn {
    pub at: SiteIs,
    pub from: Vec<BattleGround>,
    /// None for open ground.
    pub to: Option<Laid>,
    pub percent: u32,
    #[serde(default)]
    pub spares: Spares,
}

/// The squares a change of the ground leaves alone, besides roads, walls and ships.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Spares {
    Nothing,
    /// The city, and the building of an open field.
    #[default]
    Site,
    /// Those, and where the two sides start.
    Start,
}

/// As the turn of a side begins, squares of the open field change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundShift {
    pub at: SiteIs,
    pub attacker_turn: bool,
    /// What was laid there; none for ground as it was.
    pub from: Option<Laid>,
    pub to: Option<Laid>,
    pub percent: u32,
}

/// Units with the ability or movement fight better on the ground they are at home on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HomeGround {
    pub flag: UnitFlag,
    pub on: Vec<BattleGround>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct HomeBonus {
    pub hit_percent: i32,
    pub block_percent: i32,
    pub defense: i32,
    /// Only for units that do not fly.
    pub on_foot: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Harm {
    /// Points that no defence stops, for the unit or for each of its figures.
    Points { points: i32, each_figure: bool },
    /// A roll of dice against the unit's defence.
    Blow {
        strength: i32,
        hit_percent_more: i32,
    },
    /// Points for a unit that fails its save.
    Rot { points: i32, modifier: i32 },
    /// It cannot leave until it finds a way out, a chance each turn.
    Lost { percent: u32, out_percent: u32 },
}

/// What a unit suffers that ends its side's turn on the ground.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroundHazard {
    pub at: SiteIs,
    pub laid: Option<Laid>,
    #[serde(default)]
    pub ground: Vec<BattleGround>,
    pub harm: Harm,
    /// A unit with any of these is not touched, nor one proof against any of `types`, of the realm or with the ability.
    #[serde(default)]
    pub spares: Vec<UnitFlag>,
    #[serde(default)]
    pub types: Vec<DamageType>,
    #[serde(default)]
    pub spares_realm: Option<Realm>,
    #[serde(default)]
    pub spares_abilities: Vec<Ability>,
}

/// Weather that may break over a battle, for both sides alike.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Storm {
    pub at: SiteIs,
    /// The spells and how many battles in a hundred have each: one roll for all of them.
    pub spells: Vec<(SpellId, u32)>,
}

/// Ground that mends the units born of it as their turn begins.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spring {
    pub units: Vec<UnitId>,
    /// The ammunition the ground fills up to.
    pub most_ammo: i32,
    /// The first that fits counts.
    pub on: Vec<SpringGround>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpringGround {
    pub ground: BattleGround,
    #[serde(default)]
    pub at: SiteIs,
    pub heals: i32,
    #[serde(default)]
    pub ammo: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct GroundRules {
    pub home: Vec<HomeGround>,
    /// Units of the race are at home there too.
    pub home_races: Vec<(crate::rules::RaceId, Vec<BattleGround>)>,
    pub home_units: Vec<(crate::rules::UnitId, Vec<BattleGround>)>,
    pub home_bonus: HomeBonus,
    /// What creatures have at home, whoever leads them.
    pub home_creatures: Option<HomeBonus>,
    /// Who has a bonus at home shoots so many percent better from such ground.
    pub vantage: Option<(BattleGround, i32)>,
    pub turns: Vec<GroundTurn>,
    pub shifts: Vec<GroundShift>,
    pub hazards: Vec<GroundHazard>,
    pub storms: Vec<Storm>,
    pub springs: Vec<Spring>,
}

/// What a retort does for its wizard's units in a battle beyond plain numbers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tactics {
    /// The defenders lose their first turn, but not those of a wizard with such tactics too, of a fortress or a
    /// guarded node, nor an army with a unit that brings more power than `power_warns_above` or is under one of
    /// `spells_warn`.
    pub surprises: bool,
    #[serde(default)]
    pub power_warns_above: Option<i32>,
    #[serde(default)]
    pub spells_warn: Vec<SpellId>,
    /// In place of the home bonus of others, and what a unit on its home ground has besides.
    pub home_bonus: HomeBonus,
    pub home_gives: Vec<UnitFlag>,
    /// A unit with the first has the second.
    pub gives: Vec<(UnitFlag, UnitFlag)>,
}

/// A curse the attackers of a city may come under as the battle begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum CurseKind {
    /// The enchantment, whatever it is.
    Spell(SpellId),
    /// One spell for a creature and another for the rest.
    ByKind {
        creature: SpellId,
        other: SpellId,
    },
    /// One part of the Warp Creature curse.
    WarpAttack,
    WarpDefense,
    WarpResistance,
    Stasis,
    /// Held fast for so many turns.
    Frozen(u32),
    /// Its ammunition is lost.
    NoAmmo,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiegeCurse {
    pub percent: u32,
    pub kind: CurseKind,
    #[serde(default)]
    pub spares_heroes: bool,
    /// A unit proof against all of these is spared.
    #[serde(default)]
    pub types: Vec<DamageType>,
    /// Only a unit with less resistance than this can get it.
    #[serde(default)]
    pub resistance_below: Option<i32>,
    #[serde(default)]
    pub only_flying: bool,
    /// Creatures of the realms are spared.
    #[serde(default)]
    pub spares_fantastic: bool,
    #[serde(default)]
    pub spares_abilities: Vec<crate::rules::Ability>,
    #[serde(default)]
    pub spares_races: Vec<crate::rules::RaceId>,
}

/// One roll for each attacker decides which curse it gets, if any, or one for all of them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiegeCurses {
    /// A unit proof against magic is spared all of them.
    pub magic_immune_spared: bool,
    #[serde(default)]
    pub one_roll: bool,
    pub curses: Vec<SiegeCurse>,
}

/// Battlefield and unit enchantments that come from outside the armies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnseenHelp {
    pub realm: Realm,
    /// At a node one of them, always the same; for the creatures of the realm each with its percent.
    pub fields: Vec<(u32, SpellId)>,
    /// One of them for each unit, by dice.
    pub gifts: Vec<SpellId>,
}

/// What the score options of a game change in its battles.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BattleOptions {
    /// Units without a wizard fight as if theirs had these.
    pub neutral_retorts: Vec<crate::rules::Id<crate::rules::RetortDef>>,
    /// Creatures without a wizard that do not regenerate have these abilities.
    pub neutral_creatures_heal: Vec<crate::rules::Ability>,
    /// These units have the ability, whoever leads them.
    pub unit_gifts: Vec<(crate::rules::UnitId, crate::rules::Ability)>,
    /// For every unit that meets the human's.
    pub against_human: Option<crate::rules::battle_number::StatBonus>,
    /// Each unit's resistance for the battle: so many percent of them have so much more or less.
    pub resistance_dice: Vec<(u32, i32)>,
    /// For those without a wizard who hold a node of the realm.
    pub node_help: Vec<UnseenHelp>,
    /// For the creatures of the realm without a wizard.
    pub creature_help: Vec<UnseenHelp>,
}

impl BattleOptions {
    pub fn add(&mut self, more: &BattleOptions) {
        self.neutral_retorts.extend(&more.neutral_retorts);
        self.neutral_creatures_heal
            .extend(&more.neutral_creatures_heal);
        self.unit_gifts.extend(&more.unit_gifts);
        self.against_human = more.against_human.or(self.against_human);
        self.resistance_dice.extend(&more.resistance_dice);
        self.node_help.extend(more.node_help.iter().cloned());
        self.creature_help
            .extend(more.creature_help.iter().cloned());
    }
}
