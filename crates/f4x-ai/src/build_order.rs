//! In what order a city's buildings bring the most (`docs/ai-design.md` section 5).
//!
//! A plan is a list of buildings. Each one costs production, and once it stands the city makes more of
//! something every turn: worth that much for each turn left of the horizon. More production brings the
//! rest of the plan sooner. What a building gives is asked of the game (`city_economy_with_building`), so
//! a building of a mod counts for all it does.

use crate::lever::Levered;
use crate::rank::Rank;
use f4x_core::city::economy::{CityEconomy, Population};
use f4x_core::city::production::ProductionItem;
use f4x_core::player::view::PlayerView;
use f4x_def::half_int::HalfInt;
use f4x_def::rules::BuildingId;

/// What a city makes more of each turn.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Gain {
    /// Gold, food, mana and research, one worth as much as the other.
    output: f32,
    production: f32,
    /// The part of `output` that is gold.
    gold: f32,
}

#[derive(Debug, Clone, PartialEq)]
struct Step {
    building: BuildingId,
    cost: f32,
    gain: Gain,
}

/// A building of the plan and what it brings for each production it costs, with what it needs first.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Planned {
    pub building: BuildingId,
    pub gain: f32,
}

#[derive(Debug, Clone, Copy)]
struct Prospect {
    /// The production of the city now.
    production: f32,
    /// The turns looked ahead.
    horizon: f32,
    /// What a production is worth when there is nothing left to build.
    spare: f32,
}

impl Prospect {
    /// What the plan brings within the horizon.
    fn worth(&self, steps: &[Step]) -> f32 {
        let mut left = self.horizon;
        let mut production = self.production;
        let mut worth = 0.0;
        for step in steps {
            let turns = step.cost / production.max(0.5);
            if turns >= left {
                // What is not finished brings nothing, and its production is not spare.
                return worth;
            }
            left -= turns;
            worth += step.gain.output * left;
            production += step.gain.production;
        }
        worth + production * left * self.spare
    }
}

/// The citizens a city has on average within the horizon.
fn citizens(e: &CityEconomy, horizon: f32) -> f32 {
    let now = e.figures as f32;
    let room = (e.max_size as f32 - now).max(0.0);
    let people = |figures, tens| Population { figures, tens }.people() as f32;
    let a_turn = e.growth_tens as f32 * people(0, 1) / people(1, 0);
    if a_turn <= 0.0 || room <= 0.0 {
        return now;
    }
    let full_after = room / a_turn;
    if full_after >= horizon {
        now + a_turn * horizon / 2.0
    } else {
        now + room * (1.0 - full_after / (2.0 * horizon))
    }
}

fn gain(now: &CityEconomy, then: &CityEconomy, horizon: f32) -> Gain {
    let more = |of: fn(&CityEconomy) -> HalfInt| (of(then) - of(now)).as_f32();
    let gold = more(|e| e.gold) - more(|e| e.gold_upkeep);
    let citizen = (now.production + now.gold).as_f32() / now.figures.max(1) as f32;
    let grown = (citizens(then, horizon) - citizens(now, horizon)) * citizen;
    let research = (then.research - now.research) as f32;
    Gain {
        output: gold + more(|e| e.food) + more(|e| e.mana) + research + grown,
        production: more(|e| e.production),
        gold,
    }
}

/// The buildings `building` still needs, the first to build first, and itself.
fn with_needs(view: &PlayerView, building: BuildingId, built: &[BuildingId]) -> Vec<BuildingId> {
    fn add(view: &PlayerView, b: BuildingId, built: &[BuildingId], list: &mut Vec<BuildingId>) {
        if built.contains(&b) || list.contains(&b) {
            return;
        }
        for &need in &view.content().rules.buildings.get(b).requires {
            add(view, need, built, list);
        }
        if !list.contains(&b) {
            list.push(b);
        }
    }
    let mut list = Vec::new();
    add(view, building, built, &mut list);
    list
}

/// The buildings worth their production, in the order that brings the most.
pub fn plan(view: &PlayerView, city: hecs::Entity, net_gold: HalfInt) -> Vec<Planned> {
    let Some(now) = view.city_economy_idle(city).filter(|e| e.figures > 0) else {
        return Vec::new();
    };
    let levers = view.levers().building;
    let prospect = Prospect {
        production: now.production.as_f32(),
        horizon: levers.horizon,
        spare: levers.spare_production,
    };
    let built = view.city_buildings(city);
    let open: Vec<Vec<BuildingId>> = view
        .content()
        .rules
        .buildings
        .iter()
        .filter(|(b, _)| !built.contains(b))
        .map(|(b, _)| with_needs(view, b, &built))
        .filter(|list| {
            let items: Vec<ProductionItem> =
                list.iter().map(|&b| ProductionItem::Building(b)).collect();
            view.valid_queue(city, &items).len() == items.len()
        })
        .collect();
    let steps: Vec<Step> = open
        .iter()
        .filter_map(|list| list.last())
        .filter_map(|&building| {
            let then = view.city_economy_with_building(city, building)?;
            Some(Step {
                building,
                cost: (view.item_cost(city, ProductionItem::Building(building)) as f32).max(1.0),
                gain: gain(&now, &then, prospect.horizon),
            })
        })
        .collect();
    let packages: Vec<Vec<Step>> = open
        .iter()
        .map(|list| {
            let step = |b: &BuildingId| steps.iter().find(|s| s.building == *b).cloned();
            list.iter().filter_map(step).collect()
        })
        .collect();
    let needs = |b: BuildingId| &view.content().rules.buildings.get(b).requires[..];
    order(&prospect, &packages, net_gold.as_f32(), needs)
}

