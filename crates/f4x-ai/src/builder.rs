//! What a city builds next, chosen by the AI (`docs/design.md`, the rule for a finished item).
//!
//! A finished item leaves the city with nothing in hand. At the start of its turn the AI looks at
//! the cities with nothing, Housing or Trade Goods (never at a standing order) and picks the next
//! item here: the garrison first, then the basics (gold, production, food), then settlers, then
//! (in a military city) the way to the race's strongest unit, then the specialty of the city's
//! special tiles, then what the plan of the city asks for. The plan is the AI's own (`economy::plan_for`); the
//! auto-builder of the core is a helper for the human player and the AI does not use it.
//!
//! Engineers and ships are not chosen here: their own modules order them (`road`, `naval`), so
//! that nothing builds them as a side effect of ranking units.

use crate::lever::Levered;
use crate::rank::Rank;
use f4x_core::city::autobuild::{garrison_minimum, BuildPlan, Focus, Mix};
use f4x_core::city::production::ProductionItem;
use f4x_core::player::view::PlayerView;
use f4x_def::half_int::HalfInt;
use f4x_def::rules::effects::Effect;
use f4x_def::rules::{BuildingId, ModOp, Stat, UnitDef, UnitId};

/// What the city needs to know besides its plan.
#[derive(Clone, Copy)]
pub struct Need {
    /// The treasury's net gold per turn.
    pub net_gold: HalfInt,
    /// A rival wizard's city is near.
    pub rival_near: bool,
    /// The most soldiers the garrison floor asks of the city: while the wizard builds up and no enemy
    /// is near, the soldiers `garrison::wanted_share` gives it, rounded up (`u32::MAX` otherwise).
    pub garrison_cap: u32,
    /// The wizard holds one city: its second city comes before the basics (the opening of a 4X game).
    pub settler_first: bool,
    /// The food the empire has left once the units it has and the units it has in production
    /// are fed: a unit that eats more than this is not started (it would be let go at the turn
    /// change).
    pub spare_food: HalfInt,
}

/// The food the empire has left over once the units it has are fed (negative when they starve),
/// counting what its cities would grow with half of their workers in the fields: the balance of
/// farmers puts people there as the army needs them, so a surplus of nothing is not yet a want.
pub fn spare_food(view: &PlayerView) -> HalfInt {
    view.budget().food_surplus - view.food_of(&view.my_units()) + view.farming_headroom()
}

/// Whether production in this city is for the AI to decide at the start of its turn: nothing in
/// hand, Housing or Trade Goods. A standing order is left alone.
pub fn is_open(item: Option<ProductionItem>) -> bool {
    matches!(
        item,
        None | Some(ProductionItem::Housing | ProductionItem::TradeGoods)
    )
}

/// What the building adds to the stats: a flat value as it is, a percentage as a tenth of it (half
/// as much again on a city's gold is worth about five points).
fn effect_total(view: &PlayerView, b: BuildingId, wanted: &[Stat]) -> f32 {
    view.content()
        .rules
        .buildings
        .get(b)
        .effects
        .iter()
        .filter_map(|r| match r.effect {
            Effect::Modify {
                stat,
                op: ModOp::Add,
                value,
                ..
            } if wanted.contains(&stat) => Some(value.as_f32()),
            Effect::Modify {
                stat,
                op: ModOp::Percent,
                value,
                ..
            } if wanted.contains(&stat) => {
                Some(value.as_f32() / view.levers().building.percent_per_point)
            }
            _ => None,
        })
        .sum()
}

