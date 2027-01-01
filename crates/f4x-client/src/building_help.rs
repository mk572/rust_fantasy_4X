//! What a building gives and requires, in words, read from the rules in play: a mod that changes a
//! building changes the sentence, and no help text can go stale (`docs/text.md`).

use crate::names::Names;
use crate::text::{Args, Term, Texts};
use f4x_def::half_int::HalfInt;
use f4x_def::map::TerrainClass;
use f4x_def::rules::effects::{Condition, Effect, Trigger};
use f4x_def::rules::global_effect::{GlobalEffect, GLOBAL_EFFECT};
use f4x_def::rules::{BuildingId, CityCount, ModOp, Rules, Scaled, Stat};

fn land_key(land: TerrainClass) -> &'static str {
    match land {
        TerrainClass::Ocean => "production.land_ocean",
        TerrainClass::Grassland => "production.land_grassland",
        TerrainClass::Forest => "production.land_forest",
        TerrainClass::Hills => "production.land_hills",
        TerrainClass::Mountains => "production.land_mountains",
        TerrainClass::Swamp => "production.land_swamp",
        TerrainClass::Desert => "production.land_desert",
        TerrainClass::Tundra => "production.land_tundra",
        TerrainClass::SorceryNode => "production.land_sorcery_node",
        TerrainClass::NatureNode => "production.land_nature_node",
        TerrainClass::ChaosNode => "production.land_chaos_node",
    }
}

/// The spell that opens the buildings of the building tree.
fn tree_spell(rules: &Rules) -> Option<u16> {
    rules
        .spells
        .defs()
        .iter()
        .find(|d| {
            d.hook_args(GLOBAL_EFFECT)
                .is_some_and(|args| args.iter().any(|a| a == GlobalEffect::BuildingTree.name()))
        })
        .map(|d| d.num)
}

/// What the building requires, empty if it is open to every city.
pub(crate) fn requirements(
    rules: &Rules,
    names: &Names,
    texts: &Texts,
    building: BuildingId,
    for_all: bool,
) -> String {
    let def = rules.buildings.get(building);
    let text = |key: &str| texts.get(key, &Args::new());
    let mut needs: Vec<String> = def
        .requires
        .iter()
        .map(|&b| names.building(rules.buildings.get(b).num).to_string())
        .collect();
    if def.needs_building_tree {
        if let Some(spell) = tree_spell(rules) {
            needs.push(texts.get(
                "production.needs_spell",
                &Args::new().term("spell", names.spell_term(spell)),
            ));
        }
    }
    if def.coastal {
        needs.push(text("production.needs_coast"));
    }
    if def.river {
        needs.push(text("production.needs_river"));
    }
    let lands: Vec<String> = def.terrain.iter().map(|&t| text(land_key(t))).collect();
    if let Some((last, first)) = lands.split_last() {
        let land = if first.is_empty() {
            last.clone()
        } else {
            let first = first.join(&text("list.sep"));
            let args = Args::new().text("a", first).text("b", last.clone());
            texts.get("production.land_or", &args)
        };
        needs.push(texts.get("production.needs_land", &Args::new().text("land", land)));
    }

    for &land in &def.all_terrain {
        let land = text(land_key(land));
        needs.push(texts.get("production.needs_land", &Args::new().text("land", land)));
    }

    let mut said = Vec::new();
    if !needs.is_empty() {
        said.push(texts.get("production.requires", &Args::new().list("needs", needs)));
    }
    // The races are worth a word where most cannot build it.
    let races = || rules.races.iter();
    let able = races().filter(|(r, _)| def.buildable_by(*r)).count();
    if for_all && able * 2 < races().count() {
        let able = races()
            .filter(|(r, _)| def.buildable_by(*r))
            .map(|(_, r)| names.race_adjective(r.num).to_string())
            .collect();
        said.push(texts.get("production.only_races", &Args::new().list("races", able)));
    }
    if let Some(old) = def.replaces {
        let old = names.building_term(rules.buildings.get(old).num);
        said.push(texts.get("production.replaces", &Args::new().term("building", old)));
    }
    if def.not_before_turn > 0 {
        let args = Args::new().count("n", def.not_before_turn);
        said.push(texts.get("production.not_before", &args));
    }
    said.join(" ")
}

fn signed(value: HalfInt) -> String {
    let sign = if value > HalfInt::ZERO { "+" } else { "" };
    format!("{sign}{value}")
}

