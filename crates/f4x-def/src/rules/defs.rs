//! Definition types: static content describing races, units, buildings, spells and
//! so on. Runtime state (damage taken, remaining duration) lives in ECS components.

use super::battle_number::{
    at_least_one, BattleSpellRules, FieldRules, FleeRules, LuckyRules, MovementRules, ToHitRules,
    TouchRules,
};
use super::combat_die::CombatDie;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::damage_type::DamageType;
use super::effects::{Condition, Effect, EffectRule, Trigger};
use super::ids::Id;
use super::registry::{Def, Registry};
use super::stats::{ModOp, Modifier, Source, Stat};
use super::{Ability, BuildingId, Realm, SpellId};
use crate::half_int::HalfInt;
use crate::map::TerrainClass;

/// A number for each plane.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaneWeight {
    pub arcanus: u32,
    pub myrror: u32,
}

/// What an ability gives its bearer in a battle fought on certain ground: on the sea, or on the
/// site of a node of a realm. It gives it when either ground fits. `effects` are passive: a
/// `Modify` changes a stat, a `GrantAbility` adds an ability for the fight.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroundGift {
    #[serde(default)]
    pub sea: bool,
    #[serde(default)]
    pub node: Option<Realm>,
    pub effects: Vec<EffectRule>,
}

/// The room a race's cities have beyond the land's and the terrain's: `percent` of it, at least `least`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RoomBonus {
    pub percent: u32,
    pub least: u32,
}

/// The food each farmer grows, for a race that names no value of its own (`RaceDef::farmer_food`;
/// halflings: 3). Fixed on purpose, no setting: the growth, the prices and the AI's plans are all
/// made for it, so another base would need a rework of the game, not a switch.
pub const FARMER_FOOD: HalfInt = HalfInt::from_int(2);
/// The production each worker makes, for a race that names no value of its own
/// (`RaceDef::worker_production`; dwarves and klackons: 3). Fixed on purpose, as [`FARMER_FOOD`].
pub const WORKER_PRODUCTION: HalfInt = HalfInt::from_int(2);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RaceDef {
    /// The race number, the id the game passes around (and the row of the racial unrest matrix).
    pub num: u16,
    /// The alias for human editing.
    pub id: String,
    /// The race's townsfolk topic in `help.ron` (an index).
    #[serde(default)]
    pub help: Option<u16>,
    /// Units cities of this race can build.
    pub units: Vec<Id<UnitDef>>,
    /// The two units a new wizard's capital starts with: the race's spearmen and its swordsmen
    /// (the swordsmen twice where the race has no spearmen).
    #[serde(default)]
    pub start_army: Vec<Id<UnitDef>>,
    /// Buildings cities of this race can build (besides race-neutral ones).
    pub buildings: Vec<Id<BuildingDef>>,
    /// What a neutral city of the race starts with: each building from the population given on.
    /// Empty: the buildings with `neutral_from`, as for every race.
    #[serde(default)]
    pub neutral_buildings: Vec<(u32, Id<BuildingDef>)>,
    /// Terrain the race's cities prefer; used by AI and map placement.
    #[serde(default)]
    pub home_terrain: Vec<TerrainClass>,
    /// How often the race is rolled for an independent city on each plane when the setting
    /// `mix_neutral_races` is on (every race has the same total across the two planes).
    #[serde(default)]
    pub neutral_weight: PlaneWeight,
    /// Applied to every city of the race.
    #[serde(default)]
    pub effects: Vec<EffectRule>,
    /// Food each farmer of the race grows; absent is the base, [`FARMER_FOOD`].
    #[serde(default)]
    pub farmer_food: Option<HalfInt>,
    /// Production per worker of the race, as an amount (2 is two, 1.5 one and a half); absent is
    /// the base, [`WORKER_PRODUCTION`].
    #[serde(default)]
    pub worker_production: Option<HalfInt>,
    /// Mana per citizen, as an amount (1 is one per citizen, 0.5 half).
    #[serde(default)]
    pub mana_per_citizen: HalfInt,
    /// Doubles the yield of mines, and the taxes unless `tax_percent` says otherwise.
    #[serde(default)]
    pub double_mining: bool,
    /// The taxes of the race's cities, in percent of the rate's; absent is 100, or 200 with
    /// `double_mining`.
    #[serde(default)]
    pub tax_percent: Option<i32>,
    /// Percent of its taxes the race's cities lose unless the owner's capital is of this race
    /// too (Warlord's Goblins: their tax avoidance).
    #[serde(default)]
    pub tax_cut_percent: i32,
    /// What the race's cities give the generic units they finish (task 1156).
    #[serde(default)]
    pub generic_gifts: Vec<GenericGift>,
    /// Research each citizen makes.
    #[serde(default)]
    pub research_per_citizen: i32,
    /// Extra percent of gold from trade.
    #[serde(default)]
    pub trade_percent: i32,
    /// Room the city's land has beyond its food, for each square of a terrain in its area, in
    /// eighths of a citizen.
    #[serde(default)]
    pub room_per_terrain: Vec<(crate::map::TerrainClass, u32)>,
    /// More room for the race's cities (Xuanyuan): a share of what the land and the race's terrain
    /// give, and at least so many citizens (`EcoMaxPop.CAS`).
    #[serde(default)]
    pub room_bonus: Option<RoomBonus>,
    /// Base chance (percent) per turn that an outpost of the race grows.
    pub outpost_growth: i32,
    /// Houses in the city picture: 0 standard, 1 tree houses, 2 mounds.
    #[serde(default)]
    pub house_type: u8,
    /// Neutral cities of this race stand on Myrror; the others on Arcanus.
    #[serde(default)]
    pub myrror: bool,
}

impl RaceDef {
    /// [`RaceDef::tax_percent`] less `tax_cut_percent` where the owner's capital is of another race.
    pub fn tax_percent_for(&self, home: bool) -> i32 {
        self.tax_percent() - if home { 0 } else { self.tax_cut_percent }
    }

    /// The taxes of the race's cities in percent of the rate's (`tax_percent`).
    pub fn tax_percent(&self) -> i32 {
        self.tax_percent
            .unwrap_or(if self.double_mining { 200 } else { 100 })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitKind {
    /// Trained by a city of its race.
    Normal,
    /// A normal unit that is a machine (catapult, steam cannon). Of no race, or one race's.
    Construct,
    /// A construct that sails.
    Ship,
    /// Hired or summoned individual with items and levels.
    Hero,
    /// Conjured by a spell; costs mana upkeep.
    Summoned,
    /// What a unit made undead counts as, in place of its own kind, for spell targets and for
    /// conditions on a unit's kind. No unit definition has it.
    Undead,
}

impl UnitKind {
    /// Whether a unit of this kind counts as `other`: a ship is a construct too, and a construct
    /// a normal unit.
    pub fn is(self, other: UnitKind) -> bool {
        self == other
            || matches!(
                (self, other),
                (UnitKind::Construct, UnitKind::Normal)
                    | (UnitKind::Ship, UnitKind::Construct | UnitKind::Normal)
            )
    }

    /// A normal unit, the constructs included.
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
    /// Food a turn: 1 is one food, 0.5 half a food, 1.5 one and a half, 0 eats nothing.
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

/// The kind of a hero, which decides what its three item slots take (`Hero_Slot_Types`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum HeroKind {
    /// Sword, armour, miscellaneous.
    Warrior,
    /// Bow, armour, miscellaneous.
    Bow,
    /// Sword or staff, armour, miscellaneous.
    SwordOrStaff,
    /// Staff, miscellaneous, miscellaneous.
    Mage,
}

/// What a hero's item slot takes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SlotKind {
    /// Sword, mace or axe.
    Sword,
    /// A bow, or what the sword slot takes.
    Bow,
    /// What the sword slot takes, or a staff or wand.
    SwordOrStaff,
    /// Staff or wand.
    Staff,
    /// Shields and mail.
    Armor,
    Misc,
}

impl HeroKind {
    /// The kinds of the hero's three slots.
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
    /// Whether an item of this kind may go in the slot (`ItemScrn.c`, `Move_Item`): an item
    /// fits the slot of its own type; the bow slot also takes the sword slot's items and the
    /// sword-or-staff slot those and the staff slot's.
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

/// Extra data for [`UnitKind::Hero`] units.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeroDef {
    /// Decides the hero's three item slots.
    pub kind: HeroKind,
    /// Gold to hire.
    pub hire_cost: u32,
    /// The three slots of a hero that the kind does not describe (Warlord's `EquipSlot1` to `3`: a hero with no weapon
    /// slot, two swords, no armour); the kind's slots when absent.
    #[serde(default)]
    pub slots: Option<[SlotKind; 3]>,
}

impl HeroDef {
    /// The kinds of the hero's three item slots.
    pub fn slots(&self) -> [SlotKind; 3] {
        self.slots.unwrap_or_else(|| self.kind.slots())
    }
}

/// What a hero is good at: a random pick needs the hero to be on every path it names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeroPath {
    Warrior,
    Mage,
    Leader,
}

/// What a random pick gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum PickGain {
    /// A hero ability, or its doubled form on a second draw.
    Ability(Id<AbilityDef>),
    /// One more casting skill.
    Skill,
}

/// One row of the draw of a hero's random abilities (`hero_picks` of `rules.ron`); every row is
/// as likely as another, and a row the hero cannot take is drawn again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickRow {
    pub gain: PickGain,
    /// The paths the hero needs all of.
    #[serde(default)]
    pub needs: Vec<HeroPath>,
    /// Only a unit with a magic ranged attack can take it.
    #[serde(default)]
    pub magic_ranged_only: bool,
    /// Only a unit with a missile ranged attack can take it (Powershot).
    #[serde(default)]
    pub missile_ranged_only: bool,
    /// A unit with this ability cannot take it.
    #[serde(default)]
    pub not_with: Option<Id<AbilityDef>>,
}

/// How a hero type starts in each wizard's game (`NewGame.c:_hero_premade_table`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeroTemplate {
    /// The hero's unit number.
    pub unit: super::UnitId,
    /// Abilities drawn at random for each wizard at the start of the game.
    pub picks: u32,
    pub paths: Vec<HeroPath>,
    /// Abilities every wizard's copy has: hero abilities of `abilities.ron` (the ones
    /// [`HeroAbilities::ids`](crate::hero::HeroAbilities::ids) can give).
    pub abilities: Vec<Id<AbilityDef>>,
    pub casting_skill: u32,
    /// Mana the hero has in battle on top of what its skill and level give
    /// (`WizardRules::hero_mana`), if it has any skill.
    #[serde(default)]
    pub mana_base: u32,
    /// The innate spells (ids in `spells.ron`), at most four.
    pub spells: Vec<Id<SpellDef>>,
    /// For the messages that name the hero (`docs/text.md`).
    #[serde(default)]
    pub gender: crate::text::Gender,
    /// Which draws can bring the hero: an offer or Summon Hero, Summon Champion, or only a spell of
    /// its own (Incarnation).
    pub class: HeroClass,
    /// The realms a wizard needs at least one book of to be offered or to summon the hero.
    #[serde(default)]
    pub books: Vec<Realm>,
}

/// The draws a hero type takes part in (`Pick_Random_Hero`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HeroClass {
    /// Drawn for an offer, a freed prisoner and Summon Hero.
    Hero,
    /// Drawn for an offer, a freed prisoner and Summon Champion.
    Champion,
    /// Drawn by nothing: only a spell of its own brings it (Torin the Chosen, Incarnation).
    Unique,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitDef {
    /// The unit type number, the id the game passes around.
    pub num: u16,
    /// A settler: the unit (by number) that stays behind when it founds a city; none if the
    /// founding uses it up.
    #[serde(default)]
    pub founding_leaves: Option<u16>,
    /// The alias for human editing.
    pub id: String,
    pub kind: UnitKind,
    /// Whether a mercenary company can be drawn from this unit. The original's
    /// `Generate_Mercenaries` leaves out the Draconian engineers, which fly and need no roads.
    pub hireable: bool,
    /// Required for `Normal` units; heroes and creatures have none.
    #[serde(default)]
    pub race: Option<Id<RaceDef>>,
    /// Required for `Summoned` units.
    #[serde(default)]
    pub realm: Option<Realm>,
    /// Production cost (gold-equivalent) or summoning mana cost.
    /// The city's area must hold a square of one of these classes; empty: any land.
    #[serde(default)]
    pub terrain: Vec<TerrainClass>,
    /// A river at the city does in place of the classes of `terrain`, or is needed by itself
    /// when there are none.
    #[serde(default)]
    pub or_river: bool,
    /// The citizens a city needs to make it (0: no limit).
    #[serde(default)]
    pub min_citizens: u32,
    pub cost: u32,
    /// Cuts of the cost by the city's race and buildings (ships: High Men, Dwarves, Academy).
    #[serde(default)]
    pub cuts: Vec<UnitCut>,
    /// What is left of the cost, after every cut, by the ores in reach: the first row whose ores are
    /// all in reach counts (put the row with most ores first).
    #[serde(default)]
    pub ore_left: Vec<OreLeft>,
    #[serde(default)]
    pub upkeep: Upkeep,
    pub stats: BTreeMap<Stat, HalfInt>,
    pub movement: MovementType,
    #[serde(default)]
    pub abilities: Vec<Ability>,
    /// Buildings the producing city must have.
    #[serde(default)]
    pub requires: Vec<BuildingId>,
    /// No city builds it: `requires` names a building its race cannot build, on purpose.
    #[serde(default)]
    pub never_built: bool,
    #[serde(default)]
    pub level_path: Option<Id<LevelPathDef>>,
    #[serde(default)]
    pub hero: Option<HeroDef>,
    /// A ship's deck in a sea battle: `(width, length)` in squares, pointed at both ends. The
    /// battle field is a diamond of about 200 squares, so two facing decks need
    /// `width + width + 1 + length <= 20`.
    #[serde(default)]
    pub deck: Option<(u8, u8)>,
    /// The spell the unit casts on its own in a battle, a number of times (Warlord's `Spellability`,
    /// `Spellcharges` and `Custom16`). One that an ability of the unit casts once (`casts_healing`)
    /// is replaced by this when it is the same spell.
    #[serde(default)]
    pub cast: Option<UnitCast>,
}

/// A spell a unit casts on its own: how many times in a battle, and how fast a used charge comes back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitCast {
    /// The spell (its number in `spells.ron`).
    pub spell: Id<SpellDef>,
    /// The charges the unit has at the start of a battle (at least 1).
    pub charges: u32,
    /// Turns it takes to win a used charge back (0: none comes back).
    #[serde(default)]
    pub recharge: u32,
}

impl UnitDef {
    /// Whether the unit is a spirit that can meld with a node.
    pub fn can_meld(&self) -> bool {
        self.abilities.contains(&Ability::new(41 /* meld */))
    }

    /// Whether the unit's normal attacks count as magical by what it is: heroes and creatures,
    /// and anything with the `magical_weapon` ability. What an item, a weapon quality or a spell
    /// adds comes on top.
    pub fn innate_magical_weapon(&self) -> bool {
        !self.kind.is_normal()
            || self
                .abilities
                .contains(&Ability::new(40 /* magical_weapon */))
    }

    /// The unit's base value of a stat as a number (0 for a stat it has none of).
    pub fn stat(&self, stat: Stat) -> f32 {
        self.stats.get(&stat).map_or(0.0, |v| v.as_f32())
    }

    /// Whether the unit has the attack a stat is the strength of: a melee attack, or a ranged one (its
    /// shot or its thrown or breath attack). A bonus to the attack counts only for a unit that has it.
    pub fn has_attack(&self, stat: Stat) -> bool {
        match stat {
            Stat::Ranged => self.stat(Stat::Ranged) > 0.0 || self.stat(Stat::Thrown) > 0.0,
            _ => self.stat(stat) > 0.0,
        }
    }

    /// Whether the unit can found a city.
    pub fn is_settler(&self) -> bool {
        self.abilities.contains(&Id::new(11 /* create_outpost */))
    }

    /// Whether the unit is a settler, an engineer or a melder (a mana spirit): the units that
    /// work and never defend a city.
    pub fn is_worker(&self) -> bool {
        self.is_settler()
            || self.stat(Stat::Construction) > 0.0
            || self.abilities.contains(&Id::new(41 /* meld */))
    }

