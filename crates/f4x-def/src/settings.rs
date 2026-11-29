//! The settings a game is played with (the data half; `f4x-core` reads them in `world/setting.rs`): chosen once when the game is made, saved and loaded with
//! it, and read by the rules through `World::settings`
//! (`docs/game-settings.md`).
//!
//! The figures of the difficulty levels and the defaults of the settings screens are
//! data, `crates/f4x-def/content/rules_settings.ron` ([`SettingsDef`]); only the default game (the Average level, read from that file) and the
//! fallback [`BasicSettings::default`] for content without that file are in the code.

use crate::half_int::HalfInt;
use serde::{Deserialize, Serialize};

use crate::rules::{Id, RealmId, RetortDef, SpellId};

/// A retort, by number.
pub type Retort = Id<RetortDef>;

/// The area the default counts are for: 60 by 40 squares.
pub const REFERENCE_AREA: u32 = 60 * 40;

/// `base` per [`REFERENCE_AREA`] squares, for a map of `width` by `height`, rounded.
pub fn scaled_count(base: u32, width: u32, height: u32) -> u32 {
    let area = u128::from(base) * u128::from(width) * u128::from(height);
    u32::try_from((area + u128::from(REFERENCE_AREA) / 2) / u128::from(REFERENCE_AREA))
        .unwrap_or(u32::MAX)
}

/// Towers of wisdom for each [`REFERENCE_AREA`] (the original's).
pub const TOWERS_PER_REFERENCE_AREA: u32 = 6;

/// Neutral cities on a plane of [`REFERENCE_AREA`] squares.
pub const NEUTRAL_CITIES_PER_PLANE: u32 = 15;

/// The size at which a city stops growing, and the range of the `max_city_size` setting.
pub const DEFAULT_MAX_CITY_SIZE: u8 = 25;
pub const MAX_CITY_SIZE_RANGE: std::ops::RangeInclusive<u8> = 5..=40;
/// The least distance between two cities (the larger of the two steps along a row and a column),
/// and the range of the `min_city_distance` setting.
pub const DEFAULT_MIN_CITY_DISTANCE: u8 = 4;
pub const MIN_CITY_DISTANCE_RANGE: std::ops::RangeInclusive<u8> = 1..=8;
/// The first turn on which a random event may happen.
pub const DEFAULT_EVENT_START_TURN: u8 = 6;
pub const EVENT_START_TURN_RANGE: std::ops::RangeInclusive<u8> = 1..=50;
/// Magic nodes on a plane of [`REFERENCE_AREA`] squares: Arcanus, Myrror (the original's).
pub const NODES_PER_REFERENCE_AREA: [u32; 2] = [16, 14];
pub const NODES_RANGE: std::ops::RangeInclusive<u8> = 0..=40;
/// The share of mineral-capable land that gets a mineral, in percent: Arcanus, Myrror.
pub const DEFAULT_MINERAL_PERCENT: [u8; 2] = [6, 10];
pub const MINERAL_PERCENT_RANGE: std::ops::RangeInclusive<u8> = 0..=30;
/// Strong and weak encounter sites of a map of [`REFERENCE_AREA`] squares (both planes).
pub const STRONG_SITES_PER_REFERENCE_AREA: u32 = 25;
pub const WEAK_SITES_PER_REFERENCE_AREA: u32 = 32;
pub const SITES_RANGE: std::ops::RangeInclusive<u8> = 0..=100;

/// The default of the `max_tile` setting (the community patch's and the mod's): units that may
/// walk onto one square. The rule set of v1.31 takes the original's nine (`rules_settings.ron`).
/// Read the game's own limit with `World::max_tile()`.
pub const DEFAULT_MAX_TILE: usize = 20;

/// The ceiling of the `max_tile` setting: half the sanity limit, because a tower takes twice the
/// walking limit and the sanity limit must stay above that (`Economy::tile_limit`).
pub const MAX_TILE_LIMIT: usize = TILE_SANITY_LIMIT / 2;

/// The most units that may stand on one tile whatever the setting and however they got there (a
/// hire, a summoning, a prisoner freed, a unit built, a stack moved in). Past it the game disbands
/// the cheapest unit of the square (`World::enforce_tile_sanity`). A game played by the rules never
/// gets near it; it keeps a cheat or an AI stuck in a loop from slowing the game down.
pub const TILE_SANITY_LIMIT: usize = 100;

/// Picks the wizard spends on books and retorts.
pub const PICKS: u8 = 11;

/// Most units a battle side fights with: the ceiling and the default of the `max_battle_side`
/// setting (nine in every rule set). Read the game's own limit with `World::max_battle_side()`.
pub const MAX_STACK: usize = 9;

/// Land as a share of each plane's tiles for the three sizes.
pub const LAND_SMALL: u8 = 15;
pub const LAND_MEDIUM: u8 = 20;
pub const LAND_LARGE: u8 = 30;

/// The most land the original map generator makes: its walks keep clear of the sides and the poles
/// and run out of room at 53 to 61 percent whatever is asked, so the setting stops here for it
/// (the noise generator takes up to 99).
pub const ORIGINAL_GENERATOR_MAX_LAND: u8 = 50;

/// The difficulty a game gets when nothing says otherwise ("Average").
pub const DEFAULT_DIFFICULTY: u8 = 2;
/// The map a game gets when nothing says otherwise: 60 by 40 squares.
pub const MAP_WIDTH: u16 = 60;
pub const MAP_HEIGHT: u16 = 40;
/// The sizes the map generator and the rest of the game are tested on: from 45 by 30
/// to 90 by 60 squares.
pub const MAP_WIDTHS: std::ops::RangeInclusive<u16> = 45..=90;
pub const MAP_HEIGHTS: std::ops::RangeInclusive<u16> = 30..=60;
/// The node setting a game gets when nothing says otherwise ("Normal").
pub const DEFAULT_MAGIC_STRENGTH: u8 = 1;

thread_local! {
    /// The settings a save file falls back on for a setting it does not name; see [`with_fallback`].
    static FALLBACK: std::cell::Cell<Option<GameSettings>> = const { std::cell::Cell::new(None) };
    /// Set while the shipped file is read for [`GameSettings::default`]: it must state everything.
    static BUILDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The settings a read did not find and had no fallback for; see [`collecting_gaps`].
    static GAPS: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Run `read` (a load of a save file) so that a setting the file does not name takes its value
/// from `defaults` (the player's default game settings) and not the built-in one.
pub fn with_fallback<R>(defaults: GameSettings, read: impl FnOnce() -> R) -> R {
    let before = FALLBACK.with(|f| f.replace(Some(defaults)));
    let out = read();
    FALLBACK.with(|f| f.set(before));
    out
}

/// Run `read` (the load of a settings file) and give the names of the settings it did not state: a
/// file must state every setting it holds, so each name is a `Missing` issue of the caller. Inside
/// `read` a missing setting is read as the shipped one, only so the read can finish.
pub fn collecting_gaps<R>(read: impl FnOnce() -> R) -> (R, Vec<&'static str>) {
    let before = GAPS.with(|g| g.take());
    let out = read();
    let gaps = GAPS.with(|g| g.replace(before));
    (out, gaps)
}

/// Whether a [`with_fallback`] is in force.
pub fn has_fallback() -> bool {
    FALLBACK.with(|f| f.get()).is_some()
}

/// What a missing setting becomes: the fallback's value when one is set (a save from before the
/// setting existed takes the player's default), else the shipped one, and the gap is noted.
fn fallback<T>(name: &'static str, get: impl Fn(&GameSettings) -> T) -> T {
    match FALLBACK.with(|f| f.get()) {
        Some(g) => get(&g),
        None => {
            assert!(
                !BUILDING.with(|b| b.get()),
                "crates/f4x-def/content/rules_settings.ron does not state `{name}`"
            );
            GAPS.with(|g| g.borrow_mut().push(name));
            get(&GameSettings::default())
        }
    }
}

/// The options step: difficulty, opponents, land size and magic power.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasicSettings {
    /// 0 intro, 1 easy, 2 average, 3 hard, 4 extreme, 5 impossible.
    #[serde(default = "default_difficulty")]
    pub difficulty: u8,
    /// Computer wizards, 1 to [`MAX_OPPONENTS`]. `setup::new_game` sets it from the number of wizards it makes.
    #[serde(default = "default_opponents")]
    pub opponents: u8,
    /// Land as a share of each plane's tiles, 1 to 99 (see [`LAND_SMALL`]).
    #[serde(default = "default_land")]
    pub land_percent: u8,
    /// Node strength: 0 weak, 1 normal, 2 powerful.
    #[serde(default = "default_magic")]
    pub magic_strength: u8,
    /// The size of each plane in squares (see [`MAP_WIDTHS`]); the counts of towers, nodes,
    /// sites and neutral cities follow the area.
    #[serde(default = "default_map_width")]
    pub map_width: u16,
    #[serde(default = "default_map_height")]
    pub map_height: u16,
    /// Towers of wisdom, on both planes at once. `None` follows the area (6 for each 60 by 40
    /// squares, the original's); the options step sets the number of the chosen map size.
    #[serde(default)]
    pub towers: Option<u8>,
    /// The most neutral cities on each plane. `None` follows the area (15 for each 60 by 40
    /// squares, the original's); the options step sets the number of the chosen map size.
    #[serde(default)]
    pub neutral_cities: Option<u8>,
    /// A diagonal step on the overland map costs half as much again as a straight one (3 half-moves
    /// on open ground); off, it costs the same. The same goes for sight: a square seen along a
    /// diagonal costs half as much again to see, or no more.
    #[serde(default = "fb_diagonal_extra_cost")]
    pub diagonal_extra_cost: bool,
    /// Make the land with the original's generator (random-walk continents, `NEWG_CreateLands`)
    /// instead of this game's noise-based one. The features, lairs and nodes are placed the same
    /// way either way. Off by default.
    #[serde(default = "fb_original_map_generator")]
    pub original_map_generator: bool,
}

