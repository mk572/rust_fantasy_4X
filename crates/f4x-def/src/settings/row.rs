//! The table of settings a player can change one by one.

use super::*;
use crate::half_int::HalfInt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Version,
    Difficulty,
    Wizard,
    Race,
    Map,
    Lair,
    Economy,
    Magic,
    Battle,
    Unit,
    Diplomacy,
}

impl Tab {
    pub const ALL: [Tab; 11] = [
        Tab::Version,
        Tab::Difficulty,
        Tab::Wizard,
        Tab::Race,
        Tab::Map,
        Tab::Lair,
        Tab::Economy,
        Tab::Magic,
        Tab::Battle,
        Tab::Unit,
        Tab::Diplomacy,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Words {
    prefix: &'static str,
    pub keys: &'static [&'static str],
}

impl Words {
    pub fn ids(self) -> impl Iterator<Item = &'static str> {
        self.keys.iter().map(move |key| {
            let name = key.split_once('.').map_or(*key, |(_, name)| name);
            name.strip_prefix(self.prefix).unwrap_or(name)
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Num {
        min: i32,
        max: i32,
        step: i32,
        suffix: &'static str,
    },
    Flag,
    Half {
        min: i32,
        max: i32,
    },
    Choice(Words),
}

#[derive(Clone, Copy)]
pub struct Row {
    pub tab: Tab,
    pub label: &'static str,
    pub id: &'static str,
    pub kind: Kind,
    pub get: fn(&GameSettings) -> i32,
    pub set: fn(&mut GameSettings, i32),
    pub open: fn(&GameSettings) -> bool,
    pub zero_when_closed: bool,
    pub most_by: Option<fn(&crate::rules::Rules) -> i32>,
    pub levels_by: Option<fn(&crate::rules::Rules) -> usize>,
    pub closed_value: i32,
    pub names_by: Option<fn(&crate::rules::Rules) -> Vec<String>>,
    /// A row of something only some contents have is left out of the screen for the others.
    pub only_if: Option<fn(&crate::rules::Rules) -> bool>,
}

impl Row {
    pub fn is_in(&self, rules: &crate::rules::Rules) -> bool {
        self.only_if.is_none_or(|has| has(rules))
    }

    pub fn closed_in(&self, rules: &crate::rules::Rules) -> bool {
        self.levels_by.is_some_and(|levels| levels(rules) <= 1)
    }

    pub fn shown_in(&self, s: &GameSettings, rules: &crate::rules::Rules) -> i32 {
        if self.closed_in(rules) {
            self.closed_value
        } else {
            self.shown(s)
        }
    }

    pub fn kind_in(&self, rules: &crate::rules::Rules) -> Kind {
        match (self.kind, self.most_by) {
            (
                Kind::Num {
                    min, step, suffix, ..
                },
                Some(most),
            ) => Kind::Num {
                min,
                max: most(rules),
                step,
                suffix,
            },
            (kind, _) => kind,
        }
    }

    pub fn shown(&self, s: &GameSettings) -> i32 {
        if self.zero_when_closed && !(self.open)(s) {
            0
        } else {
            (self.get)(s)
        }
    }
}

const MINERAL_LEVEL: Words = Words {
    prefix: "mineral_",
    keys: &[
        "custom.mineral_poor",
        "custom.mineral_fair",
        "custom.mineral_rich",
    ],
};
const WIZARD_WAY: Words = Words {
    prefix: "way_",
    keys: &[
        "custom.way_original",
        "custom.way_ready",
        "custom.way_scratch",
    ],
};
const MELEE: Words = Words {
    prefix: "melee_",
    keys: &[
        "custom.melee_zero",
        "custom.melee_half",
        "custom.melee_full",
    ],
};
const ACCESS: Words = Words {
    prefix: "access_",
    keys: &[
        "custom.access_all",
        "custom.access_human_only",
        "custom.access_off",
    ],
};
const FREQUENCY: Words = Words {
    prefix: "frequency_",
    keys: &[
        "custom.frequency_half",
        "custom.frequency_normal",
        "custom.frequency_double",
    ],
};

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

/// The range of a number of the settings (`limits.ron`), with the step of its row.
fn limits(field: &str, step: i32) -> (i32, i32, i32) {
    let range = GameSettings::range_of::<i32>(field);
    (*range.start(), *range.end(), step)
}

/// The same of a number in halves, which the row counts.
fn half_limits(field: &str) -> Kind {
    let range = GameSettings::range_of::<HalfInt>(field);
    Kind::Half {
        min: range.start().raw(),
        max: range.end().raw(),
    }
}

fn row(
    tab: Tab,
    label: &'static str,
    kind: Kind,
    get: fn(&GameSettings) -> i32,
    set: fn(&mut GameSettings, i32),
) -> Row {
    Row {
        tab,
        label,
        id: label.strip_prefix("custom.").unwrap_or(label),
        kind,
        get,
        set,
        open: |_| true,
        zero_when_closed: false,
        most_by: None,
        levels_by: None,
        closed_value: 0,
        names_by: None,
        only_if: None,
    }
}

fn with_outlander(row: Row) -> Row {
    Row {
        only_if: Some(|rules| rules.config.wizard.outlander.is_some()),
        ..row
    }
}

fn num(
    tab: Tab,
    label: &'static str,
    (min, max, step): (i32, i32, i32),
    suffix: &'static str,
    get: fn(&GameSettings) -> i32,
    set: fn(&mut GameSettings, i32),
) -> Row {
    let kind = Kind::Num {
        min,
        max,
        step,
        suffix,
    };
    row(tab, label, kind, get, set)
}

fn flag(
    tab: Tab,
    label: &'static str,
    get: fn(&GameSettings) -> i32,
    set: fn(&mut GameSettings, i32),
) -> Row {
    Row {
        zero_when_closed: true,
        ..row(tab, label, Kind::Flag, get, set)
    }
}

fn choice(
    tab: Tab,
    label: &'static str,
    words: Words,
    get: fn(&GameSettings) -> i32,
    set: fn(&mut GameSettings, i32),
) -> Row {
    row(tab, label, Kind::Choice(words), get, set)
}

fn with_lairs(row: Row) -> Row {
    Row {
        open: |s| s.world.lairs_enabled,
        ..row
    }
}

fn with_lairs_on(s: &GameSettings) -> GameSettings {
    let mut s = *s;
    s.world.lairs_enabled = true;
    s
}

fn sites(row: Row) -> Row {
    Row {
        zero_when_closed: true,
        ..with_lairs(row)
    }
}

pub fn rows() -> Vec<Row> {
    vec![
        flag(
            Tab::Version,
            "custom.console_cheats",
            |s| s.console_cheats.into(),
            |s, v| s.console_cheats = v != 0,
        ),
        num(
            Tab::Difficulty,
            "custom.gold_you",
            limits("wizards.starting_gold.human", 25),
            "",
            |s| s.wizards.starting_gold.human,
            |s, v| s.wizards.starting_gold.human = v,
        ),
        num(
            Tab::Difficulty,
            "custom.gold_ai",
            limits("wizards.starting_gold.ai", 25),
            "",
            |s| s.wizards.starting_gold.ai,
            |s, v| s.wizards.starting_gold.ai = v,
        ),
        num(
            Tab::Difficulty,
            "custom.mana_you",
            limits("wizards.starting_mana.human", 25),
            "",
            |s| s.wizards.starting_mana.human,
            |s, v| s.wizards.starting_mana.human = v,
        ),
        num(
            Tab::Difficulty,
            "custom.mana_ai",
            limits("wizards.starting_mana.ai", 25),
            "",
            |s| s.wizards.starting_mana.ai,
            |s, v| s.wizards.starting_mana.ai = v,
        ),
        num(
            Tab::Difficulty,
            "custom.picks_you",
            limits("wizards.picks.human", 1),
            "",
            |s| s.wizards.picks.human.into(),
            |s, v| s.wizards.picks.human = v as u8,
        ),
        num(
            Tab::Difficulty,
            "custom.picks_ai",
            limits("wizards.picks.ai", 1),
            "",
            |s| s.wizards.picks.ai.into(),
            |s, v| s.wizards.picks.ai = v as u8,
        ),
        num(
            Tab::Difficulty,
            "custom.ai_growth",
            limits("ai.growth_percent", 5),
            "%",
            |s| s.ai.growth_percent.into(),
            |s, v| s.ai.growth_percent = v as u16,
        ),
        num(
            Tab::Difficulty,
            "custom.ai_outpost_growth",
            limits("ai.outpost_growth_percent", 5),
            "%",
            |s| s.ai.outpost_growth_percent.into(),
            |s, v| s.ai.outpost_growth_percent = v as u16,
        ),
        num(
            Tab::Difficulty,
            "custom.ai_production",
            limits("ai.production_percent", 5),
            "%",
            |s| s.ai.production_percent.into(),
            |s, v| s.ai.production_percent = v as u16,
        ),
        num(
            Tab::Difficulty,
            "custom.ai_gold",
            limits("ai.gold_percent", 5),
            "%",
            |s| s.ai.gold_percent.into(),
            |s, v| s.ai.gold_percent = v as u16,
        ),
        num(
            Tab::Difficulty,
            "custom.ai_mana",
            limits("ai.mana_percent", 5),
            "%",
            |s| s.ai.mana_percent.into(),
            |s, v| s.ai.mana_percent = v as u16,
        ),
        num(
            Tab::Difficulty,
            "custom.ai_food",
            limits("ai.food_percent", 5),
            "%",
            |s| s.ai.food_percent.into(),
            |s, v| s.ai.food_percent = v as u16,
        ),
        num(
            Tab::Difficulty,
            "custom.ai_research",
            limits("ai.research_percent", 5),
            "%",
            |s| s.ai.research_percent.into(),
            |s, v| s.ai.research_percent = v as u16,
        ),
        num(
            Tab::Difficulty,
            "custom.ai_maintenance",
            limits("ai.maintenance_percent", 5),
            "%",
            |s| s.ai.maintenance_percent.into(),
            |s, v| s.ai.maintenance_percent = v as u16,
        ),
        num(
            Tab::Difficulty,
            "custom.ai_unit_upkeep",
            limits("ai.unit_upkeep_percent", 5),
            "%",
            |s| s.ai.unit_upkeep_percent.into(),
            |s, v| s.ai.unit_upkeep_percent = v as u16,
        ),
        num(
            Tab::Difficulty,
            "custom.ai_spell_cost",
            limits("ai.spell_cost_percent", 5),
            "%",
            |s| s.ai.spell_cost_percent.into(),
            |s, v| s.ai.spell_cost_percent = v as u16,
        ),
        num(
            Tab::Magic,
            "custom.ai_skill",
            limits("ai.skill_more_percent", 5),
            "%",
            |s| s.ai.skill_more_percent.into(),
            |s, v| s.ai.skill_more_percent = v as u16,
        ),
        num(
            Tab::Battle,
            "custom.monster_strength",
            limits("world.monster_strength_more_percent", 5),
            "%",
            |s| s.world.monster_strength_more_percent.into(),
            |s, v| s.world.monster_strength_more_percent = v as i16,
        ),
        num(
            Tab::Battle,
            "custom.monster_cap",
            limits("world.monster_cap_more_percent", 5),
            "%",
            |s| s.world.monster_cap_more_percent.into(),
            |s, v| s.world.monster_cap_more_percent = v as i16,
        ),
        num(
            Tab::Unit,
            "custom.ai_unit_cost_cut",
            limits("ai.unit_cost_cut_percent", 5),
            "%",
            |s| s.ai.unit_cost_cut_percent.into(),
            |s, v| s.ai.unit_cost_cut_percent = v as u16,
        ),
        num(
            Tab::Unit,
            "custom.ai_hero_xp",
            limits("ai.hero_xp_percent", 5),
            "%",
            |s| s.ai.hero_xp_percent.into(),
            |s, v| s.ai.hero_xp_percent = v as u16,
        ),
        num(
            Tab::Battle,
            "custom.ai_lightning_turns",
            limits("ai.lightning_turns_percent", 25),
            "%",
            |s| s.ai.lightning_turns_percent.into(),
            |s, v| s.ai.lightning_turns_percent = v as u16,
        ),
        num(
            Tab::Battle,
            "custom.conquest_toll",
            limits("world.conquest_toll_percent", 1),
            "%",
            |s| s.world.conquest_toll_percent.into(),
            |s, v| s.world.conquest_toll_percent = v as u8,
        ),
        num(
            Tab::Difficulty,
            "custom.city_bonus",
            limits("world.neutral_city_size_bonus", 1),
            "",
            |s| s.world.neutral_city_size_bonus.into(),
            |s, v| s.world.neutral_city_size_bonus = v as u8,
        ),
        num(
            Tab::Difficulty,
            "custom.raider_size",
            limits("world.raider_percent", 5),
            "%",
            |s| s.world.raider_percent.into(),
            |s, v| s.world.raider_percent = v as u16,
        ),
        num(
            Tab::Difficulty,
            "custom.score",
            limits("scoring.score_percent", 10),
            "%",
            |s| s.scoring.score_percent.into(),
            |s, v| s.scoring.score_percent = v as u16,
        ),
        num(
            Tab::Wizard,
            "custom.max_books",
            limits("wizards.max_books_per_realm", 1),
            "",
            |s| s.wizards.max_books_per_realm.into(),
            |s, v| s.wizards.max_books_per_realm = v as u8,
        ),
        num(
            Tab::Wizard,
            "custom.max_books_total",
            limits("wizards.max_books_total", 1),
            "",
            |s| s.wizards.max_books_total.into(),
            |s, v| s.wizards.max_books_total = v as u8,
        ),
        with_outlander(flag(
            Tab::Wizard,
            "custom.outlander_human",
            |s| s.wizards.outlanders.human.into(),
            |s, v| s.wizards.outlanders.human = u8::from(v != 0),
        )),
        with_outlander(num(
            Tab::Wizard,
            "custom.outlanders_ai",
            limits("wizards.outlanders.ai", 1),
            "",
            |s| s.wizards.outlanders.ai.into(),
            |s, v| s.wizards.outlanders.ai = v as u8,
        )),
        flag(
            Tab::Wizard,
            "custom.ban_life_and_death",
            |s| s.rules.ban_life_and_death.into(),
            |s, v| s.rules.ban_life_and_death = v != 0,
        ),
        flag(
            Tab::Wizard,
            "custom.two_pick_myrran",
            |s| s.rules.two_pick_myrran.into(),
            |s, v| s.rules.two_pick_myrran = v != 0,
        ),
        flag(
            Tab::Wizard,
            "custom.adamant_alchemy",
            |s| s.rules.adamant_alchemy.into(),
            |s, v| s.rules.adamant_alchemy = v != 0,
        ),
        flag(
            Tab::Wizard,
            "custom.start_settler",
            |s| s.starting_units.settler.into(),
            |s, v| s.starting_units.settler = v != 0,
        ),
        flag(
            Tab::Wizard,
            "custom.start_magic_spirit",
            |s| s.starting_units.magic_spirit.into(),
            |s, v| s.starting_units.magic_spirit = v != 0,
        ),
        flag(
            Tab::Wizard,
            "custom.start_trireme",
            |s| s.starting_units.trireme.into(),
            |s, v| s.starting_units.trireme = v != 0,
        ),
        choice(
            Tab::Wizard,
            "custom.ai_way",
            WIZARD_WAY,
            |s| s.ai.wizards.way as i32,
            |s, v| {
                s.ai.wizards.way = match v {
                    1 => WizardWay::Ready,
                    2 => WizardWay::Scratch,
                    _ => WizardWay::Original,
                }
            },
        ),
        num(
            Tab::Unit,
            "custom.ai_defenders",
            limits("ai.extra_defenders", 1),
            "",
            |s| s.ai.extra_defenders.into(),
            |s, v| s.ai.extra_defenders = v as u8,
        ),
        flag(
            Tab::Wizard,
            "custom.ai_randomise",
            |s| s.ai.wizards.randomise.into(),
            |s, v| s.ai.wizards.randomise = v != 0,
        ),
        num(
            Tab::Wizard,
            "custom.ai_merge",
            limits("ai.wizards.consolidate_percent", 5),
            "%",
            |s| s.ai.wizards.consolidate_percent.into(),
            |s, v| s.ai.wizards.consolidate_percent = v as u8,
        ),
        num(
            Tab::Wizard,
            "custom.ai_erasure_dice",
            limits("ai.wizards.erasure_dice.0", 1),
            "",
            |s| s.ai.wizards.erasure_dice.0.into(),
            |s, v| s.ai.wizards.erasure_dice.0 = v as u8,
        ),
        num(
            Tab::Wizard,
            "custom.ai_erasure_sides",
            limits("ai.wizards.erasure_dice.1", 1),
            "",
            |s| s.ai.wizards.erasure_dice.1.into(),
            |s, v| s.ai.wizards.erasure_dice.1 = v as u8,
        ),
        flag(
            Tab::Wizard,
            "custom.ai_myrran",
            |s| s.ai.wizards.myrran_rule.into(),
            |s, v| s.ai.wizards.myrran_rule = v != 0,
        ),
        flag(
            Tab::Wizard,
            "custom.ai_summoning_spell",
            |s| s.ai.wizards.guaranteed_summoning_spell.into(),
            |s, v| s.ai.wizards.guaranteed_summoning_spell = v != 0,
        ),
        flag(
            Tab::Race,
            "custom.limit_ai_races",
            |s| s.rules.limit_ai_races.into(),
            |s, v| s.rules.limit_ai_races = v != 0,
        ),
        flag(
            Tab::Race,
            "custom.mix_neutral_races",
            |s| s.rules.mix_neutral_races.into(),
            |s, v| s.rules.mix_neutral_races = v != 0,
        ),
        num(
            Tab::Map,
            "custom.opponents",
            limits("basic.opponents", 1),
            "",
            |s| s.basic.opponents.into(),
            |s, v| s.basic.opponents = v as u8,
        ),
        num(
            Tab::Map,
            "custom.land",
            limits("basic.land_percent", 1),
            "%",
            |s| s.basic.land_percent.into(),
            |s, v| {
                let most = if s.basic.original_map_generator {
                    ORIGINAL_GENERATOR_MAX_LAND
                } else {
                    99
                };
                s.basic.land_percent = (v as u8).min(most);
            },
        ),
        num(
            Tab::Map,
            "custom.map_width",
            limits("basic.map_width", 5),
            "",
            |s| s.basic.map_width.into(),
            |s, v| s.basic.map_width = v as u16,
        ),
        num(
            Tab::Map,
            "custom.map_height",
            limits("basic.map_height", 5),
            "",
            |s| s.basic.map_height.into(),
            |s, v| s.basic.map_height = v as u16,
        ),
        Row {
            most_by: Some(|rules| rules.config.magic_level_count() as i32 - 1),
            levels_by: Some(|rules| rules.config.magic_level_count()),
            names_by: Some(|rules| rules.config.magic_keys()),
            ..num(
                Tab::Map,
                "custom.magic",
                (0, 0, 1),
                "",
                |s| s.basic.magic_strength.into(),
                |s, v| s.basic.magic_strength = v as u8,
            )
        },
        flag(
            Tab::Map,
            "custom.original_generator",
            |s| s.basic.original_map_generator.into(),
            |s, v| {
                s.basic.original_map_generator = v != 0;
                if v != 0 {
                    s.basic.land_percent = s.basic.land_percent.min(ORIGINAL_GENERATOR_MAX_LAND);
                }
            },
        ),
        flag(
            Tab::Map,
            "custom.extend_tiny_islands",
            |s| s.rules.extend_tiny_islands.into(),
            |s, v| s.rules.extend_tiny_islands = v != 0,
        ),
        flag(
            Tab::Map,
            "custom.single_continent",
            |s| s.world.single_continent.into(),
            |s, v| s.world.single_continent = v != 0,
        ),
        Row {
            open: |s| !s.world.single_continent,
            ..num(
                Tab::Map,
                "custom.max_continent",
                limits("world.max_continent_percent", 5),
                "%",
                |s| s.world.max_continent_percent.into(),
                |s, v| s.world.max_continent_percent = v as u8,
            )
        },
        flag(
            Tab::Map,
            "custom.inland_lakes",
            |s| s.world.inland_lakes.into(),
            |s, v| s.world.inland_lakes = v != 0,
        ),
        flag(
            Tab::Map,
            "custom.polar_caps",
            |s| s.world.polar_caps.into(),
            |s, v| s.world.polar_caps = v != 0,
        ),
        flag(
            Tab::Map,
            "custom.diagonal_extra_cost",
            |s| s.basic.diagonal_extra_cost.into(),
            |s, v| s.basic.diagonal_extra_cost = v != 0,
        ),
        row(
            Tab::Map,
            "custom.start_reveal_radius",
            half_limits("world.start_reveal_radius"),
            |s| s.world.start_reveal_radius.raw(),
            |s, v| s.world.start_reveal_radius = HalfInt::from_raw(v),
        ),
        num(
            Tab::Map,
            "custom.towers",
            limits("basic.towers", 1),
            "",
            |s| s.basic.tower_count().into(),
            |s, v| s.basic.towers = Some(v as u8),
        ),
        num(
            Tab::Map,
            "custom.neutral_cities",
            limits("basic.neutral_cities", 1),
            "",
            |s| s.basic.neutral_city_count() as i32,
            |s, v| s.basic.neutral_cities = Some(v as u8),
        ),
        num(
            Tab::Map,
            "custom.neutral_city_least",
            limits("world.neutral_city_least", 1),
            "",
            |s| s.world.neutral_city_least.into(),
            |s, v| s.world.neutral_city_least = v as u8,
        ),
        num(
            Tab::Map,
            "custom.neutral_city_most",
            limits("world.neutral_city_most", 1),
            "",
            |s| s.world.neutral_city_most.into(),
            |s, v| s.world.neutral_city_most = v as u8,
        ),
        flag(
            Tab::Map,
            "custom.neutral_advanced_buildings",
            |s| s.world.neutral_advanced_buildings.into(),
            |s, v| s.world.neutral_advanced_buildings = v != 0,
        ),
        flag(
            Tab::Map,
            "custom.roads_at_start",
            |s| s.rules.roads_at_start.into(),
            |s, v| s.rules.roads_at_start = v != 0,
        ),
        num(
            Tab::Map,
            "custom.nodes_arcanus",
            limits("world.nodes_arcanus", 1),
            "",
            |s| s.node_count(0).into(),
            |s, v| s.world.nodes_arcanus = Some(v as u8),
        ),
        num(
            Tab::Map,
            "custom.nodes_myrror",
            limits("world.nodes_myrror", 1),
            "",
            |s| s.node_count(1).into(),
            |s, v| s.world.nodes_myrror = Some(v as u8),
        ),
        Row {
            only_if: Some(|rules| !rules.config.mineral_bonus.is_empty()),
            ..flag(
                Tab::Map,
                "custom.mineral_bonus",
                |s| s.world.mineral_bonus.into(),
                |s, v| s.world.mineral_bonus = v != 0,
            )
        },
        num(
            Tab::Map,
            "custom.mineral_arcanus",
            limits("world.mineral_percent_arcanus", 1),
            "%",
            |s| s.world.mineral_percent_arcanus.into(),
            |s, v| s.world.mineral_percent_arcanus = v as u8,
        ),
        num(
            Tab::Map,
            "custom.mineral_myrror",
            limits("world.mineral_percent_myrror", 1),
            "%",
            |s| s.world.mineral_percent_myrror.into(),
            |s, v| s.world.mineral_percent_myrror = v as u8,
        ),
        Row {
            levels_by: Some(|rules| rules.config.mineral_level_count()),
            closed_value: 1,
            ..choice(
                Tab::Map,
                "custom.mineral_level",
                MINERAL_LEVEL,
                |s| s.world.mineral_level.into(),
                |s, v| s.world.mineral_level = v as u8,
            )
        },
        Row {
            most_by: Some(|rules| rules.config.climate_level_count() as i32 - 1),
            levels_by: Some(|rules| rules.config.climate_level_count()),
            names_by: Some(|rules| rules.config.climate_keys()),
            ..num(
                Tab::Map,
                "custom.climate",
                limits("world.climate", 1),
                "",
                |s| s.world.climate.into(),
                |s, v| s.world.climate = v as u8,
            )
        },
        Row {
            most_by: Some(|rules| rules.config.climate_level_count() as i32 - 1),
            levels_by: Some(|rules| rules.config.climate_level_count()),
            names_by: Some(|rules| rules.config.climate_keys()),
            closed_value: 1,
            ..num(
                Tab::Map,
                "custom.climate_myrror",
                limits("world.climate_myrror", 1),
                "",
                |s| s.climate_of(crate::map::Plane::Myrror).into(),
                |s, v| s.world.climate_myrror = Some(v as u8),
            )
        },
        flag(
            Tab::Lair,
            "custom.lairs",
            |s| s.world.lairs_enabled.into(),
            |s, v| s.world.lairs_enabled = v != 0,
        ),
        sites(num(
            Tab::Lair,
            "custom.strong_sites",
            limits("world.strong_sites", 1),
            "",
            |s| with_lairs_on(s).strong_site_count() as i32,
            |s, v| s.world.strong_sites = Some(v as u8),
        )),
        sites(num(
            Tab::Lair,
            "custom.weak_sites",
            limits("world.weak_sites", 1),
            "",
            |s| with_lairs_on(s).weak_site_count() as i32,
            |s, v| s.world.weak_sites = Some(v as u8),
        )),
        num(
            Tab::Lair,
            "custom.lair_guards",
            limits("world.lair_guard_percent", 5),
            "%",
            |s| s.world.lair_guard_percent.into(),
            |s, v| s.world.lair_guard_percent = v as u16,
        ),
        num(
            Tab::Lair,
            "custom.tower_guards",
            limits("world.tower_guard_percent", 5),
            "%",
            |s| s.world.tower_guard_percent.into(),
            |s, v| s.world.tower_guard_percent = v as u16,
        ),
        with_lairs(num(
            Tab::Lair,
            "custom.strong_guards",
            limits("world.strong_guard_percent", 5),
            "%",
            |s| s.world.strong_guard_percent.into(),
            |s, v| s.world.strong_guard_percent = v as u16,
        )),
        with_lairs(num(
            Tab::Lair,
            "custom.weak_guards",
            limits("world.weak_guard_percent", 5),
            "%",
            |s| s.world.weak_guard_percent.into(),
            |s, v| s.world.weak_guard_percent = v as u16,
        )),
        flag(
            Tab::Lair,
            "custom.lair_realm_nature",
            |s| (!s.world.lair_realms_off.nature).into(),
            |s, v| s.world.lair_realms_off.nature = v == 0,
        ),
        flag(
            Tab::Lair,
            "custom.lair_realm_sorcery",
            |s| (!s.world.lair_realms_off.sorcery).into(),
            |s, v| s.world.lair_realms_off.sorcery = v == 0,
        ),
        flag(
            Tab::Lair,
            "custom.lair_realm_chaos",
            |s| (!s.world.lair_realms_off.chaos).into(),
            |s, v| s.world.lair_realms_off.chaos = v == 0,
        ),
        flag(
            Tab::Lair,
            "custom.lair_realm_life",
            |s| (!s.world.lair_realms_off.life).into(),
            |s, v| s.world.lair_realms_off.life = v == 0,
        ),
        flag(
            Tab::Lair,
            "custom.lair_realm_death",
            |s| (!s.world.lair_realms_off.death).into(),
            |s, v| s.world.lair_realms_off.death = v == 0,
        ),
        flag(
            Tab::Lair,
            "custom.stronger_lairs",
            |s| s.rules.stronger_lairs.into(),
            |s, v| s.rules.stronger_lairs = v != 0,
        ),
        with_lairs(flag(
            Tab::Lair,
            "custom.monsters",
            |s| s.world.monsters_enabled.into(),
            |s, v| s.world.monsters_enabled = v != 0,
        )),
        with_lairs(num(
            Tab::Lair,
            "custom.monster_start",
            limits("world.monster_start_turn", 10),
            "",
            |s| s.world.monster_start_turn.into(),
            |s, v| s.world.monster_start_turn = v as u8,
        )),
        with_lairs(flag(
            Tab::Lair,
            "custom.monsters_gone_wild",
            |s| s.rules.monsters_gone_wild.into(),
            |s, v| s.rules.monsters_gone_wild = v != 0,
        )),
        flag(
            Tab::Lair,
            "custom.raiders",
            |s| s.world.raiders_enabled.into(),
            |s, v| s.world.raiders_enabled = v != 0,
        ),
        flag(
            Tab::Lair,
            "custom.revolting_raiders",
            |s| s.rules.revolting_raiders.into(),
            |s, v| s.rules.revolting_raiders = v != 0,
        ),
        flag(
            Tab::Lair,
            "custom.sea_raids",
            |s| s.world.sea_raids.into(),
            |s, v| s.world.sea_raids = v != 0,
        ),
        flag(
            Tab::Economy,
            "custom.settlers_cost_citizen",
            |s| s.rules.settlers_cost_citizen.into(),
            |s, v| s.rules.settlers_cost_citizen = v != 0,
        ),
        flag(
            Tab::Economy,
            "custom.keep_surplus_production",
            |s| s.rules.keep_surplus_production.into(),
            |s, v| s.rules.keep_surplus_production = v != 0,
        ),
        num(
            Tab::Economy,
            "custom.max_city_size",
            limits("rules.max_city_size", 1),
            "",
            |s| s.rules.max_city_size.into(),
            |s, v| s.rules.max_city_size = v as u8,
        ),
        num(
            Tab::Economy,
            "custom.min_city_distance",
            limits("rules.min_city_distance", 1),
            "",
            |s| s.rules.min_city_distance.into(),
            |s, v| s.rules.min_city_distance = v as u8,
        ),
        flag(
            Tab::Economy,
            "custom.miners_guild_half_ore",
            |s| s.rules.miners_guild_half_ore.into(),
            |s, v| s.rules.miners_guild_half_ore = v != 0,
        ),
        flag(
            Tab::Economy,
            "custom.river_roads",
            |s| s.rules.river_roads.into(),
            |s, v| s.rules.river_roads = v != 0,
        ),
        num(
            Tab::Economy,
            "custom.lair_treasure",
            limits("world.lair_treasure_percent", 5),
            "%",
            |s| s.world.lair_treasure_percent.into(),
            |s, v| s.world.lair_treasure_percent = v as u16,
        ),
        flag(
            Tab::Economy,
            "custom.treasure_patch_150",
            |s| s.rules.treasure_patch_150.into(),
            |s, v| s.rules.treasure_patch_150 = v != 0,
        ),
        num(
            Tab::Economy,
            "custom.human_production_cut",
            limits("human.production_cut_percent", 5),
            "%",
            |s| s.human.production_cut_percent.into(),
            |s, v| s.human.production_cut_percent = v as u16,
        ),
        num(
            Tab::Economy,
            "custom.human_gold_cut",
            limits("human.gold_cut_percent", 5),
            "%",
            |s| s.human.gold_cut_percent.into(),
            |s, v| s.human.gold_cut_percent = v as u16,
        ),
        num(
            Tab::Economy,
            "custom.human_food_cut",
            limits("human.food_cut_percent", 5),
            "%",
            |s| s.human.food_cut_percent.into(),
            |s, v| s.human.food_cut_percent = v as u16,
        ),
        num(
            Tab::Economy,
            "custom.human_research_cut",
            limits("human.research_cut_percent", 5),
            "%",
            |s| s.human.research_cut_percent.into(),
            |s, v| s.human.research_cut_percent = v as u16,
        ),
        num(
            Tab::Economy,
            "custom.human_unrest",
            limits("human.unrest_percent", 5),
            "%",
            |s| s.human.unrest_percent.into(),
            |s, v| s.human.unrest_percent = v as u16,
        ),
        num(
            Tab::Economy,
            "custom.human_city_production",
            limits("human.city_production", 5),
            "",
            |s| s.human.city_production.into(),
            |s, v| s.human.city_production = v as u16,
        ),
        num(
            Tab::Economy,
            "custom.human_fortress_power",
            limits("human.fortress_power", 5),
            "",
            |s| s.human.fortress_power.into(),
            |s, v| s.human.fortress_power = v as u16,
        ),
        num(
            Tab::Economy,
            "custom.ai_city_food",
            limits("ai.city_food", 1),
            "",
            |s| s.ai.city_food.into(),
            |s, v| s.ai.city_food = v as u8,
        ),
        num(
            Tab::Economy,
            "custom.ai_myrran_growth",
            limits("ai.myrran_growth", 5),
            "",
            |s| s.ai.myrran_growth.into(),
            |s, v| s.ai.myrran_growth = v as u16,
        ),
        num(
            Tab::Economy,
            "custom.ai_arcanian_growth",
            limits("ai.arcanian_growth", 5),
            "",
            |s| s.ai.arcanian_growth.into(),
            |s, v| s.ai.arcanian_growth = v as u16,
        ),
        choice(
            Tab::Magic,
            "custom.spell_of_mastery",
            ACCESS,
            |s| access_value(s.rules.spell_of_mastery),
            |s, v| s.rules.spell_of_mastery = access_of(v),
        ),
        choice(
            Tab::Magic,
            "custom.spell_of_return",
            ACCESS,
            |s| access_value(s.rules.spell_of_return),
            |s, v| s.rules.spell_of_return = access_of(v),
        ),
        flag(
            Tab::Magic,
            "custom.suppress_affects_return",
            |s| (!s.rules.suppress_spares_return).into(),
            |s, v| s.rules.suppress_spares_return = v == 0,
        ),
        flag(
            Tab::Magic,
            "custom.spell_binding_always_succeeds",
            |s| s.rules.spell_binding_always_succeeds.into(),
            |s, v| s.rules.spell_binding_always_succeeds = v != 0,
        ),
        Row {
            most_by: Some(|rules| i32::from(crate::settings::arcane_cap_most(rules))),
            ..num(
                Tab::Magic,
                "custom.arcane_cap",
                limits("rules.arcane_candidate_cap", 1),
                "",
                |s| s.rules.arcane_candidate_cap.into(),
                |s, v| s.rules.arcane_candidate_cap = v as u8,
            )
        },
        flag(
            Tab::Magic,
            "custom.multiple_summoning_circles",
            |s| s.rules.multiple_summoning_circles.into(),
            |s, v| s.rules.multiple_summoning_circles = v != 0,
        ),
        flag(
            Tab::Battle,
            "custom.flee_you",
            |s| s.rules.safe_flee.human.into(),
            |s, v| s.rules.safe_flee.human = v != 0,
        ),
        flag(
            Tab::Battle,
            "custom.flee_ai",
            |s| s.rules.safe_flee.ai.into(),
            |s, v| s.rules.safe_flee.ai = v != 0,
        ),
        flag(
            Tab::Battle,
            "custom.taken_units_die",
            |s| s.rules.taken_units_die.into(),
            |s, v| s.rules.taken_units_die = v != 0,
        ),
        num(
            Tab::Battle,
            "custom.max_battle_side",
            limits("rules.max_battle_side", 1),
            "",
            |s| s.rules.max_battle_side as i32,
            |s, v| s.rules.max_battle_side = v as usize,
        ),
        num(
            Tab::Unit,
            "custom.max_tile",
            (MAX_STACK as i32, limits("rules.max_tile", 1).1, 1),
            "",
            |s| s.rules.max_tile as i32,
            |s, v| s.rules.max_tile = v as usize,
        ),
        choice(
            Tab::Battle,
            "custom.melee_vs_fliers",
            MELEE,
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
        flag(
            Tab::Battle,
            "custom.walls_cover_city",
            |s| s.rules.walls_cover_city.into(),
            |s, v| s.rules.walls_cover_city = v != 0,
        ),
        flag(
            Tab::Battle,
            "custom.original_battlefield",
            |s| s.rules.original_battlefield.into(),
            |s, v| s.rules.original_battlefield = v != 0,
        ),
        flag(
            Tab::Battle,
            "custom.illusion_immunity_protects",
            |s| s.rules.illusion_immunity_protects.into(),
            |s, v| s.rules.illusion_immunity_protects = v != 0,
        ),
        flag(
            Tab::Battle,
            "custom.death_immunity_exceptions",
            |s| s.rules.death_immunity_exceptions.into(),
            |s, v| s.rules.death_immunity_exceptions = v != 0,
        ),
        flag(
            Tab::Battle,
            "custom.magic_immunity_exceptions",
            |s| s.rules.magic_immunity_exceptions.into(),
            |s, v| s.rules.magic_immunity_exceptions = v != 0,
        ),
        flag(
            Tab::Battle,
            "custom.combat_forecast",
            |s| s.rules.combat_forecast.into(),
            |s, v| s.rules.combat_forecast = v != 0,
        ),
        num(
            Tab::Unit,
            "custom.trireme_capacity",
            limits("rules.trireme_capacity", 1),
            "",
            |s| s.rules.trireme_capacity.into(),
            |s, v| s.rules.trireme_capacity = v as u8,
        ),
        num(
            Tab::Unit,
            "custom.galley_capacity",
            limits("rules.galley_capacity", 1),
            "",
            |s| s.rules.galley_capacity.into(),
            |s, v| s.rules.galley_capacity = v as u8,
        ),
        flag(
            Tab::Unit,
            "custom.heroes",
            |s| s.world.heroes_enabled.into(),
            |s, v| s.world.heroes_enabled = v != 0,
        ),
        flag(
            Tab::Diplomacy,
            "custom.color_wheel_relations",
            |s| s.rules.color_wheel_relations.into(),
            |s, v| s.rules.color_wheel_relations = v != 0,
        ),
        flag(
            Tab::Diplomacy,
            "custom.expanded_diplomacy",
            |s| s.rules.expanded_diplomacy.into(),
            |s, v| s.rules.expanded_diplomacy = v != 0,
        ),
        flag(
            Tab::Diplomacy,
            "custom.allied_trespass_penalty",
            |s| s.rules.allied_trespass_penalty.into(),
            |s, v| s.rules.allied_trespass_penalty = v != 0,
        ),
        flag(
            Tab::Diplomacy,
            "custom.defeat_loot",
            |s| s.rules.defeat_loot.into(),
            |s, v| s.rules.defeat_loot = v != 0,
        ),
        flag(
            Tab::Diplomacy,
            "custom.random_events",
            |s| s.events.random_events.into(),
            |s, v| s.events.random_events = v != 0,
        ),
        choice(
            Tab::Diplomacy,
            "custom.event_frequency",
            FREQUENCY,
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
            Tab::Diplomacy,
            "custom.event_pressure",
            limits("events.pressure_percent", 5),
            "%",
            |s| s.events.pressure_percent.into(),
            |s, v| s.events.pressure_percent = v as u16,
        ),
        num(
            Tab::Diplomacy,
            "custom.event_start",
            limits("events.start_turn", 1),
            "",
            |s| s.events.start_turn.into(),
            |s, v| s.events.start_turn = v as u8,
        ),
    ]
}

pub fn changed(work: &GameSettings, reference: &GameSettings) -> Vec<&'static str> {
    let mut on_map = *reference;
    on_map.basic.map_width = work.basic.map_width;
    on_map.basic.map_height = work.basic.map_height;
    rows()
        .into_iter()
        .filter(|r| {
            let base = if matches!(r.id, "map_width" | "map_height") {
                reference
            } else {
                &on_map
            };
            (r.get)(work) != (r.get)(base)
        })
        .map(|r| r.id)
        .collect()
}

pub fn rebased(work: &GameSettings, old: &GameSettings, new: GameSettings) -> GameSettings {
    let own = changed(work, old);
    let mut out = new;
    for r in rows() {
        if own.contains(&r.id) {
            (r.set)(&mut out, (r.get)(work));
        }
    }
    out
}