/// The sentence for a change of the stat, `None` for one without a sentence of its own.
fn stat_key(stat: Stat) -> Option<&'static str> {
    Some(match stat {
        Stat::CityFood | Stat::CityFoodFlat => "effect.food",
        Stat::CityFoodEaten => "effect.food_eaten",
        Stat::FarmerFood => "effect.farmer_food",
        Stat::CityProduction => "effect.production",
        Stat::CityGold => "effect.gold",
        Stat::CityMana => "effect.mana",
        Stat::CityResearch => "effect.research",
        Stat::CityUnrest => "effect.unrest",
        Stat::CityGrowth => "effect.growth",
        Stat::CityMaxSize => "effect.max_size",
        Stat::CityLandSizePercent => "effect.land_size",
        Stat::CityShrinkPercent => "effect.shrink",
        Stat::CitySight => "effect.sight",
        Stat::StartingXp => "effect.starting_xp",
        Stat::Fame => "effect.fame",
        Stat::CastingSkill => "effect.casting_skill",
        Stat::OverlandSkill => "effect.overland_skill",
        Stat::CombatSkillPool => "effect.battle_skill",
        Stat::UnitCostPercent => "effect.unit_cost",
        _ => return None,
    })
}

struct Say<'a> {
    rules: &'a Rules,
    names: &'a Names,
    texts: &'a Texts,
}

impl Say<'_> {
    fn stat(&self, stat: Stat, amount: String) -> String {
        match stat_key(stat) {
            Some(key) => self.texts.get(key, &Args::new().text("n", amount)),
            None => {
                let name = crate::temp_effect_view::stat_key(stat);
                let name = self.texts.get(name, &Args::new());
                let args = Args::new().text("n", amount).text("stat", name);
                self.texts.get("effect.other", &args)
            }
        }
    }

    fn effect(&self, effect: &Effect) -> Option<String> {
        let Effect::Modify {
            stat, op, value, ..
        } = effect
        else {
            return None;
        };
        let amount = match op {
            ModOp::Add if crate::temp_effect_view::is_chance(*stat) => {
                crate::temp_effect_view::chance(self.rules.battle.combat_die, value.floor())
            }
            ModOp::Add => signed(*value),
            ModOp::Percent => format!("{}%", signed(*value)),
            _ => value.to_string(),
        };
        Some(self.stat(*stat, amount))
    }

    fn building(&self, building: BuildingId) -> Term {
        self.names
            .building_term(self.rules.buildings.get(building).num)
    }

    fn count(&self, per: CityCount, every: u32) -> String {
        let args = Args::new().count("n", every);
        let (key, args) = match per {
            CityCount::Farmers => ("effect.per_farmer", args),
            CityCount::Workers => ("effect.per_worker", args),
            CityCount::Citizens => ("effect.per_citizen", args),
            CityCount::NonFarmers => ("effect.per_non_farmer", args),
            CityCount::MaxSize => ("effect.per_max_size", args),
            CityCount::WaterSquares => ("effect.per_water", args),
            CityCount::ShoreSquares => ("effect.per_shore", args),
            CityCount::City => ("effect.per_city", args),
            CityCount::Volcanoes => ("effect.per_volcano", args),
            CityCount::Rebels => ("effect.per_rebel", args),
            CityCount::ReligiousBuildings => ("effect.per_religious_building", args),
            CityCount::ReligiousPower(_) => ("effect.per_religious_power", args),
            CityCount::ReligiousCalm => ("effect.per_religious_calm", args),
            CityCount::SurplusFood => ("effect.per_surplus_food", args),
            CityCount::Mineral(n) => (
                "effect.per_mineral",
                args.term("mineral", self.names.feature_term(n)),
            ),
            CityCount::Building(b) => (
                "effect.per_building",
                args.term("building", self.building(b)),
            ),
            CityCount::Terrain(land) => (
                "effect.per_land",
                args.text("land", self.texts.get(land_key(land), &Args::new())),
            ),
            CityCount::RetortCitizens(r) => {
                let retort = self.names.retort_term(self.rules.retorts.get(r).num);
                ("effect.per_retort_citizen", args.term("retort", retort))
            }
        };
        self.texts.get(key, &args)
    }

    /// Effects that differ only in what they change, as one sentence part.
    fn scaled(&self, group: &[&Scaled]) -> String {
        let Some(&s) = group.first() else {
            return String::new();
        };
        let gain = |(num, den): (u32, u32)| {
            let gains = group.iter().map(|s| {
                let amount = s.times.unwrap_or(1) * num as i32;
                let amount = signed(if s.halves {
                    HalfInt::from_raw(amount)
                } else {
                    HalfInt::from_int(amount)
                });
                self.stat(s.stat, amount)
            });
            let both = |a: String, b: String| {
                let args = Args::new().text("a", a).text("b", b);
                self.texts.get("effect.both", &args)
            };
            let args = Args::new()
                .text("gain", gains.reduce(both).unwrap_or_default())
                .text("count", self.count(s.per, den.max(1)));
            self.texts.get("effect.scaled", &args)
        };
        let ratio = s.ratio.unwrap_or((1, 1));
        let mut said = gain(ratio);
        if s.up && ratio.1 > 1 {
            said = self
                .texts
                .get("effect.rounded_up", &Args::new().text("gain", said));
        }
        if let Some(cap) = s.cap {
            let args = Args::new().text("gain", said).count("n", cap);
            said = self.texts.get("effect.at_most", &args);
        }
        let with = |said: String, building| {
            let args = Args::new()
                .text("gain", said)
                .term("building", self.building(building));
            self.texts.get("effect.with_building", &args)
        };
        if let Some(needs) = s.needs {
            said = with(said, needs);
        }
        if let Some((building, num, den)) = s.better_with {
            let better = with(gain((num, den)), building);
            let args = Args::new().text("gain", said).text("better", better);
            said = self.texts.get("effect.or_better", &args);
        }
        said
    }
}