fn default_difficulty() -> u8 {
    fallback("difficulty", |g| g.basic.difficulty)
}

fn default_opponents() -> u8 {
    fallback("opponents", |g| g.basic.opponents)
}

fn default_land() -> u8 {
    fallback("land_percent", |g| g.basic.land_percent)
}

fn default_magic() -> u8 {
    fallback("magic_strength", |g| g.basic.magic_strength)
}

fn default_map_width() -> u16 {
    fallback("map_width", |g| g.basic.map_width)
}

fn default_map_height() -> u16 {
    fallback("map_height", |g| g.basic.map_height)
}

impl BasicSettings {
    /// The towers of wisdom of the map: the setting, or 6 for every 60 by 40 squares.
    pub fn tower_count(&self) -> u8 {
        self.towers.unwrap_or_else(|| {
            scaled_count(
                TOWERS_PER_REFERENCE_AREA,
                self.map_width.into(),
                self.map_height.into(),
            )
            .min(255) as u8
        })
    }

    /// The most neutral cities on each plane: the setting, or 15 for every 60 by 40 squares.
    pub fn neutral_city_count(&self) -> u32 {
        self.neutral_cities.map_or_else(
            || {
                scaled_count(
                    NEUTRAL_CITIES_PER_PLANE,
                    self.map_width.into(),
                    self.map_height.into(),
                )
            },
            u32::from,
        )
    }

    /// Squares of both planes for each wizard.
    pub fn squares_per_player(&self) -> u32 {
        let squares = 2 * u64::from(self.map_width) * u64::from(self.map_height);
        u32::try_from(squares / (u64::from(self.opponents) + 1)).unwrap_or(u32::MAX)
    }

    /// The squares each wizard has when the game leaves fewer than [`MIN_SQUARES_PER_PLAYER`]:
    /// the game still starts, but the player is warned that there may be too little room to
    /// expand.
    pub fn crowding(&self) -> Option<u32> {
        let each = self.squares_per_player();
        (each < MIN_SQUARES_PER_PLAYER).then_some(each)
    }
}

/// A value that can differ between the human wizard and the computer wizards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Split<T> {
    pub human: T,
    pub ai: T,
}

impl<T: Copy> Split<T> {
    pub fn both(value: T) -> Self {
        Self {
            human: value,
            ai: value,
        }
    }

    /// The value for a human or for a computer wizard.
    pub fn of(&self, human: bool) -> T {
        if human {
            self.human
        } else {
            self.ai
        }
    }
}

/// What a wizard starts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WizardSettings {
    /// Gold at the start: `(5 - difficulty) * 25` for the human, 150 for every computer wizard.
    pub starting_gold: Split<i32>,
    /// Mana in the treasury at the start.
    pub starting_mana: Split<i32>,
    /// Picks for books and retorts. The human's creation screen still spends 11 (it reads this
    /// in stage 3); the computer wizards' is read when they are made.
    pub picks: Split<u8>,
    /// The most books a wizard may start with in one realm, 5 to 13 (two realms and a retort fit in
    /// the picks), the same for every wizard. A ready-made wizard with more in a realm loses the
    /// surplus, and its picks are spent again. The spell library's rows stop at 11 books, so 12 and
    /// 13 start with the spells of 11.
    #[serde(default = "fb_max_books_per_realm")]
    pub max_books_per_realm: u8,
    /// The most books a wizard has in all realms, 12 to 65 (5 realms of 13). Computer wizards are
    /// filled up to it and no more, and a ready-made wizard over it loses books. Treasure: a wizard
    /// with more books than this finds no more (it turns the reward into a retort), so a wizard
    /// reaches one over it.
    #[serde(default = "fb_max_books_total")]
    pub max_books_total: u8,
}

/// The most books in one realm, and the setting's default.
pub const DEFAULT_MAX_BOOKS_PER_REALM: u8 = 11;
/// The most books in all realms, and the setting's default.
pub const DEFAULT_MAX_BOOKS_TOTAL: u8 = 12;
/// The range of `WizardSettings::max_books_total`: five realms of the most books each.
pub const BOOKS_TOTAL_RANGE: std::ops::RangeInclusive<u8> = 12..=65;
/// The range of `WizardSettings::max_books_per_realm`.
pub const BOOKS_PER_REALM_RANGE: std::ops::RangeInclusive<u8> = 5..=13;

fn fb_max_books_total() -> u8 {
    fallback("max_books_total", |g| g.wizards.max_books_total)
}

fn fb_max_books_per_realm() -> u8 {
    fallback("max_books_per_realm", |g| g.wizards.max_books_per_realm)
}

/// How the computer wizards are made (`docs/game-settings.md` 4.8, from the original's
/// `Init_Computer_Players_Wizard_Profile`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiWizardSettings {
    /// Draw ready-made wizards at random and fill their picks up to `picks.ai`; off takes the
    /// next free ready-made wizard as it is.
    pub randomise: bool,
    /// Chance (percent) that an AI wizard's opposed realms are merged (Death with Chaos, Nature or
    /// Sorcery; Life with Chaos, Nature or Sorcery).
    pub consolidate_percent: u8,
    /// "Erasure dice": the number of dice and their sides. Each pip rolled takes a book or the
    /// retorts away from an AI wizard.
    pub erasure_dice: (u8, u8),
    /// With four or more wizards, one or two AI wizards are made Myrran (three books become the
    /// retort) when none is.
    pub myrran_rule: bool,
    /// An AI wizard knows a common summoning spell of its main realm from the start
    /// (`SpellLibraryDef::ai_main_realm_known`), even when erased books left the realm with one.
    /// The human wizard never gets it.
    pub guaranteed_summoning_spell: bool,
}

/// The original's difficulty bonuses for the computer wizards (`difficulty_modifiers_table`),
/// as percents of the figure a human would get.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSettings {
    pub growth_percent: u16,
    pub outpost_growth_percent: u16,
    pub production_percent: u16,
    pub gold_percent: u16,
    pub mana_percent: u16,
    pub food_percent: u16,
    pub research_percent: u16,
    /// Building maintenance.
    pub maintenance_percent: u16,
    /// Gold upkeep of units.
    pub unit_upkeep_percent: u16,
    pub wizards: AiWizardSettings,
}

