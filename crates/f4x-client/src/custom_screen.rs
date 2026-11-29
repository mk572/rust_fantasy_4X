//! The Custom screen of the new-game options (task 503): every gameplay setting of
//! `GameSettings` in one list, changed one by one. A plain list for now; the design waits for the
//! full set of options. The same list, read-only, is what the Game settings box shows in a
//! running game (`options_screen::GameSettingsPage`), so no setting is missing from one or the
//! other.

use crate::font::{rgb, Ink};
use crate::font_ramp;
use crate::frame::Align;
use crate::frame::Layout;
use crate::input::Input;
use crate::page::Page;
use crate::text::{Args, Texts};
use crate::ui;
use crate::view::{App, Screen};
use f4x_core::world::setting::{
    EventFrequency, GameSettings, MeleeVsFliers, SettingsDef, SpellAccess, MAP_HEIGHTS, MAP_WIDTHS,
    MAX_OPPONENTS, MAX_TILE_LIMIT,
};
use f4x_def::half_int::HalfInt;
use macroquad::prelude::*;

/// How a setting is changed.
#[derive(Clone, Copy)]
pub(crate) enum Kind {
    /// A whole number from `min` to `max` in steps of `step`, `suffix` after it (`%`).
    Num {
        min: i32,
        max: i32,
        step: i32,
        suffix: &'static str,
    },
    /// On or off.
    Flag,
    /// Half-squares (the value is in halves: 5 is 2.5), `min` to `max`.
    Half { min: i32, max: i32 },
    /// One of these words (text keys), by index.
    Choice(&'static [&'static str]),
}

/// One setting: its words, how it is changed, and where it lives in the record.
#[derive(Clone, Copy)]
pub(crate) struct Field {
    pub label: &'static str,
    pub kind: Kind,
    pub get: fn(&GameSettings) -> i32,
    pub set: fn(&mut GameSettings, i32),
    /// Whether the row can be changed with these settings; if not it is shown grey.
    pub open: fn(&GameSettings) -> bool,
}

/// A row of the list: a heading or a setting.
#[derive(Clone, Copy)]
pub(crate) enum Row {
    Heading(&'static str),
    Field(Field),
}

/// A spell access setting as the number of its choice word, and back.
fn access_value(access: SpellAccess) -> i32 {
    match access {
        SpellAccess::All => 0,
        SpellAccess::HumanOnly => 1,
        SpellAccess::Off => 2,
    }
}

fn access_of(value: i32) -> SpellAccess {
    match value {
        0 => SpellAccess::All,
        1 => SpellAccess::HumanOnly,
        _ => SpellAccess::Off,
    }
}

const MAGIC_WORDS: &[&str] = &["options.weak", "options.normal", "options.powerful"];
const MELEE_WORDS: &[&str] = &[
    "custom.melee_zero",
    "custom.melee_half",
    "custom.melee_full",
];
const ACCESS_WORDS: &[&str] = &[
    "custom.access_all",
    "custom.access_human_only",
    "custom.access_off",
];
const FREQUENCY_WORDS: &[&str] = &[
    "custom.frequency_half",
    "custom.frequency_normal",
    "custom.frequency_double",
];

/// The smallest and largest value of a range and a step of one, for a number row.
fn span(range: &std::ops::RangeInclusive<u8>) -> (i32, i32, i32) {
    (i32::from(*range.start()), i32::from(*range.end()), 1)
}

fn num(
    label: &'static str,
    (min, max, step): (i32, i32, i32),
    suffix: &'static str,
    get: fn(&GameSettings) -> i32,
    set: fn(&mut GameSettings, i32),
) -> Row {
    Row::Field(Field {
        label,
        kind: Kind::Num {
            min,
            max,
            step,
            suffix,
        },
        get,
        set,
        open: |_| true,
    })
}

fn flag(
    label: &'static str,
    get: fn(&GameSettings) -> i32,
    set: fn(&mut GameSettings, i32),
) -> Row {
    Row::Field(Field {
        label,
        kind: Kind::Flag,
        get,
        set,
        open: |_| true,
    })
}

fn choice(
    label: &'static str,
    words: &'static [&'static str],
    get: fn(&GameSettings) -> i32,
    set: fn(&mut GameSettings, i32),
) -> Row {
    Row::Field(Field {
        label,
        kind: Kind::Choice(words),
        get,
        set,
        open: |_| true,
    })
}

/// The value a row shows: a switch that means nothing with these settings reads as off.
fn shown(f: &Field, s: &GameSettings) -> i32 {
    match f.kind {
        Kind::Flag if !(f.open)(s) => 0,
        _ => (f.get)(s),
    }
}

/// A row that means something only with lairs: grey without them.
fn with_lairs(row: Row) -> Row {
    match row {
        Row::Field(f) => Row::Field(Field {
            open: |s| s.world.lairs_enabled,
            ..f
        }),
        heading => heading,
    }
}