/// The best building of those the city may start that adds one of the stats, by what it adds for
/// the price; buildings the treasury cannot carry are left out. When none can be started yet, the
/// building it waits for (a marketplace asks for a builders hall) is the one to build.
fn best_adding(
    view: &PlayerView,
    city: hecs::Entity,
    need: Need,
    stats: &[Stat],
) -> Option<BuildingId> {
    let rules = &view.content().rules;
    let affordable =
        |d: &f4x_def::rules::BuildingDef| need.net_gold >= HalfInt::from_int(d.upkeep_gold as i32);
    let startable = |b: BuildingId| view.can_build(city, ProductionItem::Building(b)).is_ok();
    let gain_per_cost = |b: BuildingId, cost: u32| {
        let gain = effect_total(view, b, stats);
        (gain > 0.0).then(|| gain / (cost.max(1) as f32).sqrt())
    };
    let best = |v: Vec<(BuildingId, f32)>| {
        v.into_iter()
            .max_by(|a, b| a.1.rank_cmp(&b.1).then(b.0.cmp(&a.0)))
            .map(|(b, _)| b)
    };
    let direct: Vec<(BuildingId, f32)> = rules
        .buildings
        .iter()
        .filter(|&(b, d)| affordable(d) && startable(b))
        .filter_map(|(b, d)| gain_per_cost(b, d.cost).map(|g| (b, g)))
        .collect();
    if let Some(b) = best(direct) {
        return Some(b);
    }
    // Nothing to start that adds the stat: what is missing for one that does.
    let opening: Vec<(BuildingId, f32)> = rules
        .buildings
        .iter()
        .filter(|&(b, d)| affordable(d) && !startable(b))
        .filter_map(|(b, d)| {
            let own = gain_per_cost(b, d.cost)?;
            Some(
                d.requires
                    .iter()
                    .copied()
                    .filter(|&r| startable(r) && affordable(rules.buildings.get(r)))
                    .map(move |r| (r, own)),
            )
        })
        .flatten()
        .collect();
    best(opening)
}

/// Whether the empire has the food to keep a unit of this kind (`Need::spare_food`).
fn fed(d: &UnitDef, need: Need) -> bool {
    d.upkeep.food <= need.spare_food
}

fn soldiers(view: &PlayerView, city: hecs::Entity, need: Need) -> Vec<UnitId> {
    view.content()
        .rules
        .units
        .iter()
        .filter(|&(_, d)| d.is_fighter() && fed(d, need))
        .map(|(u, _)| u)
        .filter(|&u| view.can_build(city, ProductionItem::Unit(u)).is_ok())
        .collect()
}

/// The soldier that is best for the price: `strength / sqrt(cost over its life)`. An elite army
/// takes the dear ones (a tenth power of the cost only).
fn best_soldier(view: &PlayerView, pool: &[UnitId], elite: bool, walks: bool) -> Option<UnitId> {
    let rules = &view.content().rules;
    pool.iter()
        .copied()
        .map(|u| {
            let d = rules.units.get(u);
            (
                u,
                f4x_core::city::autobuild::soldier_value(d, rules, walks, elite),
            )
        })
        .max_by(|a, b| a.1.rank_cmp(&b.1).then(b.0.cmp(&a.0)))
        .map(|(u, _)| u)
}

/// What a recruit of this kind is worth in a fight for what it costs to keep (task 730): its
/// combat rating at the first level (measured, or estimated for a mod's unit, task 899) over its
/// lifetime cost (`autobuild::lifetime_cost`: the base cost and `upkeep_turns` turns of upkeep,
/// gold, food and mana counting alike; the cost `unit_efficiency.ron` records, worked out here so
/// that a unit with no row has one). Not the file's `per_100`, which averages the levels: a
/// garrison unit is built as a recruit and fights little. `None` for a unit with no rating.
fn recruit_efficiency(rules: &f4x_def::rules::Rules, d: &UnitDef) -> Option<f32> {
    let cost = f4x_core::city::autobuild::lifetime_cost(d, rules);
    rules.combat_rating(d, 0).map(|r| r / cost)
}

/// The unit a garrison is built from: the most efficient of the normal units the city may build
/// (a creature of the fantastic kind keeps no order and costs mana: not for a garrison), the one
/// with the most strength for the resources it eats. Falls back to [`best_soldier`] when the pool
/// has no rated normal unit.
fn best_garrison_soldier(view: &PlayerView, pool: &[UnitId]) -> Option<UnitId> {
    let rules = &view.content().rules;
    pool.iter()
        .copied()
        .filter_map(|u| {
            let d = rules.units.get(u);
            (d.kind == f4x_def::rules::UnitKind::Normal)
                .then(|| recruit_efficiency(rules, d))
                .flatten()
                .map(|e| (u, e))
        })
        .max_by(|a, b| a.1.rank_cmp(&b.1).then(b.0.cmp(&a.0)))
        .map(|(u, _)| u)
        .or_else(|| best_soldier(view, pool, false, false))
}

