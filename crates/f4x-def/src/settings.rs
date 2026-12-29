//! The settings of a game, chosen at its start and saved with it (`docs/game-settings.md`).

use crate::half_int::HalfInt;
use serde::{Deserialize, Serialize};

use crate::rules::{Id, Rarity, Realm, RetortDef, SpellId};

pub mod row;
pub mod score_option;
pub mod set;
use score_option::{ChosenOptions, ScoreOption, ScoreOptionTab};
use set::SettingSet;

pub type Retort = Id<RetortDef>;

/// How many of each thing of the map there are on so many squares of a plane; a map of another size has them in
/// proportion.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MapCounts {
    pub squares: u32,
    /// The planes share them.
    pub towers: u32,
    pub neutral_cities: u32,
    /// Of Arcanus and of Myrror.
    pub nodes: (u32, u32),
    pub strong_sites: u32,
    pub weak_sites: u32,
    /// With less room for each wizard the game is crowded.
    pub squares_per_wizard: u32,
}

impl MapCounts {
    /// A count of the settings on a map of a size.
    pub fn on_map(&self, count: u32, width: u32, height: u32) -> u32 {
        let all = u128::from(count) * u128::from(width) * u128::from(height);
        let squares = u128::from(self.squares.max(1));
        u32::try_from((all + squares / 2) / squares).unwrap_or(u32::MAX)
    }
}

fn default_counts() -> MapCounts {
    fallback("counts", |g| g.basic.counts)
}
/// A tower takes twice the walking limit, so that limit goes up to half of this (`limits.ron`).
pub const TILE_SANITY_LIMIT: usize = 100;

pub const MAX_STACK: usize = 9;

/// The original generator runs out of room above this.
pub const ORIGINAL_GENERATOR_MAX_LAND: u8 = 50;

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
    #[serde(default = "default_counts")]
    pub counts: MapCounts,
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
    fn on_map(&self, count: u32) -> u32 {
        self.counts
            .on_map(count, self.map_width.into(), self.map_height.into())
    }

    pub fn tower_count(&self) -> u8 {
        self.towers
            .unwrap_or_else(|| self.on_map(self.counts.towers).min(255) as u8)
    }

    pub fn neutral_city_count(&self) -> u32 {
        self.neutral_cities
            .map_or_else(|| self.on_map(self.counts.neutral_cities), u32::from)
    }

    pub fn squares_per_player(&self) -> u32 {
        let squares = 2 * u64::from(self.map_width) * u64::from(self.map_height);
        u32::try_from(squares / (u64::from(self.opponents) + 1)).unwrap_or(u32::MAX)
    }

    pub fn crowding(&self) -> Option<u32> {
        let each = self.squares_per_player();
        (each < self.counts.squares_per_wizard).then_some(each)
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
    /// Food every city of a computer wizard has on top.
    #[serde(default)]
    pub city_food: u8,
    /// Casting skill on the map, in percent of the wizard's own.
    #[serde(default)]
    pub skill_more_percent: u16,
    /// People a turn more in a city of a Myrran race whose wizard is Myrran, while the human's is not.
    #[serde(default)]
    pub myrran_growth: u16,
    /// The same in a city of a race of Arcanus whose wizard is not Myrran, while the human's is.
    #[serde(default)]
    pub arcanian_growth: u16,
    pub wizards: AiWizardSettings,
}