fn counted_alike(a: &Scaled, b: &Scaled) -> bool {
    (a.per, a.ratio, a.up, a.needs, a.better_with, a.cap)
        == (b.per, b.ratio, b.up, b.needs, b.better_with, b.cap)
}

/// What the building gives, empty if the rules in play give it no number.
pub(crate) fn effects(rules: &Rules, names: &Names, texts: &Texts, building: BuildingId) -> String {
    let def = rules.buildings.get(building);
    let say = Say {
        rules,
        names,
        texts,
    };
    let parts: Vec<String> = def
        .effects
        .iter()
        .filter(|r| r.when == Trigger::Passive && r.condition == Condition::Always)
        .filter_map(|r| say.effect(&r.effect))
        .collect();
    let plain = parts.join(&texts.get("list.sep", &Args::new()));
    let mut parts = Vec::new();
    if !plain.is_empty() {
        parts.push(plain);
    }
    let mut groups: Vec<Vec<&Scaled>> = Vec::new();
    for s in &def.scaled {
        match groups
            .iter_mut()
            .find(|g| g.first().is_some_and(|f| counted_alike(f, s)))
        {
            Some(group) => group.push(s),
            None => groups.push(vec![s]),
        }
    }
    parts.extend(groups.iter().map(|g| say.scaled(g)));
    // A formula for housing of its own takes no count of the buildings.
    if def.housing_percent != 0 && rules.config.city.housing_formula.is_none() {
        let args = Args::new().text("n", signed(HalfInt::from_int(def.housing_percent)));
        parts.push(texts.get("effect.housing", &args));
    }
    if let Some(percent) = 100_u32.checked_div(def.heal_divisor) {
        let args = Args::new().count("n", percent);
        parts.push(texts.get("effect.healing", &args));
    }
    if def.garrison_xp > 0 {
        let args = Args::new().count("n", def.garrison_xp);
        parts.push(texts.get("effect.garrison_xp", &args));
    }
    for &spell in &def.siege_spells {
        let spell = names.spell_term(rules.spells.get(spell).num);
        parts.push(texts.get("effect.siege_spell", &Args::new().term("spell", spell)));
    }
    for c in &def.cover {
        let ability = names.ability_term(rules.abilities.get(c.grant).num);
        let key = if c.inside {
            "effect.cover_inside"
        } else {
            "effect.cover"
        };
        parts.push(texts.get(key, &Args::new().term("ability", ability)));
    }
    if let Some(curses) = &def.siege_curses {
        let percent: u32 = curses.curses.iter().map(|c| c.percent).sum();
        let args = Args::new().count("n", percent);
        parts.push(texts.get("effect.siege_curses", &args));
    }
    if parts.is_empty() {
        return String::new();
    }
    let args = Args::new().text(
        "effects",
        parts.join(&texts.get("effect.sep", &Args::new())),
    );
    let line = texts.get("effect.line", &args);
    let mut letters = line.chars();
    letters.next().map_or_else(String::new, |first| {
        first.to_uppercase().chain(letters).collect()
    })
}

/// The help of a building: its flavor, what it does and what it requires, a line each. The text
/// holds the flavor and, on a second line, what no number of the rules says. `for_all` also names the races, which goes without saying in a city that can build it.
pub(crate) fn text(
    rules: &Rules,
    names: &Names,
    texts: &Texts,
    building: BuildingId,
    help: &str,
    for_all: bool,
) -> String {
    let (flavor, special) = help.split_once('\n').unwrap_or((help, ""));
    let does = [effects(rules, names, texts, building), special.to_string()];
    let does: Vec<String> = does.into_iter().filter(|s| !s.is_empty()).collect();
    [
        flavor.to_string(),
        does.join(" "),
        requirements(rules, names, texts, building, for_all),
    ]
    .into_iter()
    .filter(|line| !line.is_empty())
    .collect::<Vec<_>>()
    .join("\n")
}
