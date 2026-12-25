//! The settings of a game, chosen at its start and saved with it (`docs/game-settings.md`).

use crate::half_int::HalfInt;
use serde::{Deserialize, Serialize};

use crate::rules::{Id, Realm, RetortDef, SpellId};

pub mod row;
pub mod set;
use set::SettingSet;

pub type Retort = Id<RetortDef>;

pub const REFERENCE_AREA: u32 = 60 * 40;

pub fn scaled_count(base: u32, width: u32, height: u32) -> u32 {
    let area = u128::from(base) * u128::from(width) * u128::from(height);
    u32::try_from((area + u128::from(REFERENCE_AREA) / 2) / u128::from(REFERENCE_AREA))
        .unwrap_or(u32::MAX)
}

pub const TOWERS_PER_REFERENCE_AREA: u32 = 6;

pub const NEUTRAL_CITIES_PER_PLANE: u32 = 15;

fn default_neutral_cities() -> u32 {
    NEUTRAL_CITIES_PER_PLANE
}

pub const DEFAULT_MAX_CITY_SIZE: u8 = 25;
pub const MAX_CITY_SIZE_RANGE: std::ops::RangeInclusive<u8> = 5..=40;
pub const DEFAULT_MIN_CITY_DISTANCE: u8 = 4;
pub const MIN_CITY_DISTANCE_RANGE: std::ops::RangeInclusive<u8> = 2..=5;
pub const DEFAULT_EVENT_START_TURN: u8 = 6;
pub const EVENT_START_TURN_RANGE: std::ops::RangeInclusive<u8> = 1..=50;
pub const NODES_PER_REFERENCE_AREA: [u32; 2] = [16, 14];
pub const NODES_RANGE: std::ops::RangeInclusive<u8> = 0..=40;
pub const DEFAULT_MINERAL_PERCENT: [u8; 2] = [6, 10];
pub const MINERAL_PERCENT_RANGE: std::ops::RangeInclusive<u8> = 0..=30;
pub const STRONG_SITES_PER_REFERENCE_AREA: u32 = 25;
pub const WEAK_SITES_PER_REFERENCE_AREA: u32 = 32;
pub const SITES_RANGE: std::ops::RangeInclusive<u8> = 0..=100;

pub const DEFAULT_MAX_TILE: usize = 20;

/// A tower takes twice the walking limit, so this is half the sanity limit.
pub const MAX_TILE_LIMIT: usize = TILE_SANITY_LIMIT / 2;

pub const TILE_SANITY_LIMIT: usize = 100;

pub const PICKS: u8 = 11;

pub const MAX_STACK: usize = 9;

pub const LAND_SMALL: u8 = 15;
pub const LAND_MEDIUM: u8 = 20;
pub const LAND_LARGE: u8 = 30;

/// The original generator runs out of room above this.
pub const ORIGINAL_GENERATOR_MAX_LAND: u8 = 50;

pub const MAP_WIDTH: u16 = 60;
pub const MAP_HEIGHT: u16 = 40;
pub const MAP_WIDTHS: std::ops::RangeInclusive<u16> = 45..=90;
pub const MAP_HEIGHTS: std::ops::RangeInclusive<u16> = 30..=60;
pub const DEFAULT_MAGIC_STRENGTH: u8 = 1;