    /// Whether the unit fights on land: it has an attack and is neither a settler, an engineer
    /// (it walks off to build roads), a ship nor a melder (a spirit that goes to a node; it fights only when a wizard is desperate for the little extra power to clear one early, which the node logic decides). The one
    /// definition of a soldier; what kind it is (normal, hero, fantastic) does not matter here,
    /// where it may stand is another question (only normal units and heroes keep a city quiet).
    pub fn is_fighter(&self) -> bool {
        self.stat(Stat::Melee).max(self.stat(Stat::Ranged)) > 0.0
            && !self.is_worker()
            && self.movement != MovementType::Sailing
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbilityDef {
    /// Hit points a regenerating unit with it heals each turn, in place of the rules' number
    /// (the most of its abilities counts; a lasting spell or item that gives Regeneration
    /// heals the rules' number at least).
    #[serde(default)]
    pub regeneration_heals: Option<i32>,
    /// The ability's number, the id the game passes around: counted from 1 and frozen.
    pub num: u16,
    /// The alias for human editing.
    pub id: String,
    #[serde(default)]
    pub description: String,
    /// The ability's topic in `help.ron` (an index).
    #[serde(default)]
    pub help: Option<u16>,
    /// What a hero ability gives per level (`abilities.ron`); none for any other ability.
    #[serde(default)]
    pub per_level: Option<PerLevel>,
    /// What the ability does against damage types: immunities and defence floors.
    #[serde(default)]
    pub defence: Vec<super::damage_type::DefenceRule>,
    /// The damage the ability adds to its unit's attack.
    #[serde(default)]
    pub attack: Option<super::damage_type::AbilityAttack>,
    /// The thrown, breath or gaze attack the ability gives: made first in melee, with the unit's
    /// `Stat::Thrown` (a gaze needs none), needing no ammunition. A unit's shot (`attack`, `Stat::Ranged`)
    /// and this attack are two attacks, whatever the unit has of either.
    #[serde(default)]
    pub thrown_attack: Option<super::damage_type::AbilityAttack>,
    /// The mana a unit with the ability casts spells with in a battle (a spell caster 20, a major
    /// one 40); 0 for an ability that does not make a caster. A caster also shoots its spell
    /// shots with it.
    #[serde(default)]
    pub caster_mana: i32,
    /// Mana a unit that already casts has on top (Focus Magic).
    #[serde(default)]
    pub caster_mana_bonus: i32,
    /// Added to the unit's ranged attack when that attack is magical (Orihalcon armor).
    #[serde(default)]
    pub magic_ranged_bonus: i32,
    /// How many times a unit with the ability may summon a demon in a battle (Summon Demon: 3).
    #[serde(default)]
    pub summons_per_battle: u32,
    /// Holy Bonus: the part of its level a ranged attack gets too (0: melee only).
    #[serde(default)]
    pub ranged_percent: i32,
    /// Invisibility: the chance in a hundred that a hit on the unit misses (0: none).
    #[serde(default)]
    pub miss_percent: i32,
    /// Bloodsucker: what a blow that hurt deals and heals on top.
    #[serde(default)]
    pub wound: Option<Wound>,
    /// Healing Aura: hit points healed among the side's normal units each of its turns.
    #[serde(default)]
    pub side_healing: i32,
    /// Amplifier (Warlord): the friendly spells of a battle in which a standing bearer is present deal one hit point more
    /// damage, or heal one more, when they deal or heal any (the bearers do not add up).
    #[serde(default)]
    pub amplifies_spells: bool,
    /// Mechanical Expert: what a standing bearer gives the units of its side that carry a mark,
    /// once however many bear it.
    #[serde(default)]
    pub side_skill: Option<SideSkill>,
    /// A hero's aura (Warlord): what the best bearer on a side gives the units of its side.
    #[serde(default)]
    pub hero_aura: Option<HeroAura>,
    /// Rampage (Warlord): the hero fights harder for the damage it has taken.
    #[serde(default)]
    pub rampage: Option<Rampage>,
    /// Irresistible Charge (Warlord): melee in tenths of a point that every normal unit of the
    /// bearer's side gets for each whole move it has spent this turn.
    #[serde(default)]
    pub charge: i32,
    /// The Wards, Chaos Boon and Death Ascension (Warlord): what a hero gets for its ability's
    /// value (`per_level`).
    #[serde(default)]
    pub grants_by_level: Vec<LevelGrant>,
    /// Goblin Horde (Warlord): the units of the bearer's race on its side hit and defend better for
    /// each unit of that race on the side.
    #[serde(default)]
    pub horde: Option<Horde>,
    /// Pox Host (Warlord): while a bearer stands, every unit of the battle is weaker, the units of
    /// the bearer's race less so.
    #[serde(default)]
    pub pox: Option<Pox>,
    /// Night Vision (Warlord): the percent to hit and to defend the unit gets in Darkness or
    /// Eternal Night (0: none).
    #[serde(default)]
    pub night_vision: i32,
    /// Rage (Warlord): the unit's melee and ranged attack rise by the figures it has lost.
    #[serde(default)]
    pub rage: bool,
    /// Junk Repair (Warlord): at the end of its side's turn each unit with the mark that has lost
    /// more than `below_percent` of its hit points heals `heals`, for each bearer standing.
    #[serde(default)]
    pub repair: Option<Repair>,
    /// Where the unit sheet lists the ability, among the abilities that have a line (lowest first); none:
    /// the sheet does not list it.
    #[serde(default)]
    pub sheet_line: Option<u16>,
    /// Ignore Pact (Warlord): the unit's presence next to another wizard's city is no trespass
    /// (settlers, engineers, clergy).
    #[serde(default)]
    pub ignores_pact: bool,
    /// Counter Immunity (Warlord): the spells the unit casts from its charges cannot be countered.
    #[serde(default)]
    pub uncounterable: bool,
    /// Trap Immunity (Warlord): a trap on the square the unit ends its turn on does not spring.
    #[serde(default)]
    pub trap_immune: bool,
    /// Mariner, Echo of the Deep (Warlord): what the unit gets in a fight on this ground.
    #[serde(default)]
    pub on_ground: Option<GroundGift>,
    /// Stealth: other players do not see the unit on the map.
    #[serde(default)]
    pub unseen_overland: bool,
    /// Armsmaster: the most experience a hero of the stack gets from it a turn (0: heroes get none).
    #[serde(default)]
    pub hero_xp_most: u32,
    /// Pathfinding, Non-Corporeal: a step the ability makes easy costs a whole move, not half.
    #[serde(default)]
    pub full_move_step: bool,
    /// First Strike: the most damage dealt before the defender strikes back (0: no limit).
    #[serde(default)]
    pub first_blow_most: i32,
    /// Weapon Immunity: a hero's weapons count as magical against it.
    #[serde(default)]
    pub ignored_by_heroes: bool,
    /// Create Undead: a unit that dies asleep is not raised.
    #[serde(default)]
    pub spares_sleepers: bool,
    /// Regeneration: a unit raised as undead does not have it.
    #[serde(default)]
    pub lost_by_raised: bool,
    /// Supernatural: the least damage of a blow that rolled many hits.
    #[serde(default)]
    pub least_damage: Option<LeastDamage>,
    /// Supernatural: the casting skill a wizard needs to raise the unit as undead (0: any).
    #[serde(default)]
    pub raised_only_with_skill: i32,
    /// Quick Casting: the moves a spell costs, in place of the unit's turn (0: the whole turn).
    #[serde(default)]
    pub cast_moves: i32,
    /// Sharpshooting: a missile attack has no penalty for distance.
    #[serde(default)]
    pub no_range_penalty: bool,
    /// Supply Commander: the shots each unit of the side gets after the first turn of a battle.
    #[serde(default)]
    pub army_ammo: i32,
    /// A magic ranged attack that uses the unit's own ammunition, not its mana.
    #[serde(default)]
    pub own_ammo: bool,
    /// Shadow: a unit without a ranged attack throws this percent of its melee strength.
    #[serde(default)]
    pub thrown_percent: i32,
    /// Necromancy: after a won battle the side's fallen rise as undead, up to this much of
    /// their cost for each level of the carrier.
    #[serde(default)]
    pub raises_own_per_level: i32,
    /// Pandora's Box: each turn of its side the carrier calls a random creature a spell summons,
    /// out of a budget of casting cost for the battle, by the carrier's level (from the first).
    #[serde(default)]
    pub summon_budgets: Vec<i32>,
    /// Primal Force: power the unit adds to its owner's each turn.
    #[serde(default)]
    pub power: i32,
    /// What a call costs the budget on top of the creature's casting cost.
    #[serde(default)]
    pub summon_surcharge: i32,
    /// A new ability with no measured value: the unit estimate gives it the mean weight of
    /// the measured ones.
    #[serde(default)]
    pub unmeasured: bool,
    /// What the ability sets on its unit in a battle.
    #[serde(default)]
    pub flags: Vec<super::unit_flag::UnitFlag>,
    pub effects: Vec<EffectRule>,
}

/// The extra of a blow that hurt: `damage` no armor blocks, and `heals` hit points back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Wound {
    pub damage: i32,
    pub heals: i32,
}

/// Goblin Horde: `percent_per_unit` to hit and to defend for each unit of the race on the side, at
/// most `most_percent`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Horde {
    pub percent_per_unit: i32,
    pub most_percent: i32,
}

/// What Pox Host takes off a unit: attack (melee and ranged), defence and resistance.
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

/// Pox Host: what `own` (units of the bearer's race) and `others` lose.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pox {
    pub own: PoxLoss,
    pub others: PoxLoss,
}

/// Junk Repair: the units that carry `mark` and are below `below_percent` of their hit points
/// heal `heals` at the end of the bearer's side's turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Repair {
    pub mark: Id<AbilityDef>,
    pub below_percent: i32,
    pub heals: i32,
}

/// What a hero ability gives the units of its side that carry the ability `mark` or are creatures of
/// `realm`: to hit and to block in percent for each point of the ability's value (`per_level`),
/// and one resistance for each `resistance_div` points of it and one hit point for each `hits_div` (0: none). The best bearer counts,
/// bonuses are not added up.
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
    /// One hit point per figure for each `hits_div` points of the value (0: none).
    #[serde(default)]
    pub hits_div: i32,
}

/// Rampage: for each `base - x` damage taken (x the ability's value divided by the hero's level,
/// at least `least`) the hero has one more attack (melee and ranged) and resistance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rampage {
    pub base: i32,
    pub least: i32,
    /// Super Rampage: once the damage taken is more than `above_percent` of the hero's hit points, its `from` attack
    /// (Thrown) is its `to` attack (Lightning Breath) of the same strength.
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

/// A thing a hero gets once its ability's value has reached `at`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelGrant {
    pub at: i32,
    #[serde(default)]
    pub spell: Option<SpellId>,
    #[serde(default)]
    pub ability: Option<Id<AbilityDef>>,
}

/// To hit and to block, in steps of 10%, for the units that carry the ability `mark`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SideSkill {
    pub mark: Id<AbilityDef>,
    #[serde(default)]
    pub to_hit: i32,
    #[serde(default)]
    pub to_block: i32,
}

/// A blow that rolled `from` hits or more deals at least `(hits - less) / divisor`, whatever
/// the defence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeastDamage {
    pub from: i32,
    pub less: i32,
    pub divisor: i32,
}

impl LeastDamage {
    pub fn of(self, hits: i32) -> i32 {
        if hits < self.from {
            0
        } else {
            (hits - self.less).max(0) / self.divisor.max(1)
        }
    }
}

/// `x * numerator / denominator` with `x = level + level_offset`, rounded down: what a hero
/// ability gives a hero of that level (0 for the first).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerLevel {
    pub numerator: i32,
    pub denominator: i32,
    pub level_offset: i32,
}

impl PerLevel {
    pub fn at(self, level: usize) -> i32 {
        // Saturating: a file may hold any number, and a validator reads this.
        (level as i32)
            .saturating_add(self.level_offset)
            .saturating_mul(self.numerator)
            / self.denominator.max(1)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BuildingDef {
    /// The first turn a city may start it.
    #[serde(default)]
    pub not_before_turn: u32,
    /// The building number, the id the game passes around.
    pub num: u16,
    /// The alias for human editing.
    pub id: String,
    /// The building's topic in `help.ron` (an index): its description in the city builder and its
    /// help pop-up.
    #[serde(default)]
    pub help: Option<u16>,
    pub cost: u32,
    #[serde(default)]
    pub upkeep_gold: u32,
    #[serde(default)]
    pub requires: Vec<BuildingId>,
    /// Building made redundant by this one. It still counts as built (for requirements
    /// and effects) but costs no upkeep.
    #[serde(default)]
    pub replaces: Option<BuildingId>,
    /// Every race that can build it, complete: a race that cannot build one of the buildings it
    /// `requires` is not listed. An empty list is a building no race builds.
    #[serde(default)]
    pub races: Vec<Id<RaceDef>>,
    #[serde(default)]
    pub effects: Vec<EffectRule>,
    /// Footprint in the city picture: 0 is 2x2, 1 is 2x3, 2 is 3x2, 3 is 3x3.
    #[serde(default)]
    pub shape: u8,
    /// Only a coastal city (one next to the sea) can build it.
    #[serde(default)]
    pub coastal: bool,
    /// Only a city whose area holds a square of one of these terrains, not corrupted, can start
    /// it (Sawmill: forest or a nature node). A volcano is mountains; a node is its own class,
    /// so the list names it. Empty: any city. One in the making stays when the land changes
    /// (`docs/game-flow.md`, "Allowed").
    #[serde(default)]
    pub terrain: Vec<crate::map::TerrainClass>,
    /// Only a city with a river on a square of its area, not corrupted, can start it.
    #[serde(default)]
    pub river: bool,
    /// Only a wizard who keeps the building tree open (a global spell with the effect
    /// `building_tree`, Warlord's Tree of Knowledge) can start it.
    #[serde(default)]
    pub needs_building_tree: bool,
    /// Who builds it cheaper, and by how much.
    #[serde(default)]
    pub discounts: Vec<Discount>,
    /// What it gives by how many of something its city has, on top of `effects`.
    #[serde(default)]
    pub scaled: Vec<Scaled>,
    /// The trade bonus of the site and the roads (not the race's own) counts a second time.
    #[serde(default)]
    pub trade_again: bool,
    /// The garrison of its city keeps twice the order (Warlord's Hold).
    #[serde(default)]
    pub garrison_hall: Option<GarrisonHall>,
    /// What every unit trained in a city with it starts with, for good (Warlord's Mother Fungus:
    /// the Children of the Mother). Not what a unit gets from a spell; see [`UnitGift`].
    #[serde(default)]
    pub trained: Vec<UnitGift>,
    /// What it gives its city besides `effects` while the city's owner knows a reform
    /// (Warlord's Education Reform, task 1195).
    #[serde(default)]
    pub reformed: Vec<ReformEffects>,
    /// The spells the city casts for its defender at the start of a battle at it, as if its owner
    /// had cast them: a battlefield enchantment (Call Lightning, High Prayer, True Light) or a
    /// wall (Wall of Fire). Not what a spell does to the city (`SpellDef::city`).
    #[serde(default)]
    pub siege_spells: Vec<Id<SpellDef>>,
    /// What the defenders of its city have in a battle at it ([`SiegeCover`]).
    #[serde(default)]
    pub cover: Vec<SiegeCover>,
    /// What it makes of the ground of a battle at its city ([`CityGround`]).
    #[serde(default)]
    pub ground: Vec<CityGround>,
    /// How much the city's builder wants it for each focus, 0 to 3, in the order of the focuses
    /// (`city/autobuild.rs`). `None`: what the builder's own table says, which names the base
    /// game's buildings.
    #[serde(default)]
    pub focus: Option<[u8; 7]>,
    /// What rules single the building out (`BuildingTag`); the rules look for the tag, never for
    /// a building's number.
    #[serde(default)]
    pub tags: Vec<BuildingTag>,
    /// Percent added to the growth bonus of a city that builds housing, while it has the building
    /// (`CityNumbers::housing_one_citizen` is the base).
    #[serde(default)]
    pub housing_percent: i32,
    /// A unit in the city heals 1 in this many of its hits a turn; 0: the building does not heal.
    /// Of the city's buildings the smallest counts (`CityNumbers::heal_city` is the city's own).
    #[serde(default)]
    pub heal_divisor: u32,
    /// A neutral city comes with it from this many citizens (past the second for a race without a
    /// `neutral_buildings` list of its own), when its race can build it.
    #[serde(default)]
    pub neutral_from: Option<u32>,
    /// Where the city's builder and the Grand Vizier place it among equals: the lower rank first.
    /// `None`: after every building that has one, in the order of the content. Ranks leave gaps so
    /// that a mod's building fits between two.
    #[serde(default)]
    pub autobuild_rank: Option<u32>,
}

/// The effects a building has while its owner knows a reform ([`BuildingDef::reformed`]).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReformEffects {
    pub reform: Id<SpellDef>,
    pub effects: Vec<EffectRule>,
}

/// A mark on a building that a rule of the game looks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BuildingTag {
    /// Uranus' Blessing: the city's power rises by `UranusNumbers::power` for it.
    UranusPower,
    /// Uranus' Blessing: the city's casting skill rises by `UranusNumbers::skill` for it.
    UranusSkill,
    /// A religious building: Evil Presence silences its magic power, Death Wish and the other
    /// spells that take the power of the temples look for it.
    Religious,
    /// Its city may use nightshade.
    Nightshade,
    /// A wizard's capital starts with it.
    CapitalStart,
}

/// What a city has a number of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CityCount {
    Farmers,
    Workers,
    Citizens,
    /// Everyone who does not farm, rebels too.
    NonFarmers,
    /// The most citizens the city can have.
    MaxSize,
    /// Squares of the city's area with this mineral (its number in `features.ron`), not corrupted.
    Mineral(u16),
    /// Ocean squares of the city's area, and river squares beside the ocean, not corrupted.
    WaterSquares,
}

/// An amount of a city's stat that grows with a count: `times * (count * ratio.0 / ratio.1)`,
/// the division rounded down, or up with `up`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scaled {
    pub stat: Stat,
    pub per: CityCount,
    /// 1 when left out.
    #[serde(default)]
    pub times: Option<i32>,
    /// `(1, 1)` when left out.
    #[serde(default)]
    pub ratio: Option<(u32, u32)>,
    #[serde(default)]
    pub up: bool,
    /// Only in a city that has this building.
    #[serde(default)]
    pub needs: Option<BuildingId>,
    /// The ratio instead in a city that has this building.
    #[serde(default)]
    pub better_with: Option<(BuildingId, u32, u32)>,
}

/// A cut of a building's cost, in percent; the cuts that apply are added up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Discount {
    /// In a city of this race.
    Race(Id<RaceDef>, u32),
    /// For a wizard with this retort.
    Retort(Id<RetortDef>, u32),
}

/// A cut of a unit's cost in the city that builds it, in percent (a negative one makes it dearer);
/// the cuts that apply are added up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitCut {
    /// In a city of this race.
    Race(Id<RaceDef>, i32),
    /// In a city that has this building.
    Building(BuildingId, i32),
}

/// What is left of a unit's cost, in percent, where every one of `ores` is in reach of the city
/// (or, with Strategic Logistics, of any city of its wizard).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OreLeft {
    pub ores: Vec<crate::map::FeatureId>,
    pub percent: i32,
}

/// An ability the units that defend a city have in a battle at it, from one of its buildings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SiegeCover {
    pub grant: Id<AbilityDef>,
    /// A unit that has the first ability already gets the second one instead of `grant`
    /// (Fortification: a Large Shield, then Missile Immunity).
    #[serde(default)]
    pub instead: Option<(Id<AbilityDef>, Id<AbilityDef>)>,
    /// Only a unit standing in the city area has it; otherwise every defender has it.
    #[serde(default)]
    pub inside: bool,
}

/// What a building makes of the ground of a battle at its city: a ring of ground round the walls or
/// the whole city area turned into something.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CityGround {
    pub kind: GroundKind,
    pub shape: GroundShape,
}

/// What the ground is turned into.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GroundKind {
    /// A cliff: walkers cannot enter it. Fliers and the non-corporeal cross it.
    Cliff,
    /// Water: walkers cannot enter it. Fliers, swimmers and water walkers cross it, and the
    /// non-corporeal.
    Water,
}

