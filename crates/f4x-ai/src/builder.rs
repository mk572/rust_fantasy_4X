//! What a city with nothing in hand builds next (`docs/design.md`).

use crate::lever::Levered;
use crate::rank::Rank;
use f4x_core::city::autobuild::{garrison_minimum, BuildPlan, Focus, Mix};
use f4x_core::city::production::ProductionItem;
use f4x_core::player::view::PlayerView;
use f4x_def::half_int::HalfInt;
use f4x_def::rules::{BuildingId, UnitDef, UnitId};

#[derive(Clone, Copy)]
pub struct Need {
    pub net_gold: HalfInt,
    pub rival_near: bool,
    pub garrison_cap: u32,
    pub weak: bool,
    pub settler_first: bool,
    pub spare_food: HalfInt,
}

pub fn spare_food(view: &PlayerView) -> HalfInt {
    view.budget().food_surplus - view.food_of(&view.my_units()) + view.farming_headroom()
}

pub fn is_open(item: Option<ProductionItem>) -> bool {
    matches!(
        item,
        None | Some(ProductionItem::Housing | ProductionItem::TradeGoods)
    )
}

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

fn recruit_efficiency(rules: &f4x_def::rules::Rules, d: &UnitDef) -> Option<f32> {
    let cost = f4x_core::city::autobuild::lifetime_cost(d, rules);
    rules.combat_rating(d, 0).map(|r| r / cost)
}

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

fn listed_buildings(view: &PlayerView, city: hecs::Entity, need: Need) -> Vec<BuildingId> {
    let rules = &view.content().rules;
    let place = |b: BuildingId| rules.buildings.get(b).autobuild_rank.unwrap_or(u32::MAX);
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

/// The known technologies that make the soldiers of the realm better.
fn arms_reforms(view: &PlayerView) -> usize {
    let spells = &view.content().rules.spells;
    let known = view.wizard().map(|w| w.known()).unwrap_or_default();
    known
        .into_iter()
        .map(|s| spells.get(s))
        .filter(|d| d.reform)
        .filter(|d| {
            let arms = |r: &f4x_def::rules::effects::EffectRule| {
                r.target == f4x_def::rules::effects::TargetSel::AllOwnUnits
            };
            !d.trained.is_empty() || d.effects.iter().any(arms)
        })
        .count()
}

fn first_gain(view: &PlayerView) -> f32 {
    let levers = view.levers().building;
    levers.first_gain * (1.0 + levers.arms_reform * arms_reforms(view) as f32)
}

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
    if units_ok && (defenders < minimum || need.weak) {
        if let Some(u) = best_garrison_soldier(view, &pool) {
            return ProductionItem::Unit(u);
        }
    }

    if need.settler_first && units_ok && plan.settlers && eco.figures >= plan.min_settler_pop {
        if let Some(u) = cheapest_settler(view, city) {
            return ProductionItem::Unit(u);
        }
    }

    let plan_of_buildings = if buildings_ok {
        crate::build_order::plan(view, city, need.net_gold)
    } else {
        Vec::new()
    };
    let first = plan_of_buildings.first().copied();
    let build = |p: crate::build_order::Planned| ProductionItem::Building(p.building);

    if units_ok && plan.settlers && eco.figures >= plan.min_settler_pop {
        if let Some(u) = cheapest_settler(view, city) {
            return ProductionItem::Unit(u);
        }
    }

    if let Some(p) = first.filter(|p| p.gain >= first_gain(view)) {
        return build(p);
    }

    if let Some(item) = military(view, city, plan, need) {
        return item;
    }

    if let Some(p) = first {
        return build(p);
    }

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

    if eco.figures < eco.max_size {
        ProductionItem::Housing
    } else {
        ProductionItem::TradeGoods
    }
}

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

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, plant_forest, spawn, COAST_CITY, P0};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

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
        let content = game(COAST_CITY, 8).content().clone();
        let rules = &content.rules;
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
                    weak: false,
                    settler_first: false,
                    spare_food: spare,
                },
                0,
            )
        };
        let ProductionItem::Unit(fed) = pick(HalfInt::from_int(10)) else {
            return Err("a soldier was expected with food to spare".into());
        };
        assert!(view.content().rules.units.get(fed).upkeep.food > HalfInt::ZERO);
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
            weak: false,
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
    fn a_garrisoned_city_builds_the_first_building_of_its_plan() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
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
                weak: false,
                settler_first: false,
                spare_food: HalfInt::from_int(10),
            },
            4,
        );
        let ProductionItem::Building(b) = item else {
            return Err(format!("a building was expected: {item:?}").into());
        };
        let first = crate::build_order::plan(&view, city, HalfInt::from_int(5));
        assert_eq!(Some(b), first.first().map(|p| p.building));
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
            weak: false,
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
}