/// The neutral world.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldSettings {
    /// Guards of lairs, towers and nodes, as a percent of the budget.
    pub lair_guard_percent: u16,
    /// Treasure of lairs, as a percent.
    pub lair_treasure_percent: u16,
    /// Added to the starting size of a neutral city.
    pub neutral_city_size_bonus: u8,
    /// Whether the independent cities raise raiding parties now and then (`threat/raider.rs`).
    pub raiders_enabled: bool,
    /// Whether a raid is now and then a landing from the sea instead (`threat/sea_raid.rs`).
    #[serde(default)]
    pub sea_raids: bool,
    /// Magic nodes on Arcanus and on Myrror. `None` follows the area (16 and 14 for each 60 by
    /// 40 squares, the original's); read the number with [`GameSettings::node_count`].
    #[serde(default)]
    pub nodes_arcanus: Option<u8>,
    #[serde(default)]
    pub nodes_myrror: Option<u8>,
    /// The share of mineral-capable land that gets a mineral, in percent, on Arcanus and on
    /// Myrror.
    #[serde(default = "fb_mineral_arcanus")]
    pub mineral_percent_arcanus: u8,
    #[serde(default = "fb_mineral_myrror")]
    pub mineral_percent_myrror: u8,
    /// Strong and weak encounter sites of the map. `None` follows the area (25 and 32 for each
    /// 60 by 40 squares, the original's); read the numbers with [`GameSettings::strong_site_count`]
    /// and [`GameSettings::weak_site_count`].
    #[serde(default)]
    pub strong_sites: Option<u8>,
    #[serde(default)]
    pub weak_sites: Option<u8>,
    /// Whether monsters now and then leave their lair to settle in another and to attack cities
    /// (`threat/monster.rs`).
    pub monsters_enabled: bool,
    /// How big a party is, as a percent of the troops in the city.
    pub raider_percent: u16,
    /// Whether the game has heroes and magic items (task 586). Off: nobody is offered, hires,
    /// summons or frees a hero; no item is sold, found, crafted or given; the spells and retorts
    /// marked `needs_heroes` are not in the game.
    #[serde(default = "fb_heroes_enabled")]
    pub heroes_enabled: bool,
    /// Whether the map has random encounter sites (ruins, caves and the rest; task 587). Off:
    /// none are placed and no monsters roam ([`GameSettings::monsters_roam`]); towers and nodes
    /// stay.
    #[serde(default = "fb_lairs_enabled")]
    pub lairs_enabled: bool,
    /// The turn from which monsters leave their lairs on Average and harder: 30, 40 or 50 (the
    /// original: 50; patch 1.40 sets 40). Intro and Easy stay at 50.
    #[serde(default = "default_monster_start")]
    pub monster_start_turn: u8,
    /// How far each wizard sees around their capital when the game starts, in squares: a step
    /// along a row or column counts 1, a diagonal step 1.5 (1 without `diagonal_extra_cost`;
    /// `map::fog::in_sight`), so 2.5 is a 5 by 5 block, without its corners when a diagonal step
    /// costs extra.
    pub start_reveal_radius: HalfInt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleSettings {
    /// A fleeing side loses nobody.
    pub safe_flee: Split<bool>,
    /// Building Settlers costs a citizen. On: a city needs two citizens to build Settlers and loses
    /// one when they are finished. Off: Settlers cost production only.
    #[serde(default = "fb_settlers_cost_citizen")]
    pub settlers_cost_citizen: bool,
    /// Production above the cost of a finished item stays with the city for the next one. Off:
    /// it is lost.
    #[serde(default = "fb_keep_surplus_production")]
    pub keep_surplus_production: bool,
    /// How hard a walking unit hits a flying one in melee.
    #[serde(default = "fb_melee_vs_fliers")]
    pub melee_vs_fliers: MeleeVsFliers,
    /// Most units on one square, from `max_battle_side` up to `MAX_TILE_LIMIT`: 9 in v1.31 (the original's), 20 in
    /// v1.6. Units above a battle side on a defended square are a reserve.
    #[serde(default = "default_max_tile")]
    pub max_tile: usize,
    /// The size at which a city stops growing, 5 to 40 (25, the original's). A larger cap needs
    /// the growth tables and the art to cope: see `docs/game-settings.md`.
    #[serde(default = "fb_max_city_size")]
    pub max_city_size: u8,
    /// The least distance between two cities, 1 to 8 (the default is 4: three squares between).
    #[serde(default = "fb_min_city_distance")]
    pub min_city_distance: u8,
    /// Most units one side fights with in a battle, from 1 to `MAX_STACK` (nine in every rule
    /// set). A larger stack sends its strongest and keeps the rest back as a reserve; summoning
    /// stops at this number too.
    #[serde(default = "default_max_battle_side")]
    pub max_battle_side: usize,
    /// Half the food and gold upkeep for the basic troops (`SettingsDef::half_upkeep` lists
    /// them). A new game takes the content's choice; it is saved with the game.
    #[serde(default = "fb_half_upkeep")]
    pub half_upkeep: bool,
    /// The question before an attack says how the two sides compare by their combat ratings
    /// ("The enemy is slightly stronger", `rules::forecast`). Off by default: it tells the
    /// player more than the original does. Saved with the game.
    #[serde(default = "fb_combat_forecast")]
    pub combat_forecast: bool,
    /// Patch 1.40 of the original: at most this many arcane spells on offer at once while another
    /// realm has spells to research. 0 is off, as in the original game. A new game takes the
    /// content's choice; it is saved with the game.
    #[serde(default = "fb_arcane_candidate_cap")]
    pub arcane_candidate_cap: u8,
    /// How many land units a Trireme carries, from the original's 2 up to `MAX_SHIP_CAPACITY`
    /// (patch 1.40 sets 8). Copied into the game's own content as the unit's Transport stat.
    #[serde(default = "default_trireme")]
    pub trireme_capacity: u8,
    /// How many land units a Galley carries, from the original's 5 up to `MAX_SHIP_CAPACITY`
    /// (patch 1.40 sets 8).
    #[serde(default = "default_galley")]
    pub galley_capacity: u8,
    /// Patch 1.40 (IW082): in a walled city, a unit anywhere inside the walls gets the +3 defence
    /// the wall sections give, not just the +1 of the original, against attackers outside.
    #[serde(default = "fb_walls_cover_city")]
    pub walls_cover_city: bool,
    /// Battles are fought on the original's field: the squares of the 24 by 24 field outside the
    /// original's band (its four corners and the rows and columns added to it: `layout::in_band`)
    /// are drawn and can be scrolled to, but nobody can enter them. Off: every square is playable.
    #[serde(default = "fb_original_battlefield")]
    pub original_battlefield: bool,
    /// Death immunity has the original's exceptions. Off (the default): a unit with death
    /// immunity is not harmed by any spell of the Death realm that harms units (Word of Death,
    /// Black Prayer and Terror included). On: those three ignore it, as they do in the original
    /// (the spells with `death_immunity_exception` in `spells.ron`).
    #[serde(default = "fb_death_immunity_exceptions")]
    pub death_immunity_exceptions: bool,
    /// Magic immunity has the original's exceptions. Off (the default): a unit with magic
    /// immunity is not harmed by any spell that harms units, whatever way it reaches them
    /// (the battlefield enchantments, Web, Warp Wood), and no attack goes through it. On: the
    /// spells with `magic_immunity_exception` in `spells.ron` and the attacks with it in
    /// `abilities.ron` (illusion, the Chaos power, the Doom Gaze) are not of the magic type.
    #[serde(default = "fb_magic_immunity_exceptions")]
    pub magic_immunity_exceptions: bool,
    /// Illusion immunity protects from the Sorcery battle spells that name the illusion type
    /// (Confusion, Vertigo, Mind Storm and Creature Binding: `types: [Illusion]` in `spells.ron`).
    /// Off: they affect an illusion-immune unit; the immunity still sees through illusion attacks.
    #[serde(default = "fb_illusion_immunity_protects")]
    pub illusion_immunity_protects: bool,
    /// The food each farmer grows (the original: 2). A race that names its own `farmer_food` in
    /// `races.ron` (halflings: 3) keeps it.
    #[serde(default = "fb_farmer_food")]
    pub farmer_food: HalfInt,
    /// The production each worker makes (the original: 2). A race that names its own
    /// `worker_production` in `races.ron` (dwarves and klackons: 3) keeps it.
    #[serde(default = "fb_worker_production")]
    pub worker_production: HalfInt,
    /// Patch 1.50 (note 251): a Miner's Guild adds half to the unit-cost saving of iron and coal,
    /// as it does to the gold and mana of the other minerals. Off (the original): it doubles the
    /// saving, iron 5 to 10 percent and coal 10 to 20.
    #[serde(default = "fb_miners_guild_half_ore")]
    pub miners_guild_half_ore: bool,
    /// Patch 1.50 (note 269): Spell Binding always takes the enemy's global enchantment. Off (the
    /// original): it is a dispel roll of twenty times the spell's cost (20,000), which almost
    /// always succeeds but can fail.
    #[serde(default = "fb_spell_binding_always_succeeds")]
    pub spell_binding_always_succeeds: bool,
    /// Roads on the map at game start (`Generate_Roads`, wiki "Roads"): neutral cities on one
    /// landmass at most ten squares apart are joined by a road unless it crosses water, enchanted
    /// on Myrror, and every city stands on a road. On in v1.31 and v1.6; off, the new world has
    /// no road at all (the community patch note 484 removed the enchanted roads Arcanus cities
    /// had).
    #[serde(default = "fb_roads_at_start")]
    pub roads_at_start: bool,
    /// A step from a river square to a river square next to it costs half a move, as a step along
    /// a road does (task 786; never enchanted, whatever the plane; a road already there is not
    /// changed). Off (the original): a river does not touch movement.
    #[serde(default = "fb_river_roads")]
    pub river_roads: bool,
    /// What defeating a wizard (taking the fortress of one who has no other way back, or the last
    /// city) brings the victor: half the loser's gold and half their mana reserve
    /// (`Conquer_Player`, patch 1.52 note 771). On in v1.31 and v1.6; off, the victor gets
    /// nothing and the loser's treasury is lost with them.
    #[serde(default = "fb_defeat_loot")]
    pub defeat_loot: bool,
    /// How two wizards' relations start. Off (the original, `Init_Diplomatic_Relations`): from
    /// their books, Life against Death hostile, Chaos a penalty, shared realms a bonus. On: the
    /// colour wheel, each realm allied with two others and opposed to two, and a wizard's books
    /// weigh by how their realm stands to the other's (`docs/diplomacy.md`).
    #[serde(default = "fb_color_wheel_relations")]
    pub color_wheel_relations: bool,
    /// Community patch, Adamant Alchemy. Off (the original): the Alchemy retort costs one pick,
    /// gives every unit its wizard builds at least magic weapons, and Mithril and Adamantium ore
    /// work only in a city with an Alchemists' Guild. On: Alchemy costs two picks and the ore
    /// works for an Alchemy wizard's cities without the guild.
    #[serde(default = "fb_adamant_alchemy")]
    pub adamant_alchemy: bool,
    /// Which races the independent cities are rolled from. Off (the original's way): the races
    /// of the plane, each as likely as the next. On: all the races on both planes, by their
    /// weights in `races.ron` (`neutral_weight`: each race has the same total, most of it on the
    /// plane it belongs to).
    #[serde(default = "fb_mix_neutral_races")]
    pub mix_neutral_races: bool,
    /// Tiny islands. Off: the map and the start towns stay as the generator leaves them, so a
    /// wizard, a tower or a node can stand on a speck of land. On: the land mass of every start
    /// town, tower and node is built out to a dozen squares (`f4x-newgame/src/island.rs`).
    #[serde(default = "fb_extend_tiny_islands")]
    pub extend_tiny_islands: bool,
    /// Community patch, 2-Pick Myrran. Off (the original): the Myrran retort costs three picks
    /// and the fortress on Myrror makes five more mana. On: it costs two picks and the fortress
    /// makes no more mana than anywhere else.
    #[serde(default = "fb_two_pick_myrran")]
    pub two_pick_myrran: bool,
    /// Patch 1.50 (notes 013, 015, 001): stronger lairs. Off (the original): the budgets, divisors,
    /// creature costs and difficulty scale of version 1.31. On: those of the patch (towers and
    /// sites with far larger budgets, up to six of the first kind of guard, the patch's costs, the
    /// guards at 150 percent on Impossible). `docs/lairs.md`, "Patch 1.50".
    #[serde(default = "fb_stronger_lairs")]
    pub stronger_lairs: bool,
    /// Patch 1.50 (notes 016 to 025): the patch's treasure. Off (the original): the budget is the
    /// guards' value with a random share and a reverse of the difficulty, a table of 2 gold, 2
    /// mana, 5 items, 1 prisoner, 3 spells and 2 books or retorts of 15. On: the budget is the
    /// guards' value plus 75, nothing random, no reverse of the difficulty, and the table, prices
    /// and amounts of the patch.
    #[serde(default = "fb_treasure_patch_150")]
    pub treasure_patch_150: bool,
    /// Patch 1.40 (IW114): an enemy's Suppress Magic does not counter the Spell of Return.
    #[serde(default = "fb_suppress_spares_return")]
    pub suppress_spares_return: bool,
    /// Whether an ally's units near a wizard's cities are held against it: on, an ally is warned
    /// and the wizard chooses at the last warning, as with a wizard pact (the original's rule). Off,
    /// allies may move through each other's land (the default in every rule set).
    #[serde(default = "fb_allied_trespass_penalty")]
    pub allied_trespass_penalty: bool,
    /// Whether diplomacy offers what the original does not have, such as an exchange of world
    /// maps (`docs/diplomacy.md`, "Expanded diplomacy options"). Off under v1.31, on in the
    /// other rule sets.
    #[serde(default = "fb_expanded_diplomacy")]
    pub expanded_diplomacy: bool,
    /// The original's limit on the races of the computer wizards above Normal difficulty: on,
    /// an AI wizard on Arcanus is Klackon, High Elf, Halfling, High Men or Nomad (`Generate_Home_Cities`);
    /// off, any Arcanus race. Myrror races are never limited. Off by default in both rule sets
    /// (our choice; the original has it on).
    #[serde(default = "fb_limit_ai_races")]
    pub limit_ai_races: bool,
    /// A wizard does not combine Life and Death books: on, the new-wizard screen refuses the second
    /// realm and the computer wizards are never given both; off, both are allowed. On in v1.31 and
    /// v1.6.
    #[serde(default = "fb_ban_life_and_death")]
    pub ban_life_and_death: bool,
    /// Monsters in lairs (the guards of towers, nodes and encounter sites) are fully healed after a
    /// battle: each assault meets the full guard, as in the original (`Lair_Make_Guardians` makes
    /// them fresh for every fight). On in v1.31 and v1.6. Off: the guards that die stay dead and
    /// the ones that live keep their wounds, healing a tenth of their hit points a turn (as a
    /// garrison does), so that an assault in waves wears a lair down.
    #[serde(default = "fb_lair_full_heal")]
    pub lair_full_heal: bool,
    /// Every cavalry unit has First Strike and every halberdier unit has Negate First Strike,
    /// whatever its own row says (`rules.ron` `targets` lists them). Off (the shipped rows): the
    /// rows as they are, where the orc cavalry lacks First Strike and the halberdiers of six
    /// races lack Negate First Strike. The setting only adds the ability, it never takes one
    /// away. Off in every rule set.
    #[serde(default = "fb_cavalry_halberdier_abilities")]
    pub cavalry_halberdier_abilities: bool,
    /// Who may research and cast the Spell of Mastery (the spell that wins the game). All: every
    /// wizard. Human only: the AI wizards never get it. Off: nobody does, and a game is won by
    /// conquest only.
    #[serde(default = "fb_spell_of_mastery")]
    pub spell_of_mastery: SpellAccess,
    /// Who may cast the Spell of Return after the fortress falls. All: every banished wizard. Human
    /// only: an AI wizard is defeated when banished. Off: banishment is final for everyone.
    #[serde(default = "fb_spell_of_return")]
    pub spell_of_return: SpellAccess,
    /// A wizard may have several summoning circles. Off: the Summoning Circle spell and Move
    /// Fortress put the one circle in the new city, and it leaves the old one. On: they add a
    /// circle and keep the old ones, and when a wizard with more than one circle casts a summoning
    /// spell, they choose the city the creature appears in. Off in every rule set.
    #[serde(default = "fb_multiple_summoning_circles")]
    pub multiple_summoning_circles: bool,
}