/// Where the ground is turned.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum GroundShape {
    /// A ring round the city area, walls included. The rings of a city lie one outside the other, by
    /// `layer` (the lowest is the first ring out from the walls), each with its `gaps`: squares of the
    /// ring that stay as they were.
    Ring { layer: u8, gaps: Vec<RingGap> },
    /// The squares of the city area, but not the one a structure stands on.
    Inside,
}

/// A square of a ring that is left open, in line with the gate of the wall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RingGap {
    /// Outside the gate.
    Gate,
    /// On the far side of the city, on the row that mirrors the gate's.
    Opposite,
}

/// A lasting gift of a building (or of a global enchantment of the unit's wizard) to the units
/// trained in its city: a change of a stat or an ability. It is put on the unit when it is
/// finished and stays with it, wherever it goes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnitGift {
    /// `needs`: only a unit whose own record has this stat above 0 gets it (a bonus to the ranged
    /// attack is for a unit that has one).
    Modify {
        stat: Stat,
        op: ModOp,
        value: HalfInt,
        #[serde(default)]
        needs: Option<Stat>,
    },
    Grant(Id<AbilityDef>),
    /// Takes an ability away from the unit (a catapult that no longer throws rocks).
    Revoke(Id<AbilityDef>),
    /// The unit casts this spell in a battle, with this many charges, and had no spell of its own
    /// (an Orc catapult's Tactical Retreat).
    Cast {
        spell: Id<SpellDef>,
        charges: i32,
    },
    /// A change of a stat by the mineral veins in the range of the city (each vein of a feature
    /// counts its amount, summed): Warlord's Survival Instinct.
    /// The sum is divided by `divide` (at least 1), rounded toward zero.
    ByOre {
        stat: Stat,
        op: ModOp,
        per: Vec<(crate::map::FeatureId, i32)>,
        divide: i32,
    },
}

/// What a race's cities give the generic units (the race-less machines and ships every race builds)
/// they finish, for good: a unit is of the race of the city that builds it and has its changes
/// (`CreateUnit.CAS` "Convert generic units to racial units", task 1156). A settler is not generic.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GenericGift {
    pub gift: UnitGift,
    /// Only these units get it (none listed: every generic unit does).
    #[serde(default)]
    pub only: Vec<Id<UnitDef>>,
    /// These units do not.
    #[serde(default)]
    pub except: Vec<Id<UnitDef>>,
    /// Only units of these kinds get it (none listed: every kind does): a ship or a machine.
    #[serde(default)]
    pub kinds: Vec<UnitKind>,
    /// Only a unit whose own record has this stat above 0 gets it.
    #[serde(default)]
    pub needs: Option<Stat>,
    /// Only a unit that has this ability in its record gets it (a retort's gift to the machines).
    #[serde(default)]
    pub with: Option<Id<AbilityDef>>,
}

/// A city with such a building counts each garrison unit twice. A wizard whose capital is of one
/// of the `races`, or who has one of the `retorts`, shares it: each of their cities without one
/// gains half of `share × halls / (1 + cities without one)` more pacified citizens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GarrisonHall {
    pub share: u32,
    #[serde(default)]
    pub races: Vec<Id<RaceDef>>,
    #[serde(default)]
    pub retorts: Vec<Id<RetortDef>>,
}

/// What is data about a realm ([`Realm`]): one row of `realms.ron` for each, in order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RealmDef {
    pub realm: Realm,
    /// The realm's spells topic in `help.ron` (an index).
    #[serde(default)]
    pub help: Option<u16>,
    pub color: (u8, u8, u8),
    /// Spells (ids) a wizard with books in this realm starts with when they choose none, in
    /// the order they are taken: common ones first.
    #[serde(default)]
    pub default_spells: Vec<Id<SpellDef>>,
}

/// The five realms that have spell books, in the original's order (`sbr_Nature` to `sbr_Death`);
/// arcane has none.
pub const BOOK_REALMS: &[Realm] = &Realm::BOOKS;

/// What the books must be before a retort may be picked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum RetortNeed {
    /// At least this many books in the realm (by alias).
    Books(Realm, u8),
    /// At least `count` realms with this many books or more each.
    Realms(u8, u8),
}

/// A retort: a special ability of a wizard, picked at the creation screen or won as loot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetortDef {
    /// Of no use without heroes and items: not in a game with them off.
    #[serde(default)]
    pub needs_heroes: bool,
    /// The retort's place in the wizard record, the id the game passes around and the saved game
    /// writes.
    pub num: u16,
    /// The alias for human editing.
    pub id: String,
    /// The retort's topic in `help.ron` (an index).
    #[serde(default)]
    pub help: Option<u16>,
    /// Picks it takes at the creation screen.
    pub cost: u8,
    /// What the books must be before it may be picked.
    #[serde(default)]
    pub requires: Vec<RetortNeed>,
    /// What the retort does. Only passive `Modify` rules count: the wizard's stats
    /// (`SpellCostPercent`, `ResearchIncome` as a percent) with a condition on the spell
    /// (`RealmIs`, `SpellIs`).
    #[serde(default)]
    pub effects: Vec<super::effects::EffectRule>,
    /// Retorts (by number) this one is not picked with, either way round.
    #[serde(default)]
    pub excludes: Vec<u16>,
    /// What it adds to the wizard's units in a battle.
    #[serde(default)]
    pub battle: Vec<RetortBattle>,
    /// People its cities of the home race can hold beyond the land's limit.
    #[serde(default)]
    pub home_race_size: u32,
    /// What it does for the realm of which the wizard holds the most books.
    #[serde(default)]
    pub primary_realm: Option<PrimaryRealm>,
    /// What each city gains for the wizard's books.
    #[serde(default)]
    pub per_book: Option<PerBook>,
    /// Power each node the wizard holds makes more, for every `NodeRules::node_power_step` turns since the start.
    #[serde(default)]
    pub node_power_per_step: i32,
    /// Percent off the overland cost of every spell that neither summons nor makes items.
    #[serde(default)]
    pub overland_cost_cut: i32,
    /// Research each turn on top of what the cities and the power make.
    #[serde(default)]
    pub research_per_turn: i32,
    /// Percent by which all the wizard's spells resist dispelling more.
    #[serde(default)]
    pub dispel_resist_percent: u32,
    /// Percent of the mercenaries' chance, on top of the offer percent (200: twice).
    #[serde(default)]
    pub mercenary_percent: Option<u32>,
    /// Percent of the offers of a hero who asks no fame that this wizard passes over.
    #[serde(default)]
    pub unknown_hero_reject_percent: u32,
    /// Heroes waiting to be hired gain levels while this wizard goes on.
    #[serde(default)]
    pub hero_growth: Option<HeroGrowth>,
    /// Spells the wizard's starting library is more likely to hold.
    #[serde(default)]
    pub library_favors: Option<LibraryFavor>,
    /// What the units the wizard has trained have for good, as a building's `trained` gifts do
    /// (Warlord's Artificer: its machines). `only`, `except` and `kinds` pick the units.
    #[serde(default)]
    pub trained: Vec<GenericGift>,
    /// Not a pick: the creation screen, a lair's treasure and a computer wizard's picks never
    /// give it; a game setting does (Warlord's Outlander, `WizardSettings::outlanders`).
    #[serde(default)]
    pub granted: bool,
    /// The wizard's spell library starts closed: no arcane spell is open to it for being arcane
    /// and none is known to it for being known to everyone (`always_known`). What is open is what
    /// its books open, what a retort gives (`retort_known`, the spells of `retorts`) and the
    /// arcane spells of `opens_with_books`, once the books are there.
    #[serde(default)]
    pub closed_library: bool,
    /// Spells that open for research once the wizard has this many books in all the realms (the
    /// Outlander's arcane spells come with its first book). Checked every turn.
    #[serde(default)]
    pub opens_with_books: Vec<BookOpening>,
    /// Books in all the realms that the wizard needs before the Spell of Mastery is open to it (0:
    /// none).
    #[serde(default)]
    pub mastery_books: u8,
    /// Books in all the realms that the wizard needs before its casting skill grows at all (0:
    /// none).
    #[serde(default)]
    pub skill_books: u8,
}

/// What a wizard must have before a spell of its retort is offered for research (`SpellDef::needs`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpellNeed {
    /// The spell is known.
    Known(Id<SpellDef>),
    /// At least this many books in the realm.
    BooksIn(Realm, u8),
    /// At least this many books in all the realms.
    Books(u8),
}

impl SpellNeed {
    /// Do the wizard's books and spells meet this need?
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

/// Spells that open to a wizard of a retort when it has enough books (`RetortDef::opens_with_books`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BookOpening {
    pub books: u8,
    pub spells: Vec<Id<SpellDef>>,
}

/// Each turn one roll of `1..=turn` (held to `roll_min..=roll_max`) names a hero type, which gains
/// a level if the roll is one of the types and its gain is below `cap_base + turn / cap_turns`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeroGrowth {
    pub roll_min: u32,
    pub roll_max: u32,
    pub cap_base: u32,
    pub cap_turns: u32,
}

/// The kind of spell a starting library favours: one not of the kind is kept one time in
/// `weight` when it is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LibraryFavor {
    pub spells: FavoredSpells,
    pub weight: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FavoredSpells {
    /// Spells that are only cast in a battle.
    CombatOnly,
    GlobalEnchantments,
}

/// Which of a wizard's units a retort's battle bonus is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum RetortUnits {
    #[default]
    All,
    Heroes,
    NotHeroes,
}

/// A retort's bonus to units in a battle. A bonus to an attack only helps a unit that has it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct RetortBattle {
    pub units: RetortUnits,
    /// Only while the units defend one of the wizard's cities.
    pub at_home: bool,
    pub melee: i32,
    pub ranged: i32,
    pub defense: i32,
    pub resistance: i32,
    pub to_hit: i32,
}

/// See `RetortDef::primary_realm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PrimaryRealm {
    pub cost_cut: i32,
    pub research_percent: i32,
    pub dispel_resist_percent: u32,
}

/// What a city gains for the books of its wizard: percents for the first book of a realm and
/// in tenths of a percent for each further one; people for the first Nature book and in
/// quarters for each further one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerBook {
    pub first_percent: i32,
    pub more_tenths: i32,
    pub first_people: u32,
    pub more_quarters: u32,
}

impl PerBook {
    /// The percent for `books` books of a realm.
    pub fn percent(&self, books: i32) -> i32 {
        if books <= 0 {
            0
        } else {
            self.first_percent + self.more_tenths * (books - 1) / 10
        }
    }

    /// The people for `books` books of Nature.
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

/// The realm of which `books` holds the most: the first of Nature, Sorcery, Chaos, Life and
/// Death among equals; none without books.
pub fn primary_realm(books: impl Fn(Realm) -> u32) -> Option<Realm> {
    let order = [
        Realm::Nature,
        Realm::Sorcery,
        Realm::Chaos,
        Realm::Life,
        Realm::Death,
    ];
    let most = order.iter().map(|&r| books(r)).max()?;
    order.into_iter().find(|&r| most > 0 && books(r) == most)
}

impl RetortDef {
    /// Do these books (per realm) meet every need?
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

/// A ready-made wizard for the creation screen: a book and retort loadout, and the name and
/// description that the local texts file fills in.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WizardDef {
    /// The wizard's place in the list, the id the game passes around.
    pub num: u16,
    /// The alias for human editing.
    pub id: String,
    /// The wizard's topic in `help.ron` (an index).
    pub help: u16,
    #[serde(default)]
    pub gender: crate::text::Gender,
    /// Spell books as `(realm id, count)`.
    pub books: Vec<(Realm, u8)>,
    /// The retorts the wizard starts with.
    pub retorts: Vec<Id<RetortDef>>,
    /// What the wizard has instead in a game without heroes and items; none: the same.
    #[serde(default)]
    pub without_heroes: Option<WizardLoadout>,
}

/// Spell books as `(realm id, count)`.
pub type Books = [(Realm, u8)];

/// The books and retorts of a ready-made wizard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WizardLoadout {
    pub books: Vec<(Realm, u8)>,
    pub retorts: Vec<Id<RetortDef>>,
}

impl WizardDef {
    /// The books and retorts the wizard starts a game with, with heroes or without.
    pub fn loadout(&self, heroes: bool) -> (&Books, &[Id<RetortDef>]) {
        match &self.without_heroes {
            Some(other) if !heroes => (&other.books, &other.retorts),
            _ => (&self.books, &self.retorts),
        }
    }
}

/// How a computer wizard is made from nothing, the way of `WizardWay::Scratch` (Caster of Magic's
/// program, `MAGIC.EXE` overlay 56; `docs/game-settings.md` 4.8). Every chance is a d100 roll at
/// most the percent given. The computer wizards of that way have the picks of the level
/// (`wizards.picks.ai`) to spend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ScratchWizardRules {
    /// The chance a wizard has books in one realm (`focused`); otherwise in two (`paired`).
    pub focused_percent: u8,
    /// The one-realm wizards: a realm and its books, then the retorts that go with it.
    pub focused: ScratchShape,
    /// The two-realm wizards.
    pub paired: ScratchShape,
    /// The realms a left-over pick may buy books in, each a tenth of the rolls of
    /// `top_up_books_percent`.
    pub top_up_realms: Vec<Realm>,
    /// While picks are left: a roll at most this buys books, above it a retort drawn from the
    /// lottery.
    pub top_up_books_percent: u8,
    /// A wizard with this many retorts buys books only.
    pub books_only_from: u8,
    /// The most books one left-over buy takes (fewer when fewer picks are left).
    pub top_up_most_books: u8,
    /// The retorts a left-over pick may draw, each once.
    pub lottery: Vec<Id<RetortDef>>,
    /// What the level adds to the chances: a step applies when the level's rank is over its
    /// `over`.
    #[serde(default)]
    pub rank_steps: Vec<ScratchRankStep>,
    /// Retorts the lottery gives only to a wizard with two picks left.
    #[serde(default)]
    pub two_pick_only: Vec<Id<RetortDef>>,
    /// What the lottery will not give.
    #[serde(default)]
    pub vetoes: Vec<ScratchVeto>,
    /// How many computer wizards may be Myrran, by the number of wizards in the game; the whole
    /// set is made again until it fits. No row for a number of wizards: no limit.
    #[serde(default)]
    pub myrran: Vec<ScratchMyrran>,
    /// The points a ready-made wizard's retort scores for a computer wizard that has it, when the
    /// portrait and name of the closest ready-made wizard are chosen (a book scores one point
    /// for each of the lesser count).
    pub retort_points: u8,
}

/// The wizards of one shape: how many books, and the retorts that go with the realms.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ScratchShape {
    /// The fewest and most books a realm of the wizard gets.
    pub books: (u8, u8),
    /// A retort tried first.
    #[serde(default)]
    pub lead: Option<ScratchLead>,
    /// The chance of the first retort of the option.
    pub first_percent: u8,
    /// The chance of the second.
    pub second_percent: u8,
    /// The realms a wizard of this shape may have, one drawn with equal chances.
    pub options: Vec<ScratchOption>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScratchLead {
    pub retort: Id<RetortDef>,
    pub percent: u8,
}

/// The realms of a wizard and the two retorts that may go with them.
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
    /// The step applies to the levels of a rank over this.
    pub over: u8,
    /// Added to the chance of the shape's `lead`.
    #[serde(default)]
    pub lead_percent_more: u8,
    /// Added to the lottery.
    #[serde(default)]
    pub lottery_more: Vec<Id<RetortDef>>,
}

/// The lottery does not give `retort` when all the conditions given hold.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScratchVeto {
    pub retort: Id<RetortDef>,
    /// The wizard has one of these retorts.
    #[serde(default)]
    pub holding: Vec<Id<RetortDef>>,
    /// The wizard has at least this many books in each of these realms.
    #[serde(default)]
    pub books: Vec<(Realm, u8)>,
    /// The wizard has books in fewer realms than this (0: the condition is not made).
    #[serde(default)]
    pub fewer_realms_than: u8,
}