/// The cheapest settlers the city may build. They are not held to the food rule of the soldiers:
/// they leave to found a city (`plan_for` builds them only with food to spare).
fn cheapest_settler(view: &PlayerView, city: hecs::Entity) -> Option<UnitId> {
    let rules = &view.content().rules;
    rules
        .units
        .iter()
        .filter(|(_, d)| d.is_settler())
        .filter(|&(u, _)| view.can_build(city, ProductionItem::Unit(u)).is_ok())
        .min_by_key(|&(u, d)| (d.cost, u))
        .map(|(u, _)| u)
}

/// The buildings the city may start and the treasury carries, in the order of the rules'
/// `autobuild_order` (those not listed after, in the order of the content).
fn listed_buildings(view: &PlayerView, city: hecs::Entity, need: Need) -> Vec<BuildingId> {
    let rules = &view.content().rules;
    let order = &rules.config.autobuild_order;
    let place = |b: BuildingId| order.iter().position(|&o| o == b).unwrap_or(usize::MAX);
    let mut v: Vec<BuildingId> = rules
        .buildings
        .iter()
        .filter(|&(_, d)| need.net_gold >= HalfInt::from_int(d.upkeep_gold as i32))
        .map(|(b, _)| b)
        .filter(|&b| view.can_build(city, ProductionItem::Building(b)).is_ok())
        .collect();
    v.sort_by_key(|&b| (place(b), b));
    v
}

/// What the rivers of a city are worth to its choice of food buildings: nothing below
/// `rivers_min` squares.
fn river_worth(view: &PlayerView, rivers: u32) -> f32 {
    if rivers >= view.levers().building.rivers_min {
        rivers as f32 * view.levers().shared.river_worth
    } else {
        0.0
    }
}

/// Land that gives production (forests, hills, mountains, desert) is a specialty only when there
/// is a good deal of it: a point of worth for each `land_production_per_point` percent, and
/// nothing below `land_production_min`.
fn terrain_production_worth(view: &PlayerView, percent: f32) -> f32 {
    if percent >= view.levers().building.land_production_min {
        percent / view.levers().building.land_production_per_point
    } else {
        0.0
    }
}

/// What the special tiles of a city make worth building, the strongest first: gold and mana from
/// ore and gems (gold and mana buildings, and the miners guild), wild game (food buildings), coal
/// and iron (production buildings and the miners guild), nightshade (the buildings that let a
/// city use it). `None` when the city has no special tile or has built what there is to build.
fn specialty(view: &PlayerView, city: hecs::Entity, need: Need) -> Option<BuildingId> {
    let sp = view.city_specials(city)?;
    let startable = |b: BuildingId| {
        view.can_build(city, ProductionItem::Building(b)).is_ok()
            && need.net_gold
                >= HalfInt::from_int(view.content().rules.buildings.get(b).upkeep_gold as i32)
    };
    // The Miners' Guild adds to what the ores and gems of the city's area give.
    let guild = BuildingId::new(view.content().rules.config.targets.miners_guild);
    let miners = startable(guild).then_some(guild);
    let nightshade = || {
        view.content()
            .rules
            .config
            .spell_effects
            .nightshade_buildings
            .iter()
            .map(|&n| BuildingId::new(n))
            .filter(|&b| startable(b))
            .min_by_key(|&b| (view.content().rules.buildings.get(b).cost, b))
    };
    // The worth of each special, in points: a point of gold or mana, a food, some percent off the
    // unit cost, some points a nightshade plant (the levers).
    let levers = view.levers().building;
    let mut wants: Vec<(f32, Option<BuildingId>)> = vec![
        (
            sp.gold,
            best_adding(view, city, need, &[Stat::CityGold]).or(miners),
        ),
        (
            sp.mana,
            best_adding(view, city, need, &[Stat::CityMana]).or(miners),
        ),
        (
            sp.food + river_worth(view, sp.rivers),
            best_adding(
                view,
                city,
                need,
                &[Stat::CityFood, Stat::CityFoodFlat, Stat::FarmerFood],
            ),
        ),
        (
            sp.unit_cost_percent / levers.unit_cost_per_point
                + terrain_production_worth(view, sp.terrain_production),
            best_adding(view, city, need, &[Stat::CityProduction]).or(miners),
        ),
        (sp.nightshade as f32 * levers.nightshade_worth, nightshade()),
    ];
    wants.retain(|&(worth, b)| worth > 0.0 && b.is_some());
    wants.sort_by(|a, b| b.0.rank_cmp(&a.0));
    wants.first().and_then(|&(_, b)| b)
}

