//! Forge cities (task 502): from the second half of the game a few of the wizard's best cities
//! build out toward the race's top unit and then make little else, so that the field army is a
//! few strong units and not a crowd of spearmen. Cheap units stay as garrisons; the strong ones
//! are what clears a tower or storms a rival's city.

use f4x_def::rules::ai_strategy::ForgeLevers;

use crate::lever::Levered;
use f4x_core::city::production::{ProductionError, ProductionItem};
use f4x_core::player::view::PlayerView;
use f4x_def::rules::{BuildingId, UnitId};

use crate::phase::{phase, Phase};

/// Is the wizard past the build-up, so that its cities work toward the strong units?
pub(crate) fn active(view: &PlayerView, round: u32) -> bool {
    round >= view.levers().forge.forge_turn && phase(view, round) != Phase::Build
}

/// How many forge cities a wizard of `cities` cities has: one for `cities_per_forge`,
/// `least_forges` at least; a rich conqueror one for `rich_cities_per_forge`.
fn forge_count(levers: &ForgeLevers, cities: usize, rich: bool) -> usize {
    if rich {
        let least = levers.least_forges;
        (cities / levers.rich_cities_per_forge).clamp(least, levers.most_forges_rich.max(least))
    } else {
        let least = levers.least_forges;
        (cities / levers.cities_per_forge).clamp(least, levers.most_forges.max(least))
    }
}

/// The forge cities: the biggest cities (the most production), the largest first; none before the
/// wizard is past its build-up.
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
    // A conqueror with gold to spare makes the strong units in half its cities.
    let rich = view.treasury().gold.floor() >= view.levers().forge.forge_rich_gold
        && crate::phase::goal(view) == crate::phase::Goal::Conquest;
    let n = forge_count(&view.levers().forge, cities.len(), rich);
    cities.into_iter().take(n).map(|(_, c)| c).collect()
}

/// The buildings a unit needs, and those they need in turn.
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

/// The dearest land fighter of the city's race whose buildings the city can still get (a coastal
/// building is no use to an inland city).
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

/// Is the unit one of the cheap ones of its race: no use in the field late in the game?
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

/// What a forge city does next toward its top unit.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Step {
    /// The unit can be built now.
    Ready(UnitId),
    /// A building on the way to it can be started now.
    Build(BuildingId),
    /// Nothing to do (no top unit, or a building is still waiting for another).
    Wait,
}

/// The next step of a city toward its top unit: the cheapest missing building that can be started,
/// or the unit itself.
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
#[allow(clippy::disallowed_types)] // a test builds the world, then plays through a seat (task 906)
mod tests {
    use super::*;

    fn levers() -> ForgeLevers {
        crate::testworld::shipped().rules.ai_strategy.forge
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
        // A new city has not built what the top unit needs, so it is told to build toward it.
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