/// The computer wizards that may be Myrran in a game of `wizards` wizards: `(fewest, most)`,
/// when the human wizard is not Myrran and when it is.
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
    /// Another wizard, by clicking one of their cities or units (Spell Blast).
    EnemyWizard,
    /// One of another wizard's global enchantments (Disjunction, Spell Binding).
    GlobalEnchantment,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Duration {
    Instant,
    Permanent,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellDef {
    /// Brings a hero or makes an item: not in a game with heroes and items off.
    #[serde(default)]
    pub needs_heroes: bool,
    /// A spell of these retorts alone (Warlord's signature spells): only a wizard who has one of them
    /// can research it, and it is in no book's pool, no lair's treasure and no trade of unknown spells.
    #[serde(default)]
    pub retorts: Vec<Id<RetortDef>>,
    /// A spell of units alone (a hero's or a creature's own, `Disabled` in Warlord's `spells.ini`):
    /// no wizard researches it, and it is in no book's pool, no lair's treasure and no trade. A unit
    /// has it from its row (`cast`) or its record (a hero's `spells`).
    #[serde(default)]
    pub of_units: bool,
    /// Of those retorts, only a wizard whose primary realm (the most books) is the spell's own
    /// researches it (a Specialist's Mastery).
    #[serde(default)]
    pub primary_only: bool,
    /// What the wizard needs before the spell is offered for research, all of it: only for a spell of
    /// a retort's alone (`retorts`). Warlord's technologies come after two others.
    #[serde(default)]
    pub needs: Vec<SpellNeed>,
    /// A reform (Warlord): a spell that is researched and never cast. It has no `contexts`, costs
    /// nothing to cast and has no target; once the wizard knows it, its `Passive` `Modify` effects
    /// change the wizard's own stats, as a retort's do (`retort_stat`). Task 1190.
    #[serde(default)]
    pub reform: bool,
    /// A unit enchantment that a wizard whose `Stat::SealsEnchantments` is above 0 makes permanent
    /// when it casts it on the map: no upkeep, and no dispel ends it (Tattoo Magic, task 1181).
    #[serde(default)]
    pub sealable: bool,
    /// The original's spell number (`SPELLDAT.LBX` record), the id the game passes around.
    pub num: u16,
    /// What every unit trained while the wizard has it as a global enchantment starts with, for
    /// good (see [`UnitGift`]).
    #[serde(default)]
    pub trained: Vec<UnitGift>,
    /// The alias for human editing.
    pub id: String,
    /// The spell's topic in `help.ron` (an index).
    #[serde(default)]
    pub help: Option<u16>,
    pub realm: Realm,
    pub rarity: Rarity,
    /// Mana to cast.
    pub cost: u32,
    pub research_cost: u32,
    pub contexts: Vec<CastContext>,
    /// A spell that can also be cast in battle costs five times as much on the map (a spell sold
    /// only for the map, or only for battle, is not dearer).
    #[serde(default)]
    pub overland_x5: bool,
    /// The times the battle price it costs on the map, in place of `overland_cost_factor`.
    #[serde(default)]
    pub overland_factor: Option<i32>,
    pub target: SpellTarget,
    pub duration: Duration,
    /// Mana per turn to keep a lasting spell going.
    #[serde(default)]
    pub upkeep: u32,
    /// Strength a dispel must beat.
    #[serde(default)]
    pub dispel_difficulty: u32,
    /// A curse the target can resist when it is cast in a battle.
    #[serde(default)]
    pub save: Option<SpellSave>,
    /// What a spell that harms units without an attack of its own (a battlefield curse, Life
    /// Drain) harms them with: a unit with a defence rule that is immune to one of these types
    /// is not harmed (Wrack, Terror and Black Prayer are death, so death immunity stops them).
    #[serde(default)]
    pub harm_types: super::damage_type::DamageTypes,
    /// The original game's version of this spell ignores the immunity to its death type (Word of
    /// Death, Black Prayer, Terror): the rule setting `death_immunity_exceptions` brings that
    /// back, and without it the spell respects the immunity like every other spell of its kind.
    #[serde(default)]
    pub death_immunity_exception: bool,
    /// The same for magic immunity (the battlefield enchantments and curses the original lets
    /// through): the rule setting `magic_immunity_exceptions` brings that back.
    #[serde(default)]
    pub magic_immunity_exception: bool,
    /// The realms of the creatures the spell may be thrown at; none listed means any unit.
    #[serde(default)]
    pub only_against: Vec<Realm>,
    /// Spells this one is not cumulative with. It cannot be cast on a unit that has one of them
    /// (or, for a global enchantment, on a wizard who keeps it), and while the unit has one its
    /// own bonuses do not count: Stone Skin gives way to Iron Skin.
    #[serde(default)]
    pub not_with: Vec<Id<SpellDef>>,
    /// Abilities a unit has of its own that make this spell pointless: it cannot be cast on a
    /// unit that has one (a unit that flies by nature cannot be given Wind Walking).
    #[serde(default)]
    pub already_able: Vec<Id<AbilityDef>>,
    /// The kinds of unit the spell may be aimed at; none listed means any unit. A unit that is
    /// several things at once, as Torin is a hero and a Life creature, is a valid target when any
    /// one of them is listed. An undead unit passes only as undead.
    #[serde(default)]
    pub unit_only: Vec<UnitKind>,
    /// The spell's bonuses to the attacks only strengthen arms the unit has: its melee attack if
    /// it has one, and a drawn or thrown shot (`weapon::drawn_shot_of`), not a boulder, a spell
    /// shot or a breath (Flame Blade).
    #[serde(default)]
    pub arms_only: bool,
    /// Nothing changes what the spell costs: no books, retorts or enchantments (Wave of Despair).
    #[serde(default)]
    pub fixed_cost: bool,
    /// The computer wizards' difficulty does not change what the spell costs overland (the Spell
    /// of Mastery and the Spell of Return in Caster of Magic).
    #[serde(default)]
    pub ai_cost_exempt: bool,
    /// What the spell does against some attacks to the unit it lasts on (Elemental Armor, Bless,
    /// Righteousness): the same rules as an ability's `defence`.
    #[serde(default)]
    pub defence: Vec<super::damage_type::DefenceRule>,
    pub effects: Vec<EffectRule>,
}

/// The resistance check against a lasting spell that harms its target.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellSave {
    /// Added to the target's resistance (negative: harder to resist).
    pub modifier: i32,
    /// A target immune to one of these damage types cannot be affected at all (a curse of
    /// Sorcery is of the illusion type, one of Death of the death type).
    #[serde(default)]
    pub types: Vec<DamageType>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemDef {
    /// The item number, the id the game passes around.
    pub num: u16,
    /// The alias for human editing.
    pub id: String,
    pub slot: ItemSlot,
    /// The item type; it fixes the slot (see [`ItemKind::slot`]).
    pub kind: ItemKind,
    pub cost: u32,
    /// The plain bonuses: attack, to hit, defence, movement, resistance.
    pub effects: Vec<EffectRule>,
    /// Added to the hero's mana in battle.
    #[serde(default)]
    pub spell_skill: i32,
    /// The size of the resistance penalty put on what the hero's spells hit.
    #[serde(default)]
    pub spell_save: i32,
    /// Special powers (ids in `item_powers.ron`).
    #[serde(default)]
    pub powers: Vec<Id<ItemPowerDef>>,
    /// The spell the hero can cast from the item, and how many times (Spell Charges).
    #[serde(default)]
    pub charges: Option<(Id<SpellDef>, u32)>,
    /// The original's flag byte: set items are left out of the Enchant Item grade, unset ones out
    /// of the Create Artifact grade (`Make_Item`).
    #[serde(default)]
    pub flag: bool,
}

/// The ten item types.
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
}

impl ItemKind {
    /// The hero slot the kind goes in.
    pub fn slot(self) -> ItemSlot {
        match self {
            Self::Sword | Self::Mace | Self::Axe | Self::Bow | Self::Staff | Self::Wand => {
                ItemSlot::Weapon
            }
            Self::Misc => ItemSlot::Misc,
            Self::Shield | Self::Chainmail | Self::Platemail => ItemSlot::Armor,
        }
    }

    /// The pictures of `ITEMS.LBX` that belong to the kind, first and last (the crafting
    /// screen's arrows step through them; `docs/heroes-items-design.md` section 6).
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
            Self::Misc => (72, 106),
            Self::Wand => (107, 115),
        }
    }
}

/// One entry of the item power table (`ITEMPOW.LBX`): a plain bonus or a special power an item
/// can carry, with what it costs to put on one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ItemPowerDef {
    /// The item power number, the id the game passes around.
    pub num: u16,
    /// The alias for human editing.
    pub id: String,
    /// At most one power of a group on an item.
    pub group: u8,
    /// Mana cost of adding the power to an item.
    pub cost: u32,
    /// The item types that may carry it.
    pub kinds: Vec<ItemKind>,
    /// Special powers: the realm and the number of books a wizard needs to add it.
    #[serde(default)]
    pub realm: Option<Realm>,
    #[serde(default)]
    pub books: u32,
    /// Only Create Artifact can add it, whatever it costs (Enchant Item also has its limit of
    /// cost, `enchant_max_power_cost`).
    #[serde(default)]
    pub artifact_only: bool,
    /// Neither spell can add it: it comes only on items that are found or bought.
    #[serde(default)]
    pub found_only: bool,
    /// Plain bonuses: what it adds (movement in whole moves; spell save is the size of the penalty).
    #[serde(default)]
    pub bonus: Option<(PowerBonus, i32)>,
    /// The lasting spell (an id of `spells.ron`) the power puts on the hero that carries the item.
    #[serde(default)]
    pub spell: Option<Id<SpellDef>>,
    /// The ability the power gives the carrier: a special attack, or Merging.
    #[serde(default)]
    pub attack: Option<Id<AbilityDef>>,
    /// More abilities the carrier gets, whatever attacks it makes (a weapon's `attack` counts
    /// for that weapon's attacks only).
    #[serde(default)]
    pub abilities: Vec<Id<AbilityDef>>,
    /// Added to the carrier's melee attack on top of the item's own attack bonus (Flaming 3,
    /// Giant Strength 1).
    #[serde(default)]
    pub melee_bonus: i32,
    /// What the bonus dice of `melee_bonus` and `ranged_bonus` are made of (Flaming: fire).
    #[serde(default)]
    pub bonus_types: Vec<DamageType>,
    /// Added to the carrier's ranged attack on top of the item's own attack bonus, for an item of
    /// one of the `ranged_kinds` (any item that counts for the ranged attack when that is empty).
    #[serde(default)]
    pub ranged_bonus: i32,
    #[serde(default)]
    pub ranged_kinds: Vec<ItemKind>,
    /// The power that puts a spell with charges in the item (a design names the spell and the
    /// charges instead of listing it).
    #[serde(default)]
    pub holds_spell: bool,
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
    /// Hit points of the carrier.
    Health,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelDef {
    /// Experience needed to reach this level.
    pub xp: u32,
    pub effects: Vec<EffectRule>,
}

/// Experience thresholds and what each level grants (units and heroes share the mechanism).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LevelPathDef {
    /// The level path's number (ours: counted from 1 in the alphabetical order of the ids).
    pub num: u16,
    /// The alias for human editing.
    pub id: String,
    pub levels: Vec<LevelDef>,
    /// Levels above the last one experience reaches: only Warlord, Crusade and the like lift a
    /// unit into them (Ultra-Elite and Champion for normal units).
    #[serde(default)]
    pub bonus: Vec<BonusLevelDef>,
}

/// A level that experience alone never gives.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BonusLevelDef {
    pub effects: Vec<EffectRule>,
}

impl LevelPathDef {
    /// Levels in all, those experience gives and the bonus levels.
    pub fn level_count(&self) -> usize {
        self.levels.len() + self.bonus.len()
    }

    /// The effects of level `index` (0-based), bonus levels last.
    pub fn level(&self, index: usize) -> Option<&[EffectRule]> {
        match self.levels.get(index) {
            Some(l) => Some(&l.effects),
            None => self
                .bonus
                .get(index - self.levels.len())
                .map(|b| &b.effects[..]),
        }
    }
}

/// A mineral a mineral site turns into, by one chance in `one_in` (for each level of the mineral
/// setting, the last one for any beyond them; 0 never), when its square is one of `terrain` on one
/// of `planes`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MineralBonus {
    /// The feature number of the mineral.
    pub feature: u16,
    pub terrain: Vec<TerrainClass>,
    pub planes: Vec<crate::map::Plane>,
    pub one_in: Vec<u32>,
}

/// How the minerals of a plane are rolled in blocks of land, as Caster of Magic's generator does
/// (`ore.ini`, task 1244): the plane is cut in blocks `block` squares apart, each of
/// 2 x `block` squares each way, and each block rolls `rolls` percent of an ore on a random square
/// of it, whatever the square is: sea and rivers lose it; grassland becomes one of the terrains
/// of `grassland` first; a forest holds wild game one time in so many and becomes one of `bare`
/// if not; a swamp likewise holds nightshade; hills, mountains and desert hold what the
/// mineral spawn rules of the level say (and `mineral_bonus`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OreBlocks {
    pub block: u32,
    /// Percents of an ore a block rolls, for each plane and then each level of the mineral
    /// setting.
    pub rolls: Vec<Vec<u32>>,
    /// The feature numbers of wild game and nightshade, and their chances in a hundred on a
    /// forest and on a swamp.
    pub wild_game: u16,
    pub wild_game_percent: u32,
    pub nightshade: u16,
    pub nightshade_percent: u32,
    /// What grassland that is rolled becomes, by weight.
    pub grassland: Vec<(TerrainClass, u32)>,
    /// What a forest or swamp that holds no food or herb becomes, by weight.
    pub bare: Vec<(TerrainClass, u32)>,
}

/// One level of the climate setting: how much of the land it makes, as percents of the normal
/// climate's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Climate {
    pub desert_percent: u32,
    pub swamp_percent: u32,
    pub river_percent: u32,
}

impl Climate {
    /// The climate of a game that has only one.
    pub const NORMAL: Climate = Climate {
        desert_percent: 100,
        swamp_percent: 100,
        river_percent: 100,
    };
}

/// One level of the magic power setting: how much of its power a node yields, and the word the
/// options step shows for it (the text key `options.magic_<id>`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MagicLevel {
    pub id: String,
    /// A node's power at this level, as a percent of its power with the level's own addition
    /// (`NodeRules::power_add`).
    pub percent: u32,
}

/// Tunable numbers that are not content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RulesConfig {
    /// Unrest percent caused by each tax rate.
    pub tax_unrest_percent: Vec<u8>,
    /// Gold each citizen who is not a rebel pays at each tax rate, in quarters (4 is one gold);
    /// one entry for each rate.
    pub tax_gold_quarters: Vec<u32>,
    /// Unrest (in tens of percent) in a city of one race under a capital of another:
    /// `{capital race: {city race: unrest}}`, both by number. Empty means none.
    pub racial_unrest: BTreeMap<u16, BTreeMap<u16, i8>>,
    /// What a spell cast in battle costs the further it is from the wizard's fortress.
    pub casting_range: CastingRange,
    /// What wizards ask for goods in a trade.
    pub trade: TradeRules,
    /// The turns of upkeep that count beside the price in what a thing costs over the time it
    /// serves (a unit, a lasting spell, the creatures a spell brings): gold, food and mana alike.
    /// Read by the builders and by the AI's rating of spells (task 874).
    pub upkeep_turns: u32,
    /// The turns of a player's city output that count in its military strength beside its army,
    /// at `trade.gold_per_rating` a spearman: what it can raise while a war lasts (task 880).
    pub war_turns: u32,
    /// How the combat forecast words how the sides compare.
    pub forecast: ForecastRules,
    /// Relations, treaties and negotiations.
    pub diplomacy: DiplomacyRules,
    /// The offers of mercenaries and heroes.
    pub offer: OfferRules,
    /// The growth of an outpost.
    pub outpost: OutpostRules,
    /// A city's economy, buying and selling, conquest, healing and the neutral cities.
    pub city: CityRules,
    /// Roads and purifying.
    pub work: WorkRules,
    /// The magic nodes.
    pub node: NodeRules,
    /// The random events.
    pub events: EventRules,
    /// The final score.
    pub score: ScoreRules,
    /// Raiders, monsters and the big events of the world.
    pub threat: ThreatRules,
    /// The fewest defenders a city wants: `(from figures, defenders)` pairs in rising order of
    /// figures; a city below the first has none.
    pub garrison_minimum: Vec<(u32, u32)>,
    /// Where a city's size class starts: the citizens at which class 1, class 2 and so on begin, in
    /// rising order; a city below the first (an outpost) is class 0, so a city's class is the number
    /// of entries it has reached. The words for the classes are in the text files (`city_size.*`).
    pub city_size_from: Vec<u32>,
    /// The Arcanus races (race numbers) a computer wizard may have above Normal difficulty when
    /// `RuleSettings::limit_ai_races` is on.
    pub limited_ai_races: Vec<Id<RaceDef>>,
    /// From this difficulty rank on (`LevelDef::rank`) the computer wizards are held to
    /// `limited_ai_races` when `RuleSettings::limit_ai_races` is on; below it they choose freely.
    pub limited_ai_races_from: u8,
    /// The pairs of realms (realm numbers) a computer wizard's books may be merged in, when the
    /// setting `ai.wizards.consolidate_percent` asks for it, in the order they are tried (ReMoM
    /// `Consolidate_Spell_Book_Realms`, `INITGAME.c`). A coin flip says which of a pair takes the
    /// books of the other: heads, the first. A pair is listed once.
    pub mergeable_realms: Vec<(Realm, Realm)>,
    /// How a computer wizard is made from nothing, for the levels whose `ai.wizards.way` is
    /// `Scratch`.
    #[serde(default)]
    pub scratch_wizards: ScratchWizardRules,
    /// The minerals (feature numbers) a world event can put on the map.
    pub event_ores: Vec<u16>,
    /// The levels of the mineral setting (poor, fair, rich), each the number of mineral sites a
    /// plane gets as a percent of what `world.mineral_percent_*` says. One level (or none) leaves
    /// the setting out of the game; otherwise exactly three, the way the setting names them.
    /// A spawn rule can hold for some levels only (`SpawnRule::levels`).
    #[serde(default)]
    pub mineral_amount_percent: Vec<u32>,
    /// Minerals a mineral site may turn into, whatever it rolled (Caster of Magic's extra
    /// adamantium on Myrror).
    #[serde(default)]
    pub mineral_bonus: Vec<MineralBonus>,
    /// Minerals rolled in blocks of land (Caster of Magic); None: the share of the squares that
    /// can hold one, `world.mineral_percent_*` of the settings.
    #[serde(default)]
    pub ore_blocks: Option<OreBlocks>,
    /// The levels of the climate setting (dry, normal, wet), as the mineral levels are.
    #[serde(default)]
    pub climates: Vec<Climate>,
    /// The levels of the magic power setting, weakest first, as many as the game offers; with none
    /// the setting is one level that leaves a node's power as it is.
    #[serde(default)]
    pub magic_levels: Vec<MagicLevel>,
    /// The wizard: the start, the costs of spells, the limits.
    pub wizard: WizardRules,
    /// Making, holding and moving magic items.
    pub item: ItemRules,
    /// The abilities the rules treat as a group, by number.
    pub abilities: AbilityRules,
    /// The numbers of the overland spells and curses.
    pub spell_effects: SpellEffectRules,
    /// Experience, fame and the level Heroism gives.
    pub renown: RenownRules,
    /// What a hero's random picks draw from.
    pub hero_picks: Vec<PickRow>,
    /// The rows of the content that a setting of the game changes.
    pub targets: SettingTargets,
}

impl RulesConfig {
    /// How many levels the mineral setting has: 1 when the content has no choice.
    pub fn mineral_level_count(&self) -> usize {
        self.mineral_amount_percent.len().max(1)
    }

    /// The level of the mineral setting `set` asks for, kept to the levels there are.
    pub fn mineral_level(&self, set: u8) -> u8 {
        set.min(u8::try_from(self.mineral_level_count() - 1).unwrap_or(u8::MAX))
    }

    /// The number of mineral sites at `set`, as a percent of the setting's own.
    pub fn mineral_amount(&self, set: u8) -> u32 {
        self.mineral_amount_percent
            .get(usize::from(self.mineral_level(set)))
            .copied()
            .unwrap_or(100)
    }

    /// How many levels the magic power setting has: 1 when the content has no choice.
    pub fn magic_level_count(&self) -> usize {
        self.magic_levels.len().max(1)
    }

    /// The level of the magic power setting `set` asks for, kept to the levels there are.
    pub fn magic_level(&self, set: u8) -> u8 {
        set.min(u8::try_from(self.magic_level_count() - 1).unwrap_or(u8::MAX))
    }