/// What the city builds next. `defenders` is the number of soldiers standing in it.
pub fn next_item(
    view: &PlayerView,
    city: hecs::Entity,
    plan: &BuildPlan,
    need: Need,
    defenders: u32,
) -> ProductionItem {
    let eco = view.city_economy(city).unwrap_or_default();
    let units_ok = plan.mix != Mix::Buildings;
    let buildings_ok = plan.mix != Mix::Units;
    let pool = soldiers(view, city, need);

    // 1. The garrison.
    let mut minimum = garrison_minimum(&view.content().rules, eco.figures).min(need.garrison_cap);
    if minimum > 0 {
        let levers = view.levers().building;
        minimum += u32::from(need.rival_near) * levers.rival_guards;
        match (plan.primary, plan.secondary) {
            (Focus::Defense, _) => minimum += levers.defense_guards,
            (_, Some(Focus::Defense)) => minimum += levers.defense_second_guards,
            _ => {}
        }
    }
    if units_ok && defenders < minimum {
        if let Some(u) = best_garrison_soldier(view, &pool) {
            return ProductionItem::Unit(u);
        }
    }

    // 1b. The opening: a wizard with one city builds its first settler before anything else.
    if need.settler_first && units_ok && plan.settlers && eco.figures >= plan.min_settler_pop {
        if let Some(u) = cheapest_settler(view, city) {
            return ProductionItem::Unit(u);
        }
    }

    // 2. Unrest.
    if eco.rebels > 0 {
        if let Some(b) = best_adding_unrest(view, city, need) {
            return ProductionItem::Building(b);
        }
    }

    // 3. The basics, before anything the plan wants: gold when the treasury runs short, then
    // production, food where the city is stuck, and gold again.
    if buildings_ok {
        if need.net_gold < HalfInt::from_int(view.levers().building.gold_floor) {
            if let Some(b) = best_adding(view, city, need, &[Stat::CityGold]) {
                return ProductionItem::Building(b);
            }
        }
        let stuck = eco.food <= HalfInt::ZERO || eco.figures + 1 >= eco.max_size;
        let basics: [(&[Stat], bool); 3] = [
            (
                &[Stat::CityFood, Stat::CityFoodFlat, Stat::FarmerFood],
                stuck,
            ),
            (&[Stat::CityProduction], true),
            (
                &[Stat::CityGold],
                need.net_gold < HalfInt::from_int(view.levers().building.rich_enough),
            ),
        ];
        for (stats, wanted) in basics {
            if wanted {
                if let Some(b) = best_adding(view, city, need, stats) {
                    return ProductionItem::Building(b);
                }
            }
        }
    }

    // 4. Settlers, where the plan lets this city build them.
    if units_ok && plan.settlers && eco.figures >= plan.min_settler_pop {
        if let Some(u) = cheapest_settler(view, city) {
            return ProductionItem::Unit(u);
        }
    }

    // 4a. A military city aims at the strongest unit of its race: the buildings it needs, then it.
    if let Some(item) = military(view, city, plan, need) {
        return item;
    }

    // 4b. The specialty: a city with special tiles builds what makes more of them.
    if buildings_ok {
        if let Some(b) = specialty(view, city, need) {
            return ProductionItem::Building(b);
        }
    }

    // 5. What the plan asks for: soldiers when the army is short, buildings otherwise.
    let building = buildings_ok
        .then(|| listed_buildings(view, city, need).first().copied())
        .flatten()
        .map(ProductionItem::Building);
    let unit = units_ok
        .then(|| best_soldier(view, &pool, plan.elite_units, true))
        .flatten()
        .map(ProductionItem::Unit);
    let pick = match plan.mix {
        Mix::Units => unit.or(building),
        Mix::Buildings | Mix::Both => building.or(unit),
    };
    if let Some(item) = pick {
        return item;
    }

    // 6. Nothing left: housing where the city can still grow, else trade goods.
    if eco.figures < eco.max_size {
        ProductionItem::Housing
    } else {
        ProductionItem::TradeGoods
    }
}