/// Every gameplay setting, in the order the screen lists them. The difficulty is not here: it is
/// chosen on the options step and fills in the figures (`GameSettings::for_difficulty`).
pub(crate) fn rows() -> Vec<Row> {
    use Row::Heading;
    vec![
        Heading("custom.h_map"),
        num(
            "custom.opponents",
            (1, i32::from(MAX_OPPONENTS), 1),
            "",
            |s| s.basic.opponents.into(),
            |s, v| s.basic.opponents = v as u8,
        ),
        num(
            "custom.land",
            (1, 99, 1),
            "%",
            |s| s.basic.land_percent.into(),
            |s, v| {
                // The original generator cannot make more land than its limit.
                let most = if s.basic.original_map_generator {
                    f4x_def::settings::ORIGINAL_GENERATOR_MAX_LAND
                } else {
                    99
                };
                s.basic.land_percent = (v as u8).min(most);
            },
        ),
        num(
            "custom.map_width",
            (
                i32::from(*MAP_WIDTHS.start()),
                i32::from(*MAP_WIDTHS.end()),
                5,
            ),
            "",
            |s| s.basic.map_width.into(),
            |s, v| s.basic.map_width = v as u16,
        ),
        num(
            "custom.map_height",
            (
                i32::from(*MAP_HEIGHTS.start()),
                i32::from(*MAP_HEIGHTS.end()),
                5,
            ),
            "",
            |s| s.basic.map_height.into(),
            |s, v| s.basic.map_height = v as u16,
        ),
        num(
            "custom.towers",
            (0, 40, 1),
            "",
            |s| s.basic.tower_count().into(),
            |s, v| s.basic.towers = Some(v as u8),
        ),
        num(
            "custom.neutral_cities",
            (0, 60, 1),
            "",
            |s| s.basic.neutral_city_count() as i32,
            |s, v| s.basic.neutral_cities = Some(v as u8),
        ),
        num(
            "custom.nodes_arcanus",
            span(&f4x_def::settings::NODES_RANGE),
            "",
            |s| s.node_count(0).into(),
            |s, v| s.world.nodes_arcanus = Some(v as u8),
        ),
        num(
            "custom.nodes_myrror",
            span(&f4x_def::settings::NODES_RANGE),
            "",
            |s| s.node_count(1).into(),
            |s, v| s.world.nodes_myrror = Some(v as u8),
        ),
        num(
            "custom.mineral_arcanus",
            span(&f4x_def::settings::MINERAL_PERCENT_RANGE),
            "%",
            |s| s.world.mineral_percent_arcanus.into(),
            |s, v| s.world.mineral_percent_arcanus = v as u8,
        ),
        num(
            "custom.mineral_myrror",
            span(&f4x_def::settings::MINERAL_PERCENT_RANGE),
            "%",
            |s| s.world.mineral_percent_myrror.into(),
            |s, v| s.world.mineral_percent_myrror = v as u8,
        ),
        with_lairs(num(
            "custom.strong_sites",
            span(&f4x_def::settings::SITES_RANGE),
            "",
            |s| s.strong_site_count() as i32,
            |s, v| s.world.strong_sites = Some(v as u8),
        )),
        with_lairs(num(
            "custom.weak_sites",
            span(&f4x_def::settings::SITES_RANGE),
            "",
            |s| s.weak_site_count() as i32,
            |s, v| s.world.weak_sites = Some(v as u8),
        )),
        choice(
            "custom.magic",
            MAGIC_WORDS,
            |s| s.basic.magic_strength.into(),
            |s, v| s.basic.magic_strength = v as u8,
        ),
        flag(
            "custom.original_generator",
            |s| s.basic.original_map_generator.into(),
            |s, v| {
                s.basic.original_map_generator = v != 0;
                if v != 0 {
                    s.basic.land_percent = s
                        .basic
                        .land_percent
                        .min(f4x_def::settings::ORIGINAL_GENERATOR_MAX_LAND);
                }
            },
        ),
        flag(
            "custom.diagonal_extra_cost",
            |s| s.basic.diagonal_extra_cost.into(),
            |s, v| s.basic.diagonal_extra_cost = v != 0,
        ),
        Row::Field(Field {
            label: "custom.start_reveal_radius",
            kind: Kind::Half { min: 0, max: 20 },
            get: |s| s.world.start_reveal_radius.raw(),
            set: |s, v| s.world.start_reveal_radius = HalfInt::from_raw(v),
            open: |_| true,
        }),
        Heading("custom.h_wizards"),
        num(
            "custom.gold_you",
            (0, 2000, 25),
            "",
            |s| s.wizards.starting_gold.human,
            |s, v| s.wizards.starting_gold.human = v,
        ),
        num(
            "custom.gold_ai",
            (0, 2000, 25),
            "",
            |s| s.wizards.starting_gold.ai,
            |s, v| s.wizards.starting_gold.ai = v,
        ),
        num(
            "custom.mana_you",
            (0, 2000, 25),
            "",
            |s| s.wizards.starting_mana.human,
            |s, v| s.wizards.starting_mana.human = v,
        ),
        num(
            "custom.mana_ai",
            (0, 2000, 25),
            "",
            |s| s.wizards.starting_mana.ai,
            |s, v| s.wizards.starting_mana.ai = v,
        ),
        num(
            "custom.picks_you",
            (5, 20, 1),
            "",
            |s| s.wizards.picks.human.into(),
            |s, v| s.wizards.picks.human = v as u8,
        ),
        num(
            "custom.picks_ai",
            (5, 20, 1),
            "",
            |s| s.wizards.picks.ai.into(),
            |s, v| s.wizards.picks.ai = v as u8,
        ),
        num(
            "custom.max_books",
            (5, 13, 1),
            "",
            |s| s.wizards.max_books_per_realm.into(),
            |s, v| s.wizards.max_books_per_realm = v as u8,
        ),
        num(
            "custom.max_books_total",
            (12, 65, 1),
            "",
            |s| s.wizards.max_books_total.into(),
            |s, v| s.wizards.max_books_total = v as u8,
        ),
        flag(
            "custom.start_settler",
            |s| s.starting_units.settler.into(),
            |s, v| s.starting_units.settler = v != 0,
        ),
        flag(
            "custom.start_magic_spirit",
            |s| s.starting_units.magic_spirit.into(),
            |s, v| s.starting_units.magic_spirit = v != 0,
        ),
        flag(
            "custom.start_trireme",
            |s| s.starting_units.trireme.into(),
            |s, v| s.starting_units.trireme = v != 0,
        ),
        Heading("custom.h_ai_cities"),
        num(
            "custom.ai_growth",
            (10, 800, 5),
            "%",
            |s| s.ai.growth_percent.into(),
            |s, v| s.ai.growth_percent = v as u16,
        ),
        num(
            "custom.ai_outpost_growth",
            (10, 800, 5),
            "%",
            |s| s.ai.outpost_growth_percent.into(),
            |s, v| s.ai.outpost_growth_percent = v as u16,
        ),
        num(
            "custom.ai_production",
            (10, 800, 5),
            "%",
            |s| s.ai.production_percent.into(),
            |s, v| s.ai.production_percent = v as u16,
        ),
        num(
            "custom.ai_gold",
            (10, 800, 5),
            "%",
            |s| s.ai.gold_percent.into(),
            |s, v| s.ai.gold_percent = v as u16,
        ),
        num(
            "custom.ai_mana",
            (10, 800, 5),
            "%",
            |s| s.ai.mana_percent.into(),
            |s, v| s.ai.mana_percent = v as u16,
        ),
        num(
            "custom.ai_food",
            (10, 800, 5),
            "%",
            |s| s.ai.food_percent.into(),
            |s, v| s.ai.food_percent = v as u16,
        ),
        num(
            "custom.ai_research",
            (10, 800, 5),
            "%",
            |s| s.ai.research_percent.into(),
            |s, v| s.ai.research_percent = v as u16,
        ),
        num(
            "custom.ai_maintenance",
            (10, 800, 5),
            "%",
            |s| s.ai.maintenance_percent.into(),
            |s, v| s.ai.maintenance_percent = v as u16,
        ),
        num(
            "custom.ai_unit_upkeep",
            (10, 800, 5),
            "%",
            |s| s.ai.unit_upkeep_percent.into(),
            |s, v| s.ai.unit_upkeep_percent = v as u16,
        ),
        Heading("custom.h_ai_wizards"),
        flag(
            "custom.ai_randomise",
            |s| s.ai.wizards.randomise.into(),
            |s, v| s.ai.wizards.randomise = v != 0,
        ),
        num(
            "custom.ai_merge",
            (0, 100, 5),
            "%",
            |s| s.ai.wizards.consolidate_percent.into(),
            |s, v| s.ai.wizards.consolidate_percent = v as u8,
        ),
        num(
            "custom.ai_erasure_dice",
            (0, 10, 1),
            "",
            |s| s.ai.wizards.erasure_dice.0.into(),
            |s, v| s.ai.wizards.erasure_dice.0 = v as u8,
        ),
        num(
            "custom.ai_erasure_sides",
            (0, 20, 1),
            "",
            |s| s.ai.wizards.erasure_dice.1.into(),
            |s, v| s.ai.wizards.erasure_dice.1 = v as u8,
        ),
        flag(
            "custom.ai_myrran",
            |s| s.ai.wizards.myrran_rule.into(),
            |s, v| s.ai.wizards.myrran_rule = v != 0,
        ),
        flag(
            "custom.ai_summoning_spell",
            |s| s.ai.wizards.guaranteed_summoning_spell.into(),
            |s, v| s.ai.wizards.guaranteed_summoning_spell = v != 0,
        ),
        Heading("custom.h_world"),
        flag(
            "custom.heroes",
            |s| s.world.heroes_enabled.into(),
            |s, v| s.world.heroes_enabled = v != 0,
        ),
        flag(
            "custom.lairs",
            |s| s.world.lairs_enabled.into(),
            |s, v| s.world.lairs_enabled = v != 0,
        ),
        num(
            "custom.lair_guards",
            (0, 300, 5),
            "%",
            |s| s.world.lair_guard_percent.into(),
            |s, v| s.world.lair_guard_percent = v as u16,
        ),
        num(
            "custom.lair_treasure",
            (0, 500, 5),
            "%",
            |s| s.world.lair_treasure_percent.into(),
            |s, v| s.world.lair_treasure_percent = v as u16,
        ),
        num(
            "custom.city_bonus",
            (0, 6, 1),
            "",
            |s| s.world.neutral_city_size_bonus.into(),
            |s, v| s.world.neutral_city_size_bonus = v as u8,
        ),
        flag(
            "custom.raiders",
            |s| s.world.raiders_enabled.into(),
            |s, v| s.world.raiders_enabled = v != 0,
        ),
        flag(
            "custom.sea_raids",
            |s| s.world.sea_raids.into(),
            |s, v| s.world.sea_raids = v != 0,
        ),
        num(
            "custom.raider_size",
            (0, 300, 5),
            "%",
            |s| s.world.raider_percent.into(),
            |s, v| s.world.raider_percent = v as u16,
        ),
        with_lairs(num(
            "custom.monster_start",
            (
                f4x_def::settings::MONSTER_START_EARLIEST.into(),
                f4x_def::settings::MONSTER_START_TURN.into(),
                10,
            ),
            "",
            |s| s.world.monster_start_turn.into(),
            |s, v| s.world.monster_start_turn = v as u8,
        )),
        with_lairs(flag(
            "custom.monsters",
            |s| s.world.monsters_enabled.into(),
            |s, v| s.world.monsters_enabled = v != 0,
        )),
        Heading("custom.h_rules"),
        flag(
            "custom.flee_you",
            |s| s.rules.safe_flee.human.into(),
            |s, v| s.rules.safe_flee.human = v != 0,
        ),
        flag(
            "custom.flee_ai",
            |s| s.rules.safe_flee.ai.into(),
            |s, v| s.rules.safe_flee.ai = v != 0,
        ),
        flag(
            "custom.settlers_cost_citizen",
            |s| s.rules.settlers_cost_citizen.into(),
            |s, v| s.rules.settlers_cost_citizen = v != 0,
        ),
        flag(
            "custom.keep_surplus_production",
            |s| s.rules.keep_surplus_production.into(),
            |s, v| s.rules.keep_surplus_production = v != 0,
        ),
        flag(
            "custom.illusion_immunity_protects",
            |s| s.rules.illusion_immunity_protects.into(),
            |s, v| s.rules.illusion_immunity_protects = v != 0,
        ),
        flag(
            "custom.death_immunity_exceptions",
            |s| s.rules.death_immunity_exceptions.into(),
            |s, v| s.rules.death_immunity_exceptions = v != 0,
        ),
        flag(
            "custom.magic_immunity_exceptions",
            |s| s.rules.magic_immunity_exceptions.into(),
            |s, v| s.rules.magic_immunity_exceptions = v != 0,
        ),
        flag(
            "custom.walls_cover_city",
            |s| s.rules.walls_cover_city.into(),
            |s, v| s.rules.walls_cover_city = v != 0,
        ),
        flag(
            "custom.original_battlefield",
            |s| s.rules.original_battlefield.into(),
            |s, v| s.rules.original_battlefield = v != 0,
        ),
        flag(
            "custom.miners_guild_half_ore",
            |s| s.rules.miners_guild_half_ore.into(),
            |s, v| s.rules.miners_guild_half_ore = v != 0,
        ),
        flag(
            "custom.spell_binding_always_succeeds",
            |s| s.rules.spell_binding_always_succeeds.into(),
            |s, v| s.rules.spell_binding_always_succeeds = v != 0,
        ),
        flag(
            "custom.lair_full_heal",
            |s| s.rules.lair_full_heal.into(),
            |s, v| s.rules.lair_full_heal = v != 0,
        ),
        flag(
            "custom.cavalry_halberdier_abilities",
            |s| s.rules.cavalry_halberdier_abilities.into(),
            |s, v| s.rules.cavalry_halberdier_abilities = v != 0,
        ),
        flag(
            "custom.multiple_summoning_circles",
            |s| s.rules.multiple_summoning_circles.into(),
            |s, v| s.rules.multiple_summoning_circles = v != 0,
        ),
        Row::Field(Field {
            label: "custom.farmer_food",
            kind: Kind::Half { min: 0, max: 20 },
            get: |s| s.rules.farmer_food.raw(),
            set: |s, v| s.rules.farmer_food = HalfInt::from_raw(v),
            open: |_| true,
        }),
        Row::Field(Field {
            label: "custom.worker_production",
            kind: Kind::Half { min: 0, max: 20 },
            get: |s| s.rules.worker_production.raw(),
            set: |s, v| s.rules.worker_production = HalfInt::from_raw(v),
            open: |_| true,
        }),
        flag(
            "custom.roads_at_start",
            |s| s.rules.roads_at_start.into(),
            |s, v| s.rules.roads_at_start = v != 0,
        ),
        flag(
            "custom.river_roads",
            |s| s.rules.river_roads.into(),
            |s, v| s.rules.river_roads = v != 0,
        ),
        flag(
            "custom.mix_neutral_races",
            |s| s.rules.mix_neutral_races.into(),
            |s, v| s.rules.mix_neutral_races = v != 0,
        ),
        flag(
            "custom.extend_tiny_islands",
            |s| s.rules.extend_tiny_islands.into(),
            |s, v| s.rules.extend_tiny_islands = v != 0,
        ),
        flag(
            "custom.two_pick_myrran",
            |s| s.rules.two_pick_myrran.into(),
            |s, v| s.rules.two_pick_myrran = v != 0,
        ),
        flag(
            "custom.adamant_alchemy",
            |s| s.rules.adamant_alchemy.into(),
            |s, v| s.rules.adamant_alchemy = v != 0,
        ),
        flag(
            "custom.color_wheel_relations",
            |s| s.rules.color_wheel_relations.into(),
            |s, v| s.rules.color_wheel_relations = v != 0,
        ),
        flag(
            "custom.expanded_diplomacy",
            |s| s.rules.expanded_diplomacy.into(),
            |s, v| s.rules.expanded_diplomacy = v != 0,
        ),
        flag(
            "custom.allied_trespass_penalty",
            |s| s.rules.allied_trespass_penalty.into(),
            |s, v| s.rules.allied_trespass_penalty = v != 0,
        ),
        flag(
            "custom.defeat_loot",
            |s| s.rules.defeat_loot.into(),
            |s, v| s.rules.defeat_loot = v != 0,
        ),
        flag(
            "custom.stronger_lairs",
            |s| s.rules.stronger_lairs.into(),
            |s, v| s.rules.stronger_lairs = v != 0,
        ),
        flag(
            "custom.treasure_patch_150",
            |s| s.rules.treasure_patch_150.into(),
            |s, v| s.rules.treasure_patch_150 = v != 0,
        ),
        flag(
            "custom.suppress_spares_return",
            |s| s.rules.suppress_spares_return.into(),
            |s, v| s.rules.suppress_spares_return = v != 0,
        ),
        flag(
            "custom.limit_ai_races",
            |s| s.rules.limit_ai_races.into(),
            |s, v| s.rules.limit_ai_races = v != 0,
        ),
        flag(
            "custom.ban_life_and_death",
            |s| s.rules.ban_life_and_death.into(),
            |s, v| s.rules.ban_life_and_death = v != 0,
        ),
        choice(
            "custom.spell_of_mastery",
            ACCESS_WORDS,
            |s| access_value(s.rules.spell_of_mastery),
            |s, v| s.rules.spell_of_mastery = access_of(v),
        ),
        choice(
            "custom.spell_of_return",
            ACCESS_WORDS,
            |s| access_value(s.rules.spell_of_return),
            |s, v| s.rules.spell_of_return = access_of(v),
        ),
        choice(
            "custom.melee_vs_fliers",
            MELEE_WORDS,
            |s| match s.rules.melee_vs_fliers {
                MeleeVsFliers::Zero => 0,
                MeleeVsFliers::Half => 1,
                MeleeVsFliers::Full => 2,
            },
            |s, v| {
                s.rules.melee_vs_fliers = match v {
                    0 => MeleeVsFliers::Zero,
                    1 => MeleeVsFliers::Half,
                    _ => MeleeVsFliers::Full,
                }
            },
        ),
        num(
            "custom.max_tile",
            (
                f4x_core::world::setting::MAX_STACK as i32,
                MAX_TILE_LIMIT as i32,
                1,
            ),
            "",
            |s| s.rules.max_tile as i32,
            |s, v| s.rules.max_tile = v as usize,
        ),
        num(
            "custom.max_city_size",
            span(&f4x_def::settings::MAX_CITY_SIZE_RANGE),
            "",
            |s| s.rules.max_city_size.into(),
            |s, v| s.rules.max_city_size = v as u8,
        ),
        num(
            "custom.min_city_distance",
            span(&f4x_def::settings::MIN_CITY_DISTANCE_RANGE),
            "",
            |s| s.rules.min_city_distance.into(),
            |s, v| s.rules.min_city_distance = v as u8,
        ),
        num(
            "custom.max_battle_side",
            (1, f4x_core::world::setting::MAX_STACK as i32, 1),
            "",
            |s| s.rules.max_battle_side as i32,
            |s, v| s.rules.max_battle_side = v as usize,
        ),
        flag(
            "custom.half_upkeep",
            |s| s.rules.half_upkeep.into(),
            |s, v| s.rules.half_upkeep = v != 0,
        ),
        flag(
            "custom.combat_forecast",
            |s| s.rules.combat_forecast.into(),
            |s, v| s.rules.combat_forecast = v != 0,
        ),
        num(
            "custom.arcane_cap",
            (0, 20, 1),
            "",
            |s| s.rules.arcane_candidate_cap.into(),
            |s, v| s.rules.arcane_candidate_cap = v as u8,
        ),
        num(
            "custom.trireme_capacity",
            (
                f4x_def::settings::TRIREME_CAPACITY.into(),
                f4x_def::settings::MAX_SHIP_CAPACITY.into(),
                1,
            ),
            "",
            |s| s.rules.trireme_capacity.into(),
            |s, v| s.rules.trireme_capacity = v as u8,
        ),
        num(
            "custom.galley_capacity",
            (
                f4x_def::settings::GALLEY_CAPACITY.into(),
                f4x_def::settings::MAX_SHIP_CAPACITY.into(),
                1,
            ),
            "",
            |s| s.rules.galley_capacity.into(),
            |s, v| s.rules.galley_capacity = v as u8,
        ),
        flag(
            "custom.console_cheats",
            |s| s.console_cheats.into(),
            |s, v| s.console_cheats = v != 0,
        ),
        Heading("custom.h_events"),
        flag(
            "custom.random_events",
            |s| s.events.random_events.into(),
            |s, v| s.events.random_events = v != 0,
        ),
        choice(
            "custom.event_frequency",
            FREQUENCY_WORDS,
            |s| match s.events.frequency {
                EventFrequency::Half => 0,
                EventFrequency::Normal => 1,
                EventFrequency::Double => 2,
            },
            |s, v| {
                s.events.frequency = match v {
                    0 => EventFrequency::Half,
                    1 => EventFrequency::Normal,
                    _ => EventFrequency::Double,
                }
            },
        ),
        num(
            "custom.event_pressure",
            (10, 200, 5),
            "%",
            |s| s.events.pressure_percent.into(),
            |s, v| s.events.pressure_percent = v as u16,
        ),
        num(
            "custom.event_start",
            span(&f4x_def::settings::EVENT_START_TURN_RANGE),
            "",
            |s| s.events.start_turn.into(),
            |s, v| s.events.start_turn = v as u8,
        ),
        Heading("custom.h_score"),
        num(
            "custom.score",
            (10, 500, 10),
            "%",
            |s| s.scoring.score_percent.into(),
            |s, v| s.scoring.score_percent = v as u16,
        ),
    ]
}