/// Who a special spell is open to (`RuleSettings::spell_of_mastery`, `spell_of_return`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellAccess {
    /// Every wizard.
    #[default]
    All,
    /// The human wizard only.
    HumanOnly,
    /// Nobody.
    Off,
}

impl SpellAccess {
    /// Whether a wizard may use the spell; `human` says whether the wizard is the human one.
    pub fn allows(self, human: bool) -> bool {
        match self {
            SpellAccess::All => true,
            SpellAccess::HumanOnly => human,
            SpellAccess::Off => false,
        }
    }
}

fn fb_spell_of_mastery() -> SpellAccess {
    fallback("spell_of_mastery", |g| g.rules.spell_of_mastery)
}

fn fb_spell_of_return() -> SpellAccess {
    fallback("spell_of_return", |g| g.rules.spell_of_return)
}

fn fb_limit_ai_races() -> bool {
    fallback("limit_ai_races", |g| g.rules.limit_ai_races)
}

// The Arcanus races a computer wizard may have above Normal difficulty when
// `RuleSettings::limit_ai_races` is on are `limited_ai_races` of `rules.ron`.

/// Trireme capacity, and the unit number of the Trireme.
pub const TRIREME_CAPACITY: u8 = 2;
pub const GALLEY_CAPACITY: u8 = 5;
/// The most a Trireme or Galley may carry.
pub const MAX_SHIP_CAPACITY: u8 = 8;

/// The first turn for monsters leaving their lairs.
pub const MONSTER_START_TURN: u8 = 50;
/// The earliest turn a game may be set to start the monsters.
pub const MONSTER_START_EARLIEST: u8 = 30;

fn fb_heroes_enabled() -> bool {
    fallback("heroes_enabled", |g| g.world.heroes_enabled)
}

fn fb_lairs_enabled() -> bool {
    fallback("lairs_enabled", |g| g.world.lairs_enabled)
}

fn default_monster_start() -> u8 {
    fallback("monster_start_turn", |g| g.world.monster_start_turn)
}

fn default_trireme() -> u8 {
    fallback("trireme_capacity", |g| g.rules.trireme_capacity)
}

fn default_galley() -> u8 {
    fallback("galley_capacity", |g| g.rules.galley_capacity)
}

fn default_max_tile() -> usize {
    fallback("max_tile", |g| g.rules.max_tile)
}

fn default_max_battle_side() -> usize {
    fallback("max_battle_side", |g| g.rules.max_battle_side)
}

fn fb_diagonal_extra_cost() -> bool {
    fallback("diagonal_extra_cost", |g| g.basic.diagonal_extra_cost)
}

fn fb_original_map_generator() -> bool {
    fallback("original_map_generator", |g| g.basic.original_map_generator)
}

fn fb_melee_vs_fliers() -> MeleeVsFliers {
    fallback("melee_vs_fliers", |g| g.rules.melee_vs_fliers)
}

fn fb_half_upkeep() -> bool {
    fallback("half_upkeep", |g| g.rules.half_upkeep)
}

fn fb_combat_forecast() -> bool {
    fallback("combat_forecast", |g| g.rules.combat_forecast)
}

fn fb_arcane_candidate_cap() -> u8 {
    fallback("arcane_candidate_cap", |g| g.rules.arcane_candidate_cap)
}

fn fb_ban_life_and_death() -> bool {
    fallback("ban_life_and_death", |g| g.rules.ban_life_and_death)
}

/// The base food of a farmer when nothing says otherwise.
pub const DEFAULT_FARMER_FOOD: HalfInt = HalfInt::from_int(2);
/// The base production of a worker when nothing says otherwise.
pub const DEFAULT_WORKER_PRODUCTION: HalfInt = HalfInt::from_int(2);
/// The most a farmer may grow or a worker make as a base value.
pub const FARMER_WORKER_MOST: HalfInt = HalfInt::from_int(10);

fn fb_farmer_food() -> HalfInt {
    fallback("farmer_food", |g| g.rules.farmer_food)
}

fn fb_worker_production() -> HalfInt {
    fallback("worker_production", |g| g.rules.worker_production)
}

fn fb_walls_cover_city() -> bool {
    fallback("walls_cover_city", |g| g.rules.walls_cover_city)
}

fn fb_original_battlefield() -> bool {
    fallback("original_battlefield", |g| g.rules.original_battlefield)
}

fn fb_magic_immunity_exceptions() -> bool {
    fallback("magic_immunity_exceptions", |g| {
        g.rules.magic_immunity_exceptions
    })
}

fn fb_death_immunity_exceptions() -> bool {
    fallback("death_immunity_exceptions", |g| {
        g.rules.death_immunity_exceptions
    })
}

fn fb_miners_guild_half_ore() -> bool {
    fallback("miners_guild_half_ore", |g| g.rules.miners_guild_half_ore)
}

fn fb_spell_binding_always_succeeds() -> bool {
    fallback("spell_binding_always_succeeds", |g| {
        g.rules.spell_binding_always_succeeds
    })
}

fn fb_two_pick_myrran() -> bool {
    fallback("two_pick_myrran", |g| g.rules.two_pick_myrran)
}

fn fb_extend_tiny_islands() -> bool {
    fallback("extend_tiny_islands", |g| g.rules.extend_tiny_islands)
}

fn fb_mix_neutral_races() -> bool {
    fallback("mix_neutral_races", |g| g.rules.mix_neutral_races)
}

fn fb_adamant_alchemy() -> bool {
    fallback("adamant_alchemy", |g| g.rules.adamant_alchemy)
}

fn fb_color_wheel_relations() -> bool {
    fallback("color_wheel_relations", |g| g.rules.color_wheel_relations)
}

fn fb_defeat_loot() -> bool {
    fallback("defeat_loot", |g| g.rules.defeat_loot)
}

fn fb_lair_full_heal() -> bool {
    fallback("lair_full_heal", |g| g.rules.lair_full_heal)
}

fn fb_cavalry_halberdier_abilities() -> bool {
    fallback("cavalry_halberdier_abilities", |g| {
        g.rules.cavalry_halberdier_abilities
    })
}

