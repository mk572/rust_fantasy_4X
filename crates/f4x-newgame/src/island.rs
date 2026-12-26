//! Builds out islands too small to play on, under towers, nodes and start towns. [`growth`] only
//! plans, so it works on a map being generated and on a game begun.

use f4x_core::world::rng::GameRng;
use std::collections::HashSet;

use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::{Map, Plane, Position};
use f4x_def::content::Content;
use rand::RngExt;
use rand_pcg::Pcg64Mcg;

const SIDES: [(i32, i32); 4] = [(0, 1), (-1, 0), (0, -1), (1, 0)];
const AROUND: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

fn is_water(map: &Map, content: &Content, plane: Plane, x: i32, y: i32) -> Option<bool> {
    let grid = map.plane(plane);
    let class = content.terrains.get(grid.get(x, y)?)?.class;
    Some(class == TerrainClass::Ocean)
}

pub fn land_mass(map: &Map, content: &Content, at: Position, limit: usize) -> HashSet<(u32, u32)> {
    mass(map, content, at, false, limit)
}

/// The land mass of a plane with the most squares; of equal ones the first from the north.
pub fn largest_land(map: &Map, content: &Content, plane: Plane) -> HashSet<(u32, u32)> {
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    let mut best = HashSet::new();
    for y in 0..map.height() {
        for x in 0..map.width() {
            let land = is_water(map, content, plane, x as i32, y as i32) == Some(false);
            if !land || seen.contains(&(x, y)) {
                continue;
            }
            let here = land_mass(map, content, Position { plane, x, y }, usize::MAX);
            seen.extend(&here);
            if here.len() > best.len() {
                best = here;
            }
        }
    }
    best
}

pub fn water_body(map: &Map, content: &Content, at: Position) -> HashSet<(u32, u32)> {
    mass(map, content, at, true, usize::MAX)
}

fn mass(
    map: &Map,
    content: &Content,
    at: Position,
    water: bool,
    limit: usize,
) -> HashSet<(u32, u32)> {
    let grid = map.plane(at.plane);
    let mut seen: HashSet<(u32, u32)> = HashSet::new();
    if is_water(map, content, at.plane, at.x as i32, at.y as i32) != Some(water) {
        return seen;
    }
    let mut todo = vec![(at.x, at.y)];
    seen.insert((at.x, at.y));
    while let Some((x, y)) = todo.pop() {
        if seen.len() >= limit {
            break;
        }
        for (dx, dy) in AROUND {
            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
            if is_water(map, content, at.plane, nx, ny) != Some(water) {
                continue;
            }
            let key = (grid.wrap_x(nx), ny as u32);
            if seen.insert(key) {
                todo.push(key);
            }
        }
    }
    seen
}

pub fn land_near(map: &Map, content: &Content, at: Position) -> usize {
    let radius = content.rules.config.city.area_radius as i32;
    let mut count = 0;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            if (dx, dy) != (0, 0)
                && is_water(map, content, at.plane, at.x as i32 + dx, at.y as i32 + dy)
                    == Some(false)
            {
                count += 1;
            }
        }
    }
    count
}

pub fn growth(
    map: &Map,
    content: &Content,
    rng: &mut impl RngExt,
    at: Position,
    taken: &dyn Fn(i32, i32) -> bool,
) -> Vec<(u32, u32)> {
    let numbers = &content.rules.config.map;
    let (least, least_near) = (
        numbers.start_land as usize,
        numbers.start_land_near as usize,
    );
    let mut land = land_mass(map, content, at, least);
    let mut near = land_near(map, content, at);
    if land.is_empty() || (land.len() >= least && near >= least_near) {
        return Vec::new();
    }
    let grid = map.plane(at.plane);
    let mut added = Vec::new();
    let radius = content.rules.config.city.area_radius;
    let within = |key: &(u32, u32)| grid.chebyshev((key.0, key.1), (at.x, at.y)) <= radius;
    while land.len() < least || near < least_near {
        let mut frontier: Vec<(u32, u32)> = Vec::new();
        for &(x, y) in &land {
            for (dx, dy) in SIDES {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                let key = (grid.wrap_x(nx), ny.max(0) as u32);
                if ny < 0
                    || is_water(map, content, at.plane, nx, ny) != Some(true)
                    || grid.is_lake(nx, ny)
                    || taken(nx, ny)
                    || land.contains(&key)
                {
                    continue;
                }
                frontier.push(key);
            }
        }
        frontier.sort_unstable();
        frontier.dedup();
        // Ground to work comes first.
        if near < least_near && frontier.iter().any(within) {
            frontier.retain(within);
        }
        if frontier.is_empty() {
            break;
        }
        let pick = frontier[rng.random_range(0..frontier.len())];
        land.insert(pick);
        added.push(pick);
        near += usize::from(within(&pick));
    }
    added
}

pub fn grow_site_islands(
    rng: &mut Pcg64Mcg,
    map: &mut Map,
    content: &Content,
    sites: &[Position],
    taken: &dyn Fn(Plane, i32, i32) -> bool,
) {
    for &site in sites {
        let Some(grass) = content
            .terrains
            .first_of_class(TerrainClass::Grassland, site.plane)
        else {
            continue;
        };
        let squares = growth(map, content, rng, site, &|x, y| taken(site.plane, x, y));
        for (x, y) in squares {
            map.plane_mut(site.plane).set(x, y, grass);
        }
    }
}