    /// What a node yields at the magic power `set`, as a percent.
    pub fn magic_percent(&self, set: u8) -> u32 {
        self.magic_levels
            .get(usize::from(self.magic_level(set)))
            .map_or(100, |l| l.percent)
    }

    /// The text keys of the levels of the magic power setting, weakest first.
    pub fn magic_keys(&self) -> Vec<String> {
        self.magic_levels
            .iter()
            .map(|l| format!("options.magic_{}", l.id))
            .collect()
    }

    /// How many levels the climate setting has: 1 when the content has no choice.
    pub fn climate_level_count(&self) -> usize {
        self.climates.len().max(1)
    }

    /// The climate `set` asks for, kept to the levels there are.
    pub fn climate(&self, set: u8) -> Climate {
        let last = self.climate_level_count() - 1;
        self.climates
            .get(usize::from(set).min(last))
            .copied()
            .unwrap_or(Climate::NORMAL)
    }

    /// The unrest (in tens of percent) of a city of the race numbered `city` under a capital of
    /// `capital`; `None` when the table says nothing of the pair.
    pub fn unrest_between(&self, capital: u16, city: u16) -> Option<i8> {
        self.racial_unrest.get(&capital)?.get(&city).copied()
    }
}

/// The rules of the battle (`battle.ron`): strengths of the attacks the abilities and fields make,
/// the defence they give, what a spell shot or a mana leak costs, the limits, the scenery of the field
/// and what the walls of a city do. The battle rules stand by themselves: nothing of them is in
/// Switches and numbers of behaviour that differs between rule sets. The default is the game's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub struct BattleChanges {
    /// The defenders of a city under Heavenly Light, and of a node a Guardian Spirit holds, have
    /// so much more melee, ranged, defense and resistance, and magical weapons.
    pub blessed_defenders: i32,
    /// A Spell Ward lets creatures of its realm in, weakened by so much to hit, defense and
    /// resistance, in place of barring them.
    pub ward_weakens: Option<(i32, i32, i32)>,
    /// The defenders of a Flying Fortress fly.
    pub fortress_lifts_defenders: bool,
    /// Only the melee attack of a held unit takes the web down.
    pub web_melee_only: bool,
    /// What Cracks Call does to a unit that falls in, in place of killing it: at least so much, or
    /// so much a figure, gone for good.
    pub fissure_damage: Option<(i32, u32)>,
    /// The hit points every unit of a wizard with Herb Mastery gets back as its turn begins.
    pub herb_mastery_heals: i32,
    /// A unit still confused when the battle ends deserts.
    pub confused_desert: bool,
    /// A hasted unit strikes twice but strikes back only once.
    pub haste_counters_once: bool,
    /// The added resistance of the check of a Stasis cast in battle, which makes the target sleep
    /// through the rest of it; `None`: Stasis is not cast in battle.
    pub stasis_in_battle: Option<i32>,
    /// A unit taken by Possession or Creature Binding cannot be freed by a dispel.
    pub taken_undispellable: bool,
    /// Holy Armor: a unit of at most this defence gets this much more of it, any other one more
    /// die face to block.
    pub holy_armor: Option<(i32, i32)>,
    /// Raise Dead gives back this percent of health in place of figures; the unit cannot be
    /// healed or raised again and counts as a creature until the battle ends.
    pub raise_dead_health_percent: Option<u32>,
    /// What an animated unit gains in melee, defence and to hit; it has Weapon Immunity, and one
    /// that fought for the enemy dies again when the battle ends.
    pub animate_bonus: Option<i32>,
    /// Animate Dead takes the dead of either side, not only the caster's own; a unit that is
    /// Magic Immune is refused unless it was the caster's (task 1104).
    pub animate_foes: bool,
    /// Animate Dead no longer refuses a unit immune to Death magic (task 1104).
    pub animate_death_creatures: bool,
    /// Defence the city's defenders gain in every fight at a city that has walls or a Wall of
    /// Fire, on top of the wall's own bonus (task 1106). 0 gives nothing.
    pub garrison_defense: i32,
    /// Only this many defence dice are rolled with the unit's to-block bonus (or penalty); the
    /// rest roll at the base chance (task 1107). `None`: all of them.
    pub block_bonus_dice: Option<i32>,
    /// A dispel of a Wall of Fire or Wall of Darkness that was on the city before the battle
    /// meets the difficulty of the overland spell that put it there (the `overland_x5` factor),
    /// not the battle spell's (task 1110).
    #[serde(default)]
    pub city_walls_resist_as_overland: bool,
    /// Who dies in Black Sleep cannot be raised.
    /// Wall of Darkness stops shots out as well as in.
    pub wall_of_darkness_both_ways: bool,
    /// The fields a Cloud of Shadow lays on the defender's side besides Darkness.
    pub cloud_of_shadow_fields: Vec<String>,
    /// The combat spells of a wizard who has researched the Spell of Mastery are not countered.
    pub mastery_is_uncounterable: bool,
    /// Warp Creature never picks a harm the unit already has.
    pub warp_never_repeats: bool,
}

/// What a trap does (Install Trap, `docs/warlord.md`): it attacks the first enemy that ends its turn on
/// it, and holds the one it hurts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct TrapRules {
    /// Dice of the attack for each of the most moves of the unit that set it, and at least `least_strength`.
    pub strength_per_move: i32,
    pub least_strength: i32,
    /// The chance to hit of each die, in percent (the normal chance doubled).
    pub hit_percent_more: i32,
    /// Turns a unit that took damage from the trap cannot move or act.
    pub trapped_turns: u32,
}

/// What Sapping Wall does to the units on the section it destroys (Warlord's `COSpell.CAS`, Disrupt).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SappingRules {
    /// The dice of the blow, each unit of the other side on the section takes it once.
    pub strength: i32,
    /// The chance to hit of each die, in percent more than the usual (the normal chance doubled).
    pub hit_percent_more: i32,
}

/// What Tactical Retreat asks of a unit (Warlord's `UnitCalc.CAS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RetreatRules {
    /// The unit can retreat only after losing at least this percent of its hit points.
    pub at_least_lost_percent: i32,
}

/// What Big Red Button does (Warlord's self-destruction, `COSpell.CAS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SelfDestructRules {
    /// The hit points each living figure of every unit on or next to the square loses, defence ignored.
    pub damage_per_figure: i32,
    /// The unit can set it off only with this percent of its hit points left or fewer.
    pub at_most_percent: i32,
}

/// `rules.ron`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct BattleRules {
    /// Behaviour a mod may change.
    #[serde(default)]
    pub changes: BattleChanges,
    /// The strength of the fire attack Immolation adds to a melee attack.
    pub immolation_strength: i32,
    /// The blows Invulnerability stops on top of the defence roll.
    pub invulnerability_block: i32,
    /// Mana a Mana Leak takes from a caster each turn.
    pub mana_leak_drain: i32,
    /// The defence a unit gains against an attack from outside a walled city: on a standing
    /// wall, and elsewhere in the city (`wall_defence` everywhere with `walls_cover_city`).
    pub wall_defence: i32,
    pub city_defence: i32,
    /// The strength of Call Lightning's bolt, and of a Wall of Fire's burn.
    pub call_lightning_strength: i32,
    pub wall_of_fire_strength: i32,
    /// The strength of the dispel a magic node's realm sets against the spells of other realms
    /// (percent chance by the dispel formula), and the bonus its aura gives its creatures.
    pub node_counter_strength: u32,
    pub node_aura_bonus: i32,
    /// What each enemy spell takes from a Counter Magic reserve.
    pub counter_magic_drain: u32,
    /// A Counter Magic of this strength whatever was paid for it, which lets a spell through
    /// with a chance of its cost over what is left, in place of the dispel roll (none: the
    /// strength is the mana paid).
    #[serde(default)]
    pub counter_magic_pool: Option<u32>,
    /// The mana one spell shot costs a caster.
    pub shot_mana: i32,
    /// The hit points of the web that holds a unit.
    pub web_hits: i32,
    /// A battle is a draw after this many turns.
    pub turn_limit: u32,
    /// The least and the most mana a Power Drain takes.
    pub power_drain_min: i32,
    pub power_drain_max: i32,
    /// The penalty to the resistance roll that frees a unit from Stasis.
    pub freeing_modifier: i32,
    /// Magic Vortex: random moves a turn, the damage it crushes a unit with, the strength of its
    /// bolt, and the damage to the city it adds each turn inside it.
    pub vortex_random_moves: usize,
    pub vortex_crush_damage: i32,
    pub vortex_bolt_strength: i32,
    pub vortex_city_damage: u32,
    /// The trap of Install Trap and the state it leaves.
    pub trap: TrapRules,
    /// The blow of Sapping Wall.
    pub sapping: SappingRules,
    /// The blast of Big Red Button.
    pub self_destruct: SelfDestructRules,
    /// The condition of Tactical Retreat.
    pub retreat: RetreatRules,
    /// How thick the scenery of the field is.
    pub scenery: SceneryRules,
    /// What the walls of a city do.
    /// The moves it takes to cross the squares of the field.
    pub movement: MovementRules,
    pub city_wall: CityWallRules,
    /// Where the units of each side start.
    pub deployment: DeploymentRules,
    /// The die of the blows and the blocks.
    pub combat_die: CombatDie,
    /// The percent of its defence a unit rolls against an armour piercing attack.
    pub armor_piercing_defense_percent: i32,
    /// A unit over the fissure of a Cracks Call falls in one time in this many.
    pub fissure_one_in: u32,
    /// The die of a resistance check, and the roll of a dispel.
    pub resistance_die: i32,
    pub dispel_die: u32,
    /// The pluses and minuses to hit and to block.
    pub to_hit: ToHitRules,
    /// What weapons of quality 1, 2 and 3 add to the attacks and the defence.
    pub weapon_material_bonus: Vec<i32>,
    /// What the Lucky ability gives.
    pub lucky: LuckyRules,
    /// The spells on the whole field.
    pub fields: FieldRules,
    /// The touches of special attacks.
    pub touches: TouchRules,
    /// The battle spells that act in a way of their own.
    pub spells: BattleSpellRules,
    /// The most Magic Vortices on a field, and the odds of a vortex's bolt.
    pub vortex_most: usize,
    pub vortex_bolt_one_in: u32,
    /// The hit points a regenerating unit gets back a turn.
    pub regeneration_heals: i32,
    /// Added to the resistance of the check against Cause Fear (and a Cloak of Fear).
    pub fear_modifier: i32,
    /// The moves a shot costs.
    pub shot_moves: crate::half_int::HalfInt,
    /// The squares a summoned demon may appear on.
    pub demon_squares: usize,
    /// The losses of the units that flee.
    pub flee: FleeRules,
    /// The percent of the reserve a battle in the background may spend by default.
    pub background_mana_percent: u32,
}

impl BattleRules {
    /// The chance that a resistance check fails: a roll of the resistance die over `resistance`
    /// and `modifier` (`resistance::resistance_failure` makes the roll).
    pub fn resistance_failure_chance(&self, resistance: i32, modifier: i32) -> f32 {
        let die = self.resistance_die.max(1);
        (die - resistance.saturating_add(modifier).clamp(0, die)) as f32 / die as f32
    }

    /// The defence left against an armour piercing attack.
    pub fn pierced(&self, defense: i32) -> i32 {
        defense.saturating_mul(self.armor_piercing_defense_percent) / 100
    }

    /// What weapons of this quality add to the attacks and the defence (0: plain weapons).
    pub fn weapon_bonus(&self, quality: u8) -> i32 {
        usize::from(quality)
            .checked_sub(1)
            .and_then(|i| self.weapon_material_bonus.get(i))
            .copied()
            .unwrap_or(0)
    }

    /// The odds that a unit over a fissure falls in.
    pub fn fissure_odds(&self) -> f32 {
        1.0 / self.fissure_one_in.max(1) as f32
    }

    /// The problems of the numbers the rolls are made with: a die without a side that can fail or
    /// succeed as said, a percent outside 0 to 100, odds of one in nothing, a divisor of zero.
    pub fn problems(&self) -> Vec<crate::issue::ContentIssue> {
        const F: &str = "battle.ron";
        let mut p = crate::issue::Issues::new();
        let die = self.combat_die;
        if die.sides < 1 {
            p.out_of_range(F, "combat_die", "sides", die.sides, "at least 1");
        }
        if die.success_from < 1 || die.success_from > die.sides {
            p.out_of_range(
                F,
                "combat_die",
                "success_from",
                die.success_from,
                "a side of the die",
            );
        }
        if die.plus_sides < 1 {
            p.out_of_range(F, "combat_die", "plus_sides", die.plus_sides, "at least 1");
        }
        let percent = self.armor_piercing_defense_percent;
        if !(0..=100).contains(&percent) {
            p.out_of_range(F, "", "armor_piercing_defense_percent", percent, "0 to 100");
        }
        if self.fissure_one_in == 0 {
            p.out_of_range(F, "", "fissure_one_in", 0, "at least 1");
        }
        if self.city_wall.ring > 2 {
            p.out_of_range(F, "city_wall", "ring", self.city_wall.ring, "at most 2");
        }
        let lightning = self.fields.call_lightning;
        for (record, field, value) in [
            ("", "resistance_die", i64::from(self.resistance_die)),
            ("", "dispel_die", i64::from(self.dispel_die)),
            ("", "vortex_bolt_one_in", i64::from(self.vortex_bolt_one_in)),
            (
                "to_hit",
                "range_penalty_squares",
                i64::from(self.to_hit.range_penalty_squares),
            ),
            ("call_lightning", "one_in", i64::from(lightning.one_in)),
            ("", "demon_squares", self.demon_squares as i64),
        ] {
            at_least_one(&mut p, record, field, value);
        }
        if let Some(f) = self.fields.fortress_lightning {
            for (field, value) in [
                ("skill_divisor", f.skill_divisor),
                ("divide", f.divide),
                ("turns_skill_divisor", f.turns_skill_divisor as i32),
            ] {
                at_least_one(&mut p, "fortress_lightning", field, i64::from(value));
            }
        }
        if lightning.least_bolts > lightning.most_bolts {
            p.out_of_range(
                F,
                "call_lightning",
                "least_bolts",
                lightning.least_bolts,
                "at most most_bolts",
            );
        }
        for (record, field, value) in [
            ("flee", "loss_percent", self.flee.loss_percent),
            ("flee", "hero_loss_percent", self.flee.hero_loss_percent),
            (
                "spells",
                "raise_dead_figures_percent",
                self.spells.raise_dead_figures_percent,
            ),
            ("", "background_mana_percent", self.background_mana_percent),
        ] {
            super::battle_number::percent(&mut p, record, field, i64::from(value));
        }
        self.movement.problems(&mut p);
        p.into_vec()
    }
}

/// The block of squares where a side's units start: they fill the columns (the x of the square, the
/// front one first), each column's rows (the y of the square) in the order given, the first
/// places going to the first units. The square of a lair's structure is skipped for the defenders.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct DeployBlock {
    pub columns: Vec<i32>,
    pub rows: Vec<i32>,
}

impl DeployBlock {
    /// The squares of the block in the order the units take them.
    pub fn squares(&self) -> Vec<(i32, i32)> {
        self.columns
            .iter()
            .flat_map(|&x| self.rows.iter().map(move |&y| (x, y)))
            .collect()
    }
}

/// Where the units start in a field battle and in a city battle (`deployment` of `battle.ron`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct DeploymentRules {
    /// With more shooters than this, melee strong ones move to the front.
    pub shooters_move_above: usize,
    /// The units the front holds before no more shooters move up.
    pub front_units: usize,
    pub attacker: DeployBlock,
    pub defender: DeployBlock,
    pub city_attacker: DeployBlock,
    /// The defenders of a city (at a wizard's fortress they also keep off the fortress's square).
    pub city_defender: DeployBlock,
}

/// What the walls of a city do in a battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CityWallRules {
    /// How many squares out from the four by four of the houses the walls stand: 0 on its edge
    /// squares, as in the original; 1 round it, a six by six (the mod `large_city_walls`). At most 2.
    pub ring: u8,
    /// A standing tower (a corner of the wall) can be entered by a unit: no, as in the original. When
    /// it cannot, nobody moves onto it, flying or teleporting units included, no summoned or merged
    /// unit comes up on it and a confused unit does not wander onto it. A broken tower can be entered.
    pub tower_enterable: bool,
    /// A unit on foot can step onto a standing wall section from outside (not the gate's, not a tower).
    pub section_enterable: bool,
    /// A flying, teleporting or non-corporeal unit can cross a standing wall section (the walkers' rule
    /// above applies to it when not).
    pub passers_cross: bool,
    /// A unit on foot can step onto the gate's square from outside while its wall stands.
    pub gate_enterable: bool,
    /// The gate, a feature of the wall: its square, counted from the corner of the city area (the
    /// wall's north-west tower). It must be a wall square that is not a corner; a test checks it.
    pub gate: (i32, i32),
    /// The chance in a hundred that a wall crusher's blow on a standing wall section brings it down: a
    /// blow in melee (also the one on a unit standing on the wall), and a shot.
    pub crush_melee_percent: u32,
    pub crush_ranged_percent: u32,
}

/// What fighting earns: experience, fame and the levels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct RenownRules {
    /// The levels of a fallen hero that cost its side a point of fame.
    pub hero_levels_per_fame: i32,
    /// Experience a won battle gives each surviving unit of the winner for each dead enemy unit,
    /// and the point every unit gains each turn.
    pub xp_per_kill: u32,
    pub xp_per_turn: u32,
    /// Units dead on one side that cost it a point of fame and earn the other side one.
    pub fame_kills: usize,
    /// A fantastic unit that costs this much (its mana budget) is a very rare foe: another point.
    pub rare_foe_cost: u32,
    /// The fame Just Cause adds while it lasts, and the conqueror of a fortress city gains.
    pub just_cause_fame: i32,
    pub fortress_prize_fame: i32,
    /// The level (from 0) Heroism lifts a unit to.
    pub heroism_level: usize,
    /// What Charmed adds to a hero's resistance: enough to pass every check.
    pub charmed_resistance: i32,
}