fn fb_multiple_summoning_circles() -> bool {
    fallback("multiple_summoning_circles", |g| {
        g.rules.multiple_summoning_circles
    })
}

fn fb_river_roads() -> bool {
    fallback("river_roads", |g| g.rules.river_roads)
}

fn fb_roads_at_start() -> bool {
    fallback("roads_at_start", |g| g.rules.roads_at_start)
}

fn fb_stronger_lairs() -> bool {
    fallback("stronger_lairs", |g| g.rules.stronger_lairs)
}

fn fb_treasure_patch_150() -> bool {
    fallback("treasure_patch_150", |g| g.rules.treasure_patch_150)
}

fn fb_allied_trespass_penalty() -> bool {
    fallback("allied_trespass_penalty", |g| {
        g.rules.allied_trespass_penalty
    })
}

fn fb_expanded_diplomacy() -> bool {
    fallback("expanded_diplomacy", |g| g.rules.expanded_diplomacy)
}

fn fb_suppress_spares_return() -> bool {
    fallback("suppress_spares_return", |g| g.rules.suppress_spares_return)
}

fn fb_max_city_size() -> u8 {
    fallback("max_city_size", |g| g.rules.max_city_size)
}

fn fb_min_city_distance() -> u8 {
    fallback("min_city_distance", |g| g.rules.min_city_distance)
}

fn fb_event_start_turn() -> u8 {
    fallback("start_turn", |g| g.events.start_turn)
}

fn fb_mineral_arcanus() -> u8 {
    fallback("mineral_percent_arcanus", |g| {
        g.world.mineral_percent_arcanus
    })
}

fn fb_mineral_myrror() -> u8 {
    fallback("mineral_percent_myrror", |g| g.world.mineral_percent_myrror)
}

fn fb_frequency() -> EventFrequency {
    fallback("frequency", |g| g.events.frequency)
}

fn fb_settlers_cost_citizen() -> bool {
    fallback("settlers_cost_citizen", |g| g.rules.settlers_cost_citizen)
}

fn fb_keep_surplus_production() -> bool {
    fallback("keep_surplus_production", |g| {
        g.rules.keep_surplus_production
    })
}

fn fb_illusion_immunity_protects() -> bool {
    fallback("illusion_immunity_protects", |g| {
        g.rules.illusion_immunity_protects
    })
}

/// A walking unit's melee attack against a flying unit (divergence 26). The flier hits back at
/// full strength whichever is chosen; thrown and breath attacks are unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeleeVsFliers {
    /// The walker's blows do nothing.
    #[default]
    Zero,
    /// Half strength, rounded up (a planned mod).
    Half,
    /// Full strength: the rule is off.
    Full,
}

impl MeleeVsFliers {
    /// The melee strength a walker has against a flier, given its strength against anything else.
    pub fn strength(self, full: i32) -> i32 {
        match self {
            MeleeVsFliers::Zero => 0,
            MeleeVsFliers::Half => (full + 1) / 2,
            MeleeVsFliers::Full => full,
        }
    }
}

/// How often the random events fire, as a multiplier on the base chance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum EventFrequency {
    Half,
    #[default]
    Normal,
    Double,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventSettings {
    pub random_events: bool,
    /// The percent of the turns waited since the last event that count as pressure: the chance of
    /// an event in a turn is the pressure over 512 (`world_event::scaled_pressure`).
    pub pressure_percent: u16,
    #[serde(default = "fb_frequency")]
    pub frequency: EventFrequency,
    /// The first turn on which an event may happen, 1 to 50. The wait is counted in turns with
    /// events on, and starts again after each event.
    #[serde(default = "fb_event_start_turn")]
    pub start_turn: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreSettings {
    /// The final score as a percent: 50, 75, 100, 200, 300 by level.
    pub score_percent: u16,
}

/// The units each wizard starts with on top of the race's starting army, human and computer
/// wizards alike. All off by default. No difficulty level and no rule set fills these in. Which
/// units the spirit and the ship are is `start_spirit` and `start_ship` of `rules.ron`; they pay
/// their upkeep like any other unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StartingUnits {
    /// The race's settlers, in the capital.
    pub settler: bool,
    /// A Magic Spirit, in the capital.
    pub magic_spirit: bool,
    /// A Trireme on the water next to the capital; none for a capital that is not on the coast.
    pub trireme: bool,
}

/// Everything a game is played with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameSettings {
    pub basic: BasicSettings,
    pub wizards: WizardSettings,
    pub ai: AiSettings,
    pub world: WorldSettings,
    pub rules: RuleSettings,
    pub events: EventSettings,
    pub scoring: ScoreSettings,
    #[serde(default)]
    pub starting_units: StartingUnits,
    /// Whether the console's cheat mode (`mode override`, `docs/console.md`) can be switched on in
    /// this game. A choice of its own: no difficulty level and no rule set changes it.
    #[serde(default = "fb_console_cheats")]
    pub console_cheats: bool,
}

fn fb_console_cheats() -> bool {
    fallback("console_cheats", |g| g.console_cheats)
}

/// Where the player's default game settings are kept.
pub const DEFAULT_GAME_FILE: &str = "settings/default_game.ron";

/// The default game settings: the rule set and the settings every new game starts from, and the
/// fallback for a setting a save file does not name (`with_fallback`). Without the file they are
/// `DefaultGame::factory`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefaultGame {
    /// The rule set the Custom screen's dropdown shows for them.
    pub preset: RuleSet,
    pub settings: GameSettings,
}

impl DefaultGame {
    /// The file's record, with every value brought into range (a file is edited by hand); none
    /// when there is no file or it cannot be read.
    pub fn load(path: &std::path::Path) -> Option<Self> {
        let record: Self = ron::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
        Some(Self {
            settings: record.settings.normalised(),
            ..record
        })
    }

    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        let failed = |e: std::io::Error| format!("{}: {e}", path.display());
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(failed)?;
        }
        let text = ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
            .map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(failed)
    }

    /// What they are when nothing was chosen: v1.31 at the content's new-game figures.
    pub fn factory(def: &SettingsDef) -> Self {
        let level = GameSettings::for_difficulty(def, def.new_game.difficulty);
        let work = GameSettings {
            basic: def.new_game,
            ..level
        };
        Self {
            preset: RuleSet::V131,
            settings: RuleSet::V131.applied(work, def),
        }
    }
}

/// One difficulty level of `crates/f4x-def/content/rules_settings.ron`: what choosing it fills in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelDef {
    pub wizards: WizardSettings,
    pub ai: AiSettings,
    pub world: WorldSettings,
    pub rules: RuleSettings,
    pub events: EventSettings,
    pub scoring: ScoreSettings,
}

/// The rule sets a new game can start from (the Custom screen's dropdown, the soak's `--rules`).
/// Picking one fills in its settings; `Custom` is every setting by hand.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum RuleSet {
    /// The original's last official patch: the rules as the original and ReMoM have them, which
    /// `rules_settings.ron` holds for each difficulty level.
    #[default]
    V131,
    /// The community patch's rule changes.
    V160,
    /// MK's mod: the options its author wants. It starts as a copy of v1.6 and takes its own
    /// changes in [`RuleSet::applied`].
    MkMod,
    /// Every setting by hand.
    Custom,
}

impl RuleSet {
    pub const ALL: [RuleSet; 4] = [
        RuleSet::V131,
        RuleSet::V160,
        RuleSet::MkMod,
        RuleSet::Custom,
    ];

    /// `work` with this rule set's rules: the difficulty level's figures for everything but the
    /// basic choices (the map, the opponents), the starting units and the console cheats, which
    /// stay. `Custom` changes nothing.
    pub fn applied(self, work: GameSettings, def: &SettingsDef) -> GameSettings {
        let level = GameSettings::for_difficulty(def, work.basic.difficulty);
        let base = GameSettings {
            basic: BasicSettings {
                diagonal_extra_cost: level.basic.diagonal_extra_cost,
                ..work.basic
            },
            starting_units: work.starting_units,
            console_cheats: work.console_cheats,
            ..level
        };
        // The patch's changes, as far as they are defined (task 530, from IW018 on still to
        // check): ships carry eight (IW003).
        let v160 = GameSettings {
            rules: RuleSettings {
                trireme_capacity: MAX_SHIP_CAPACITY,
                galley_capacity: MAX_SHIP_CAPACITY,
                max_tile: DEFAULT_MAX_TILE,
                walls_cover_city: true,
                miners_guild_half_ore: true,
                spell_binding_always_succeeds: true,
                suppress_spares_return: true,
                // Not the patch's: our own offers come with the newer rule sets.
                expanded_diplomacy: true,
                keep_surplus_production: true,
                ..base.rules
            },
            ..base
        };
        match self {
            RuleSet::V131 => base,
            RuleSet::V160 => v160,
            // A copy of v1.6 for now; MK's own options are set here, on top of it.
            RuleSet::MkMod => v160,
            RuleSet::Custom => work,
        }
    }
}

/// How many difficulty levels the file has: Intro, Easy, Average, Hard, Extreme, Impossible.
pub const LEVELS: usize = 6;
/// The last level, Impossible.
pub const MAX_DIFFICULTY: u8 = 5;
/// Extreme (patch 1.40), a level between Hard and Impossible. It is a level like any other:
/// choosing it changes no rule set.
pub const EXTREME: u8 = 4;

/// One land size on the new-game options step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandSize {
    /// The size's id (`small`); its words are the text keys `options.land_<id>`.
    pub id: String,
    /// Land as a share of each plane's tiles.
    pub land_percent: u8,
}

/// One map size on the new-game options step.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapSize {
    /// The size's id (`small`); its words are the text keys `options.map_<id>`.
    pub id: String,
    /// Squares across and down, each plane (see [`MAP_WIDTHS`]).
    pub width: u16,
    pub height: u16,
    /// Towers of wisdom on this size of map (both planes share them).
    pub towers: u8,
    /// The most neutral cities on each plane of this size.
    pub neutral_cities: u8,
}