pub fn build_out(world: &mut f4x_core::world::World, at: Position, rng: &mut GameRng) {
    let Some(map) = world.map() else {
        return;
    };
    let sites = world.economy().site_squares();
    let squares = growth(map, world.content(), rng, at, &|x, y| {
        sites
            .iter()
            .any(|s| s.plane == at.plane && s.x as i32 == x && s.y as i32 == y)
    });
    let Some(grass) = world
        .content()
        .terrains
        .first_of_class(TerrainClass::Grassland, at.plane)
    else {
        return;
    };
    for (x, y) in squares {
        world.scenario_set_terrain(Position { x, y, ..at }, grass);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers() -> f4x_core::rules::MapRules {
        f4x_def::testdir::shipped().rules.config.map
    }
    fn stream(seed: u64) -> rand_pcg::Pcg64Mcg {
        <rand_pcg::Pcg64Mcg as rand::SeedableRng>::seed_from_u64(seed)
    }

    use f4x_core::map::Grid;
    use f4x_def::testdir::{shipped, TestResult};

    fn ocean_map(c: &Content) -> Result<(Map, f4x_def::map::TerrainId), &'static str> {
        let ocean = c
            .terrains
            .first_of_class(TerrainClass::Ocean, Plane::Arcanus)
            .ok_or("no ocean in the content")?;
        Ok((
            Map::new(Grid::new(30, 20, ocean), Grid::new(30, 20, ocean)),
            ocean,
        ))
    }

    #[test]
    fn a_speck_of_land_is_built_out_to_the_least_a_mass_may_have() -> TestResult {
        let c = shipped();
        let grass = c
            .terrains
            .first_of_class(TerrainClass::Grassland, Plane::Arcanus)
            .ok_or("no grassland in the content")?;
        for seed in 0..40 {
            let (mut map, _) = ocean_map(c)?;
            let site = Position {
                plane: Plane::Arcanus,
                x: 10,
                y: 10,
            };
            map.plane_mut(Plane::Arcanus).set(10, 10, grass);
            grow_site_islands(&mut stream(seed), &mut map, c, &[site], &|_, _, _| false);
            let mass = land_mass(&map, c, site, usize::MAX);
            assert_eq!(mass.len(), numbers().start_land as usize, "seed {seed}");
        }
        Ok(())
    }

    #[test]
    fn a_mass_that_is_big_enough_is_left_alone() -> TestResult {
        let c = shipped();
        let (mut map, _) = ocean_map(c)?;
        let grass = c
            .terrains
            .first_of_class(TerrainClass::Grassland, Plane::Arcanus)
            .ok_or("no grassland in the content")?;
        for y in 4..7 {
            for x in 5..9 {
                map.plane_mut(Plane::Arcanus).set(x, y, grass);
            }
        }
        let site = Position {
            plane: Plane::Arcanus,
            x: 6,
            y: 5,
        };
        assert!(growth(&map, c, &mut stream(1), site, &|_, _| false).is_empty());
        Ok(())
    }

    #[test]
    fn a_town_at_the_end_of_a_thin_strip_gets_ground_to_work() -> TestResult {
        let c = shipped();
        let (mut map, _) = ocean_map(c)?;
        let grass = c
            .terrains
            .first_of_class(TerrainClass::Grassland, Plane::Arcanus)
            .ok_or("no grassland in the content")?;
        for x in 5..5 + numbers().start_land {
            map.plane_mut(Plane::Arcanus).set(x, 5, grass);
        }
        let site = Position {
            plane: Plane::Arcanus,
            x: 5,
            y: 5,
        };
        assert_eq!(land_near(&map, c, site), 2);
        for seed in 0..20 {
            let mut grown = map.clone();
            for (x, y) in growth(&grown, c, &mut stream(seed), site, &|_, _| false) {
                grown.plane_mut(Plane::Arcanus).set(x, y, grass);
            }
            assert!(
                land_near(&grown, c, site) >= numbers().start_land_near as usize,
                "seed {seed}"
            );
        }
        Ok(())
    }

    #[test]
    fn ground_that_must_stay_is_not_built_on_and_the_growth_stays_on_the_map() -> TestResult {
        let c = shipped();
        let (mut map, _) = ocean_map(c)?;
        let grass = c
            .terrains
            .first_of_class(TerrainClass::Grassland, Plane::Arcanus)
            .ok_or("no grassland in the content")?;
        map.plane_mut(Plane::Arcanus).set(3, 0, grass);
        let site = Position {
            plane: Plane::Arcanus,
            x: 3,
            y: 0,
        };
        let squares = growth(&map, c, &mut stream(7), site, &|x, y| (x, y) == (4, 0));
        assert!(!squares.contains(&(4, 0)));
        assert!(squares.iter().all(|&(_, y)| y < 20));
        assert_eq!(squares.len(), numbers().start_land as usize - 1);
        Ok(())
    }
}