/// The value after (or, going back, before) `v`, wrapping from the last to the first.
pub(crate) fn stepped(kind: Kind, v: i32, back: bool) -> i32 {
    let (min, max, step) = match kind {
        Kind::Num { min, max, step, .. } => (min, max, step),
        Kind::Flag => (0, 1, 1),
        Kind::Half { min, max } => (min, max, 1),
        Kind::Choice(words) => (0, words.len() as i32 - 1, 1),
    };
    let next = if back { v - step } else { v + step };
    if next > max {
        min
    } else if next < min {
        max
    } else {
        next
    }
}

/// A value in words: the number, On or Off, or the choice's word.
pub(crate) fn value_text(texts: &Texts, field: &Field, v: i32) -> String {
    let word = |key: &str| texts.get(key, &Args::new());
    match field.kind {
        Kind::Num { suffix, .. } => format!("{v}{suffix}"),
        Kind::Flag => word(if v != 0 { "custom.on" } else { "custom.off" }),
        Kind::Half { .. } => HalfInt::from_raw(v).to_string(),
        Kind::Choice(words) => word(
            words
                .get(v.max(0) as usize)
                .copied()
                .unwrap_or("custom.off"),
        ),
    }
}

/// The list of what a game is played with, a heading or a setting and its value on each line
/// (the heading's value is empty): the difficulty first, then every row of [`rows`].
pub(crate) fn lines(texts: &Texts, s: &GameSettings, def: &SettingsDef) -> Vec<(String, String)> {
    let word = |key: &str| texts.get(key, &Args::new());
    let level = word(
        crate::options_screen::DIFFICULTIES
            [usize::from(s.basic.difficulty.min(f4x_def::settings::MAX_DIFFICULTY))],
    );
    let custom = if s.is_level(def) {
        String::new()
    } else {
        word("options.custom")
    };
    let mut out = vec![(word("options.difficulty"), format!("{level}{custom}"))];
    for row in rows() {
        out.push(match row {
            Row::Heading(key) => (word(key), String::new()),
            Row::Field(f) => (word(f.label), value_text(texts, &f, shown(&f, s))),
        });
    }
    out
}