/// What a level gives to the human's cities, or takes from them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields, default)]
pub struct HumanSettings {
    pub production_cut_percent: u16,
    pub gold_cut_percent: u16,
    pub food_cut_percent: u16,
    pub research_cut_percent: u16,
    /// Added to the percent of unhappy citizens.
    pub unrest_percent: u16,
    /// Production of every city on top.
    pub city_production: u16,
    /// Power of the fortress on top.
    pub fortress_power: u16,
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
    /// The minerals of `mineral_bonus` of the rules (the extra adamantium of Myrror).
    #[serde(default = "fb_mineral_bonus")]
    pub mineral_bonus: bool,
    /// The climate of Arcanus, and of Myrror unless `climate_myrror` names another.
    #[serde(default = "fb_climate")]
    pub climate: u8,
    #[serde(default)]
    pub climate_myrror: Option<u8>,
    /// Each plane has one continent; `max_continent_percent` is not read then.
    #[serde(default)]
    pub single_continent: bool,
    /// The most a continent may have of the land its plane is to have, in percent.
    #[serde(default = "fb_max_continent_percent")]
    pub max_continent_percent: u8,
    #[serde(default = "fb_inland_lakes")]
    pub inland_lakes: bool,
    #[serde(default = "fb_polar_caps")]
    pub polar_caps: bool,
    /// The budget of the guards of towers, of strong and of weak sites, on top of `lair_guard_percent`.
    #[serde(default = "fb_tower_guard_percent")]
    pub tower_guard_percent: u16,
    #[serde(default = "fb_strong_guard_percent")]
    pub strong_guard_percent: u16,
    #[serde(default = "fb_weak_guard_percent")]
    pub weak_guard_percent: u16,
    #[serde(default)]
    pub lair_realms_off: crate::rules::lair::RealmsOff,
    /// The population of a neutral city at the start is brought into these two; where they cross, the least holds.
    #[serde(default = "fb_neutral_city_least")]
    pub neutral_city_least: u8,
    #[serde(default = "fb_neutral_city_most")]
    pub neutral_city_most: u8,
    /// Neutral cities start with every building of their list, whatever their size.
    #[serde(default)]
    pub neutral_advanced_buildings: bool,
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
    /// How much more a party of monsters may cost, in percent (less than 0: less).
    #[serde(default)]
    pub monster_strength_more_percent: i16,
    /// The same for the dearest monster in it, where the rules have such a cap.
    #[serde(default)]
    pub monster_cap_more_percent: i16,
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
    /// Raids by `threat.revolting_raiders` of the rules.
    #[serde(default)]
    pub revolting_raiders: bool,
    /// Monsters by `threat.monsters_gone_wild` of the rules.
    #[serde(default)]
    pub monsters_gone_wild: bool,
    /// A unit taken by Possession or Creature Binding dies for good at the end of the battle, whoever wins.
    #[serde(default = "fb_taken_units_die")]
    pub taken_units_die: bool,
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

fn fb_taken_units_die() -> bool {
    fallback("taken_units_die", |g| g.rules.taken_units_die)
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

fn fb_mineral_bonus() -> bool {
    fallback("mineral_bonus", |g| g.world.mineral_bonus)
}

fn fb_mineral_level() -> u8 {
    fallback("mineral_level", |g| g.world.mineral_level)
}

fn fb_max_continent_percent() -> u8 {
    fallback("max_continent_percent", |g| g.world.max_continent_percent)
}

fn fb_inland_lakes() -> bool {
    fallback("inland_lakes", |g| g.world.inland_lakes)
}

fn fb_polar_caps() -> bool {
    fallback("polar_caps", |g| g.world.polar_caps)
}

fn fb_tower_guard_percent() -> u16 {
    fallback("tower_guard_percent", |g| g.world.tower_guard_percent)
}

fn fb_strong_guard_percent() -> u16 {
    fallback("strong_guard_percent", |g| g.world.strong_guard_percent)
}

fn fb_weak_guard_percent() -> u16 {
    fallback("weak_guard_percent", |g| g.world.weak_guard_percent)
}

fn fb_neutral_city_least() -> u8 {
    fallback("neutral_city_least", |g| g.world.neutral_city_least)
}

fn fb_neutral_city_most() -> u8 {
    fallback("neutral_city_most", |g| g.world.neutral_city_most)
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
    #[serde(default)]
    pub human: HumanSettings,
    pub ai: AiSettings,
    pub world: WorldSettings,
    pub rules: RuleSettings,
    pub events: EventSettings,
    pub scoring: ScoreSettings,
    #[serde(default)]
    pub starting_units: StartingUnits,
    #[serde(default = "fb_console_cheats")]
    pub console_cheats: bool,
    #[serde(default)]
    pub score_options: ChosenOptions,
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
    #[serde(default)]
    pub human: HumanSettings,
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
    pub levels: Vec<LevelDef>,
    pub setting_sets: Vec<SettingSet>,
    /// The options a new game offers in place of the custom settings, in the order they are shown.
    #[serde(default)]
    pub score_options: Vec<ScoreOption>,
    #[serde(default)]
    pub score_option_tabs: Vec<ScoreOptionTab>,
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
    /// The spells the options of the game ban (`OptionRules::spells_banned`).
    #[serde(skip)]
    pub banned: Vec<SpellId>,
    /// `OptionRules::optional_spells`.
    #[serde(skip)]
    pub optional_open: bool,
    pub known: Vec<Rarities>,
    pub researchable: Vec<Rarities>,
    pub chosen: Vec<Rarities>,
    /// From so many books on, the chosen spells of the rarity a wizard does not know are on offer at the start.
    #[serde(default)]
    pub offer_chosen_from: Vec<(Rarity, u8)>,
    pub always_known: Vec<SpellId>,
    pub retort_known: std::collections::BTreeMap<Retort, Vec<SpellId>>,
    pub arcane_closed: Vec<SpellId>,
    /// The original's table is off by one spell from what its code names (`INITGAME.c`).
    pub ai_main_realm_known: std::collections::BTreeMap<Realm, SpellId>,
    /// That spell is one of those its books give, not one more.
    #[serde(default)]
    pub ai_main_realm_counts: bool,
    pub ai_main_realm_researchable: std::collections::BTreeMap<Realm, SpellId>,
    pub ai_main_realm_researchable_from: u8,
    pub arcane_candidate_cap: u8,
}

impl SpellLibraryDef {
    pub fn is_open(&self, spell: &crate::rules::SpellDef) -> bool {
        !self.is_out(spell) && !spell.of_units && spell.retorts.is_empty()
    }

    /// The game as it is played has no such spell.
    pub fn is_out(&self, spell: &crate::rules::SpellDef) -> bool {
        (self.heroes_off && spell.needs_heroes)
            || (spell.optional && !self.optional_open)
            || self.banned.iter().any(|b| b.num() == spell.num)
    }

    pub fn row(table: &[Rarities], books: u8) -> Rarities {
        let zero = Rarities {
            common: 0,
            uncommon: 0,
            rare: 0,
            very_rare: 0,
        };
        table
            .get(usize::from(books).min(table.len().saturating_sub(1)))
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
            if rows.is_empty() || rows.len() != self.known.len() {
                problems.out_of_range(
                    "rules_settings.ron",
                    "spell_library",
                    name,
                    rows.len(),
                    format!("as many rows as known ({})", self.known.len().max(1)),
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
    /// The rules a new game starts with: those of the level it is set to.
    pub fn new_game_rules(&self) -> RuleSettings {
        self.level(self.new_game.difficulty)
            .map_or_else(|| GameSettings::default().rules, |level| level.rules)
    }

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
        if self.levels.windows(2).any(|w| w[0].rank > w[1].rank) {
            problems.out_of_range(
                F,
                "",
                "levels",
                "ranks",
                "never falling from the easiest level to the hardest",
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
        self.validate_score_options(F, &mut problems);
        if self.new_game.opponents > self.max_opponents {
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
        if self.map_sizes.is_empty() {
            problems.missing(F, "", "map_sizes");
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
            0 => (self.world.nodes_arcanus, self.basic.counts.nodes.0),
            _ => (self.world.nodes_myrror, self.basic.counts.nodes.1),
        };
        set.unwrap_or_else(|| self.basic.on_map(per).min(255) as u8)
    }

    pub fn monsters_roam(&self) -> bool {
        self.world.lairs_enabled && self.world.monsters_enabled
    }

    pub fn strong_site_count(&self) -> u32 {
        if !self.world.lairs_enabled {
            return 0;
        }
        self.world.strong_sites.map_or_else(
            || self.basic.on_map(self.basic.counts.strong_sites),
            u32::from,
        )
    }

    pub fn weak_site_count(&self) -> u32 {
        if !self.world.lairs_enabled {
            return 0;
        }
        self.world.weak_sites.map_or_else(
            || self.basic.on_map(self.basic.counts.weak_sites),
            u32::from,
        )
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
            human: level.human,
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
            score_options: ChosenOptions::default(),
        }
    }

    pub fn is_level(&self, def: &SettingsDef) -> bool {
        let level = Self::for_difficulty(def, self.basic.difficulty);
        self.wizards == level.wizards
            && self.human == level.human
            && self.ai == level.ai
            && self.world == level.world
            && self.rules == level.rules
            && self.events.random_events == level.events.random_events
            && self.scoring == level.scoring
    }

    /// What `limits.ron` says of a number of the settings, by its way in the record.
    fn limit_of(field: &str) -> Option<&'static crate::load::limit::Limit> {
        let way = match field.strip_prefix("basic.") {
            Some(choice) => format!("new_game.{choice}"),
            None => format!("levels.{field}"),
        };
        crate::load::limit::Limits::shipped().of("rules_settings.ron", &way)
    }

    /// The numbers outside their limits (`limits.ron`), and those that do not go together.
    pub fn validate(&self) -> Vec<crate::issue::ContentIssue> {
        use crate::issue::Issues;
        let mut p = Issues::new();
        let walked = crate::load::limit::each_number(self, &mut |field, v| {
            let name = field.strip_prefix("basic.").unwrap_or(field);
            if let Some(limit) = Self::limit_of(field).filter(|l| !l.holds(v)) {
                p.out_of_range("", name, name, v, limit);
            }
        });
        if let Err(e) = walked {
            p.conflict("", "", e.to_string());
        }
        let b = &self.basic;
        if b.original_map_generator
            && (ORIGINAL_GENERATOR_MAX_LAND + 1..=99).contains(&b.land_percent)
        {
            let most = format!("1 to {ORIGINAL_GENERATOR_MAX_LAND}");
            p.out_of_range("", "land_percent", "land_percent", b.land_percent, most);
        }
        if self.rules.max_tile < self.rules.max_battle_side {
            let least = format!("{} (a battle side) or more", self.rules.max_battle_side);
            p.out_of_range(
                "",
                "rules.max_tile",
                "rules.max_tile",
                self.rules.max_tile,
                least,
            );
        }
        p.into_vec()
    }

    pub fn climate_of(&self, plane: crate::map::Plane) -> u8 {
        match plane {
            crate::map::Plane::Arcanus => self.world.climate,
            crate::map::Plane::Myrror => self.world.climate_myrror.unwrap_or(self.world.climate),
        }
    }

    /// The settings with every number brought inside its limits (`limits.ron`).
    pub fn normalised(mut self) -> Self {
        macro_rules! bring_in {
            ($($($part:ident).+ $([$n:tt])?,)*) => {
                $(self.$($part).+$(.$n)?.bring_in(concat!($(".", stringify!($part)),+ $(, ".", $n)?));)*
            };
        }
        bring_in! {
            basic.opponents, basic.land_percent, basic.map_width, basic.map_height,
            basic.towers, basic.neutral_cities,
            wizards.starting_gold.human, wizards.starting_gold.ai,
            wizards.starting_mana.human, wizards.starting_mana.ai,
            wizards.picks.human, wizards.picks.ai,
            wizards.outlanders.human, wizards.outlanders.ai,
            wizards.max_books_total, wizards.max_books_per_realm,
            ai.growth_percent, ai.outpost_growth_percent, ai.production_percent, ai.gold_percent,
            ai.mana_percent, ai.food_percent, ai.research_percent, ai.maintenance_percent,
            ai.unit_upkeep_percent, ai.spell_cost_percent, ai.hero_xp_percent,
            ai.unit_cost_cut_percent, ai.lightning_turns_percent, ai.extra_defenders,
            ai.city_food, ai.skill_more_percent, ai.myrran_growth, ai.arcanian_growth,
            human.production_cut_percent, human.gold_cut_percent, human.food_cut_percent,
            human.research_cut_percent, human.unrest_percent, human.city_production,
            human.fortress_power, world.monster_strength_more_percent, world.monster_cap_more_percent,
            ai.wizards.consolidate_percent, ai.wizards.erasure_dice[0], ai.wizards.erasure_dice[1],
            world.lair_guard_percent, world.lair_treasure_percent, world.neutral_city_size_bonus,
            world.conquest_toll_percent, world.raider_percent, world.start_reveal_radius,
            basic.counts.squares, basic.counts.towers, basic.counts.neutral_cities, basic.counts.nodes[0],
            basic.counts.nodes[1], basic.counts.strong_sites, basic.counts.weak_sites,
            basic.counts.squares_per_wizard,
            world.monster_start_turn, world.mineral_percent_arcanus, world.mineral_percent_myrror,
            world.mineral_level, world.climate, world.climate_myrror,
            world.max_continent_percent, world.tower_guard_percent, world.strong_guard_percent,
            world.weak_guard_percent, world.neutral_city_least, world.neutral_city_most, world.nodes_arcanus, world.nodes_myrror,
            world.strong_sites, world.weak_sites,
            rules.trireme_capacity, rules.galley_capacity, rules.max_battle_side, rules.max_tile,
            rules.max_city_size, rules.min_city_distance,
            events.start_turn, events.pressure_percent, scoring.score_percent,
        }
        if self.basic.original_map_generator {
            self.basic.land_percent = self.basic.land_percent.min(ORIGINAL_GENERATOR_MAX_LAND);
        }
        self.rules.max_tile = self.rules.max_tile.max(self.rules.max_battle_side);
        self
    }

    /// The least and the greatest value a number of the settings may have (`limits.ron`), by its way in the
    /// record: `rules.max_city_size`.
    pub fn range_of<T: Limited>(field: &str) -> std::ops::RangeInclusive<T> {
        #[expect(
            clippy::expect_used,
            reason = "the file is built in and a test looks up each"
        )]
        let limit = Self::limit_of(field).expect("a number of the settings has a limit");
        T::from_limit(limit.min)..=T::from_limit(limit.max)
    }
}

/// A kind of number a setting has.
pub trait Limited: Copy + PartialOrd {
    fn from_limit(v: f64) -> Self;

    fn bring_in(&mut self, field: &str) {
        let range = GameSettings::range_of::<Self>(field.trim_start_matches('.'));
        if *self < *range.start() {
            *self = *range.start();
        } else if *self > *range.end() {
            *self = *range.end();
        }
    }
}

macro_rules! limited {
    ($($kind:ty)*) => {
        $(impl Limited for $kind {
            fn from_limit(v: f64) -> Self {
                v as $kind
            }
        })*
    };
}

limited!(u8 u16 u32 usize i16 i32);

impl Limited for HalfInt {
    fn from_limit(v: f64) -> Self {
        HalfInt::from_raw((v * 2.0) as i32)
    }
}

/// A setting that may be left to the game has no number to bring in.
impl<T: Limited> Limited for Option<T> {
    fn from_limit(v: f64) -> Self {
        Some(T::from_limit(v))
    }

    fn bring_in(&mut self, field: &str) {
        if let Some(v) = self {
            v.bring_in(field);
        }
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