/// How many opponents the game offers at most. Nine opponents are ten wizards on a 90 by 60 map.
pub const MAX_OPPONENTS: u8 = 9;

/// The least land a wizard should have to expand into, in squares of both planes together
/// (`crowding`): the original's 4800 squares for five wizards is 960 each.
pub const MIN_SQUARES_PER_PLAYER: u32 = 900;

/// Which troops cost half the upkeep, and whether they do. Upkeep is whole food and gold for
/// each unit, so about every second unit costs nothing: the ones with an even serial number pay
/// (the number is the order the game made the units in, kept for each unit for good).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct HalfUpkeep {
    pub enabled: bool,
    /// The units, by their id without the race (`spearmen` for `high_elf_spearmen`), so the
    /// setting does not depend on the language.
    pub units: Vec<String>,
}

/// `crates/f4x-def/content/rules_settings.ron`: the difficulty levels, the defaults of the new-game choices, the
/// map and land sizes and the spell library. The file is required and has every level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SettingsDef {
    /// The new-game choices before the player changes them.
    pub new_game: BasicSettings,
    /// The most computer wizards a new game can have, 1 to [`MAX_OPPONENTS`].
    pub max_opponents: u8,
    /// Half the food and gold upkeep for the basic troops (a divergence inspired by the Caster of
    /// Magic mod). Off when the file has no such entry.
    pub half_upkeep: HalfUpkeep,
    /// The mana the fortress adds to the power base when it stands on Myrror (the original's
    /// five; the setting `two_pick_myrran` takes it to zero in a game).
    pub myrror_fortress_power: i32,
    /// The land sizes the options step offers, smallest first.
    pub land_sizes: Vec<LandSize>,
    /// The map sizes the options step offers, smallest first.
    pub map_sizes: Vec<MapSize>,
    /// Intro, Easy, Average, Hard, Extreme, Impossible; empty or exactly [`LEVELS`].
    pub levels: Vec<LevelDef>,
    /// The spells a new wizard knows and may research.
    pub spell_library: SpellLibraryDef,
}

/// How many spells of each rarity: the columns of the tables in [`SpellLibraryDef`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rarities {
    pub common: u8,
    pub uncommon: u8,
    pub rare: u8,
    pub very_rare: u8,
}

/// `rules_settings.ron`, `spell_library`: what a new wizard starts with. The tables are indexed by the
/// number of books in a realm, `0` to [`SpellLibraryDef::MAX_BOOKS`] (so they have 12 rows). A
/// count above what the realm has means all of them. The original's numbers are in
/// `INITGAME.c` (`Init_Computer_Players_Spell_Library`) and `NewGame.c`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SpellLibraryDef {
    /// The game is played without heroes (`WorldSettings::heroes_enabled` off): the spells
    /// marked `needs_heroes` are not in it. A game sets it in its own copy of the content.
    #[serde(skip)]
    pub heroes_off: bool,
    /// Spells of the realm the wizard knows at the start: the realm's chosen spells first, then
    /// its default list (`realms.ron`) in order.
    pub known: Vec<Rarities>,
    /// Spells of the realm the wizard may research, the known ones included (picked at random).
    pub researchable: Vec<Rarities>,
    /// Spells of the realm the wizard chooses at creation (the rest of `known` are defaults).
    pub chosen: Vec<Rarities>,
    /// Spells every wizard knows at the start.
    pub always_known: Vec<SpellId>,
    /// Spells a retort gives at the start, by the retort's number (`retorts.ron`).
    pub retort_known: std::collections::BTreeMap<Retort, Vec<SpellId>>,
    /// Spells of the arcane realm nobody may research at the start (they come by other ways).
    pub arcane_closed: Vec<SpellId>,
    /// A computer wizard also knows this spell of its main realm (the realm with most books;
    /// the first of the realms in file order on a tie), by realm number. The original's table is
    /// off by one spell from what its code names (`INITGAME.c`, `OGBUG`); these are the spells
    /// it really gives, and the ones the wiki lists.
    pub ai_main_realm_known: std::collections::BTreeMap<RealmId, SpellId>,
    /// From this difficulty on (3 is Hard) a computer wizard may also research this spell of its
    /// main realm, by realm number.
    pub ai_main_realm_researchable: std::collections::BTreeMap<RealmId, SpellId>,
    pub ai_main_realm_researchable_from: u8,
    /// Patch 1.40 of the original: while another realm has spells to research, at most this many
    /// arcane spells are on offer at once (4 in the patch). 0 is off, as in the original game.
    pub arcane_candidate_cap: u8,
}

impl SpellLibraryDef {
    /// Whether the spell is in this game at all.
    pub fn is_open(&self, spell: &crate::rules::SpellDef) -> bool {
        !(self.heroes_off && spell.needs_heroes)
    }

    /// Most books in a realm; the tables have one row more.
    pub const MAX_BOOKS: usize = 11;

    /// The row for a number of books (more than the most counts as the most).
    pub fn row(table: &[Rarities], books: u8) -> Rarities {
        let zero = Rarities {
            common: 0,
            uncommon: 0,
            rare: 0,
            very_rare: 0,
        };
        table
            .get(usize::from(books).min(Self::MAX_BOOKS))
            .copied()
            .unwrap_or(zero)
    }

    /// Every table of the wrong length, as an `OutOfRange` issue (file and place are the caller's).
    pub fn validate(&self) -> Vec<crate::issue::ContentIssue> {
        let mut problems = crate::issue::Issues::new();
        for (name, rows) in [
            ("known", &self.known),
            ("researchable", &self.researchable),
            ("chosen", &self.chosen),
        ] {
            if rows.len() != Self::MAX_BOOKS + 1 {
                problems.out_of_range(
                    "rules_settings.ron",
                    "spell_library",
                    name,
                    rows.len(),
                    format!("{} rows", Self::MAX_BOOKS + 1),
                );
            }
        }
        problems.into_vec()
    }
}

/// The new-game choices of the shipped `rules_settings.ron` (the Average level).
impl Default for BasicSettings {
    fn default() -> Self {
        GameSettings::default().basic
    }
}

impl SettingsDef {
    /// The level `difficulty` (above Impossible counts as Impossible), if the file has levels.
    pub fn level(&self, difficulty: u8) -> Option<&LevelDef> {
        self.levels.get(usize::from(difficulty.min(MAX_DIFFICULTY)))
    }

    /// The settings a new game starts from: the level the new-game choices name. `None` for the
    /// empty content (no levels), which has no game to play.
    pub fn default_game(&self) -> Option<GameSettings> {
        self.level(self.new_game.difficulty)?;
        Some(GameSettings::for_difficulty(self, self.new_game.difficulty))
    }

    /// Every problem with the file (empty when it is fine): the number of levels, and each level and
    /// the new-game choices within range.
    pub fn validate(&self) -> Vec<crate::issue::ContentIssue> {
        const F: &str = "rules_settings.ron";
        let mut problems = crate::issue::Issues::new();
        if self.levels.len() != LEVELS {
            problems.out_of_range(
                F,
                "",
                "levels",
                self.levels.len(),
                format!("{LEVELS} levels"),
            );
        }
        for d in 0..self.levels.len() as u8 {
            let level = GameSettings::for_difficulty(self, d);
            for mut p in level.validate() {
                p.file = F.to_string();
                p.at = format!("level {d}: {}", p.at);
                problems.push(p);
            }
        }
        for p in self.spell_library.validate() {
            problems.push(p);
        }
        if !(1..=MAX_OPPONENTS).contains(&self.max_opponents) {
            problems.out_of_range(
                F,
                "",
                "max_opponents",
                self.max_opponents,
                format!("1 to {MAX_OPPONENTS}"),
            );
        } else if self.new_game.opponents > self.max_opponents {
            problems.out_of_range(
                F,
                "new_game",
                "opponents",
                self.new_game.opponents,
                format!("at most max_opponents ({})", self.max_opponents),
            );
        }
        if self.land_sizes.is_empty() {
            problems.missing(F, "", "land_sizes");
        }
        for size in &self.land_sizes {
            if !(1..=99).contains(&size.land_percent) {
                problems.out_of_range(
                    F,
                    format!("land size {:?}", size.id),
                    "land_percent",
                    size.land_percent,
                    "1 to 99",
                );
            }
        }
        if self.map_sizes.is_empty() {
            problems.missing(F, "", "map_sizes");
        }
        for size in &self.map_sizes {
            if !MAP_WIDTHS.contains(&size.width) || !MAP_HEIGHTS.contains(&size.height) {
                problems.out_of_range(
                    F,
                    format!("map size {:?}", size.id),
                    "width and height",
                    format!("{} by {}", size.width, size.height),
                    format!("a width of {MAP_WIDTHS:?} and a height of {MAP_HEIGHTS:?}"),
                );
            }
        }
        // The id of a size is the end of a text key (`options.land_<id>`): a plain word, once.
        for (kind, ids) in [
            (
                "land size",
                self.land_sizes.iter().map(|s| &s.id).collect::<Vec<_>>(),
            ),
            (
                "map size",
                self.map_sizes.iter().map(|s| &s.id).collect::<Vec<_>>(),
            ),
        ] {
            let mut seen = std::collections::HashSet::new();
            for id in ids {
                problems.extend_opt(crate::load::id_problem(F, kind, id));
                if !seen.insert(id) {
                    problems.duplicate(F, format!("{kind} {id:?}"), "the id", format!("{id:?}"));
                }
            }
        }
        let choices = GameSettings {
            basic: self.new_game,
            ..GameSettings::default()
        };
        for mut p in choices.validate() {
            p.file = F.to_string();
            p.at = format!("new_game: {}", p.at);
            problems.push(p);
        }
        problems.into_vec()
    }
}