impl App {
    pub fn open_custom(&mut self) {
        let work = self.options.custom.unwrap_or_else(|| {
            self.options
                .settings(&self.game.content().as_loaded().settings)
        });
        let preset = self.options.preset;
        // A rule set other than Fully customized is what the rows are compared with.
        let reference = (preset != Preset::Custom)
            .then(|| preset.applied(work, &self.game.content().as_loaded().settings));
        self.open_page(
            Screen::Options,
            CustomPage {
                work,
                preset,
                reference,
                green: Vec::new(),
                open: None,
                top: 0,
                defaults: false,
            },
        );
    }

    /// The same list for the default game settings (the Settings screen's button): OK keeps
    /// them for every new game, Back drops the changes.
    pub fn open_default_game(&mut self) {
        let (work, preset) = (self.default_game.settings, self.default_game.preset);
        let reference = (preset != Preset::Custom)
            .then(|| preset.applied(work, &self.game.content().as_loaded().settings));
        self.open_page(
            Screen::GameSettings,
            CustomPage {
                work,
                preset,
                reference,
                green: Vec::new(),
                open: None,
                top: 0,
                defaults: true,
            },
        );
    }
}

/// Rows in a column, and rows in view (two columns).
const COLUMN: usize = 15;
const VISIBLE: usize = 2 * COLUMN;
const ROW: f32 = 9.0;
/// Height of the two boxes: the title, the rows and the buttons under them.
const BOX_HEIGHT: f32 = 29.0 + COLUMN as f32 * ROW + 8.0 + 12.0 + 14.0;