thread_local! {
    static FALLBACK: std::cell::Cell<Option<GameSettings>> = const { std::cell::Cell::new(None) };
    static BUILDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static GAPS: std::cell::RefCell<Vec<&'static str>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Puts back what was there, also when the reading in between panics.
struct Restore<F: FnMut()>(F);

impl<F: FnMut()> Drop for Restore<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// Serde gives a default function no argument, so the settings to fall back on wait in the thread.
pub fn with_fallback<R>(defaults: GameSettings, read: impl FnOnce() -> R) -> R {
    let before = FALLBACK.with(|f| f.replace(Some(defaults)));
    let _restore = Restore(|| FALLBACK.with(|f| f.set(before)));
    read()
}

pub fn collecting_gaps<R>(read: impl FnOnce() -> R) -> (R, Vec<&'static str>) {
    let mut before = GAPS.with(|g| g.take());
    let restore = Restore(|| GAPS.with(|g| *g.borrow_mut() = std::mem::take(&mut before)));
    let out = read();
    let gaps = GAPS.with(|g| g.take());
    drop(restore);
    (out, gaps)
}

pub fn has_fallback() -> bool {
    FALLBACK.with(|f| f.get()).is_some()
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct BasicSettings {
    #[serde(default = "default_difficulty")]
    pub difficulty: u8,
    #[serde(default = "default_opponents")]
    pub opponents: u8,
    #[serde(default = "default_land")]
    pub land_percent: u8,
    #[serde(default = "default_magic")]
    pub magic_strength: u8,
    #[serde(default = "default_map_width")]
    pub map_width: u16,
    #[serde(default = "default_map_height")]
    pub map_height: u16,
    #[serde(default)]
    pub towers: Option<u8>,
    #[serde(default)]
    pub neutral_cities: Option<u8>,
    #[serde(default = "fb_diagonal_extra_cost")]
    pub diagonal_extra_cost: bool,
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

    pub fn squares_per_player(&self) -> u32 {
        let squares = 2 * u64::from(self.map_width) * u64::from(self.map_height);
        u32::try_from(squares / (u64::from(self.opponents) + 1)).unwrap_or(u32::MAX)
    }

    pub fn crowding(&self) -> Option<u32> {
        let each = self.squares_per_player();
        (each < MIN_SQUARES_PER_PLAYER).then_some(each)
    }
}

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

    pub fn of(&self, human: bool) -> T {
        if human {
            self.human
        } else {
            self.ai
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WizardSettings {
    pub starting_gold: Split<i32>,
    pub starting_mana: Split<i32>,
    pub picks: Split<u8>,
    #[serde(default = "fb_max_books_per_realm")]
    pub max_books_per_realm: u8,
    #[serde(default = "fb_max_books_total")]
    pub max_books_total: u8,
    #[serde(default = "fb_outlanders")]
    pub outlanders: Split<u8>,
}

pub const DEFAULT_MAX_BOOKS_PER_REALM: u8 = 11;
pub const DEFAULT_MAX_BOOKS_TOTAL: u8 = 12;
pub const BOOKS_TOTAL_RANGE: std::ops::RangeInclusive<u8> = 12..=65;
pub const BOOKS_PER_REALM_RANGE: std::ops::RangeInclusive<u8> = 5..=13;

fn fb_outlanders() -> Split<u8> {
    fallback("outlanders", |g| g.wizards.outlanders)
}

fn fb_max_books_total() -> u8 {
    fallback("max_books_total", |g| g.wizards.max_books_total)
}

fn fb_max_books_per_realm() -> u8 {
    fallback("max_books_per_realm", |g| g.wizards.max_books_per_realm)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WizardWay {
    #[default]
    Original,
    Ready,
    Scratch,
}

/// `Init_Computer_Players_Wizard_Profile`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiWizardSettings {
    #[serde(default)]
    pub way: WizardWay,
    pub randomise: bool,
    pub consolidate_percent: u8,
    pub erasure_dice: (u8, u8),
    pub myrran_rule: bool,
    pub guaranteed_summoning_spell: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSettings {
    pub growth_percent: u16,
    pub outpost_growth_percent: u16,
    pub production_percent: u16,
    pub gold_percent: u16,
    pub mana_percent: u16,
    pub food_percent: u16,
    pub research_percent: u16,
    pub maintenance_percent: u16,
    pub unit_upkeep_percent: u16,
    pub spell_cost_percent: u16,
    pub hero_xp_percent: u16,
    #[serde(default)]
    pub unit_cost_cut_percent: u16,
    pub lightning_turns_percent: u16,
    #[serde(default)]
    pub extra_defenders: u8,
    pub wizards: AiWizardSettings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorldSettings {
    pub lair_guard_percent: u16,
    pub lair_treasure_percent: u16,
    pub neutral_city_size_bonus: u8,
    pub conquest_toll_percent: u8,
    pub raiders_enabled: bool,
    #[serde(default)]
    pub sea_raids: bool,
    #[serde(default)]
    pub nodes_arcanus: Option<u8>,
    #[serde(default)]
    pub nodes_myrror: Option<u8>,
    #[serde(default = "fb_mineral_arcanus")]
    pub mineral_percent_arcanus: u8,
    #[serde(default = "fb_mineral_myrror")]
    pub mineral_percent_myrror: u8,
    #[serde(default = "fb_mineral_level")]
    pub mineral_level: u8,
    #[serde(default = "fb_climate")]
    pub climate: u8,
    #[serde(default)]
    pub strong_sites: Option<u8>,
    #[serde(default)]
    pub weak_sites: Option<u8>,
    pub monsters_enabled: bool,
    pub raider_percent: u16,
    #[serde(default = "fb_heroes_enabled")]
    pub heroes_enabled: bool,
    #[serde(default = "fb_lairs_enabled")]
    pub lairs_enabled: bool,
    #[serde(default = "default_monster_start")]
    pub monster_start_turn: u8,
    pub start_reveal_radius: HalfInt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleSettings {
    pub safe_flee: Split<bool>,
    #[serde(default = "fb_settlers_cost_citizen")]
    pub settlers_cost_citizen: bool,
    #[serde(default = "fb_keep_surplus_production")]
    pub keep_surplus_production: bool,
    #[serde(default = "fb_melee_vs_fliers")]
    pub melee_vs_fliers: MeleeVsFliers,
    #[serde(default = "default_max_tile")]
    pub max_tile: usize,
    #[serde(default = "fb_max_city_size")]
    pub max_city_size: u8,
    #[serde(default = "fb_min_city_distance")]
    pub min_city_distance: u8,
    #[serde(default = "default_max_battle_side")]
    pub max_battle_side: usize,
    #[serde(default = "fb_combat_forecast")]
    pub combat_forecast: bool,
    #[serde(default = "fb_arcane_candidate_cap")]
    pub arcane_candidate_cap: u8,
    #[serde(default = "default_trireme")]
    pub trireme_capacity: u8,
    #[serde(default = "default_galley")]
    pub galley_capacity: u8,
    #[serde(default = "fb_walls_cover_city")]
    pub walls_cover_city: bool,
    #[serde(default = "fb_original_battlefield")]
    pub original_battlefield: bool,
    #[serde(default = "fb_death_immunity_exceptions")]
    pub death_immunity_exceptions: bool,
    #[serde(default = "fb_magic_immunity_exceptions")]
    pub magic_immunity_exceptions: bool,
    #[serde(default = "fb_illusion_immunity_protects")]
    pub illusion_immunity_protects: bool,
    #[serde(default = "fb_miners_guild_half_ore")]
    pub miners_guild_half_ore: bool,
    #[serde(default = "fb_spell_binding_always_succeeds")]
    pub spell_binding_always_succeeds: bool,
    #[serde(default = "fb_roads_at_start")]
    pub roads_at_start: bool,
    #[serde(default = "fb_river_roads")]
    pub river_roads: bool,
    #[serde(default = "fb_defeat_loot")]
    pub defeat_loot: bool,
    #[serde(default = "fb_color_wheel_relations")]
    pub color_wheel_relations: bool,
    #[serde(default = "fb_adamant_alchemy")]
    pub adamant_alchemy: bool,
    #[serde(default = "fb_mix_neutral_races")]
    pub mix_neutral_races: bool,
    #[serde(default = "fb_extend_tiny_islands")]
    pub extend_tiny_islands: bool,
    #[serde(default = "fb_two_pick_myrran")]
    pub two_pick_myrran: bool,
    #[serde(default = "fb_stronger_lairs")]
    pub stronger_lairs: bool,
    #[serde(default = "fb_treasure_patch_150")]
    pub treasure_patch_150: bool,
    #[serde(default = "fb_suppress_spares_return")]
    pub suppress_spares_return: bool,
    #[serde(default = "fb_allied_trespass_penalty")]
    pub allied_trespass_penalty: bool,
    #[serde(default = "fb_expanded_diplomacy")]
    pub expanded_diplomacy: bool,
    #[serde(default = "fb_limit_ai_races")]
    pub limit_ai_races: bool,
    #[serde(default = "fb_ban_life_and_death")]
    pub ban_life_and_death: bool,
    #[serde(default = "fb_spell_of_mastery")]
    pub spell_of_mastery: SpellAccess,
    #[serde(default = "fb_spell_of_return")]
    pub spell_of_return: SpellAccess,
    #[serde(default = "fb_multiple_summoning_circles")]
    pub multiple_summoning_circles: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpellAccess {
    #[default]
    All,
    HumanOnly,
    Off,
}

impl SpellAccess {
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

pub const TRIREME_CAPACITY: u8 = 2;
pub const GALLEY_CAPACITY: u8 = 5;
pub const MAX_SHIP_CAPACITY: u8 = 8;

pub const MONSTER_START_TURN: u8 = 50;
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

fn fb_combat_forecast() -> bool {
    fallback("combat_forecast", |g| g.rules.combat_forecast)
}

pub fn arcane_cap_most(rules: &crate::rules::Rules) -> u8 {
    u8::try_from(rules.config.wizard.research_slots.saturating_sub(1)).unwrap_or(u8::MAX)
}

pub fn arcane_cap_problem(
    cap: u8,
    rules: &crate::rules::Rules,
    file: &str,
    at: &str,
) -> Option<crate::issue::ContentIssue> {
    let most = arcane_cap_most(rules);
    (cap > most).then(|| {
        crate::issue::ContentIssue::new(file, at, crate::issue::IssueKind::OutOfRange).with([
            "rules.arcane_candidate_cap".to_string(),
            cap.to_string(),
            format!("0 to {most} (one less than the research slots)"),
        ])
    })
}

pub fn difficulty_problem(
    difficulty: u8,
    settings: &SettingsDef,
    file: &str,
    at: &str,
) -> Option<crate::issue::ContentIssue> {
    let last = settings.last_level();
    (difficulty > last).then(|| {
        crate::issue::ContentIssue::new(file, at, crate::issue::IssueKind::OutOfRange).with([
            "difficulty".to_string(),
            difficulty.to_string(),
            format!("0 to {last} (a level of the game)"),
        ])
    })
}

fn fb_arcane_candidate_cap() -> u8 {
    fallback("arcane_candidate_cap", |g| g.rules.arcane_candidate_cap)
}

fn fb_ban_life_and_death() -> bool {
    fallback("ban_life_and_death", |g| g.rules.ban_life_and_death)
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

fn fb_mineral_level() -> u8 {
    fallback("mineral_level", |g| g.world.mineral_level)
}

fn fb_climate() -> u8 {
    fallback("climate", |g| g.world.climate)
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

/// Divergence 26.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MeleeVsFliers {
    #[default]
    Zero,
    Half,
    Full,
}

impl MeleeVsFliers {
    pub fn strength(self, full: i32) -> i32 {
        match self {
            MeleeVsFliers::Zero => 0,
            MeleeVsFliers::Half => (full + 1) / 2,
            MeleeVsFliers::Full => full,
        }
    }
}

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
    pub pressure_percent: u16,
    #[serde(default = "fb_frequency")]
    pub frequency: EventFrequency,
    #[serde(default = "fb_event_start_turn")]
    pub start_turn: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScoreSettings {
    pub score_percent: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct StartingUnits {
    pub settler: bool,
    pub magic_spirit: bool,
    pub trireme: bool,
}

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
    #[serde(default = "fb_console_cheats")]
    pub console_cheats: bool,
}

fn fb_console_cheats() -> bool {
    fallback("console_cheats", |g| g.console_cheats)
}

pub const DEFAULT_GAME_FILE: &str = "settings/default_game.ron";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefaultGame {
    #[serde(default)]
    pub set: SettingSet,
    pub settings: GameSettings,
}

impl DefaultGame {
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

    pub fn factory(def: &SettingsDef) -> Self {
        let set = def.base_set().clone();
        Self {
            settings: set.settings(def, def.new_game.difficulty),
            set,
        }
    }

    pub fn current_set(&self, def: &SettingsDef) -> SettingSet {
        if !self.set.name.is_empty() {
            return self.set.clone();
        }
        def.setting_set(&self.set.id)
            .unwrap_or_else(|| def.base_set())
            .clone()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelDef {
    pub id: String,
    pub rank: u8,
    pub stronger_guard_percent: i32,
    pub wizards: WizardSettings,
    pub ai: AiSettings,
    pub world: WorldSettings,
    pub rules: RuleSettings,
    pub events: EventSettings,
    pub scoring: ScoreSettings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LandSize {
    pub id: String,
    pub land_percent: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapSize {
    pub id: String,
    pub width: u16,
    pub height: u16,
    pub towers: u8,
    pub neutral_cities: u8,
}

pub const MAX_OPPONENTS: u8 = 9;

pub const MIN_SQUARES_PER_PLAYER: u32 = 900;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SettingsDef {
    pub new_game: BasicSettings,
    pub max_opponents: u8,
    pub myrror_fortress_power: i32,
    /// The options screen of a new game also asks for the minerals and the climate.
    #[serde(default)]
    pub options_minerals_climate: bool,
    pub land_sizes: Vec<LandSize>,
    pub map_sizes: Vec<MapSize>,
    #[serde(default)]
    pub event_pressure_percent: Option<u16>,
    #[serde(default)]
    pub event_start_turn: Option<u8>,
    #[serde(default = "default_neutral_cities")]
    pub neutral_cities_per_plane: u32,
    pub levels: Vec<LevelDef>,
    pub setting_sets: Vec<SettingSet>,
    pub spell_library: SpellLibraryDef,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rarities {
    pub common: u8,
    pub uncommon: u8,
    pub rare: u8,
    pub very_rare: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct SpellLibraryDef {
    #[serde(skip)]
    pub heroes_off: bool,
    pub known: Vec<Rarities>,
    pub researchable: Vec<Rarities>,
    pub chosen: Vec<Rarities>,
    pub always_known: Vec<SpellId>,
    pub retort_known: std::collections::BTreeMap<Retort, Vec<SpellId>>,
    pub arcane_closed: Vec<SpellId>,
    /// The original's table is off by one spell from what its code names (`INITGAME.c`).
    pub ai_main_realm_known: std::collections::BTreeMap<Realm, SpellId>,
    pub ai_main_realm_researchable: std::collections::BTreeMap<Realm, SpellId>,
    pub ai_main_realm_researchable_from: u8,
    pub arcane_candidate_cap: u8,
}

impl SpellLibraryDef {
    pub fn is_open(&self, spell: &crate::rules::SpellDef) -> bool {
        !(self.heroes_off && spell.needs_heroes) && !spell.of_units && spell.retorts.is_empty()
    }

    pub const MAX_BOOKS: usize = 11;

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

impl Default for BasicSettings {
    fn default() -> Self {
        GameSettings::default().basic
    }
}

impl SettingsDef {
    pub fn base_set(&self) -> &SettingSet {
        static NONE: SettingSet = SettingSet {
            id: String::new(),
            name: String::new(),
            changes: std::collections::BTreeMap::new(),
        };
        self.setting_sets.first().unwrap_or(&NONE)
    }

    pub fn setting_set(&self, id: &str) -> Option<&SettingSet> {
        self.setting_sets.iter().find(|s| s.id == id)
    }

    pub fn level(&self, difficulty: u8) -> Option<&LevelDef> {
        self.levels
            .get(usize::from(difficulty).min(self.levels.len().saturating_sub(1)))
    }

    pub fn last_level(&self) -> u8 {
        u8::try_from(self.levels.len().saturating_sub(1)).unwrap_or(u8::MAX)
    }

    pub fn rank(&self, difficulty: u8) -> u8 {
        self.level(difficulty).map_or(difficulty, |l| l.rank)
    }

    pub fn default_game(&self) -> Option<GameSettings> {
        self.level(self.new_game.difficulty)?;
        Some(GameSettings::for_difficulty(self, self.new_game.difficulty))
    }

    pub fn validate(&self) -> Vec<crate::issue::ContentIssue> {
        const F: &str = "rules_settings.ron";
        let mut problems = crate::issue::Issues::new();
        if self.levels.is_empty() {
            problems.missing(F, "", "levels");
        }
        if usize::from(self.new_game.difficulty) >= self.levels.len().max(1) {
            problems.out_of_range(
                F,
                "new_game",
                "difficulty",
                self.new_game.difficulty,
                format!("a level of the file (0 to {})", self.last_level()),
            );
        }
        let mut seen = std::collections::HashSet::new();
        for level in &self.levels {
            problems.extend_opt(crate::load::id_problem(F, "level", &level.id));
            if !seen.insert(&level.id) {
                problems.duplicate(
                    F,
                    format!("level {:?}", level.id),
                    "the id",
                    level.id.clone(),
                );
            }
        }
        if self.levels.windows(2).any(|w| w[0].rank >= w[1].rank) {
            problems.out_of_range(
                F,
                "",
                "levels",
                "ranks",
                "rising from the easiest level to the hardest",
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
        let mut set_ids = std::collections::HashSet::new();
        for set in &self.setting_sets {
            problems.extend_opt(crate::load::id_problem(F, "setting set", &set.id));
            let at = format!("setting set {:?}", set.id);
            if !set_ids.insert(&set.id) {
                problems.duplicate(F, at.clone(), "the id", format!("{:?}", set.id));
            }
            for mut p in set.validate() {
                p.file = F.to_string();
                p.at = format!("{at}: {}", p.at);
                problems.push(p);
            }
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
    pub fn node_count(&self, plane: usize) -> u8 {
        let (set, per) = match plane {
            0 => (self.world.nodes_arcanus, NODES_PER_REFERENCE_AREA[0]),
            _ => (self.world.nodes_myrror, NODES_PER_REFERENCE_AREA[1]),
        };
        set.unwrap_or_else(|| self.scaled_to_map(per))
    }

    pub fn monsters_roam(&self) -> bool {
        self.world.lairs_enabled && self.world.monsters_enabled
    }

    pub fn strong_site_count(&self) -> u32 {
        if !self.world.lairs_enabled {
            return 0;
        }
        self.world.strong_sites.map_or_else(
            || self.scaled_to_map_u32(STRONG_SITES_PER_REFERENCE_AREA),
            u32::from,
        )
    }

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

    pub fn for_difficulty(def: &SettingsDef, difficulty: u8) -> Self {
        let d = difficulty.min(def.last_level());
        let Some(level) = def.level(d) else {
            let mut game = Self {
                basic: BasicSettings {
                    difficulty: d,
                    ..def.new_game
                },
                ..Self::default()
            };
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
                arcane_candidate_cap: def.spell_library.arcane_candidate_cap,
                ..level.rules
            },
            events: EventSettings {
                pressure_percent: def
                    .event_pressure_percent
                    .unwrap_or(level.events.pressure_percent),
                start_turn: def.event_start_turn.unwrap_or(level.events.start_turn),
                ..level.events
            },
            scoring: level.scoring,
            starting_units: StartingUnits::default(),
            console_cheats: true,
        }
    }

    pub fn is_level(&self, def: &SettingsDef) -> bool {
        let level = Self::for_difficulty(def, self.basic.difficulty);
        self.wizards == level.wizards
            && self.ai == level.ai
            && self.world == level.world
            && self.rules == level.rules
            && self.events.random_events == level.events.random_events
            && self.scoring == level.scoring
    }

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
        for (name, level) in [
            ("world.mineral_level", self.world.mineral_level),
            ("world.climate", self.world.climate),
        ] {
            check(level <= 2, name, &level, "0 to 2".to_string());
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
            w.outlanders.human <= 1,
            "wizards.outlanders.human",
            &w.outlanders.human,
            "0 or 1".into(),
        );
        check(
            w.outlanders.ai <= MAX_OPPONENTS,
            "wizards.outlanders.ai",
            &w.outlanders.ai,
            format!("at most {MAX_OPPONENTS}"),
        );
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
            ("ai.spell_cost_percent", a.spell_cost_percent),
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
            self.world.conquest_toll_percent <= 75,
            "world.conquest_toll_percent",
            &self.world.conquest_toll_percent,
            "0 to 75".into(),
        );
        check(
            self.ai.extra_defenders <= 8,
            "ai.extra_defenders",
            &self.ai.extra_defenders,
            "0 to 8".into(),
        );
        for (name, v) in [
            ("ai.hero_xp_percent", self.ai.hero_xp_percent),
            ("ai.unit_cost_cut_percent", self.ai.unit_cost_cut_percent),
            (
                "ai.lightning_turns_percent",
                self.ai.lightning_turns_percent,
            ),
        ] {
            check((0..=800).contains(&v), name, &v, "0 to 800".into());
        }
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

    pub fn normalised(mut self) -> Self {
        let b = &mut self.basic;
        b.opponents = b.opponents.clamp(1, MAX_OPPONENTS);
        let most_land = if b.original_map_generator {
            ORIGINAL_GENERATOR_MAX_LAND
        } else {
            99
        };
        b.land_percent = b.land_percent.clamp(1, most_land);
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
        w.outlanders.human = w.outlanders.human.min(1);
        w.outlanders.ai = w.outlanders.ai.min(MAX_OPPONENTS);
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
            &mut a.spell_cost_percent,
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
        self.world.conquest_toll_percent = self.world.conquest_toll_percent.min(75);
        self.ai.hero_xp_percent = self.ai.hero_xp_percent.min(800);
        self.ai.unit_cost_cut_percent = self.ai.unit_cost_cut_percent.min(800);
        self.ai.lightning_turns_percent = self.ai.lightning_turns_percent.min(800);
        self.ai.extra_defenders = self.ai.extra_defenders.min(8);
        self.world.raider_percent = self.world.raider_percent.min(300);
        self.world.start_reveal_radius = self
            .world
            .start_reveal_radius
            .clamp(HalfInt::ZERO, HalfInt::from_int(10));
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
        self.world.mineral_level = self.world.mineral_level.min(2);
        self.world.climate = self.world.climate.min(2);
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

impl Default for GameSettings {
    fn default() -> Self {
        static AVERAGE: std::sync::OnceLock<GameSettings> = std::sync::OnceLock::new();
        #[expect(clippy::expect_used, reason = "the file is built into the program")]
        *AVERAGE.get_or_init(|| {
            BUILDING.with(|b| b.set(true));
            let _restore = Restore(|| BUILDING.with(|b| b.set(false)));
            let def: SettingsDef = ron::from_str(include_str!("../content/rules_settings.ron"))
                .expect("crates/f4x-def/content/rules_settings.ron parses");
            GameSettings::for_difficulty(&def, 2)
        })
    }
}