fn order<'a>(
    prospect: &Prospect,
    packages: &[Vec<Step>],
    mut net_gold: f32,
    needs: impl Fn(BuildingId) -> &'a [BuildingId],
) -> Vec<Planned> {
    let mut chosen: Vec<Step> = Vec::new();
    let mut gains: Vec<Planned> = Vec::new();
    let mut worth = prospect.worth(&chosen);
    loop {
        let mut best: Option<(f32, f32, Vec<Step>, Vec<Step>)> = None;
        for package in packages {
            let fresh: Vec<Step> = package
                .iter()
                .filter(|s| !chosen.iter().any(|c| c.building == s.building))
                .cloned()
                .collect();
            let gold: f32 = fresh.iter().map(|s| s.gain.gold).sum();
            if fresh.is_empty() || (gold < 0.0 && net_gold + gold < 0.0) {
                continue;
            }
            let cost: f32 = fresh.iter().map(|s| s.cost).sum();
            let last: Vec<Step> = chosen.iter().chain(&fresh).cloned().collect();
            let first: Vec<Step> = fresh.iter().chain(&chosen).cloned().collect();
            let (at_end, at_start) = (prospect.worth(&last), prospect.worth(&first));
            // What it needs may be in the plan already, and then it cannot go before it.
            let free = fresh.iter().all(|s| {
                needs(s.building)
                    .iter()
                    .all(|n| !chosen.iter().any(|c| c.building == *n))
            });
            let (total, with) = if free && at_start > at_end {
                (at_start, first)
            } else {
                (at_end, last)
            };
            let each = (total - worth) / cost;
            if total > worth && best.as_ref().is_none_or(|b| each.rank_cmp(&b.0).is_gt()) {
                best = Some((each, total, with, fresh));
            }
        }
        let Some((each, total, with, fresh)) = best else {
            break;
        };
        net_gold += fresh.iter().map(|s| s.gain.gold).sum::<f32>();
        gains.extend(fresh.iter().map(|s| Planned {
            building: s.building,
            gain: each,
        }));
        chosen = with;
        worth = total;
    }
    swap_to_the_best(prospect, &mut chosen, needs);
    chosen
        .iter()
        .filter_map(|s| gains.iter().find(|p| p.building == s.building).copied())
        .collect()
}

/// Neighbours change places as long as that brings more.
fn swap_to_the_best<'a>(
    prospect: &Prospect,
    steps: &mut [Step],
    needs: impl Fn(BuildingId) -> &'a [BuildingId],
) {
    let mut worth = prospect.worth(steps);
    for _ in 0..steps.len() {
        let mut swapped = false;
        for i in 1..steps.len() {
            if needs(steps[i].building).contains(&steps[i - 1].building) {
                continue;
            }
            steps.swap(i - 1, i);
            let other = prospect.worth(steps);
            if other > worth {
                worth = other;
                swapped = true;
            } else {
                steps.swap(i - 1, i);
            }
        }
        if !swapped {
            break;
        }
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, COAST_CITY, P0};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn city_of(w: &f4x_master::Game) -> Result<hecs::Entity, &'static str> {
        w.economy()
            .city_at(at(COAST_CITY.0, COAST_CITY.1))
            .ok_or("a city on the coast")
    }

    fn step(view: &PlayerView, city: hecs::Entity, b: BuildingId, horizon: f32) -> Option<Step> {
        Some(Step {
            building: b,
            cost: view.item_cost(city, ProductionItem::Building(b)) as f32,
            gain: gain(
                &view.city_economy_idle(city)?,
                &view.city_economy_with_building(city, b)?,
                horizon,
            ),
        })
    }

    #[test]
    fn a_plan_can_be_built_in_its_order_and_no_swap_of_neighbours_brings_more() -> TestResult {
        let w = game(COAST_CITY, 8 /* high_men */);
        let city = city_of(&w)?;
        let view = PlayerView::new(&w, P0);
        let plan = plan(&view, city, HalfInt::from_int(10));
        assert!(plan.len() > 1, "{plan:?}");
        let items: Vec<_> = plan
            .iter()
            .map(|p| ProductionItem::Building(p.building))
            .collect();
        assert_eq!(view.valid_queue(city, &items), items);

        let levers = view.levers().building;
        let prospect = Prospect {
            production: view
                .city_economy_idle(city)
                .ok_or("no economy")?
                .production
                .as_f32(),
            horizon: levers.horizon,
            spare: levers.spare_production,
        };
        let steps: Vec<Step> = plan
            .iter()
            .filter_map(|p| step(&view, city, p.building, levers.horizon))
            .collect();
        let worth = prospect.worth(&steps);
        assert!(worth > prospect.worth(&[]), "the plan brings nothing");
        for i in 1..steps.len() {
            let mut other = items.clone();
            other.swap(i - 1, i);
            if view.valid_queue(city, &other) == other {
                let mut swapped = steps.clone();
                swapped.swap(i - 1, i);
                assert!(prospect.worth(&swapped) <= worth, "{i}: {steps:?}");
            }
        }
        Ok(())
    }

    #[test]
    fn a_wizard_without_income_plans_no_building_that_costs_more_gold_than_it_brings() -> TestResult
    {
        let w = game(COAST_CITY, 8 /* high_men */);
        let city = city_of(&w)?;
        let view = PlayerView::new(&w, P0);
        let mut gold = 0.0;
        for p in plan(&view, city, HalfInt::ZERO) {
            let step = step(&view, city, p.building, view.levers().building.horizon);
            gold += step.ok_or("no economy")?.gain.gold;
        }
        assert!(gold >= 0.0, "{gold}");
        Ok(())
    }
}