pub(crate) use f4x_core::world::setting::RuleSet as Preset;

/// The text key of a rule set's name.
pub(crate) fn preset_key(preset: Preset) -> &'static str {
    match preset {
        Preset::V131 => "custom.preset_v131",
        Preset::V160 => "custom.preset_v160",
        Preset::MkMod => "custom.preset_mk_mod",
        Preset::Custom => "custom.preset_custom",
    }
}

/// The working copy of the settings, changed row by row; OK keeps it for the new game, Back
/// drops it.
pub(crate) struct CustomPage {
    work: GameSettings,
    preset: Preset,
    /// What the chosen rule set gives; a row that differs from it is shown red. None for Fully
    /// customized.
    reference: Option<GameSettings>,
    /// The rows that choosing a rule set or a difficulty changed, shown green until the player
    /// changes them.
    green: Vec<&'static str>,
    /// The dropdown whose list is open.
    open: Option<Menu>,
    top: usize,
    /// Editing the default game settings, not the next game's.
    defaults: bool,
}

impl Page for CustomPage {
    /// Two of the stone boxes of the in-game settings side by side, a column of settings in each.
    fn frame(&mut self, app: &mut App, input: &Input) {
        clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
        let bw = app
            .art_picture("resource", 0, 0)
            .map_or(186.0, |t| crate::resolution::logical_w(&t));
        let width = 2.0 * bw + 4.0;
        let lay = Layout::with_width(width);
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let by = ((crate::resolution::DESIGN_H - BOX_HEIGHT) / 2.0).floor();
        let all = rows();
        app.draw_stone_box(&lay, 0.0, by, BOX_HEIGHT);
        app.draw_stone_box(&lay, bw + 4.0, by, BOX_HEIGHT);
        let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
        let light = Ink::Set(font_ramp::DIALOG_TEXT);
        let (title, hint) = (
            app.text(if self.defaults {
                "custom.defaults_title"
            } else {
                "custom.title"
            }),
            app.text("custom.hint"),
        );
        app.stone_text(view, 4, gold, &title, bw / 2.0, by + 6.0, Align::Center);
        app.stone_text(view, 1, light, &hint, bw / 2.0, by + 17.0, Align::Center);
        let wheel = input.mouse_wheel().1;
        let last = all.len().saturating_sub(VISIBLE);
        if wheel > 0.0 || input.key_pressed(KeyCode::Up) {
            self.top = self.top.saturating_sub(1);
        }
        if wheel < 0.0 || input.key_pressed(KeyCode::Down) {
            self.top = (self.top + 1).min(last);
        }
        if input.key_pressed(KeyCode::PageUp) {
            self.top = self.top.saturating_sub(VISIBLE);
        }
        if input.key_pressed(KeyCode::PageDown) {
            self.top = (self.top + VISIBLE).min(last);
        }
        let (left, right) = (
            input.mouse_pressed(MouseButton::Left),
            input.mouse_pressed(MouseButton::Right),
        );
        let mut changed = None;
        for (n, row) in all.iter().enumerate().skip(self.top).take(VISIBLE) {
            let at = n - self.top;
            let x = (at / COLUMN) as f32 * (bw + 4.0);
            let y = by + 29.0 + (at % COLUMN) as f32 * ROW;
            match row {
                Row::Heading(key) => {
                    let text = app.text(key);
                    app.stone_text(view, 1, gold, &text, x + 9.0, y, Align::Left);
                }
                Row::Field(f) => {
                    let r = lay.rect((x + 6.0, y - 1.0, bw - 12.0, ROW));
                    let open = (f.open)(&self.work);
                    let hover = open && self.open.is_none() && ui::hit(r, true, input).hovered();
                    if hover {
                        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.5, 0.38, 0.26, 1.0));
                        if left || right {
                            changed = Some((*f, right));
                        }
                    }
                    let label = app.text(f.label);
                    let value = value_text(app.texts(), f, shown(f, &self.work));
                    let (label_ink, value_ink) = match self.mark(f) {
                        _ if !open => (Ink::Flat(GREY), Ink::Flat(GREY)),
                        Mark::Green => (Ink::Flat(GREEN), Ink::Flat(GREEN)),
                        Mark::Red => (Ink::Flat(RED), Ink::Flat(RED)),
                        Mark::None => (light, gold),
                    };
                    app.stone_text(view, 1, label_ink, &label, x + 9.0, y, Align::Left);
                    app.stone_text(view, 1, value_ink, &value, x + bw - 9.0, y, Align::Right);
                }
            }
        }
        if let Some((f, back)) = changed {
            let v = stepped(f.kind, (f.get)(&self.work), back);
            (f.set)(&mut self.work, v);
            self.green.retain(|&l| l != f.label);
        }
        self.dropdown(app, input, &lay, (bw, by));
        let range = app.text_with(
            "custom.range",
            &Args::new()
                .count("from", self.top + 1)
                .count("to", (self.top + VISIBLE).min(all.len()))
                .count("of", all.len()),
        );
        let button_y = by + BOX_HEIGHT - 24.0;
        app.stone_text(
            view,
            1,
            light,
            &range,
            bw + 4.0 + bw / 2.0,
            by + 166.0,
            Align::Center,
        );
        let (ok_label, back_label) = (app.text("ui.ok"), app.text("ui.back"));
        let back =
            app.red_button_sized(&lay, &back_label, (bw - 60.0) / 2.0, button_y, 60.0, input);
        let ok = app.red_button_sized(
            &lay,
            &ok_label,
            bw + 4.0 + (bw - 60.0) / 2.0,
            button_y,
            60.0,
            input,
        );
        if ok || input.key_pressed(KeyCode::Enter) {
            if self.defaults {
                let rec = f4x_def::settings::DefaultGame {
                    preset: self.preset,
                    settings: self.work,
                };
                if let Err(why) =
                    rec.save(std::path::Path::new(f4x_def::settings::DEFAULT_GAME_FILE))
                {
                    let args = Args::new().text("why", why);
                    app.log.push(app.text_with("settings.save_failed", &args));
                }
                app.apply_default_game(rec);
                app.open_settings();
            } else {
                let settings = app.game.content().as_loaded().settings.clone();
                app.options.keep_custom(self.work, self.preset, &settings);
                app.open_options();
            }
        } else if back || input.key_pressed(KeyCode::Escape) {
            if self.defaults {
                app.open_settings();
            } else {
                app.open_options();
            }
        }
    }
}