impl GameSettings {
    /// The magic nodes of a plane (0 Arcanus, 1 Myrror): the setting, or the default number for a
    /// map of this area.
    pub fn node_count(&self, plane: usize) -> u8 {
        let (set, per) = match plane {
            0 => (self.world.nodes_arcanus, NODES_PER_REFERENCE_AREA[0]),
            _ => (self.world.nodes_myrror, NODES_PER_REFERENCE_AREA[1]),
        };
        set.unwrap_or_else(|| self.scaled_to_map(per))
    }

    /// Whether monsters leave their lairs: their setting, and none without lairs.
    pub fn monsters_roam(&self) -> bool {
        self.world.lairs_enabled && self.world.monsters_enabled
    }

    /// The strong encounter sites of the map: the setting, or 25 for every 60 by 40 squares;
    /// none without lairs.
    pub fn strong_site_count(&self) -> u32 {
        if !self.world.lairs_enabled {
            return 0;
        }
        self.world.strong_sites.map_or_else(
            || self.scaled_to_map_u32(STRONG_SITES_PER_REFERENCE_AREA),
            u32::from,
        )
    }

    /// The weak encounter sites of the map: the setting, or 32 for every 60 by 40 squares;
    /// none without lairs.
    pub fn weak_site_count(&self) -> u32 {
        if !self.world.lairs_enabled {
            return 0;
        }
        self.world.weak_sites.map_or_else(
            || self.scaled_to_map_u32(WEAK_SITES_PER_REFERENCE_AREA),
            u32::from,
        )
    }

    fn scaled_to_map_u32(&self, base: u32) -> u32 {
        scaled_count(
            base,
            self.basic.map_width.into(),
            self.basic.map_height.into(),
        )
    }

    fn scaled_to_map(&self, base: u32) -> u8 {
        self.scaled_to_map_u32(base).min(255) as u8
    }

    /// The settings of a difficulty level: the file's figures for it, with the other basic
    /// choices at their defaults. Without levels in the file it is the default game.
    pub fn for_difficulty(def: &SettingsDef, difficulty: u8) -> Self {
        let d = difficulty.min(MAX_DIFFICULTY);
        let Some(level) = def.level(d) else {
            let mut game = Self {
                basic: BasicSettings {
                    difficulty: d,
                    ..def.new_game
                },
                ..Self::default()
            };
            game.rules.half_upkeep = def.half_upkeep.enabled;
            game.rules.arcane_candidate_cap = def.spell_library.arcane_candidate_cap;
            return game;
        };
        Self {
            basic: BasicSettings {
                difficulty: d,
                ..def.new_game
            },
            wizards: level.wizards,
            ai: level.ai,
            world: level.world,
            rules: RuleSettings {
                half_upkeep: def.half_upkeep.enabled,
                arcane_candidate_cap: def.spell_library.arcane_candidate_cap,
                ..level.rules
            },
            events: level.events,
            scoring: level.scoring,
            starting_units: StartingUnits::default(),
            console_cheats: true,
        }
    }

    /// The same game with `n` opponents.
    pub fn with_opponents(mut self, n: u8) -> Self {
        self.basic.opponents = n;
        self
    }

    /// Whether every value the difficulty fills in is the level's own (the advanced screen shows
    /// "Custom" when it is not).
    pub fn is_level(&self, def: &SettingsDef) -> bool {
        let level = Self::for_difficulty(def, self.basic.difficulty);
        self.wizards == level.wizards
            && self.ai == level.ai
            && self.world == level.world
            && self.rules == level.rules
            && self.events.random_events == level.events.random_events
            && self.scoring == level.scoring
    }

    /// Every value out of its range (empty when the record is fine): one `OutOfRange` issue for each,
    /// whose place is the setting and whose values are the setting's name, what was found and what
    /// is allowed. The caller gives the issues their file.
    pub fn validate(&self) -> Vec<crate::issue::ContentIssue> {
        use crate::issue::{ContentIssue, IssueKind};
        let b = &self.basic;
        let mut problems = Vec::new();
        let mut check = |ok: bool, name: &str, found: &dyn std::fmt::Display, allowed: String| {
            if !ok {
                problems.push(ContentIssue::new("", name, IssueKind::OutOfRange).with([
                    name.to_string(),
                    found.to_string(),
                    allowed,
                ]));
            }
        };
        check(
            b.difficulty <= MAX_DIFFICULTY,
            "difficulty",
            &b.difficulty,
            format!("0 to {MAX_DIFFICULTY}"),
        );
        check(
            (1..=MAX_OPPONENTS).contains(&b.opponents),
            "opponents",
            &b.opponents,
            format!("1 to {MAX_OPPONENTS}"),
        );
        let most_land = if b.original_map_generator {
            ORIGINAL_GENERATOR_MAX_LAND
        } else {
            99
        };
        check(
            (1..=most_land).contains(&b.land_percent),
            "land_percent",
            &b.land_percent,
            format!("1 to {most_land}"),
        );
        check(
            b.magic_strength <= 2,
            "magic_strength",
            &b.magic_strength,
            "0 to 2".into(),
        );
        check(
            MAP_WIDTHS.contains(&b.map_width),
            "map_width",
            &b.map_width,
            format!("{} to {}", MAP_WIDTHS.start(), MAP_WIDTHS.end()),
        );
        check(
            MAP_HEIGHTS.contains(&b.map_height),
            "map_height",
            &b.map_height,
            format!("{} to {}", MAP_HEIGHTS.start(), MAP_HEIGHTS.end()),
        );
        check(
            (1..=MAX_STACK).contains(&self.rules.max_battle_side),
            "max_battle_side",
            &self.rules.max_battle_side,
            format!("1 to {MAX_STACK}"),
        );
        check(
            (self.rules.max_battle_side..=MAX_TILE_LIMIT).contains(&self.rules.max_tile),
            "max_tile",
            &self.rules.max_tile,
            format!(
                "{} (a battle side) to {MAX_TILE_LIMIT}",
                self.rules.max_battle_side
            ),
        );
        check(
            MAX_CITY_SIZE_RANGE.contains(&self.rules.max_city_size),
            "max_city_size",
            &self.rules.max_city_size,
            format!(
                "{} to {}",
                MAX_CITY_SIZE_RANGE.start(),
                MAX_CITY_SIZE_RANGE.end()
            ),
        );
        check(
            MIN_CITY_DISTANCE_RANGE.contains(&self.rules.min_city_distance),
            "min_city_distance",
            &self.rules.min_city_distance,
            format!(
                "{} to {}",
                MIN_CITY_DISTANCE_RANGE.start(),
                MIN_CITY_DISTANCE_RANGE.end()
            ),
        );
        check(
            EVENT_START_TURN_RANGE.contains(&self.events.start_turn),
            "events.start_turn",
            &self.events.start_turn,
            format!(
                "{} to {}",
                EVENT_START_TURN_RANGE.start(),
                EVENT_START_TURN_RANGE.end()
            ),
        );
        for (name, set) in [
            ("world.nodes_arcanus", self.world.nodes_arcanus),
            ("world.nodes_myrror", self.world.nodes_myrror),
        ] {
            check(
                set.is_none_or(|n| NODES_RANGE.contains(&n)),
                name,
                &set.unwrap_or_default(),
                format!("at most {}", NODES_RANGE.end()),
            );
        }
        for (name, percent) in [
            (
                "world.mineral_percent_arcanus",
                self.world.mineral_percent_arcanus,
            ),
            (
                "world.mineral_percent_myrror",
                self.world.mineral_percent_myrror,
            ),
        ] {
            check(
                MINERAL_PERCENT_RANGE.contains(&percent),
                name,
                &percent,
                format!(
                    "{} to {}",
                    MINERAL_PERCENT_RANGE.start(),
                    MINERAL_PERCENT_RANGE.end()
                ),
            );
        }
        for (name, set) in [
            ("world.strong_sites", self.world.strong_sites),
            ("world.weak_sites", self.world.weak_sites),
        ] {
            check(
                set.is_none_or(|n| SITES_RANGE.contains(&n)),
                name,
                &set.unwrap_or_default(),
                format!("at most {}", SITES_RANGE.end()),
            );
        }
        let w = &self.wizards;
        for (name, gold) in [
            ("wizards.starting_gold.human", w.starting_gold.human),
            ("wizards.starting_gold.ai", w.starting_gold.ai),
            ("wizards.starting_mana.human", w.starting_mana.human),
            ("wizards.starting_mana.ai", w.starting_mana.ai),
        ] {
            check((0..=2000).contains(&gold), name, &gold, "0 to 2000".into());
        }
        check(
            BOOKS_PER_REALM_RANGE.contains(&w.max_books_per_realm),
            "wizards.max_books_per_realm",
            &w.max_books_per_realm,
            format!(
                "{} to {}",
                BOOKS_PER_REALM_RANGE.start(),
                BOOKS_PER_REALM_RANGE.end()
            ),
        );
        check(
            BOOKS_TOTAL_RANGE.contains(&w.max_books_total),
            "wizards.max_books_total",
            &w.max_books_total,
            format!(
                "{} to {}",
                BOOKS_TOTAL_RANGE.start(),
                BOOKS_TOTAL_RANGE.end()
            ),
        );
        for (name, picks) in [
            ("wizards.picks.human", w.picks.human),
            ("wizards.picks.ai", w.picks.ai),
        ] {
            check((5..=20).contains(&picks), name, &picks, "5 to 20".into());
        }
        let a = &self.ai;
        for (name, v) in [
            ("ai.growth_percent", a.growth_percent),
            ("ai.outpost_growth_percent", a.outpost_growth_percent),
            ("ai.production_percent", a.production_percent),
            ("ai.gold_percent", a.gold_percent),
            ("ai.mana_percent", a.mana_percent),
            ("ai.food_percent", a.food_percent),
            ("ai.research_percent", a.research_percent),
            ("ai.maintenance_percent", a.maintenance_percent),
            ("ai.unit_upkeep_percent", a.unit_upkeep_percent),
        ] {
            check((10..=800).contains(&v), name, &v, "10 to 800".into());
        }
        let aw = &a.wizards;
        check(
            aw.consolidate_percent <= 100,
            "ai.wizards.consolidate_percent",
            &aw.consolidate_percent,
            "0 to 100".into(),
        );
        check(
            aw.erasure_dice.0 <= 10,
            "ai.wizards.erasure_dice (dice)",
            &aw.erasure_dice.0,
            "0 to 10".into(),
        );
        check(
            aw.erasure_dice.1 <= 20,
            "ai.wizards.erasure_dice (sides)",
            &aw.erasure_dice.1,
            "0 to 20".into(),
        );
        check(
            self.world.lair_guard_percent <= 300,
            "world.lair_guard_percent",
            &self.world.lair_guard_percent,
            "0 to 300".into(),
        );
        check(
            self.world.lair_treasure_percent <= 500,
            "world.lair_treasure_percent",
            &self.world.lair_treasure_percent,
            "0 to 500".into(),
        );
        check(
            self.world.neutral_city_size_bonus <= 6,
            "world.neutral_city_size_bonus",
            &self.world.neutral_city_size_bonus,
            "0 to 6".into(),
        );
        check(
            self.world.raider_percent <= 300,
            "world.raider_percent",
            &self.world.raider_percent,
            "0 to 300".into(),
        );
        check(
            (HalfInt::ZERO..=HalfInt::from_int(10)).contains(&self.world.start_reveal_radius),
            "world.start_reveal_radius",
            &self.world.start_reveal_radius,
            "0 to 10".into(),
        );
        for (name, v) in [
            ("rules.farmer_food", self.rules.farmer_food),
            ("rules.worker_production", self.rules.worker_production),
        ] {
            check(
                (HalfInt::ZERO..=FARMER_WORKER_MOST).contains(&v),
                name,
                &v,
                format!("0 to {FARMER_WORKER_MOST}"),
            );
        }
        check(
            self.rules.arcane_candidate_cap <= 20,
            "rules.arcane_candidate_cap",
            &self.rules.arcane_candidate_cap,
            "0 to 20".into(),
        );
        check(
            (MONSTER_START_EARLIEST..=MONSTER_START_TURN).contains(&self.world.monster_start_turn),
            "world.monster_start_turn",
            &self.world.monster_start_turn,
            format!("{MONSTER_START_EARLIEST} to {MONSTER_START_TURN}"),
        );
        check(
            (TRIREME_CAPACITY..=MAX_SHIP_CAPACITY).contains(&self.rules.trireme_capacity),
            "rules.trireme_capacity",
            &self.rules.trireme_capacity,
            format!("{TRIREME_CAPACITY} to {MAX_SHIP_CAPACITY}"),
        );
        check(
            (GALLEY_CAPACITY..=MAX_SHIP_CAPACITY).contains(&self.rules.galley_capacity),
            "rules.galley_capacity",
            &self.rules.galley_capacity,
            format!("{GALLEY_CAPACITY} to {MAX_SHIP_CAPACITY}"),
        );
        check(
            (10..=200).contains(&self.events.pressure_percent),
            "events.pressure_percent",
            &self.events.pressure_percent,
            "10 to 200".into(),
        );
        check(
            (10..=500).contains(&self.scoring.score_percent),
            "scoring.score_percent",
            &self.scoring.score_percent,
            "10 to 500".into(),
        );
        problems
    }