/// What a military city (a plan whose first focus is Offense: the wizard's objective gives it a
/// share of its cities, and a rival's city near gives it one too) builds toward the strongest unit
/// its race can have (`forge::step`): the cheapest missing building on the way that the treasury
/// can carry, then the unit, unless the plan allows only buildings.
fn military(
    view: &PlayerView,
    city: hecs::Entity,
    plan: &BuildPlan,
    need: Need,
) -> Option<ProductionItem> {
    if plan.primary != Focus::Offense {
        return None;
    }
    match crate::forge::step(view, city) {
        crate::forge::Step::Ready(u)
            if plan.mix != Mix::Buildings && fed(view.content().rules.units.get(u), need) =>
        {
            Some(ProductionItem::Unit(u))
        }
        crate::forge::Step::Build(b)
            if need.net_gold
                >= HalfInt::from_int(view.content().rules.buildings.get(b).upkeep_gold as i32) =>
        {
            Some(ProductionItem::Building(b))
        }
        _ => None,
    }
}

/// A building that lowers unrest, the cheapest of those the city may start.
fn best_adding_unrest(view: &PlayerView, city: hecs::Entity, need: Need) -> Option<BuildingId> {
    let rules = &view.content().rules;
    rules
        .buildings
        .iter()
        .filter(|&(_, d)| need.net_gold >= HalfInt::from_int(d.upkeep_gold as i32))
        .filter(|&(b, _)| view.can_build(city, ProductionItem::Building(b)).is_ok())
        .filter(|&(b, _)| {
            rules.buildings.get(b).effects.iter().any(|r| {
                matches!(r.effect, Effect::Modify { stat: Stat::CityUnrest, value, .. } if value < HalfInt::ZERO)
            })
        })
        .min_by_key(|&(b, d)| (d.cost, b))
        .map(|(b, _)| b)
}

#[cfg(test)]
#[allow(clippy::disallowed_types)] // a test builds the world, then plays through a seat (task 906)
mod tests {
    use super::*;
    use crate::testworld::{at, game, plant_forest, spawn, COAST_CITY, P0};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// The buildings the builder has no reason of its own to choose, and why (class 7 of
    /// `docs/f4x-ai-test-design.md`). Each is built only when the list of the buildings a city may
    /// start comes to it (`listed_buildings`: the autobuild order, then the rest by number).
    const BY_THE_LIST_ONLY: &[(u16, &str)] = &[(
        7, /* war_college */
        "no stat the builder asks for, no unit needs it, not in the autobuild order",
    )];

    /// Every building has a place in what the builder chooses: it is in the autobuild order, adds to a
    /// stat the builder asks for (gold, mana, food, production), lowers unrest, or is a step to a unit
    /// (`forge`); or it is named as one the builder takes only from the list.
    #[test]
    fn every_building_has_a_place_in_the_builder_or_is_named() {
        let rules = &f4x_def::testdir::shipped().rules;
        let order = &rules.config.autobuild_order;
        let asked = [
            Stat::CityGold,
            Stat::CityMana,
            Stat::CityFood,
            Stat::CityFoodFlat,
            Stat::FarmerFood,
            Stat::CityProduction,
        ];
        let mut unplaced: Vec<u16> = Vec::new();
        for (b, d) in rules.buildings.iter() {
            let adds = d.effects.iter().any(|r| {
                matches!(r.effect, Effect::Modify { stat, value, .. }
                    if asked.contains(&stat) && value > HalfInt::ZERO)
            });
            let unrest = d.effects.iter().any(|r| {
                matches!(r.effect, Effect::Modify { stat: Stat::CityUnrest, value, .. }
                    if value < HalfInt::ZERO)
            });
            let a_step = rules.units.iter().any(|(_, u)| u.requires.contains(&b));
            if !order.contains(&b) && !adds && !unrest && !a_step {
                unplaced.push(d.num);
            }
        }
        unplaced.sort_unstable();
        let named: Vec<u16> = BY_THE_LIST_ONLY.iter().map(|&(n, _)| n).collect();
        assert_eq!(unplaced, named, "a building gained or lost its place");
    }