/// The two dropdowns at the top of the right box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Menu {
    Preset,
    Difficulty,
}

/// How a row is marked: green when choosing a rule set or a difficulty changed it, red when it
/// differs from the chosen rule set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    None,
    Green,
    Red,
}

const GREEN: Color = rgb(110, 230, 110);
const RED: Color = rgb(255, 96, 84);
const GREY: Color = rgb(150, 140, 125);

/// `fresh` (a new game at some difficulty) with what the default game settings `base` changed
/// from their own level put on top: a rule switch, a capacity. `fresh`'s basic choices stay.
pub(crate) fn on_level(
    base: &f4x_def::settings::DefaultGame,
    fresh: GameSettings,
    def: &SettingsDef,
) -> GameSettings {
    let own = base.preset.applied(
        GameSettings::for_difficulty(def, base.settings.basic.difficulty),
        def,
    );
    let mut out = fresh;
    copy_changed(&mut out, &base.settings, &own);
    out.basic = fresh.basic;
    out
}

/// Copy into `dst` every row of `src` that differs from `base`.
pub(crate) fn copy_changed(dst: &mut GameSettings, src: &GameSettings, base: &GameSettings) {
    for row in rows() {
        if let Row::Field(f) = row {
            if (f.get)(src) != (f.get)(base) {
                (f.set)(dst, (f.get)(src));
            }
        }
    }
}

/// The labels of the rows whose value differs between two records.
fn differing(a: &GameSettings, b: &GameSettings) -> Vec<&'static str> {
    rows()
        .into_iter()
        .filter_map(|row| match row {
            Row::Field(f) if (f.get)(a) != (f.get)(b) => Some(f.label),
            _ => None,
        })
        .collect()
}

impl CustomPage {
    /// The mark of a row: green while it is what the last choice of a rule set changed, red when
    /// it differs from the chosen rule set (which stays chosen).
    fn mark(&self, f: &Field) -> Mark {
        if self.green.contains(&f.label) {
            Mark::Green
        } else if self
            .reference
            .is_some_and(|r| (f.get)(&r) != (f.get)(&self.work))
        {
            Mark::Red
        } else {
            Mark::None
        }
    }

    /// Choose a rule set, and a difficulty with it when given: the rows take the set's values
    /// under that level, those that changed are green, and the set becomes what red compares
    /// with. A level is the base of a rule set, so a difficulty chosen with Fully customized
    /// goes to v1.31.
    fn choose(&mut self, preset: Preset, difficulty: Option<u8>, def: &SettingsDef) {
        let before = self.work;
        let mut start = before;
        let mut preset = preset;
        if let Some(level) = difficulty {
            start.basic.difficulty = level;
            if preset == Preset::Custom {
                preset = Preset::V131;
            }
        }
        self.preset = preset;
        self.work = preset.applied(start, def);
        if preset == Preset::Custom {
            self.reference = None;
            self.green.clear();
        } else {
            self.reference = Some(self.work);
            self.green = differing(&before, &self.work);
        }
    }

