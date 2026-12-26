//! Weak lairs around every wizard's first city (`start_lairs` of `lairs.ron`).

use f4x_core::feature::def::FeatureKind;
use f4x_core::feature::lair::create;
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::{FeatureId, Position};
use f4x_core::world::rng::GameRng;
use f4x_core::world::World;
use rand::{Rng, RngExt, SeedableRng};

pub(crate) fn place_start_lairs(world: &mut World, rng: &mut GameRng) {
    let Some(rule) = world.content().rules.lairs.start_lairs else {
        return;
    };
    if !world.settings().world.lairs_enabled {
        return;
    }
    let mut dice = rand_pcg::Pcg64Mcg::seed_from_u64(rng.next_u64());
    for player in world.wizards() {
        let Some(home) = world.wizard(player).and_then(|w| w.fortress()) else {
            continue;
        };
        let mut free = free_squares(world, home, rule.near, rule.rim);
        for _ in 0..rule.count {
            if free.is_empty() {
                break;
            }
            let (at, kinds) = free.swap_remove(dice.random_range(0..free.len()));
            let kind = kinds[dice.random_range(0..kinds.len())];
            let budget = create::roll_budget(&mut dice, rule.budget);
            world.raise_lair(at, kind, budget, &mut dice);
            pay_in_gold(world, at);
        }
    }
}

/// Where treasure is handed out over the world, these lairs come after it and hold their worth in gold.
fn pay_in_gold(world: &mut World, at: Position) {
    let content = world.content().clone();
    let (Some(plan), Some(lair)) = (
        &content.rules.lairs.treasure_plan,
        world.economy().lair_at(at),
    ) else {
        return;
    };
    let gold = crate::treasure::worth(world, plan, &lair) as u32;
    let hoard = f4x_core::feature::lair::Hoard {
        gold,
        ..Default::default()
    };
    world.set_hoard(lair.entity, hoard);
}

/// The empty land around the city, each square with the sites its terrain may have.
fn free_squares(
    world: &World,
    home: Position,
    near: u32,
    rim: u32,
) -> Vec<(Position, Vec<FeatureId>)> {
    let Some(map) = world.map() else {
        return Vec::new();
    };
    let grid = map.plane(home.plane);
    let features = &world.content().features;
    let mut out = Vec::new();
    for y in rim..grid.height().saturating_sub(rim) {
        for x in 0..grid.width() {
            let at = Position {
                plane: home.plane,
                x,
                y,
            };
            let class = world.economy().terrain_class_at(at);
            if grid.chebyshev((x, y), (home.x, home.y)) > near
                || grid.mineral(x as i32, y as i32).is_some()
                || grid.is_lake(x as i32, y as i32)
                || world.economy().feature_entity_at(at).is_some()
                || world.economy().city_at(at).is_some()
                || !world.units().units_at(at).is_empty()
            {
                continue;
            }
            let Some(class) = class.filter(|&c| c != TerrainClass::Ocean) else {
                continue;
            };
            let kinds: Vec<FeatureId> = features
                .weighted(FeatureKind::Encounter, class, home.plane, 0)
                .into_iter()
                .filter(|&(_, weight)| weight > 0)
                .map(|(f, _)| f)
                .collect();
            if !kinds.is_empty() {
                out.push((at, kinds));
            }
        }
    }
    out
}