    /// Every unit a city builds or hires is one the army, the settling, the works or the sea has a
    /// use for: a fighter, a settler, a worker (an engineer, a spirit) or a ship.
    #[test]
    fn every_unit_has_a_use_the_ai_knows() {
        let rules = &f4x_def::testdir::shipped().rules;
        let unused: Vec<&str> = rules
            .units
            .iter()
            .filter(|(_, u)| {
                !(u.is_fighter()
                    || u.is_settler()
                    || u.is_worker()
                    || u.movement == f4x_def::rules::MovementType::Sailing)
            })
            .map(|(_, u)| u.id.as_str())
            .collect();
        assert!(unused.is_empty(), "units the AI has no use for: {unused:?}");
    }

    #[test]
    fn only_nothing_housing_and_trade_goods_are_open() {
        let rules = game(COAST_CITY, 8).content().rules.clone();
        let building = rules.buildings.iter().next().map(|(b, _)| b);
        let unit = rules.units.iter().next().map(|(u, _)| u);
        assert!(is_open(None));
        assert!(is_open(Some(ProductionItem::Housing)));
        assert!(is_open(Some(ProductionItem::TradeGoods)));
        assert!(!is_open(building.map(ProductionItem::Building)));
        assert!(!is_open(unit.map(ProductionItem::Unit)));
    }

    #[test]
    fn the_food_to_spare_counts_what_the_workers_could_farm() {
        let w = game(COAST_CITY, 8 /* high_men */);
        let view = PlayerView::new(&w, P0);
        let plain = view.budget().food_surplus - view.food_of(&view.my_units());
        assert!(
            view.farming_headroom() > HalfInt::ZERO,
            "the city has workers"
        );
        assert_eq!(spare_food(&view), plain + view.farming_headroom());
    }

    #[test]
    fn a_city_with_no_food_to_spare_does_not_build_a_soldier_that_eats() -> TestResult {
        let w = game(COAST_CITY, 8 /* high_men */);
        let city = w
            .economy()
            .city_at(at(COAST_CITY.0, COAST_CITY.1))
            .ok_or("a city on the coast")?;
        let view = PlayerView::new(&w, P0);
        let plan = BuildPlan::default();
        let pick = |spare: HalfInt| {
            next_item(
                &view,
                city,
                &plan,
                Need {
                    net_gold: HalfInt::from_int(5),
                    rival_near: false,
                    garrison_cap: u32::MAX,
                    settler_first: false,
                    spare_food: spare,
                },
                0,
            )
        };
        // The city has no defender, so with food to spare its first item is a soldier.
        let ProductionItem::Unit(fed) = pick(HalfInt::from_int(10)) else {
            return Err("a soldier was expected with food to spare".into());
        };
        assert!(view.content().rules.units.get(fed).upkeep.food > HalfInt::ZERO);
        // With none to spare it builds no unit that eats.
        if let ProductionItem::Unit(u) = pick(HalfInt::ZERO) {
            assert_eq!(
                view.content().rules.units.get(u).upkeep.food,
                HalfInt::ZERO,
                "a unit that eats was chosen"
            );
        }
        Ok(())
    }