    /// The dropdowns at the top of the right box: the rule set and the difficulty, each showing
    /// its choice and, when open, its list. Picking a rule set fills in its settings; picking a
    /// difficulty fills in that level's figures under the chosen rule set.
    fn dropdown(&mut self, app: &mut App, input: &Input, lay: &Layout, (bw, by): (f32, f32)) {
        const H: f32 = 11.0;
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let (x, w) = (bw + 4.0 + 9.0, bw - 18.0);
        let light = Ink::Set(font_ramp::DIALOG_TEXT);
        let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
        let clicked = input.mouse_pressed(MouseButton::Left);
        let draw_item = |app: &mut App, y: f32, text: &str, hover: bool| {
            let r = lay.rect((x, y, w, H));
            let fill = if hover {
                Color::new(0.5, 0.38, 0.26, 1.0)
            } else {
                Color::new(0.16, 0.11, 0.09, 1.0)
            };
            draw_rectangle(r.x, r.y, r.w, r.h, fill);
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, Color::new(0.65, 0.5, 0.35, 1.0));
            app.stone_text(view, 1, gold, text, x + 4.0, y + 2.0, Align::Left);
        };
        let heads = [
            (
                Menu::Preset,
                by + 5.0,
                format!(
                    "{} {}",
                    app.text("custom.preset"),
                    app.text(preset_key(self.preset))
                ),
            ),
            (
                Menu::Difficulty,
                by + 17.0,
                format!(
                    "{} {}",
                    app.text("options.difficulty"),
                    app.text(
                        crate::options_screen::DIFFICULTIES[usize::from(
                            self.work
                                .basic
                                .difficulty
                                .min(f4x_def::settings::MAX_DIFFICULTY)
                        )]
                    )
                ),
            ),
        ];
        let mut toggled = None;
        for (menu, y, text) in &heads {
            let hover = ui::hit(lay.rect((x, *y, w, H)), true, input).hovered();
            draw_item(app, *y, text, hover);
            app.stone_text(view, 1, light, "v", x + w - 8.0, y + 2.0, Align::Left);
            if hover && clicked {
                toggled = Some(*menu);
            }
        }
        if let Some(menu) = toggled {
            self.open = (self.open != Some(menu)).then_some(menu);
            return;
        }
        let Some(open) = self.open else { return };
        let y = heads.iter().find(|h| h.0 == open).map_or(by, |h| h.1);
        let items: Vec<String> = match open {
            Menu::Preset => Preset::ALL
                .iter()
                .map(|p| app.text(preset_key(*p)))
                .collect(),
            Menu::Difficulty => crate::options_screen::DIFFICULTIES
                .iter()
                .map(|k| app.text(k))
                .collect(),
        };
        let mut picked = None;
        for (i, text) in items.iter().enumerate() {
            let iy = y + H * (i as f32 + 1.0);
            let hover = ui::hit(lay.rect((x, iy, w, H)), true, input).hovered();
            draw_item(app, iy, text, hover);
            if hover && clicked {
                picked = Some(i);
            }
        }
        if let Some(i) = picked {
            let def = app.game.content().as_loaded().settings.clone();
            match open {
                Menu::Preset => self.choose(Preset::ALL[i], None, &def),
                // The level's figures replace every rule, so a hand-made set is gone.
                Menu::Difficulty => self.choose(self.preset, Some(i as u8), &def),
            }
            self.open = None;
        } else if clicked {
            self.open = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn average() -> GameSettings {
        GameSettings::default()
    }

    #[test]
    fn a_step_wraps_round_and_goes_back() {
        let kind = Kind::Num {
            min: 5,
            max: 20,
            step: 5,
            suffix: "",
        };
        assert_eq!(stepped(kind, 20, false), 5);
        assert_eq!(stepped(kind, 5, true), 20);
        assert_eq!(stepped(kind, 10, false), 15);
        assert_eq!(stepped(Kind::Flag, 1, false), 0);
        assert_eq!(stepped(Kind::Choice(MELEE_WORDS), 2, false), 0);
    }

    /// Every setting of the record that the rules read is in the list: changing each row's
    /// value changes the record, and the rows together reach every field.
    #[test]
    fn every_row_changes_the_record() {
        for row in rows() {
            let Row::Field(f) = row else { continue };
            let mut s = average();
            let before = (f.get)(&s);
            let v = stepped(f.kind, before, false);
            (f.set)(&mut s, v);
            assert_ne!(s, average(), "{} changes nothing", f.label);
            assert_eq!((f.get)(&s), v, "{} does not read back", f.label);
        }
    }

    /// The list reaches every field of the record: with each row moved one step, the only
    /// field left as it was is the difficulty, which the options step chooses.
    #[test]
    fn the_rows_reach_every_field_of_the_record() {
        let before = average();
        let mut after = before;
        for row in rows() {
            if let Row::Field(f) = row {
                let v = stepped(f.kind, (f.get)(&after), false);
                (f.set)(&mut after, v);
            }
        }
        let pretty = ron::ser::PrettyConfig::default();
        let (a, b) = (
            ron::ser::to_string_pretty(&before, pretty.clone()).expect("ron"),
            ron::ser::to_string_pretty(&after, pretty).expect("ron"),
        );
        let same: Vec<_> = a
            .lines()
            .zip(b.lines())
            .filter(|(x, y)| x == y && x.contains(':') && !x.trim_end().ends_with('('))
            .map(|(x, _)| x.trim().to_string())
            .collect();
        assert_eq!(same, ["difficulty: 2,"], "fields no row changes: {same:?}");
    }

    #[test]
    fn stepping_through_a_rows_range_stays_valid() {
        for row in rows() {
            let Row::Field(f) = row else { continue };
            let mut s = average();
            let mut v = (f.get)(&s);
            for _ in 0..200 {
                v = stepped(f.kind, v, false);
                (f.set)(&mut s, v);
                assert_eq!(
                    s.validate(),
                    Vec::<f4x_def::issue::ContentIssue>::new(),
                    "{} at {v} is out of range",
                    f.label
                );
            }
        }
    }

    #[test]
    fn without_lairs_their_rows_are_closed_and_the_monsters_read_as_off() {
        let mut s = average();
        let closed = |s: &GameSettings| -> Vec<&'static str> {
            rows()
                .into_iter()
                .filter_map(|r| match r {
                    Row::Field(f) if !(f.open)(s) => Some(f.label),
                    _ => None,
                })
                .collect()
        };
        assert!(closed(&s).is_empty());
        s.world.lairs_enabled = false;
        assert_eq!(
            closed(&s),
            [
                "custom.strong_sites",
                "custom.weak_sites",
                "custom.monster_start",
                "custom.monsters"
            ]
        );
        for row in rows() {
            let Row::Field(f) = row else { continue };
            if f.label == "custom.monsters" {
                assert!(s.world.monsters_enabled, "the setting is kept");
                assert_eq!(shown(&f, &s), 0);
            }
        }
    }

    #[test]
    fn every_label_has_words() {
        let texts = crate::test_app::shipped::texts();
        for row in rows() {
            let keys: Vec<&str> = match row {
                Row::Heading(k) => vec![k],
                Row::Field(f) => {
                    let mut keys = vec![f.label];
                    if let Kind::Choice(words) = f.kind {
                        keys.extend(words);
                    }
                    keys
                }
            };
            for key in keys {
                assert!(texts.has(key), "no text for {key}");
            }
        }
    }

    #[test]
    fn a_running_games_list_has_a_line_for_every_row() {
        let def = crate::test_app::shipped::settings();
        let texts = crate::test_app::shipped::texts();
        let s = GameSettings::for_difficulty(def, 5);
        let lines = lines(texts, &s, def);
        assert_eq!(lines.len(), rows().len() + 1);
        assert_eq!(lines[0], ("Difficulty".into(), "Impossible".into()));
        let gold = lines
            .iter()
            .find(|(l, _)| l == "Starting gold, you")
            .expect("a gold line");
        assert_eq!(gold.1, "25");
        let mut custom = s;
        custom.wizards.starting_gold.human = 300;
        assert_eq!(lines_first(texts, &custom, def), "Impossible (custom)");
    }