/// What Lycanthropy takes off the unit it turns into werewolves.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LycanthropyClears {
    /// Spells that end on the unit.
    pub spells: Vec<SpellId>,
    /// Abilities it was given for good (what the ores of the city that made it gave).
    pub abilities: Vec<Ability>,
    /// The quality of its weapons goes back to normal.
    pub weapon_quality: bool,
}

/// Focus Magic: what a magical ranged or breath attack gains, the least strength and the shots
/// of one made new, the attack a unit without either gets, and the ability that gives a caster
/// more mana.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FocusNumbers {
    pub ranged: i32,
    pub least: i32,
    pub ammo: i32,
    pub bolt: Option<Ability>,
    pub casting: Option<Ability>,
}

/// Altar of Peace: the research of the city is `base` plus `percent` of the average standing with
/// the wizards met, from 0 to `most`; a standing is the number of the treaty.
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

/// Uranus' Blessing: the power each building of the city tagged `UranusPower` gives on top, the
/// casting skill points each one tagged `UranusSkill` gives, and the Counter Magic its defender
/// starts with.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UranusNumbers {
    pub power: i32,
    pub skill: i32,
    pub counter_magic: u32,
}

/// Power Link: a spell that costs less than `cheap_below` gives `cheap_times` its cost, a dearer
/// one what it is short of `up_to`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PowerLinkNumbers {
    pub cheap_below: u32,
    pub cheap_times: u32,
    pub up_to: u32,
}

/// Divine Order: what it adds to casting costs, in percent (negative: cheaper).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DivineOrderNumbers {
    pub city_and_unit_percent: i32,
    pub global_percent: i32,
    pub summon_percent: i32,
    pub combat_percent: i32,
}

/// Whose squares a dispel of a whole square may be cast at (`OverlandChanges::dispel_squares`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DispelSquare {
    /// A square with the caster's own city or unit, or a warped node.
    Own,
    /// A square with another wizard's city or unit; never a node.
    Foreign,
}

/// Switches and numbers of overland behaviour that differs between rule sets. The default is the
/// game's own.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub struct OverlandChanges {
    /// Gaia's Blessing raises the most citizens by this percent in place of the land's food.
    pub gaia_size_percent: Option<u32>,
    /// What Gaia's Blessing multiplies the production of a forest by (0: by 2).
    pub gaia_forest_factor: u32,
    /// The rebels Stream of Life calms; `None`: all.
    pub stream_calms: Option<i32>,
    /// The power Life Force gives its wizard for each citizen.
    pub life_force_power_a_citizen: i32,
    /// The power each volcano gives (0: 1).
    pub volcano_power: i32,
    /// Earthquake, Call the Void, Raise Volcano and Meteor Storm end an outpost that is no fortress.
    pub strikes_end_outposts: bool,
    /// Earthquake leaves a floating city alone and no ward keeps it off.
    pub earthquake_spares_floating: bool,
    /// The percent of each building's collapse under a raised volcano (0: `collapse_percent`).
    pub volcano_collapse_percent: u32,
    /// Raise Volcano is refused on a river.
    pub no_volcano_on_rivers: bool,
    /// Drain Power takes this much and this percent of the reserve, and the caster gains it as
    /// skill; `None`: the dice.
    pub drain: Option<(i32, u32)>,
    /// A warped node gives its caster this percent of its power and its owner the rest, in place
    /// of costing the owner.
    pub warp_node_share: Option<i32>,
    /// What Disjunction's difficulty counts for in percent: its chance is the strength over that.
    pub disjunction_percent: Option<u32>,
    /// Under another wizard's Eternal Night: what religious buildings keep of their power, in
    /// percent, and what non-death units lose of their resistance.
    pub eternal_night: Option<(u32, i32)>,
    /// Evil Presence ends what religious buildings calm, not their power, and the training
    /// buildings do nothing.
    pub evil_presence_calm: bool,
    /// Consecration purifies the corrupted squares of its city as each turn ends.
    pub consecration_purifies: bool,
    /// What a city under Heavenly Light makes of power.
    pub heavenly_light_power: i32,
    /// A dispel of a whole square attacks only the curses there: the enchantments on a city or a
    /// unit of another than their caster.
    pub area_dispel_curses_only: bool,
    /// Earth Lore also shows what guards the lairs, nodes and towers of its block: the wizard
    /// knows their guards as after a fight for the site (task 1108).
    pub earth_lore_shows_guards: bool,
    /// The spells that dispel a whole square and whose square the program asks of them
    /// (`Square_Has_Disenchant_Target`, task 1108): the others take any square.
    pub dispel_squares: Vec<(SpellId, DispelSquare)>,
    /// Casting Holy Arms ends its wizard's Holy Weapons.
    pub holy_arms_ends_holy_weapons: bool,
    /// No ward or Consecration keeps an Earthquake off a city: it shakes the ground below.
    pub earthquake_ignores_wards: bool,
    /// Meteor Storm spares its caster's units.
    pub meteor_spares_own: bool,
    /// Evil Omens makes the spells of the other wizards dearer, not its keeper's own.
    pub evil_omens_spares_keeper: bool,
    /// The power a node held by a Guardian Spirit gives more.
    pub guardian_node_power: i32,
    /// Time Stop's upkeep grows by the first each turn and the second for each town taken, and
    /// nothing is looted; `None`: it stays.
    pub time_stop_growth: Option<(i32, i32)>,
    /// Seismic Mastery's wizard aims the earthquake, in place of the largest enemy city.
    pub seismic_is_aimed: bool,
    /// Spell Binding copies the spell and leaves it standing; the rounds before the next use
    /// after the first and after a later one, and the most uses.
    pub binding_copies: Option<(u32, u32, u32)>,
}

/// What the overland spells do: chances in percent of a hundred, strengths, penalties, and the
/// buildings and realms they single out (numbers of `buildings.ron`, `realms.ron`, `units.ron`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SpellEffectRules {
    /// Behaviour of the overland and city spells a mod may change.
    #[serde(default)]
    pub changes: OverlandChanges,
    /// Wind Mastery: the movement in percent of the keeper's ships and fliers, and of the others'.
    pub wind_mastery_own_percent: i32,
    pub wind_mastery_other_percent: i32,
    /// The die of the chance Suppress Magic takes against a spell: `Random(suppress_magic_die)` not
    /// over its share of the strength against the difficulty.
    pub suppress_magic_die: u32,
    /// Cruel Unminding takes `Random(unminding_die)` percent of the casting skill.
    pub unminding_die: u32,
    /// Call the Void reaches this many squares around its city (corners included).
    pub void_radius: i32,
    /// Gaia's Blessing, each turn on every square of its city's area: purifies a corrupted one 1
    /// time in `gaia_purify_die` (Consecration always), turns a desert to grassland 1 time in
    /// `gaia_desert_die` and a volcano to hills 1 time in `gaia_volcano_die`.
    pub gaia_purify_die: u32,
    pub gaia_desert_die: u32,
    pub gaia_volcano_die: u32,
    /// Charm of Life: the percent of a figure's hits it adds.
    pub charm_of_life_percent: i32,
    /// The levels Crusade adds.
    pub crusade_levels: usize,
    /// A volcano: each building of the city under it collapses, its square gets a mineral, and
    /// it cools into mountains each turn; Armageddon's volcano under a city takes a building, a
    /// unit and a citizen with this chance.
    pub collapse_percent: u32,
    pub mineral_percent: u32,
    /// A volcano goes out each turn with this chance, in thousandths.
    pub cool_per_mille: u32,
    pub armageddon_city_percent: u32,
    /// A corrupted square heals by itself each turn.
    pub corruption_fade_percent: u32,
    /// The unrest another wizard's Armageddon, and a Great Wasting, add to a city.
    pub armageddon_unrest: i32,
    pub wasting_unrest: i32,
    /// Chaos Rift: bolts on each unit in the city every turn, their strength, and the chance a
    /// building falls.
    pub chaos_rift_bolts: u32,
    pub chaos_rift_strength: i32,
    pub chaos_rift_building_percent: u32,
    /// Meteor Storm: the strength of the fire attack on each unit outside a city, and the chance a
    /// building of another wizard's city falls.
    pub meteor_strength: i32,
    pub meteor_building_percent: u32,
    /// Call the Void: the chance each building falls, the damage to each unit, the chance each
    /// square near the city is corrupted and each citizen but the first dies.
    pub void_building_percent: u32,
    pub void_unit_damage: u32,
    pub void_corrupt_percent: u32,
    pub void_citizen_percent: u32,
    /// Nature's Wrath: the chance a unit dies and a building falls.
    pub wrath_unit_percent: u32,
    pub wrath_building_percent: u32,
    /// Great Wasting and Armageddon: `min_squares` plus up to `square_spread - 1` squares a turn,
    /// none within `safe_distance` of the caster's cities, `scatter_tries` draws for them; a sea
    /// square that was rolled is kept with `sea_percent`.
    pub safe_distance: i32,
    pub min_squares: u32,
    pub square_spread: u32,
    pub scatter_tries: u32,
    /// A Stream of Life also heals the units of the Death realm that were not made undead.
    pub stream_heals_death: bool,
    /// Armageddon's squares a turn: this many for each step of the land size, one more than its
    /// number (small 0, medium 1, large 2), in place of `min_squares` and `square_spread`; 0 keeps those.
    pub armageddon_per_land_size: u32,
    /// The same for Doomsday (`doomsday_min_squares` and `doomsday_square_spread` when 0).
    pub doomsday_per_land_size: u32,
    pub sea_percent: u32,
    /// The power a sanctified unit makes each turn.
    pub sanctify_power: i32,
    /// Drought: the citizens taken off the city's size limit, and the tens of people a city over
    /// its limit loses each turn on top of the usual.
    pub drought_size_penalty: u32,
    pub drought_shrink: i32,
    /// Dark Ritual: the power of the city's religious buildings, in percent.
    pub dark_ritual_percent: i32,
    /// Enlightenment: research per citizen, and the experience a hero gains each turn.
    pub enlightenment_research: i32,
    /// AEther Binding: how many times as strong its caster's dispels are.
    pub aether_dispel_power: u32,
    /// Seismic Mastery: the listed cost from which a spell of its wizard shakes an enemy city,
    /// and the power each of its wizard's nodes gives on top.
    pub seismic_cast_cost: u32,
    pub seismic_node_power: i32,
    /// Fairy Ring: the listed cost from which another wizard's spell brings a creature.
    pub fairy_ring_cast_cost: u32,
    /// Fairy Ring: the casting skill that gives a roll for a rarer creature, and each roll's chance
    /// in a hundred.
    pub fairy_ring_skill_per_roll: u32,
    pub fairy_ring_roll_percent: u32,
    pub power_link: PowerLinkNumbers,
    pub divine_order: DivineOrderNumbers,
    pub altar_of_peace: AltarNumbers,
    pub uranus: UranusNumbers,
    pub focus_magic: FocusNumbers,
    /// Blood Lust: the percent of its melee strength a unit strikes a normal unit with.
    pub blood_lust_percent: i32,
    pub enlightenment_hero_xp: u32,
    /// Doomsday: `doomsday_min_squares` plus up to `doomsday_square_spread - 1` corrupted squares
    /// a turn, the unrest in other wizards' cities and their extra shrinking when over the limit.
    pub doomsday_min_squares: u32,
    pub doomsday_square_spread: u32,
    pub doomsday_unrest: i32,
    pub doomsday_shrink: i32,
    /// The unit Lycanthropy makes of a normal unit.
    pub werewolves: Id<UnitDef>,
    /// What Lycanthropy takes off the unit it changes: these spells and abilities, and the
    /// quality of its weapons (task 1105). Empty: the unit keeps all of it.
    #[serde(default)]
    pub lycanthropy_clears: LycanthropyClears,
    /// Black Wind's and Great Unsummoning's penalty to the resistance roll.
    pub black_wind_modifier: i32,
    pub unsummoning_modifier: i32,
    /// Whether Great Unsummoning also strikes the caster's own creatures.
    pub unsummoning_strikes_own: bool,
    /// Drain Power takes the sum of `drain_rolls` rolls of a die of `drain_die` sides.
    pub drain_rolls: u32,
    pub drain_die: u32,
    /// Earthquake: the chance a building falls and a unit that cannot fly or slip through the
    /// ground dies.
    pub earthquake_building_percent: u32,
    pub earthquake_unit_percent: u32,
    /// How hard Spell Lock is to dispel, and the strength of Suppress Magic's standing dispel.
    pub spell_lock_difficulty: u32,
    pub suppress_magic_strength: u32,
    /// The realms whose spells Consecration keeps off the city and the units in it.
    pub consecration_realms: Vec<Realm>,
    /// The City Walls building.
    pub city_walls: Id<BuildingDef>,
    /// The dispel strength each nightshade plant adds (the buildings that allow it carry the tag
    /// `Nightshade`).
    pub nightshade_strength: u32,
    /// The block Earth Lore explores, in squares, centred on the square aimed at.
    pub earth_lore_width: u32,
    pub earth_lore_height: u32,
    /// Enchant Road enchants the roads within this many squares of the square aimed at.
    pub enchant_road_radius: u32,
    /// The unit Floating Island raises.
    pub floating_island: Id<UnitDef>,
    /// The realms whose spells Evil Omens makes dearer.
    pub evil_omens_realms: Vec<Realm>,
    /// The realms whose casting shakes the caster's cities under another wizard's Nature's Wrath.
    pub natures_wrath_realms: Vec<Realm>,
    /// The realms whose spells Life Force and Tranquility stand against.
    pub life_force_realms: Vec<Realm>,
    pub tranquility_realms: Vec<Realm>,
}

/// The rows a setting of the game changes: the retorts that cost two picks under Adamant Alchemy
/// and 2-Pick Myrran and the ships whose capacity the player sets (numbers of `retorts.ron`,
/// `units.ron` and `buildings.ron`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SettingTargets {
    pub alchemy_retort: Id<RetortDef>,
    pub myrran_retort: Id<RetortDef>,
    pub trireme_unit: Id<UnitDef>,
    pub galley_unit: Id<UnitDef>,
    /// The Miners' Guild, which adds to what the ores of a city's area give
    /// (`miners_guild_half_ore`).
    pub miners_guild: Id<BuildingDef>,
}

/// Abilities (numbers of `abilities.ron`) the rules treat as a group, and what they are worth.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct AbilityRules {
    /// What a unit's ability does for how quickly it gets to a square, in percent of its movement
    /// rate (`mobility`): `(ability, percent)`; the best that applies counts, none is multiplied.
    pub mobility: Vec<(Id<AbilityDef>, u32)>,
    /// The same for the movement kind of the unit: flying and swimming.
    pub flying_movement_pct: u32,
    pub swimming_movement_pct: u32,
    /// Abilities that carry the whole stack a unit stands in (pathfinding, wind walking).
    pub stack_carriers: Vec<Id<AbilityDef>>,
    /// What an undead unit is immune to, besides what its kind already is.
    pub undead_immunities: Vec<Id<AbilityDef>>,
    /// The magic ranged attacks, the only ones Arcane Power adds to.
    pub magic_ranged: Vec<Id<AbilityDef>>,
    /// The hero abilities that train the stack, and their super forms.
    pub armsmaster: Id<AbilityDef>,
    pub super_armsmaster: Id<AbilityDef>,
    pub mutation: MutationRules,
}

/// Chaos mutations: what each gives, and the abilities that mark a mutated unit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct MutationRules {
    /// The ability that marks a unit as mutated, and the ones that name its mutation.
    pub mutated: Id<AbilityDef>,
    pub armor_marker: Id<AbilityDef>,
    pub wings_marker: Id<AbilityDef>,
    pub breath_marker: Id<AbilityDef>,
    /// The ability the wings give (flying) and the breath (fire breath).
    pub wings_ability: Id<AbilityDef>,
    pub breath_ability: Id<AbilityDef>,
    /// The thrown-attack ability: a unit with it and a ranged attack of at most
    /// `thrown_most` may still get the breath.
    pub thrown_ability: Id<AbilityDef>,
    pub thrown_most: i32,
    /// Defence the demon-skin armour adds; whole moves a unit with wings has at least; strength
    /// of the fire breath (its `Thrown`).
    pub armor_defense: i32,
    pub wings_moves: i32,
    pub breath_strength: i32,
}

/// What it costs to make an item and how many a wizard may hold and carry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ItemRules {
    /// What the plain item of each kind costs before its powers (a kind not listed costs nothing).
    pub base_cost: Vec<(ItemKind, u32)>,
    /// The defence a kind adds of its own (the mail), on top of its powers.
    pub kind_defense: Vec<(ItemKind, i32)>,
    /// Most powers on one item, and most charges of an embedded spell.
    pub max_powers: usize,
    pub max_charges: u32,
    /// The group of powers that are free to combine (the special powers); the others allow one
    /// power each.
    pub free_group: u8,
    /// The most a single power may cost on an item of Enchant Item.
    pub enchant_max_power_cost: u32,
    /// What moving an item to a hero somewhere else costs, in mana.
    pub transfer_mana: i32,
    /// A random item asked for no value is worth `random_value_base`, plus a hundred-step of
    /// `random_value_step` up to `random_value_steps` times; its powers cost at most
    /// `random_max_power_cost` (Enchant Item: the cap above) and it has at most `random_max_powers`
    /// of them (`enchant_random_powers` from Enchant Item, `other_random_powers` on a kind that is
    /// not in `many_power_kinds`).
    pub random_value_base: u32,
    pub random_value_step: u32,
    pub random_value_steps: u32,
    pub random_max_power_cost: u32,
    pub enchant_random_powers: usize,
    pub many_random_powers: usize,
    pub other_random_powers: usize,
    pub many_power_kinds: Vec<ItemKind>,
    /// A plain power (a stat bonus) on a miscellaneous item costs this many times its price; each
    /// charge of a spell costs this many times the spell's.
    pub misc_plain_factor: u32,
    pub charge_cost_factor: u32,
    /// The anvil gives this percent of an item's value in mana.
    pub anvil_percent: u32,
    /// A prefab item given for a value costs at least this percent of it.
    pub prefab_least_percent: u32,
    /// How many draws the search for a prefab item and for a random item's powers gets.
    pub search_tries: u32,
}