    #[test]
    fn a_city_with_no_defender_builds_the_most_efficient_normal_unit_it_may() -> TestResult {
        let w = game(COAST_CITY, 8 /* high_men */);
        let city = w
            .economy()
            .city_at(at(COAST_CITY.0, COAST_CITY.1))
            .ok_or("a city on the coast")?;
        let view = PlayerView::new(&w, P0);
        let need = Need {
            net_gold: HalfInt::from_int(5),
            rival_near: false,
            garrison_cap: u32::MAX,
            settler_first: false,
            spare_food: HalfInt::from_int(10),
        };
        let ProductionItem::Unit(chosen) = next_item(&view, city, &BuildPlan::default(), need, 0)
        else {
            return Err("a soldier was expected in a city with no defender".into());
        };
        let rules = &view.content().rules;
        let value = |u: UnitId| recruit_efficiency(rules, rules.units.get(u));
        let best = value(chosen).ok_or("the chosen unit has no efficiency")?;
        assert_eq!(
            rules.units.get(chosen).kind,
            f4x_def::rules::UnitKind::Normal
        );
        for u in soldiers(&view, city, need) {
            if rules.units.get(u).kind == f4x_def::rules::UnitKind::Normal {
                assert!(
                    value(u).is_none_or(|v| v <= best),
                    "{} is more efficient than {}",
                    rules.units.get(u).id,
                    rules.units.get(chosen).id
                );
            }
        }
        Ok(())
    }