    fn lines_first(texts: &Texts, s: &GameSettings, def: &SettingsDef) -> String {
        lines(texts, s, def).remove(0).1
    }

    #[test]
    fn a_preset_fills_in_its_rules_and_keeps_the_map() {
        let def = crate::test_app::shipped::settings();
        let level = GameSettings::for_difficulty(def, 2);
        let mut work = level;
        work.wizards.starting_gold.human = 999;
        work.rules.half_upkeep = true;
        work.basic.map_width = 75;
        work.basic.diagonal_extra_cost = true;
        let filled = Preset::V131.applied(work, def);
        assert_eq!(filled.wizards, level.wizards);
        assert_eq!(filled.rules, level.rules);
        assert!(!filled.basic.diagonal_extra_cost);
        assert_eq!(filled.basic.map_width, 75);
        assert_eq!(Preset::Custom.applied(work, def), work);
    }

    fn page(def: &SettingsDef) -> CustomPage {
        let work = GameSettings::for_difficulty(def, 2);
        CustomPage {
            work,
            preset: Preset::V131,
            reference: Some(work),
            green: Vec::new(),
            open: None,
            top: 0,
            defaults: false,
        }
    }

    fn mark_of(page: &CustomPage, label: &str) -> Mark {
        let Some(Row::Field(f)) = rows()
            .into_iter()
            .find(|r| matches!(r, Row::Field(f) if f.label == label))
        else {
            panic!("no row {label}")
        };
        page.mark(&f)
    }

    #[test]
    fn choosing_a_rule_set_marks_the_rows_it_changed_green() {
        let def = crate::test_app::shipped::settings();
        let mut p = page(def);
        p.work.wizards.starting_gold.human = 300;
        p.work.rules.half_upkeep = true;
        p.choose(Preset::V131, None, def);
        assert_eq!(p.preset, Preset::V131);
        assert_eq!(mark_of(&p, "custom.gold_you"), Mark::Green);
        assert_eq!(mark_of(&p, "custom.half_upkeep"), Mark::Green);
        assert_eq!(mark_of(&p, "custom.score"), Mark::None);
        assert_eq!(p.work.wizards.starting_gold.human, 75);
    }

    /// The starting units are a choice of their own: no rule set and no difficulty touches
    /// them, they never make a level "custom", and a default game that has them keeps them when
    /// another level is chosen.
    #[test]
    fn rule_sets_and_levels_leave_the_starting_units_alone() {
        let def = crate::test_app::shipped::settings();
        let mut p = page(def);
        p.work.starting_units.settler = true;
        p.work.starting_units.trireme = true;
        let chosen = p.work.starting_units;
        assert!(p.work.is_level(def));
        for preset in Preset::ALL {
            p.choose(preset, Some(5), def);
            assert_eq!(p.work.starting_units, chosen, "{preset:?}");
        }
        let base = f4x_def::settings::DefaultGame {
            preset: Preset::V131,
            settings: GameSettings {
                starting_units: chosen,
                ..GameSettings::for_difficulty(def, 2)
            },
        };
        let merged = on_level(&base, GameSettings::for_difficulty(def, 4), def);
        assert_eq!(merged.starting_units, chosen);
    }

    /// Console cheats are a choice of their own too, under both values.
    #[test]
    fn rule_sets_and_levels_leave_the_console_cheats_alone() {
        let def = crate::test_app::shipped::settings();
        for chosen in [false, true] {
            let mut p = page(def);
            p.work.console_cheats = chosen;
            assert!(p.work.is_level(def), "{chosen}");
            for preset in Preset::ALL {
                p.choose(preset, Some(5), def);
                assert_eq!(p.work.console_cheats, chosen, "{preset:?}");
            }
            let base = f4x_def::settings::DefaultGame {
                preset: Preset::V131,
                settings: GameSettings {
                    console_cheats: chosen,
                    ..GameSettings::for_difficulty(def, 2)
                },
            };
            let merged = on_level(&base, GameSettings::for_difficulty(def, 4), def);
            assert_eq!(merged.console_cheats, chosen);
        }
    }

    #[test]
    fn choosing_extreme_fills_in_its_figures_and_leaves_the_rule_set_alone() {
        let def = crate::test_app::shipped::settings();
        let mut p = page(def);
        p.choose(Preset::V131, Some(f4x_def::settings::EXTREME), def);
        assert_eq!(p.preset, Preset::V131);
        assert_eq!(p.work.basic.difficulty, f4x_def::settings::EXTREME);
        assert_eq!(p.work.ai.production_percent, 300);
        assert_eq!(p.work.rules.galley_capacity, 5);
        assert_eq!(mark_of(&p, "custom.gold_you"), Mark::Green);
        // Under v1.6 the ships stay at eight.
        p.choose(Preset::V160, Some(f4x_def::settings::EXTREME), def);
        assert_eq!(p.preset, Preset::V160);
        assert_eq!(p.work.rules.galley_capacity, 8);
    }

    #[test]
    fn a_green_row_stays_green_until_the_player_changes_it() {
        let def = crate::test_app::shipped::settings();
        let mut p = page(def);
        p.work.wizards.starting_gold.human = 300;
        p.choose(Preset::V131, None, def);
        // Changing the row: no longer green, and red because it now differs from the set.
        p.green.retain(|&l| l != "custom.gold_you");
        p.work.wizards.starting_gold.human = 100;
        assert_eq!(mark_of(&p, "custom.gold_you"), Mark::Red);
        // Back to the set's own value: no mark.
        p.work.wizards.starting_gold.human = 75;
        assert_eq!(mark_of(&p, "custom.gold_you"), Mark::None);
    }

    #[test]
    fn a_changed_row_is_red_and_the_rule_set_stays_chosen() {
        let def = crate::test_app::shipped::settings();
        let mut p = page(def);
        p.work.rules.max_tile = 15;
        assert_eq!(p.preset, Preset::V131);
        assert_eq!(mark_of(&p, "custom.max_tile"), Mark::Red);
        assert_eq!(mark_of(&p, "custom.score"), Mark::None);
    }

    #[test]
    fn fully_customized_marks_nothing() {
        let def = crate::test_app::shipped::settings();
        let mut p = page(def);
        p.work.rules.max_tile = 15;
        p.choose(Preset::Custom, None, def);
        assert_eq!(p.work.rules.max_tile, 15, "nothing is filled in");
        assert_eq!(mark_of(&p, "custom.max_tile"), Mark::None);
        assert!(p.green.is_empty());
    }

    #[test]
    fn a_new_difficulty_marks_the_rows_the_level_changed() {
        let def = crate::test_app::shipped::settings();
        let mut p = page(def);
        p.choose(Preset::V131, Some(5), def);
        assert_eq!(p.work.basic.difficulty, 5);
        assert_eq!(mark_of(&p, "custom.gold_you"), Mark::Green);
        assert_eq!(mark_of(&p, "custom.max_tile"), Mark::None);
    }
}