impl WizardRules {
    /// A hero's mana in battle, before its items: 0 for a hero without casting skill, else
    /// `(skill + hero_mana_skill_add) * (level + hero_mana_level_add) * hero_mana_percent / 100 + mana_base`
    /// (`level` is the 0-based level, `mana_base` the hero type's own).
    pub fn hero_mana(&self, skill: i32, level: i32, mana_base: i32) -> i32 {
        if skill <= 0 {
            return 0;
        }
        (skill + self.hero_mana_skill_add)
            * (level + self.hero_mana_level_add)
            * self.hero_mana_percent
            / 100
            + mana_base
    }
}

impl ItemRules {
    /// What the plain item of a kind costs before its powers.
    pub fn base_cost(&self, kind: ItemKind) -> u32 {
        self.base_cost
            .iter()
            .find(|(k, _)| *k == kind)
            .map_or(0, |&(_, c)| c)
    }

    /// The defence the kind adds of its own.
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
    /// The tax rate everyone starts with: a gold for each citizen.
    pub start_tax_rate: u8,
    /// The gold every player starts with (a wizard's is then set by the settings).
    pub start_gold: i32,
    /// The least maximum population of a fortress's land when the map is made, kept through every
    /// pass of the search for a start but the last.
    pub min_start_size: u32,
    /// The food a start must feed, by level of the climate setting (dry, normal, wet), instead of
    /// the size for the wizard's place (`TERRAIN.INI` `MinFood*`); empty: that size. And the most
    /// the minerals of its area may be worth (`FeatureDef::start_value`; `MaxOreQuality`).
    #[serde(default)]
    pub start_food: Vec<u32>,
    #[serde(default)]
    pub start_ore_max: Option<u32>,
    /// The Spell of Mastery costs this percent of the research cost of every spell gained since the
    /// start less.
    pub mastery_gained_percent: i32,
    /// A new wizard's casting skill: this much for each book (before the retorts).
    pub skill_per_book: i32,
    /// The mana upkeep of a summoned or fantastic creature made undead, in percent of its own.
    pub undead_upkeep_percent: i32,
    /// A Noble hero brings this much gold a turn; the empire's spare food sells at this many for a
    /// gold.
    pub noble_hero_gold: i32,
    pub food_per_gold: i32,
    /// Citizens in the capital at the start and how many of them farm (its buildings carry the
    /// tag `CapitalStart`).
    pub capital_figures: u32,
    pub capital_farmers: u32,
    /// The Magic Spirit and the ship a wizard starts with when the game's `starting_units`
    /// settings ask for them.
    pub start_spirit: Id<UnitDef>,
    pub start_ship: Id<UnitDef>,
    /// The most retorts a wizard has, and how many spells are offered for research at once.
    pub max_retorts: usize,
    /// The most retorts a wizard may be made with (`max_retorts` still caps those found later).
    pub max_chosen_retorts: usize,
    /// Picks the creation screen gives for books and retorts.
    pub creation_picks: u8,
    /// Cuts of a spell's cost take their percent of what the others leave; off, they add.
    pub cost_cuts_multiply: bool,
    pub research_slots: usize,
    /// A wizard with less casting skill than this does not resign to the Spell of Return.
    pub resign_below_skill: i32,
    /// A spell cast overland that can also be cast in battle costs this many times the battle
    /// price.
    pub overland_cost_factor: i32,
    /// Alchemy: the percent of what is put in that comes back, before the wizard's retorts
    /// (`Stat::AlchemyPercent`).
    pub alchemy_percent: i32,
    /// Evil Omens: life and nature spells cost this many percent more.
    pub evil_omens_percent: i32,
    /// Each book beyond `book_steps_from` in the realm of a spell takes `book_step_percent` off
    /// its cost and adds as much to its research.
    pub book_steps_from: i32,
    pub book_step_percent: i32,
    /// Books of one realm that take `mastery_discount` research points off the Spell of Mastery.
    pub mastery_discount_books: i32,
    pub mastery_discount: i32,
    /// A hero's mana in battle (see [`WizardRules::hero_mana`]): `(casting skill + hero_mana_skill_add) *
    /// (level + hero_mana_level_add) * hero_mana_percent / 100`, plus the `mana_base` of its type.
    pub hero_mana_percent: i32,
    pub hero_mana_skill_add: i32,
    pub hero_mana_level_add: i32,
    /// The fortress' power in half points: `fortress_half_per_book` for each spellbook up to
    /// `fortress_books_full`, `fortress_half_per_extra_book` for each one beyond.
    pub fortress_half_per_book: i32,
    pub fortress_books_full: i32,
    pub fortress_half_per_extra_book: i32,
    /// The share of its mana a hero standing on the fortress adds to the wizard's casting skill: one
    /// part in `hero_fortress_share` (2 is half).
    pub hero_fortress_share: i32,
    /// The retort the setting `WizardSettings::outlanders` gives (a `granted` one); none: the
    /// setting does nothing in this content.
    #[serde(default)]
    pub outlander: Option<Id<RetortDef>>,
}

/// What a good is worth to a wizard in a trade, in percent (`worth` = cost * percent / 100).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct TradeRules {
    /// A unit is worth its cost and this percent more for each level.
    pub unit_level_percent: i32,
    /// What one more book in the realm of a spell adds to its worth, and the books that count.
    pub spell_book_pct: i32,
    pub spell_book_cap: i32,
    /// An item to a holder with a hero that has a free slot for it, with one whose slot for it is
    /// taken, and with no hero that could use it.
    pub item_free_slot_pct: i32,
    pub item_taken_slot_pct: i32,
    pub item_no_user_pct: i32,
    /// A unit to a wizard at war.
    pub unit_at_war_pct: i32,
    /// What one spearman of combat rating (the estimate) is worth in gold: a unit is worth
    /// at least its rating times this, whatever it cost to make (the median unit cost per spearman
    /// of the rating file is about ten). 0 leaves a unit at its cost.
    #[serde(default)]
    pub gold_per_rating: i32,
}

/// The combat forecast before an attack (setting `combat_forecast`, `Forecast` in core).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ForecastRules {
    /// The shares of the other side's worth (percent, rising), below which a side is completely
    /// outmatched, much weaker and slightly weaker; the same shares turned over (a side worth
    /// 100 / share times the other) are the marks of being slightly stronger, much stronger and
    /// the other side outmatched. Between the two inner marks the sides are even.
    pub bands_pct: [u32; 3],
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct DiplomacyRules {
    /// What Subversion takes off every other wizard's relation to its target.
    pub subversion_penalty: i32,
    /// The cities a wizard may hold before the others take it amiss, for each step of the land
    /// size (small, medium, large) on a map of the reference size.
    pub cities_per_land: i32,
    /// The most messages a negotiation takes: the offer and the counters that follow it.
    pub max_rounds: u8,
    /// A pact needs a relation above `pact_relation`, an alliance above `alliance_relation`.
    pub pact_relation: i32,
    pub alliance_relation: i32,
    /// A treaty partner's unit this near a city (squares) trespasses.
    pub trespass_distance: i32,
    /// The turns of trespass in a row, each a warning, after which the city's owner chooses what to do.
    pub trespass_warnings: u8,
    /// The most that trade adds to a town's gold: this percent for each of its citizens.
    pub trade_cap_percent: i32,
    /// What each trade pact of the town's owner adds to `trade_cap_percent`.
    pub trade_pact_cap_percent: i32,
    /// The trade for each citizen of a road-connected town of a trade pact partner, in percent,
    /// in place of the usual trade with that town.
    pub trade_pact_percent: i32,
    /// A research pact gives each partner this percent of what the two research together,
    pub research_pact_percent: i32,
    /// and this much percent more for each spell book of a realm both hold.
    pub research_pact_book_percent: i32,
    /// The turns in which each of two wizards that make peace leaves the other alone: the first
    /// number plus one roll of a die of the second's sides (see ReMoM `DIPLOMAC.c`,
    /// `Declare_Peace`).
    pub peace_turns: (u32, u32),
    /// The same for a wizard that yields to a threat, who leaves the threatener alone (see ReMoM
    /// `DIPLOMAC.c`, the answers to a threat).
    pub threat_peace_turns: (u32, u32),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct OfferRules {
    /// No mercenaries are offered before this turn; the computer wizards do not hire before
    /// `ai_first_turn`.
    pub first_turn: u32,
    pub ai_first_turn: u32,
    /// The most any offer's chance can be (percent) before the computer wizards' bonus, and that
    /// bonus.
    pub max_chance: i32,
    pub ai_bonus: i32,
    /// A merchant sells an item for this many times its cost.
    pub item_price_markup: u32,
    /// The chance of each offer: `base + fame / fame_per` percent, before the wizard's percent.
    pub item_chance: OfferChance,
    pub mercenary_chance: OfferChance,
    pub hero_chance: OfferChance,
    /// When not empty, a hero calls one turn in this many, by the number of heroes the wizard
    /// has (the last entry for any more), whatever its fame; the computer wizards take the first.
    pub hero_one_in: Vec<u32>,
    /// A hero asking fame is offered with `fame * this / asked` percent; 0: always.
    pub hero_fame_weight: u32,
    /// A company is level 1 and one unit, one more for each of these a `Random(100)` roll with the
    /// fame added reaches (rising).
    pub mercenary_level_from: Vec<i32>,
    pub mercenary_count_from: Vec<i32>,
    /// A mercenary costs this percent of its unit's cost, and `mercenary_level_percent` more for
    /// each level.
    pub mercenary_price_percent: i32,
    pub mercenary_level_percent: i32,
    /// A hero costs its unit's cost plus this percent of it for each level its kept experience gives.
    pub hero_level_percent: i32,
    /// A hero is offered when `(cost - hero_fame_base) / hero_fame_per` of its unit is below the
    /// wizard's fame; an offer draws this many hero types before it gives up.
    pub hero_fame_base: i32,
    pub hero_fame_per: i32,
    pub hero_tries: u32,
}

/// The chance of an offer: `base + fame / fame_per` percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct OfferChance {
    pub base: i32,
    pub fame_per: i32,
    /// The most this offer's chance can be, in place of `max_chance`.
    #[serde(default)]
    pub max: Option<i32>,
}

/// How thick the scenery of a battle field is, as a percent of what the original lays: the field
/// is bigger than the original's, so the original's number is first scaled to its area.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SceneryRules {
    /// The trees of a field on forest ground.
    pub forest_trees_percent: u32,
    /// The rocks of a field on mountain ground.
    pub mountain_rocks_percent: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct OutpostRules {
    /// Tens of people a new outpost starts with, and at which it becomes a city of one (kept: a
    /// new hamlet starts with a head start).
    pub start_tens: u32,
    pub city_tens: u32,
    /// The chance (percent) that an outpost grows: its race's `outpost_growth` (this for one with
    /// no race), more for the land, its minerals and these spells on it (spell number, percent).
    pub raceless_growth: i32,
    pub spell_growth: Vec<(Id<SpellDef>, i32)>,
    /// The chance (percent) that an outpost loses people, and more for these curses on it.
    pub shrink_percent: i32,
    pub curse_shrink: Vec<(Id<SpellDef>, i32)>,
    /// A growing outpost gains `Random(gain_die)` tens, a shrinking one loses `Random(loss_die)`.
    pub gain_die: u32,
    pub loss_die: u32,
    /// Growth by a formula each turn in place of the chance and `gain_die`.
    #[serde(default)]
    pub steady: Option<SteadyOutpost>,
    /// The buildings a new outpost starts with.
    #[serde(default)]
    pub buildings: Vec<Id<BuildingDef>>,
}

/// An outpost that grows every turn by `(largest size + extra_size) * factor` people, more by
/// the race's, the minerals' and the spells' percents (the land's size is not one of them);
/// shrinks with a chance of `shrink_from - largest size` percent (and the curses') by
/// `shrink_tens` tens of people.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SteadyOutpost {
    pub extra_size: i32,
    pub factor: i32,
    pub shrink_from: i32,
    pub shrink_tens: u32,
}

/// A chance in percent that grows with the damage of a battle: `base + per_damage * damage`, at
/// most `most`.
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

/// What housing adds to a city's growth, in people, shared by its workers: `scale` times (what
/// the land holds plus the race's growth in tens of people, less `offset`) over `divisor`, times
/// (`full` less the citizens) over `full_divisor`, and at least `floor`. It adds nothing to a city
/// that does not grow by itself.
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
    /// The tens of people housing adds to a city of `figures` with `workers` among them.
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

/// The share of its gold, surplus food, production, power and research a city loses for its
/// distance from the fortress of its wizard. The fortress city pays nothing, nor does a wizard who
/// has none yet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DistancePenalty {
    /// The percent for a city as many squares from the fortress as this (and further), and for a
    /// city on the other plane.
    pub cap: i32,
    /// The percent a banished wizard's cities pay.
    pub banished: i32,
}

/// What a volcano's square gives the production of a city that works it, in percent, instead of
/// the terrain's own (`VolcanoOwnerProduction` of Warlord's `TERRAIN.INI`; task 1243).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VolcanoProduction {
    /// For a city of the wizard whose volcano it is.
    pub owner: i32,
    /// For any other city.
    pub other: i32,
}

/// The numbers of a city's economy, of buying and selling, of a conquest and of a neutral city.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CityRules {
    /// The rows at the top and at the bottom of a map where no city may be founded.
    #[serde(default)]
    pub polar_rows: u32,
    /// A miners' guild adds half to the saving of iron and coal in every game of these rules, as
    /// the setting `miners_guild_half_ore` does for one game.
    #[serde(default)]
    pub miners_guild_half_ore: bool,
    /// Gold to finish an item: this many times what is left when nothing is done, when less than
    /// half of it is done, and otherwise.
    pub buy_factor: [u32; 3],
    /// A building sold brings its cost over `sale_divisor`, city walls that over `walls_sale_divisor`
    /// again (at least 1).
    pub sale_divisor: u32,
    pub walls_sale_divisor: u32,
    /// What the minerals, buildings, race and the like take off a unit's cost is at most this
    /// much: it costs at least this percent.
    pub unit_cost_floor_percent: i32,
    /// The same for a computer wizard whose difficulty gives a cut of its own (`ai.unit_cost_cut_percent`).
    pub unit_cost_floor_ai_percent: i32,
    /// No cut takes the cost below this percent (the units that cost less by their ores come under
    /// it, `UnitDef::ore_left`).
    pub unit_cost_least_percent: i32,
    /// Percent off a settlers' cost for each city its wizard owns (Warlord: 5).
    pub settler_cut_per_city_percent: i32,
    /// What a city far from its wizard's fortress loses (`docs/warlord.md`, "City economy").
    /// None: nothing.
    #[serde(default)]
    pub distance_penalty: Option<DistancePenalty>,
    /// What a volcano's square gives a city's production. None: the terrain's own (mountains).
    #[serde(default)]
    pub volcano_production: Option<VolcanoProduction>,
    /// The growth bonus (percent) while a city builds housing: for a city of one; and what these
    /// buildings add (`BuildingDef::housing_percent`).
    pub housing_one_citizen: i32,
    /// Housing by the size of the land instead of the percent above (Caster of Magic).
    pub housing_formula: Option<HousingFormula>,
    /// The food of a city's buildings raises its most citizens, as it does its food.
    pub food_buildings_raise_size: bool,
    /// The gold (percent) a city's site adds: on a shore, on a river, at a river mouth.
    pub shore_trade: i32,
    pub river_trade: i32,
    pub river_mouth_trade: i32,
    /// The food a square of sea gives where a river runs into it with at most three other land
    /// squares around (`River Mouth` of `TERRAIN.INI`; a lake gives what a river does, two).
    pub river_mouth_food: HalfInt,
    /// Two of a city's own soldiers in it calm one rebel.
    pub police_per_rebel: i32,
    /// Tens of people that starve for each food the city lacks.
    pub starve_tens: i64,
    /// The chance in ten that each citizen but the last dies of Pestilence in a turn: 1 in this.
    pub pestilence_die: u32,
    /// A city taken: each citizen but one dies, and each building is wrecked, by a chance that
    /// grows with the damage of the battle; razing it brings this percent of its buildings' cost;
    /// keeping it gains the winner its size class less this much fame.
    pub citizen_toll: DamageChance,
    pub building_toll: DamageChance,
    pub razing_loot_percent: u32,
    /// The fame razing a city brings, as a percent of its size class (negative: it costs fame).
    pub razing_fame_percent: i32,
    /// Production above an item's cost goes to the next one, whatever the game's setting
    /// `keep_surplus_production` says.
    #[serde(default)]
    pub keep_surplus: bool,
    pub kept_fame_less: i32,
    /// A unit heals 1 in `heal_field` of its hits a turn (the rest by chance), 1 in `heal_city` in
    /// its owner's city, and 1 in the `heal_divisor` of a building of the city; a healer next to
    /// it adds 1 in `heal_healer`.
    pub heal_field: u32,
    pub heal_city: u32,
    pub heal_healer: u32,
    /// The units on a ship that sinks at a shore get to land with this chance (percent): heroes,
    /// the others.
    pub sunk_hero_lands_percent: u32,
    pub sunk_unit_lands_percent: u32,
    /// A neutral city's citizens: `base + Random(die)` and the setting's bonus; from difficulty
    /// `big_from_difficulty` one in `big_chance_die` is `big_base + Random(big_die)` and the bonus
    /// instead. Its defenders are `garrison`.
    pub neutral: NeutralCityRules,
}

/// How big a new neutral city is and how many defend it.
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
    /// Every city's extra citizens from `big_from_difficulty` on.
    #[serde(default)]
    pub big_level_bonus: u32,
    /// A big city's extra citizens below difficulty `big_bonus_below`.
    #[serde(default)]
    pub big_bonus: u32,
    #[serde(default)]
    pub big_bonus_below: u32,
    #[serde(default)]
    pub garrison: NeutralGarrison,
}

/// Who defends a new neutral city, of the soldiers its race can build there.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub enum NeutralGarrison {
    /// One melee and one ranged soldier, the last of the race's list, for each
    /// `citizens_per_defender` citizens.
    #[default]
    PerCitizens,
    /// One unit, the dearest ranged one or else the dearest melee one: as many as the citizens,
    /// but at least `min` and at most `max` (Caster of Magic for Windows).
    OneKind { min: u32, max: u32 },
    /// The dearest melee unit for half the citizens (rounded down) and the dearest ranged one for
    /// the rest, or one of them for all; at most `max` (Caster of Magic).
    Halves { max: u32 },
}