    #[test]
    fn a_garrisoned_city_builds_a_basic_building_before_the_rest_of_the_list() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        // A forest, so the Sawmill is open to the city.
        plant_forest(&mut w, at(COAST_CITY.0 - 1, COAST_CITY.1 - 1));
        let city = w
            .economy()
            .city_at(at(COAST_CITY.0, COAST_CITY.1))
            .ok_or("a city on the coast")?;
        spawn(&mut w, P0, at(COAST_CITY.0, COAST_CITY.1), 104, 2);
        let view = PlayerView::new(&w, P0);
        let plan = BuildPlan::default();
        let item = next_item(
            &view,
            city,
            &plan,
            Need {
                net_gold: HalfInt::from_int(5),
                rival_near: false,
                garrison_cap: u32::MAX,
                settler_first: false,
                spare_food: HalfInt::from_int(10),
            },
            4,
        );
        let ProductionItem::Building(b) = item else {
            return Err(format!("a building was expected: {item:?}").into());
        };
        // A basic: it adds gold, production or food (the list of the rules comes after).
        let basics = [
            Stat::CityGold,
            Stat::CityProduction,
            Stat::CityFood,
            Stat::CityFoodFlat,
            Stat::FarmerFood,
        ];
        let rules = &view.content().rules;
        assert!(
            effect_total(&view, b, &basics) > 0.0,
            "{}",
            rules.buildings.get(b).id
        );
        Ok(())
    }

    #[test]
    fn a_city_with_a_gold_tile_specializes_in_what_adds_gold_and_one_without_does_not() -> TestResult
    {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let city = w
            .economy()
            .city_at(at(COAST_CITY.0, COAST_CITY.1))
            .ok_or("a city on the coast")?;
        let need = Need {
            net_gold: HalfInt::from_int(10),
            rival_near: false,
            garrison_cap: u32::MAX,
            settler_first: false,
            spare_food: HalfInt::from_int(10),
        };
        assert_eq!(specialty(&PlayerView::new(&w, P0), city, need), None);
        let gold_ore = w.content().features.id_numbered(10 /* gold_ore */);
        let mut map = w.map().ok_or("the game has a map")?.clone();
        map.plane_mut(f4x_core::map::Plane::Arcanus).set_mineral(
            COAST_CITY.0,
            COAST_CITY.1 + 2,
            gold_ore,
        );
        w.set_map(map);
        let view = PlayerView::new(&w, P0);
        let b = specialty(&view, city, need).ok_or("a gold tile makes a specialty")?;
        let rules = &view.content().rules;
        let adds_gold = |x: BuildingId| effect_total(&view, x, &[Stat::CityGold]) > 0.0;
        let opens_gold = rules
            .buildings
            .iter()
            .any(|(o, d)| d.requires.contains(&b) && adds_gold(o));
        assert!(
            adds_gold(b) || opens_gold || b.num() == rules.config.targets.miners_guild,
            "{}",
            rules.buildings.get(b).id
        );
        Ok(())
    }

    #[test]
    fn a_military_city_builds_toward_the_strongest_unit_and_another_city_does_not() -> TestResult {
        let w = game(COAST_CITY, 8 /* high_men */);
        let city = w
            .economy()
            .city_at(at(COAST_CITY.0, COAST_CITY.1))
            .ok_or("a city on the coast")?;
        let view = PlayerView::new(&w, P0);
        let need = Need {
            net_gold: HalfInt::from_int(10),
            rival_near: false,
            garrison_cap: u32::MAX,
            settler_first: false,
            spare_food: HalfInt::from_int(10),
        };
        let expected = match crate::forge::step(&view, city) {
            crate::forge::Step::Ready(u) => Some(ProductionItem::Unit(u)),
            crate::forge::Step::Build(b) => Some(ProductionItem::Building(b)),
            crate::forge::Step::Wait => None,
        };
        assert!(
            expected.is_some(),
            "a new city has something to build toward the strongest unit of its race"
        );
        let military_plan = BuildPlan {
            primary: Focus::Offense,
            ..BuildPlan::default()
        };
        assert_eq!(military(&view, city, &military_plan, need), expected);
        let other = BuildPlan {
            primary: Focus::Production,
            ..BuildPlan::default()
        };
        assert_eq!(military(&view, city, &other, need), None);
        Ok(())
    }

    /// A city whose area gets the special `change` puts on the map, and what it specializes in.
    fn specialty_after(
        change: impl Fn(&mut f4x_core::map::Grid, u32, u32),
    ) -> Result<(Option<BuildingId>, f4x_master::Game), Box<dyn std::error::Error>> {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let city = w
            .economy()
            .city_at(at(COAST_CITY.0, COAST_CITY.1))
            .ok_or("a city on the coast")?;
        let mut map = w.map().ok_or("the game has a map")?.clone();
        change(
            map.plane_mut(f4x_core::map::Plane::Arcanus),
            COAST_CITY.0,
            COAST_CITY.1,
        );
        w.set_map(map);
        let need = Need {
            net_gold: HalfInt::from_int(10),
            rival_near: false,
            garrison_cap: u32::MAX,
            settler_first: false,
            spare_food: HalfInt::from_int(10),
        };
        let b = specialty(&PlayerView::new(&w, P0), city, need);
        Ok((b, w))
    }

    #[test]
    fn mana_crystals_make_a_city_build_what_adds_mana() -> TestResult {
        let crystal = game(COAST_CITY, 8)
            .content()
            .features
            .id_numbered(17 /* quork_crystal */);
        let (b, w) = specialty_after(|grid, x, y| grid.set_mineral(x, y + 2, crystal))?;
        let b = b.ok_or("a mana tile makes a specialty")?;
        let view = PlayerView::new(&w, P0);
        let rules = &view.content().rules;
        let adds = |x: BuildingId| effect_total(&view, x, &[Stat::CityMana]) > 0.0;
        assert!(
            adds(b)
                || b.num() == rules.config.targets.miners_guild
                || rules
                    .buildings
                    .iter()
                    .any(|(o, d)| d.requires.contains(&b) && adds(o)),
            "{}",
            rules.buildings.get(b).id
        );
        Ok(())
    }

    #[test]
    fn rivers_make_a_city_build_what_adds_food() -> TestResult {
        let (b, w) = specialty_after(|grid, x, y| {
            for dx in 0..crate::testworld::shipped()
                .rules
                .ai_strategy
                .building
                .rivers_min
            {
                grid.set_river(x + dx - 1, y + 1, true);
            }
        })?;
        let b = b.ok_or("rivers make a specialty")?;
        let view = PlayerView::new(&w, P0);
        let rules = &view.content().rules;
        let food = [Stat::CityFood, Stat::CityFoodFlat, Stat::FarmerFood];
        let adds = |x: BuildingId| effect_total(&view, x, &food) > 0.0;
        assert!(
            adds(b)
                || rules
                    .buildings
                    .iter()
                    .any(|(o, d)| d.requires.contains(&b) && adds(o)),
            "{}",
            rules.buildings.get(b).id
        );
        Ok(())
    }
}
