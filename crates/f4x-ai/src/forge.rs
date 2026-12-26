//! Forge cities: a few cities build toward the race's top unit.

use crate::setting::strategy::ForgeLevers;

use crate::lever::Levered;
use f4x_core::city::production::{ProductionError, ProductionItem};
use f4x_core::player::view::PlayerView;
use f4x_def::rules::{BuildingId, UnitId};

use crate::phase::{phase, Phase};

pub(crate) fn active(view: &PlayerView, round: u32) -> bool {
    round >= view.levers().forge.forge_turn && phase(view, round) != Phase::Build
}

fn forge_count(levers: &ForgeLevers, cities: usize, rich: bool) -> usize {
    if rich {
        let least = levers.least_forges;
        (cities / levers.rich_cities_per_forge).clamp(least, levers.most_forges_rich.max(least))
    } else {
        let least = levers.least_forges;
        (cities / levers.cities_per_forge).clamp(least, levers.most_forges.max(least))
    }
}

pub(crate) fn forges(view: &PlayerView, round: u32) -> Vec<hecs::Entity> {
    if !active(view, round) {
        return Vec::new();
    }
    let mut cities: Vec<(u32, hecs::Entity)> = view
        .my_cities()
        .into_iter()
        .filter_map(|(c, _)| {
            let size = view.city_economy(c)?.figures;
            (size > 0).then_some((size, c))
        })
        .collect();
    cities.sort_by_key(|&(size, c)| (std::cmp::Reverse(size), view.serial_of(c)));
    let rich = view.treasury().gold.floor() >= view.levers().forge.forge_rich_gold
        && crate::phase::goal(view) == crate::phase::Goal::Conquest;
    let n = forge_count(&view.levers().forge, cities.len(), rich);
    cities.into_iter().take(n).map(|(_, c)| c).collect()
}

pub(crate) fn chain(view: &PlayerView, unit: UnitId) -> Vec<BuildingId> {
    let rules = &view.content().rules;
    let mut found: Vec<BuildingId> = Vec::new();
    let mut todo: Vec<BuildingId> = rules.units.get(unit).requires.clone();
    while let Some(b) = todo.pop() {
        if found.contains(&b) {
            continue;
        }
        found.push(b);
        todo.extend(rules.buildings.get(b).requires.iter().copied());
    }
    found
}

pub(crate) fn top_unit(view: &PlayerView, city: hecs::Entity) -> Option<UnitId> {
    let rules = &view.content().rules;
    let race = rules.races.get(view.city_race(city)?);
    race.units
        .iter()
        .copied()
        .filter(|&u| view.content().rules.units.get(u).is_fighter())
        .filter(|&u| {
            chain(view, u).into_iter().all(|b| {
                !matches!(
                    view.can_build(city, ProductionItem::Building(b)),
                    Err(ProductionError::WrongRace
                        | ProductionError::NotCoastal
                        | ProductionError::WrongTerrain
                        | ProductionError::TreeClosed)
                )
            })
        })
        .max_by_key(|&u| (rules.units.get(u).cost, u))
}

pub(crate) fn low_tier(view: &PlayerView, unit: hecs::Entity) -> bool {
    let Some(def) = view.unit_def(unit) else {
        return false;
    };
    let rules = &view.content().rules;
    let Some(race) = def.race else {
        return false;
    };
    def.kind.is_normal()
        && rules
            .races
            .get(race)
            .units
            .iter()
            .copied()
            .filter(|&u| view.content().rules.units.get(u).is_fighter())
            .map(|u| rules.units.get(u).cost)
            .max()
            .is_some_and(|top| def.cost * 100 <= view.levers().forge.low_tier_percent * top)
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    Ready(UnitId),
    Build(BuildingId),
    Wait,
}

pub(crate) fn step(view: &PlayerView, city: hecs::Entity) -> Step {
    let Some(unit) = top_unit(view, city) else {
        return Step::Wait;
    };
    if view.can_build(city, ProductionItem::Unit(unit)).is_ok() {
        return Step::Ready(unit);
    }
    let rules = &view.content().rules;
    chain(view, unit)
        .into_iter()
        .filter(|&b| view.can_build(city, ProductionItem::Building(b)).is_ok())
        .min_by_key(|&b| (rules.buildings.get(b).cost, b))
        .map_or(Step::Wait, Step::Build)
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;

    fn levers() -> ForgeLevers {
        f4x_ai::setting::of(crate::testworld::shipped())
            .strategy
            .forge
    }
    use crate::testworld::{game, COAST_CITY, P0};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_young_game_has_no_forge_cities() -> TestResult {
        let w = game(COAST_CITY, 8 /* high_men */);
        assert!(forges(&PlayerView::new(&w, P0), w.round()).is_empty());
        Ok(())
    }

    #[test]
    fn a_city_without_barracks_builds_toward_the_top_unit() -> TestResult {
        let w = game(COAST_CITY, 8 /* high_men */);
        let view = PlayerView::new(&w, P0);
        let (city, _) = view.my_cities()[0];
        let rules = &view.content().rules;
        let top = top_unit(&view, city).ok_or("no top unit")?;
        let cheapest = rules
            .races
            .get(view.city_race(city).ok_or("no race")?)
            .units
            .iter()
            .copied()
            .filter(|&u| view.content().rules.units.get(u).is_fighter())
            .map(|u| rules.units.get(u).cost)
            .min()
            .ok_or("no unit")?;
        assert!(rules.units.get(top).cost > cheapest);
        assert!(matches!(step(&view, city), Step::Build(_) | Step::Ready(_)));
        Ok(())
    }

    #[test]
    fn a_conqueror_with_gold_to_spare_forges_in_more_cities() {
        let k = levers();
        let many = k.cities_per_forge * (k.most_forges + 1);
        assert_eq!(forge_count(&k, many, false), k.most_forges);
        let some = k.rich_cities_per_forge * (k.least_forges + 1);
        assert_eq!(forge_count(&k, some, true), k.least_forges + 1);
        assert!(forge_count(&k, some, false) < forge_count(&k, some, true));
        let all = k.rich_cities_per_forge * (k.most_forges_rich + 1);
        assert_eq!(forge_count(&k, all, true), k.most_forges_rich);
        for rich in [false, true] {
            assert_eq!(forge_count(&k, 1, rich), k.least_forges, "never fewer");
        }
    }
}