/// The final score (`world/endgame.rs`): a point for each known spell, one for each
/// `townsfolk_per_point` citizens, `conquest` for each wizard banished, `fame_points` for each point
/// of fame, `mastery` for the Spell of Mastery, and for a wizard who kept the fortress and whom no
/// other wizard's mastery beat, `time_from` less `time_per_turn` for each turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ScoreRules {
    pub townsfolk_per_point: u32,
    pub conquest: i32,
    pub fame_points: i32,
    pub mastery: i32,
    pub time_from: i32,
    pub time_per_turn: i32,
}

/// The random events (`world_event`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct EventRules {
    /// An event comes when `Random(pressure_die)` is not over the pressure; it draws a kind and a
    /// victim at most `draw_tries` times.
    pub pressure_die: u32,
    pub draw_tries: u32,
    /// A wizard's weight as a victim: its power for a bad event, `good_weight_from` less it (at
    /// least 0) for a good one, all halved until they add up to `weight_most` or less.
    pub good_weight_from: i32,
    pub weight_most: i32,
    /// A plague or a population boom ends on a 1 of `Random(end_die)` once it has gone on over
    /// `end_after` turns; a moon, a conjunction or Mana Short when the roll is not over the turns
    /// less `world_end_less`, once over `end_after`.
    pub end_die: u32,
    pub end_after: u32,
    pub world_end_less: u32,
    /// Pirates come to a wizard with at least `piracy_min_gold` and take `pirates_base +
    /// Random(pirates_die)` percent of the gold, in tens.
    pub piracy_min_gold: i32,
    pub pirates_base: i32,
    pub pirates_die: u32,
    /// A donation: `donation_base + Random(donation_die) * donation_step` gold.
    pub donation_base: i32,
    pub donation_die: u32,
    pub donation_step: i32,
    /// A plague kills a citizen when `Random(plague_die)` is below the citizens, and the city keeps
    /// more than `plague_least`; it ends when the city is smaller, which is set back to that.
    pub plague_die: u32,
    pub plague_least: u32,
    /// What a random event is drawn from. A mod that changes it states the whole table.
    pub table: Vec<crate::rules::event::EventRow>,
    /// A donation's roll also counts once for each turn of the game.
    #[serde(default)]
    pub donation_per_turn: bool,
    /// A town with as many conjured defenders as normal ones does not rebel either (else it
    /// takes more).
    #[serde(default)]
    pub rebellion_held_on_tie: bool,
    /// The most a gift is worth; 0 for any value.
    #[serde(default)]
    pub gift_value: u32,
    /// A gift can be a plain enchanted item, not only an artifact.
    #[serde(default)]
    pub gift_any_item: bool,
    /// AEther Flux takes this percent off every spell.
    #[serde(default)]
    pub flux_cost_cut: i32,
    /// Stroke of Genius completes each wizard's research; the Spell of Mastery only goes on by
    /// this many points.
    #[serde(default)]
    pub stroke_mastery_research: i32,
    /// The Good Moon takes this percent off the unit enchantments.
    #[serde(default)]
    pub good_moon_enchantment_cut: i32,
    /// The moon of its own realm gives a wizard's religious buildings this percent more mana.
    #[serde(default)]
    pub moon_gain_percent: i32,
    /// The moon of the opposite realm takes this percent of the mana of its religious buildings.
    #[serde(default)]
    pub moon_loss_percent: i32,
    /// The Bad Moon takes this much resistance from every unit in battle.
    #[serde(default)]
    pub bad_moon_resistance: i32,
    /// The Nature Conjunction gives this much defence and resistance to the fantastic units
    /// that are not of Death.
    #[serde(default)]
    pub nature_creature_bonus: i32,
    /// The Chaos Conjunction makes direct damage spells this percent stronger.
    #[serde(default)]
    pub chaos_damage_percent: i32,
    /// The Sorcery Conjunction multiplies the power that goes to casting skill (0: not at all).
    #[serde(default)]
    pub sorcery_skill_times: i32,
}

/// What the events going on change in a battle, as the world has them when it begins.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct EventSky {
    /// Resistance every unit loses.
    pub resistance_loss: i32,
    /// Defence and resistance of the fantastic units that are not of Death.
    pub creature_bonus: i32,
    /// Percent more strength of a direct damage spell.
    pub damage_percent: i32,
    /// Percent off a unit's spell.
    pub cost_cut: i32,
}

/// The magic nodes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct NodeRules {
    /// A spirit melding with a node a rival holds and guards takes it with this chance (percent).
    pub rival_guarded_meld_percent: u32,
    /// The power a warped node gives its owner (a loss).
    pub warped_power: i32,
    /// Turns between two steps of the Astrologer's node power (`RetortDef::node_power_per_step`).
    pub node_power_step: u32,
    /// A node's power when the map is made: `base` plus 0 to `spread - 1`, on Arcanus and on Myrror.
    pub start_power: [(u8, u8); 2],
    /// What a node's power has added before the game's magic power level (`RulesConfig::magic_levels`)
    /// scales it: the node yields `(power + power_add) * percent / 100`.
    #[serde(default)]
    pub power_add: i32,
}

/// Roads and purifying the land.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct WorkRules {
    /// The turns one worker needs for a road on each kind of land (water takes none), and more on a
    /// river square for the bridge.
    pub road_turns: Vec<(crate::map::TerrainClass, u8)>,
    pub bridge_turns: u8,
    /// What a unit under the spell `endurance` (spell number) adds to its road building.
    pub endurance: Id<SpellDef>,
    pub endurance_construction: u32,
    /// The turns a unit takes to purify a corrupted square.
    pub purify_turns: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ThreatRules {
    /// The raider clock's limit.
    pub raider_limit: u32,
    /// Extra damage the fighting toll counts when monsters win a city.
    pub rampage_damage: u32,
    /// The cheapest monster a budget still buys.
    pub cheapest_monster: i32,
    /// Lairs guarded by creatures of these realms (realm numbers) do not send out monsters.
    pub spared_realms: Vec<Realm>,
    /// From this difficulty on the setting `monster_start_turn` says when monsters leave their
    /// lairs; below it the setting's default does.
    pub monster_setting_from_difficulty: u8,
    /// The monsters' clock goes off at `monster_clock_base` less `monster_clock_step` for each
    /// difficulty level; their budget is two dice of the difficulty plus one, times the turn over
    /// `monster_budget_turns`, and `ai_land_budget_percent` of it on a landmass of the computer
    /// wizards only.
    pub monster_clock_base: u32,
    pub monster_clock_step: u32,
    pub monster_budget_turns: u32,
    pub ai_land_budget_percent: i32,
    /// A city monsters rampage through turns to ruins one time in `ruins_die`; the dearest
    /// `ruin_guard_kinds` kinds of them stay to guard the ruins.
    pub ruins_die: u32,
    pub ruin_guard_kinds: usize,
    /// With no city to send raiders, the raider clock adds this to the monsters' clock.
    pub no_raider_monster_clock: u32,
    /// Raiders from a computer wizard's fortress city: this fraction of the count.
    pub fortress_raiders: (u32, u32),
    /// Raiders on Myrror before this turn: the count over `myrror_raider_divisor`.
    pub myrror_raider_until: u32,
    pub myrror_raider_divisor: u32,
    /// The level of raiders, from land or sea: one more for each of these turns reached.
    pub raider_level_from: Vec<u32>,
    /// The alternative raid from the sea (`threat/sea_raid.rs`, setting `sea_raids`).
    #[serde(default)]
    pub sea_raid: SeaRaidRules,
    /// The other way of keeping the clocks and the budget that the Caster of Magic DLC has
    /// (`docs/archive/caster_of_magic_gaps.md`, "Difficulty levels"); the default is the original's.
    #[serde(default)]
    pub clocks: ClockRules,
}

/// What differs in the DLC's raider and monster clocks, the monsters' budget and the raiders'
/// count. Every field's default is the original's way.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ClockRules {
    /// The monsters' clock grows each turn by a roll of this many sides, plus the offset, plus the
    /// difficulty rank (`(3, -1)`: `Random(3) - 1 + rank`); none: by a roll from 1 to the rank plus 1.
    #[serde(default)]
    pub monster_roll: Option<(u32, i32)>,
    /// The monsters' clock goes off at this number over the number of wizards in the game, in
    /// place of `monster_clock_base` less a step for each rank.
    #[serde(default)]
    pub monster_limit_over_players: Option<u32>,
    /// The monsters leave their lairs from this turn, in place of the setting `monster_start_turn`.
    #[serde(default)]
    pub monster_first_turn: Option<u32>,
    /// The raiders come from this turn.
    #[serde(default)]
    pub raider_first_turn: u32,
    /// Before its first turn a clock keeps what it has counted; in the original it starts again
    /// from nothing each time it goes off.
    #[serde(default)]
    pub clocks_keep_count: bool,
    /// There must be more intact lairs than this for the monsters to leave (the original: none,
    /// so one is enough).
    #[serde(default)]
    pub monster_lairs_over: u32,
    /// The monsters' budget is `(rank + level_plus) * (turn + rank + turn_plus) + flat` in place
    /// of two rolls of the rank times the turn over `monster_budget_turns`.
    #[serde(default)]
    pub monster_budget: Option<(i32, i32, i32)>,
    /// Before this turn a raiding party is the count times the turn over it (0: no such ramp).
    #[serde(default)]
    pub raider_ramp_turns: u32,
}

/// The raid from the sea: a free party of a random race lands on a far coast.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SeaRaidRules {
    /// The chance, in percent, that a raid is a sea raid when the setting is on.
    pub chance_percent: u32,
    /// The ship: `(from turn, unit number)`, in rising order of turn; the last one that has begun
    /// is sent.
    pub ships: Vec<(u32, Id<UnitDef>)>,
    /// The party's size by turn, in rising order of turn: each step is `(from turn, base, dice,
    /// pool)`. The party has `base` plus one roll of a die of `dice` sides fighters, each rolled
    /// among the `pool` cheapest military units of the race (0: all of them). The last step that
    /// has begun counts.
    pub parties: Vec<(u32, u32, u32, usize)>,
    /// How many coast squares are rolled; the one furthest from any town is the landing.
    pub coast_rolls: u32,
}

/// The range multiplier of a spell cast in battle, in percent of its cost: `at_fortress` at the
/// fortress itself, else `base` plus `step` for each of the `beyond` distances the battle is
/// further than; a battle on another plane counts as `far` squares away.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct CastingRange {
    pub at_fortress: i32,
    pub base: i32,
    pub step: i32,
    pub beyond: Vec<u32>,
    pub far: u32,
    /// The cost beyond each distance of `beyond`, in place of `base` and `step` (empty: none).
    #[serde(default)]
    pub values: Vec<i32>,
    /// What a banished wizard pays in a battle, in tenths: the plain cost, and that of one whose
    /// retorts fix the casting distance (Channeler). None: a banished wizard cannot cast.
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
    /// Whether a city of `race` may build it: the race is in the building's list. The list is
    /// complete (it already accounts for the buildings this one needs), and an empty list is no
    /// race.
    pub fn buildable_by(&self, race: super::RaceId) -> bool {
        self.races.contains(&race)
    }
}

impl Rules {
    /// The buildings that carry the tag, in the order of the content.
    pub fn buildings_tagged(&self, tag: BuildingTag) -> Vec<BuildingId> {
        self.buildings
            .iter()
            .filter(|(_, d)| d.tags.contains(&tag))
            .map(|(b, _)| b)
            .collect()
    }

    /// The 0-based level that `xp` experience points give a unit on its level path: the last
    /// level whose threshold they reach (0 for a unit without a path). Nothing a unit is given
    /// besides (Heroism, a wizard's retorts) is in it.
    pub fn xp_level(&self, unit: &UnitDef, xp: u32) -> usize {
        unit.level_path
            .map(|p| self.level_paths.get(p))
            .map_or(0, |path| {
                path.levels.iter().rposition(|l| l.xp <= xp).unwrap_or(0)
            })
    }

    /// The combat rating of a unit at an experience level (from 0; the level of
    /// `UnitView::unit_level`; a level past the last one known takes the last): its worth in High
    /// Men spearmen, looked up in [`Self::worth`]. `None` for a unit with no estimate (the ships until task 869).
    pub fn combat_rating(&self, unit: &UnitDef, level: usize) -> Option<f32> {
        let levels = self.worth.get(usize::from(unit.num))?;
        levels.get(level).or_else(|| levels.last()).copied()
    }

    /// Whether no row of the content but a unit's own base stats names the stat `Sight` (a stat
    /// modifier of it could only come from a row that does, and the rows are all that makes one).
    /// Reads the debug text of the rows, so it errs towards `false`: the word `Sight` on its own
    /// anywhere counts (`CitySight` does not).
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
        !text.match_indices("Sight").any(|(at, _)| {
            !text[..at]
                .chars()
                .next_back()
                .is_some_and(|c| c.is_ascii_alphanumeric())
        })
    }

    /// Work out [`Self::worth`] for every unit, once, when the content is loaded (and again after a
    /// change of the units or the estimate): its estimate at every level of its path
    /// ([`Self::estimated_rating`], task 899), a hero's times the hero factor. Every unit is
    /// estimated, the shipped ones too, so a unit a mod adds or changes is worth what its stats and
    /// abilities say; the measured ratings of the ladder are the tool's reference
    /// (`crates/f4x-tools/reference/`), not content.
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

    /// What a unit of this definition is worth in a fight at a level, in spearmen: its
    /// [`Self::combat_rating`], and nothing for a unit with neither a row nor an estimate (the
    /// ships wait for task 869). What the AI and the game weigh a unit by.
    pub fn unit_worth(&self, unit: &UnitDef, level: usize) -> f32 {
        self.combat_rating(unit, level).unwrap_or(0.0)
    }

    /// Whether `race` is left out of the building's list for its own sake, not because it cannot
    /// build what the building needs: what the original's help text names as a race's missing
    /// buildings (`cant_build`).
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
    /// The bonuses of the spell that a unit gets for its experience level (`Condition::LevelAtLeast`),
    /// for a unit of `level`.
    pub fn level_modifiers(&self, spell: SpellId, level: usize) -> Vec<Modifier> {
        self.effects
            .iter()
            .filter(|r| r.when == Trigger::Passive)
            .filter_map(|r| match (&r.condition, &r.effect) {
                (
                    Condition::LevelAtLeast(least),
                    Effect::Modify {
                        stat,
                        op,
                        value,
                        types,
                    },
                ) if level >= *least => Some(
                    Modifier::amount(*stat, *op, *value, Source::Spell(spell)).of_types(*types),
                ),
                _ => None,
            })
            .collect()
    }

    /// Drop from `mods`, which this spell gives, the bonuses to attacks the unit cannot take
    /// them with (see `arms_only`): `melee` and `shot` say which it has.
    pub fn fit_to_arms(&self, mods: &mut Vec<Modifier>, melee: bool, shot: bool) {
        if self.arms_only {
            mods.retain(|m| match m.stat {
                Stat::Melee => melee,
                Stat::Ranged => shot,
                _ => true,
            });
        }
    }

    /// What the spell is aimed at in a battle. A dispel aimed at a square on the map takes every
    /// unit of the battle, the one square it is fought on, so there is nothing to pick there.
    pub fn battle_target(&self) -> SpellTarget {
        let dispels = matches!(
            super::counter_effect::CounterEffect::of(self),
            Some((super::counter_effect::CounterEffect::Dispel, _))
        );
        if super::unit_effect::UnitEffect::Stasis.is_in(self) && self.target == SpellTarget::Tile {
            // Cast in battle it takes one enemy unit.
            SpellTarget::EnemyUnit
        } else if dispels && self.target == SpellTarget::Tile {
            SpellTarget::Battlefield
        } else {
            self.target
        }
    }

    /// The types the spell harms with that a unit's immunity can stop: `harm_types`, less the
    /// death type when the spell is an exception to death immunity and the rule
    /// `death_immunity_exceptions` is on, and less the magic type likewise for magic immunity.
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
    /// What this spell, lasting on a unit, gives up when `newer` is cast on the same unit: if it
    /// is not with `newer` (`not_with`), every plain bonus it adds (a passive, always-on `Add`
    /// modifier) comes back negated and tagged with this spell, so the two do not both count.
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

    /// Whether the spell runs the named `Custom` hook.
    pub fn has_hook(&self, hook: &str) -> bool {
        self.hook_args(hook).is_some()
    }

    /// The arguments the spell gives the named `Custom` hook, if it runs it.
    /// Whether the spell carries `hook` with `arg` among its arguments.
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

/// All rules definitions.
/// `Default` is the empty rules (zeros and empty lists), for a game that is not given content yet;
/// the loader never uses it.
#[derive(Debug, Clone, PartialEq, Default)]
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
    /// The starting record of each hero type, in the order of the hero units (optional).
    pub hero_templates: Vec<HeroTemplate>,
    /// The estimate of the combat rating of a unit, from its stats and abilities, and the shares for
    /// what a unit carries (`unit_estimate.ron`, optional; task 899).
    pub estimate: super::unit_estimate::UnitEstimate,
    /// What each unit is worth in a fight at each level (from 0), in spearmen, by unit number: its
    /// estimate, a hero's times the hero factor; empty for a unit with none (a ship). Worked out once when the content is loaded ([`Self::resolve_worth`]), so that
    /// [`Self::combat_rating`] only looks it up.
    pub worth: Vec<Vec<f32>>,
    /// Whether no definition of the content can change the sight of a unit: the stat `Sight`
    /// is named by no ability, spell, item, retort, hero or other row but the unit's own base
    /// ([`Self::scan_sight_unmodified`], worked out when the content is loaded). False for
    /// rules built by hand, which keeps the slow way.
    pub sight_unmodified: bool,
    /// What the load left out so that the game can still play (`docs/content-policy.md`): one issue
    /// for each row dropped, each with a `Degrade` outcome. Empty for a game with nothing wrong.
    pub degraded: Vec<crate::issue::ContentIssue>,
    /// The rules of the battle (`battle.ron`, optional: without it the original's numbers).
    pub battle: BattleRules,
    /// The guard and treasure rules of the sites (`lairs.ron`).
    pub lairs: super::lair::LairRules,
    /// The levers of the strategic AI (`ai_strategy.ron`).
    pub ai_strategy: super::ai_strategy::StrategyAiRules,
    /// The levers of the battle AI (`ai_battle.ron`).
    pub ai_battle: super::ai_battle::BattleAiRules,
}