    /// The record with every value brought into range (what a load does).
    pub fn normalised(mut self) -> Self {
        let b = &mut self.basic;
        b.difficulty = b.difficulty.min(MAX_DIFFICULTY);
        b.opponents = b.opponents.clamp(1, MAX_OPPONENTS);
        b.land_percent = b.land_percent.clamp(1, 99);
        b.magic_strength = b.magic_strength.min(2);
        b.map_width = b.map_width.clamp(*MAP_WIDTHS.start(), *MAP_WIDTHS.end());
        b.map_height = b.map_height.clamp(*MAP_HEIGHTS.start(), *MAP_HEIGHTS.end());
        let w = &mut self.wizards;
        w.starting_gold.human = w.starting_gold.human.clamp(0, 2000);
        w.starting_gold.ai = w.starting_gold.ai.clamp(0, 2000);
        w.starting_mana.human = w.starting_mana.human.clamp(0, 2000);
        w.starting_mana.ai = w.starting_mana.ai.clamp(0, 2000);
        w.picks.human = w.picks.human.clamp(5, 20);
        w.picks.ai = w.picks.ai.clamp(5, 20);
        w.max_books_total = w
            .max_books_total
            .clamp(*BOOKS_TOTAL_RANGE.start(), *BOOKS_TOTAL_RANGE.end());
        w.max_books_per_realm = w
            .max_books_per_realm
            .clamp(*BOOKS_PER_REALM_RANGE.start(), *BOOKS_PER_REALM_RANGE.end());
        let a = &mut self.ai;
        for v in [
            &mut a.growth_percent,
            &mut a.outpost_growth_percent,
            &mut a.production_percent,
            &mut a.gold_percent,
            &mut a.mana_percent,
            &mut a.food_percent,
            &mut a.research_percent,
            &mut a.maintenance_percent,
            &mut a.unit_upkeep_percent,
        ] {
            *v = (*v).clamp(10, 800);
        }
        a.wizards.consolidate_percent = a.wizards.consolidate_percent.min(100);
        a.wizards.erasure_dice = (
            a.wizards.erasure_dice.0.min(10),
            a.wizards.erasure_dice.1.min(20),
        );
        self.world.lair_guard_percent = self.world.lair_guard_percent.min(300);
        self.world.lair_treasure_percent = self.world.lair_treasure_percent.min(500);
        self.world.neutral_city_size_bonus = self.world.neutral_city_size_bonus.min(6);
        self.world.raider_percent = self.world.raider_percent.min(300);
        self.world.start_reveal_radius = self
            .world
            .start_reveal_radius
            .clamp(HalfInt::ZERO, HalfInt::from_int(10));
        self.rules.arcane_candidate_cap = self.rules.arcane_candidate_cap.min(20);
        self.rules.farmer_food = self
            .rules
            .farmer_food
            .clamp(HalfInt::ZERO, FARMER_WORKER_MOST);
        self.rules.worker_production = self
            .rules
            .worker_production
            .clamp(HalfInt::ZERO, FARMER_WORKER_MOST);
        self.world.monster_start_turn = self
            .world
            .monster_start_turn
            .clamp(MONSTER_START_EARLIEST, MONSTER_START_TURN);
        self.rules.trireme_capacity = self
            .rules
            .trireme_capacity
            .clamp(TRIREME_CAPACITY, MAX_SHIP_CAPACITY);
        self.rules.galley_capacity = self
            .rules
            .galley_capacity
            .clamp(GALLEY_CAPACITY, MAX_SHIP_CAPACITY);
        self.rules.max_battle_side = self.rules.max_battle_side.clamp(1, MAX_STACK);
        self.rules.max_tile = self
            .rules
            .max_tile
            .clamp(self.rules.max_battle_side, MAX_TILE_LIMIT);
        self.rules.max_city_size = self
            .rules
            .max_city_size
            .clamp(*MAX_CITY_SIZE_RANGE.start(), *MAX_CITY_SIZE_RANGE.end());
        self.rules.min_city_distance = self.rules.min_city_distance.clamp(
            *MIN_CITY_DISTANCE_RANGE.start(),
            *MIN_CITY_DISTANCE_RANGE.end(),
        );
        self.events.start_turn = self.events.start_turn.clamp(
            *EVENT_START_TURN_RANGE.start(),
            *EVENT_START_TURN_RANGE.end(),
        );
        for percent in [
            &mut self.world.mineral_percent_arcanus,
            &mut self.world.mineral_percent_myrror,
        ] {
            *percent =
                (*percent).clamp(*MINERAL_PERCENT_RANGE.start(), *MINERAL_PERCENT_RANGE.end());
        }
        for nodes in [&mut self.world.nodes_arcanus, &mut self.world.nodes_myrror] {
            *nodes = nodes.map(|n| n.min(*NODES_RANGE.end()));
        }
        for sites in [&mut self.world.strong_sites, &mut self.world.weak_sites] {
            *sites = sites.map(|n| n.min(*SITES_RANGE.end()));
        }
        self.events.pressure_percent = self.events.pressure_percent.clamp(10, 200);
        self.scoring.score_percent = self.scoring.score_percent.clamp(10, 500);
        self
    }
}

/// The game as the shipped rules play it: the Average level of `crates/f4x-def/content/rules_settings.ron`
/// (read at build time, so there is one set of figures). A game made for play picks its level in
/// `f4x_newgame::setup::new_game`; a bare `World::new` and a `NewGame::default()` start from this.
impl Default for GameSettings {
    fn default() -> Self {
        static AVERAGE: std::sync::OnceLock<GameSettings> = std::sync::OnceLock::new();
        *AVERAGE.get_or_init(|| {
            BUILDING.with(|b| b.set(true));
            let def: SettingsDef = ron::from_str(include_str!("../content/rules_settings.ron"))
                .expect("crates/f4x-def/content/rules_settings.ron parses");
            BUILDING.with(|b| b.set(false));
            GameSettings::for_difficulty(&def, 2)
        })
    }
}
