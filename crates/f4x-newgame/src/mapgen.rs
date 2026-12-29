//! Deterministic map generation: integer-only value noise (same map on every platform), wrapping
//! horizontally.

use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg64Mcg;

mod original;
pub mod shape;

use crate::place;
use f4x_core::feature::def::FeatureKind;
use f4x_core::feature::entity::Placement;
use f4x_core::map::layer::{Layer, Size};
use f4x_core::map::terrain::{TerrainClass, Terrains, REQUIRED_CLASSES};
use f4x_core::map::{Grid, Map, Plane, Position, TerrainId};
use f4x_def::content::Content;
use f4x_def::rules::MapRules;
use f4x_def::settings::GameSettings;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaneParams {
    pub mineral_percent: u8,
    pub node_count: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GenParams {
    pub width: u32,
    pub height: u32,
    pub land_percent: u8,
    pub tower_count: u8,
    pub strong_sites: u32,
    pub weak_sites: u32,
    pub difficulty: u8,
    pub lair_guard_percent: u16,
    pub lair_treasure_percent: u16,
    pub tower_guard_percent: u16,
    pub strong_guard_percent: u16,
    pub weak_guard_percent: u16,
    pub lair_style: f4x_core::rules::lair::LairStyle,
    pub magic_strength: u8,
    pub mineral_level: u8,
    pub mineral_bonus: bool,
    /// By plane.
    pub climates: [u8; 2],
    pub single_continent: bool,
    pub max_continent_percent: u8,
    pub inland_lakes: bool,
    pub polar_caps: bool,
    pub original_generator: bool,
    pub extend_tiny_islands: bool,
    pub planes: [PlaneParams; 2],
    pub counts: f4x_def::settings::MapCounts,
}

/// The map of an unchanged new game, by the generator of this game.
impl Default for GenParams {
    fn default() -> Self {
        let mut settings = GameSettings::default();
        settings.basic.original_map_generator = false;
        crate::setup::gen_params(&settings)
    }
}

impl GenParams {
    /// The same on a map of another size.
    pub fn sized(width: u32, height: u32) -> Self {
        let d = Self::default();
        let on_map = |count| d.counts.on_map(count, width, height);
        let nodes = |p: PlaneParams, count| PlaneParams {
            node_count: on_map(count).min(255) as u8,
            ..p
        };
        Self {
            width,
            height,
            tower_count: on_map(d.counts.towers).min(255) as u8,
            strong_sites: on_map(d.counts.strong_sites),
            weak_sites: on_map(d.counts.weak_sites),
            planes: [
                nodes(d.planes[0], d.counts.nodes.0),
                nodes(d.planes[1], d.counts.nodes.1),
            ],
            ..d
        }
    }
}

impl GenParams {
    pub fn climate(&self, plane: Plane) -> u8 {
        self.climates[plane.index()]
    }

    /// The shape the land is brought into; none where it stays as it was drawn.
    fn shape(&self, wanted: usize, numbers: &MapRules) -> Option<shape::Shape> {
        let limited = self.max_continent_percent < 100;
        (self.single_continent || limited || !self.inland_lakes).then(|| shape::Shape {
            single: self.single_continent,
            most: limited.then(|| wanted * usize::from(self.max_continent_percent) / 100),
            fill: if self.inland_lakes {
                0
            } else {
                numbers.lake_most_squares
            },
        })
    }

    /// Where shaped land may lie: clear of the caps, which would join the continents.
    fn open_to_land(&self, size: Size) -> Layer<bool> {
        let margin = if self.polar_caps { 3 } else { 1 };
        let mut open = Layer::new(size, false);
        for (x, y) in size.all() {
            open[(x, y)] = y >= margin && y + margin < size.height;
        }
        open
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GenError {
    BadParams(String),
    MissingTerrain { class: TerrainClass, plane: Plane },
    MissingFeature { kind: FeatureKind },
}

impl std::fmt::Display for GenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            GenError::BadParams(m) => write!(f, "bad map parameters: {m}"),
            GenError::MissingTerrain { class, plane } => {
                write!(f, "no terrain of class {class:?} defined for {plane:?}")
            }
            GenError::MissingFeature { kind } => write!(f, "no feature of kind {kind:?} defined"),
        }
    }
}

impl std::error::Error for GenError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generated {
    pub map: Map,
    pub placements: Vec<Placement>,
}

pub const SIDE_RANGE: std::ops::RangeInclusive<u32> = 8..=1024;

pub fn generate(seed: u64, params: &GenParams, content: &Content) -> Result<Generated, GenError> {
    if !SIDE_RANGE.contains(&params.width) || !SIDE_RANGE.contains(&params.height) {
        return Err(GenError::BadParams(format!(
            "width and height must be {} to {}",
            SIDE_RANGE.start(),
            SIDE_RANGE.end()
        )));
    }
    // One stream for the whole map; the order of the draws matters.
    let mut rng = Pcg64Mcg::seed_from_u64(seed);
    let rng = &mut rng;
    let arcanus = generate_plane(rng, Plane::Arcanus, params, content)?;
    let myrror = generate_plane(rng, Plane::Myrror, params, content)?;
    let mut map = Map::new(arcanus, myrror);
    let placed = place::place_features(rng, params, content, &mut map)?;
    let nodes = crate::node::generate_nodes(rng, &map, &placed, content);
    if params.original_generator {
        original::extend_islands(rng, &mut map, &placed, content);
    }
    if params.extend_tiny_islands {
        let mut sites = Vec::new();
        for plane in Plane::all() {
            for y in 0..map.height() {
                for x in 0..map.width() {
                    let kind = placed
                        .get(plane, x as i32, y as i32)
                        .and_then(|f| content.features.try_get(f))
                        .map(|d| d.kind);
                    if matches!(kind, Some(FeatureKind::Node | FeatureKind::Tower)) {
                        sites.push(Position { plane, x, y });
                    }
                }
            }
        }
        crate::island::grow_site_islands(rng, &mut map, content, &sites, &|plane, x, y| {
            placed.get(plane, x, y).is_some()
        });
    }
    let lairs = crate::lair::generate_lairs(rng, params, &map, &placed, &nodes, content);
    let mut placements = Vec::new();
    for plane in Plane::all() {
        for y in 0..map.height() {
            for x in 0..map.width() {
                let Some(feature) = placed.get(plane, x as i32, y as i32) else {
                    continue;
                };
                let Some(def) = content.features.try_get(feature) else {
                    continue;
                };
                let at = Position { plane, x, y };
                match def.kind {
                    FeatureKind::Mineral => map.plane_mut(plane).set_mineral(x, y, Some(feature)),
                    FeatureKind::Tower if plane == Plane::Myrror => {}
                    _ => placements.push(Placement {
                        at,
                        feature,
                        node: nodes.iter().find(|(p, _)| *p == at).map(|(_, n)| n.clone()),
                        lair: lairs
                            .iter()
                            .find(|(p, ..)| *p == at)
                            .map(|(_, l, _)| l.clone()),
                        guards: lairs
                            .iter()
                            .find(|(p, ..)| *p == at)
                            .map(|(_, _, g)| g.clone())
                            .unwrap_or_default(),
                    }),
                }
            }
        }
    }
    Ok(Generated { map, placements })
}

fn generate_plane(
    rng: &mut Pcg64Mcg,
    plane: Plane,
    params: &GenParams,
    content: &Content,
) -> Result<Grid, GenError> {
    let climate = &content.rules.config.climate(params.climate(plane));
    let pick = |class| {
        content
            .terrains
            .first_of_class(class, plane)
            .ok_or(GenError::MissingTerrain { class, plane })
    };
    for &class in REQUIRED_CLASSES {
        pick(class)?;
    }
    let (ocean, grass, forest, hills, mountains, swamp, desert, tundra) = (
        pick(TerrainClass::Ocean)?,
        pick(TerrainClass::Grassland)?,
        pick(TerrainClass::Forest)?,
        pick(TerrainClass::Hills)?,
        pick(TerrainClass::Mountains)?,
        pick(TerrainClass::Swamp)?,
        pick(TerrainClass::Desert)?,
        pick(TerrainClass::Tundra)?,
    );

    let (w, h) = (params.width, params.height);
    let numbers = &content.rules.config.map;
    if params.original_generator {
        return Ok(original::generate_plane(
            rng,
            params,
            climate,
            original::Terrain {
                ocean,
                grass,
                forest,
                hills,
                mountains,
                swamp,
                desert,
                tundra,
            },
            numbers,
        ));
    }
    let shares = numbers.shares;
    let (mountain_share, hill_share) = (
        shares.mountain * (100 + climate.more_mountains_percent) / 100,
        shares.hill * (100 + climate.more_hills_percent) / 100,
    );
    let size = Size::new(w, h);
    let across = |freq: u32| ((freq * w + 30) / 60).max(2);
    let elevation = noise_field(rng, size, across(numbers.land_lattice), 4);
    let moisture = noise_field(rng, size, across(5), 3);

    // The polar caps come on top of `land_percent`, as in the original.
    let mut cap = Layer::new(size, false);
    for x in 0..if params.polar_caps { w } else { 0 } {
        for row in [0, h - 1] {
            cap[(x, row)] = true;
        }
        for row in [1, h - 2] {
            if rng.random_range(0..4) == 0 {
                for k in 0..rng.random_range(0..4) {
                    cap[((x + k).min(w - 1), row)] = true;
                }
            }
        }
    }
    let open_sea: Vec<i32> = size
        .all()
        .filter(|&i| !cap[i])
        .map(|i| elevation[i])
        .collect();
    let wanted = (w * h * u32::from(params.land_percent) / 100) as usize;
    let sea_level = percentile(
        &open_sea,
        100 - (wanted * 100 / open_sea.len().max(1)).min(99),
    );
    let mut is_land = elevation.map(|&e| e >= sea_level);
    if let Some(asked) = params.shape(wanted, numbers) {
        let open = params.open_to_land(size);
        is_land = shape::shape(&is_land, &open, &elevation, size, wanted, asked);
    }
    for (land, &c) in is_land.iter_mut().zip(&cap) {
        *land |= c;
    }

    let mut core: Vec<(u32, u32)> = size.all().filter(|&i| is_land[i] && !cap[i]).collect();
    let take = |core: &mut Vec<(u32, u32)>, share: u32| -> Vec<(u32, u32)> {
        let n = (core.len() * share as usize / 1000).min(core.len());
        core.drain(..n).collect()
    };
    // Of equal squares the order is that of the rows.
    let row_first = |(x, y): (u32, u32)| (y, x);
    core.sort_by_key(|&i| std::cmp::Reverse((elevation[i], row_first(i))));
    let mount = take(&mut core, mountain_share);
    let hilly = take(&mut core, hill_share * 1000 / (1000 - mountain_share));
    let belt = |i: (u32, u32)| {
        let half = (h - 1) as i32;
        let from_equator = (i.1 as i32 * 2 - half).abs() * 100 / half;
        moisture[i] + (from_equator - numbers.desert_belt).abs() * numbers.desert_pull / 10
    };
    core.sort_by_key(|&i| (belt(i), row_first(i)));
    let rest = 1000 - mountain_share - hill_share;
    let desert_share = (shares.desert * climate.desert_percent / 100).min(rest - shares.forest);
    let swamp_share =
        (shares.swamp * climate.swamp_percent / 100).min(rest - desert_share - shares.forest);
    let dry = take(&mut core, desert_share * 1000 / rest);
    core.sort_by_key(|&i| std::cmp::Reverse((moisture[i], row_first(i))));
    let rest = rest - desert_share;
    let wet = take(&mut core, swamp_share * 1000 / rest);
    let green = take(&mut core, shares.forest * 1000 / (rest - swamp_share));

    let mut grid = Grid::new(w, h, ocean);
    let mut paint = |tiles: &[(u32, u32)], t: TerrainId| {
        for &(x, y) in tiles {
            grid.set(x, y, t);
        }
    };
    paint(&mount, mountains);
    paint(&hilly, hills);
    paint(&dry, desert);
    paint(&wet, swamp);
    paint(&green, forest);
    paint(&core, grass);
    let further = h * climate.tundra_reach_percent / 100;
    let pole_band = (h / 5).min(8).max(further);
    let reach = numbers.tundra_reach + further;
    for y in 0..h {
        for x in 0..w {
            let from_pole = y.min(h - 1 - y);
            let open = grid
                .get(x as i32, y as i32)
                .is_some_and(|t| t == grass || t == forest);
            if cap[(x, y)]
                || (from_pole < pole_band && open && rng.random_range(1..=reach) > from_pole)
            {
                grid.set(x, y, tundra);
            }
        }
    }
    place_rivers(
        &mut grid,
        &elevation,
        &is_land,
        [hills, mountains],
        ocean,
        (rng, climate.river_percent, params.inland_lakes),
        numbers,
    );
    if params.inland_lakes {
        place_lakes(&mut grid, ocean, [hills, mountains], rng, numbers);
    }
    Ok(grid)
}

fn place_rivers(
    grid: &mut Grid,
    elevation: &Layer<i32>,
    is_land: &Layer<bool>,
    steep: [TerrainId; 2],
    ocean: TerrainId,
    (rng, river_percent, lakes): (&mut Pcg64Mcg, u32, bool),
    numbers: &MapRules,
) {
    let (w, h) = (grid.width(), grid.height());
    let land = is_land.iter().filter(|&&l| l).count();
    let mut sources: Vec<(u32, u32)> = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| {
            is_land[(x, y)]
                && y >= 2
                && y + 2 < h
                && elevation[(x, y)] > numbers.river_source_height
        })
        .collect();
    for i in (1..sources.len()).rev() {
        sources.swap(i, rng.random_range(0..=i));
    }
    let rivers = (land / 80).max(1) * river_percent as usize / 100;
    sources.truncate(if river_percent == 0 { 0 } else { rivers.max(1) });
    for (sx, sy) in sources {
        let mut seen = std::collections::HashSet::new();
        let (mut x, mut y) = (sx, sy);
        let mut flagged = Vec::new();
        let mut reached_water = false;
        let mut lake_at = None;
        for _ in 0..(w + h) {
            if !seen.insert((x, y)) {
                break;
            }
            if !is_land[(x, y)] {
                reached_water = true;
                break;
            }
            if grid.has_river(x as i32, y as i32) {
                reached_water = true;
                break;
            }
            flagged.push((x, y));
            let next = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .filter_map(|&(dx, dy)| {
                    let ny = y as i32 + dy;
                    (ny >= 0 && ny < h as i32).then(|| (grid.wrap_x(x as i32 + dx), ny as u32))
                })
                .filter(|p| !seen.contains(p))
                .min_by_key(|&(nx, ny)| (elevation[(nx, ny)], ny, nx));
            match next {
                Some((nx, ny))
                    if elevation[(nx, ny)] > elevation[(x, y)]
                        && flagged.len() >= 3
                        && y >= 2
                        && y + 2 < h =>
                {
                    if lakes {
                        lake_at = Some((x, y));
                        reached_water = true;
                    }
                    break;
                }
                Some(p) => (x, y) = p,
                None => break,
            }
        }
        if let Some((lx, ly)) = lake_at {
            flagged.retain(|&p| p != (lx, ly));
            let here = grid.get(lx as i32, ly as i32);
            if here.is_some_and(|t| !steep.contains(&t) && t != ocean) {
                grid.set(lx, ly, ocean);
                grid.set_lake(lx, ly, true);
            }
        }
        // A river that reaches no water would be a puddle.
        if !reached_water {
            continue;
        }
        for (x, y) in flagged {
            // Never on open sea; a lake may be crossed.
            let open_sea =
                grid.get(x as i32, y as i32) == Some(ocean) && !grid.is_lake(x as i32, y as i32);
            if grid
                .get(x as i32, y as i32)
                .is_some_and(|t| !steep.contains(&t))
                && !open_sea
            {
                grid.set_river(x, y, true);
            }
        }
    }
}

fn place_lakes(
    grid: &mut Grid,
    ocean: TerrainId,
    steep: [TerrainId; 2],
    rng: &mut Pcg64Mcg,
    numbers: &MapRules,
) {
    let (w, h) = (grid.width(), grid.height());
    let land = (0..h)
        .flat_map(|y| (0..w).map(move |x| (x, y)))
        .filter(|&(x, y)| grid.get(x as i32, y as i32).is_some_and(|t| t != ocean))
        .count();
    let want = land / numbers.squares_per_lake.max(1) as usize;
    let mut tries = want * 40 + 20;
    let mut placed = 0;
    while placed < want && tries > 0 {
        tries -= 1;
        let (x, y) = (
            rng.random_range(0..w),
            rng.random_range(2..h.saturating_sub(2).max(3)),
        );
        let quiet = (-2i32..=2).all(|dy| {
            (-2i32..=2).all(|dx| {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                grid.get(nx, ny)
                    .is_some_and(|t| t != ocean && !steep.contains(&t))
                    && !grid.has_river(nx, ny)
            })
        });
        if quiet {
            grid.set(x, y, ocean);
            grid.set_lake(x, y, true);
            placed += 1;
        }
    }
}

fn percentile(values: &[i32], pct: usize) -> i32 {
    if values.is_empty() {
        return 0;
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted[(sorted.len() * pct / 100).min(sorted.len() - 1)]
}

fn noise_field(rng: &mut Pcg64Mcg, size: Size, base_freq: u32, octaves: u32) -> Layer<i32> {
    let (w, h) = (size.width, size.height);
    let total_weight: i32 = (1 << octaves) - 1;
    let mut out = Layer::new(size, 0i32);
    for o in 0..octaves {
        let freq = base_freq << o;
        let weight = 1 << (octaves - 1 - o);
        let rows = (freq as u64 * h as u64 / w as u64) as u32 + 2;
        let lattice: Vec<i32> = (0..freq * rows)
            .map(|_| rng.random_range(0..=255))
            .collect();
        let at = |ix: u32, iy: u32| lattice[(iy * freq + ix % freq) as usize];
        for y in 0..h {
            let yf = (y as u64 * freq as u64 * 256 / w as u64) as u32;
            let (iy, fy) = (yf >> 8, (yf & 255) as i32);
            for x in 0..w {
                let xf = (x as u64 * freq as u64 * 256 / w as u64) as u32;
                let (ix, fx) = (xf >> 8, (xf & 255) as i32);
                let top = lerp(at(ix, iy), at(ix + 1, iy), smooth(fx));
                let bottom = lerp(at(ix, iy + 1), at(ix + 1, iy + 1), smooth(fx));
                out[(x, y)] += weight * lerp(top, bottom, smooth(fy));
            }
        }
    }
    out.iter_mut().for_each(|v| *v /= total_weight);
    out
}

fn smooth(t: i32) -> i32 {
    (t * t * (3 * 256 - 2 * t)) >> 16
}

fn lerp(a: i32, b: i32, t: i32) -> i32 {
    a + (((b - a) * t) >> 8)
}

pub fn land_percent(grid: &Grid, terrains: &Terrains) -> u32 {
    let mut land = 0;
    for y in 0..grid.height() {
        for x in 0..grid.width() {
            if grid
                .get(x as i32, y as i32)
                .and_then(|id| terrains.get(id))
                .is_some_and(|d| d.class != TerrainClass::Ocean)
            {
                land += 1;
            }
        }
    }
    land * 100 / (grid.width() * grid.height())
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::shipped;
    use f4x_def::testdir::TestResult;

    #[test]
    fn same_seed_same_map_different_seed_differs() -> TestResult {
        let (c, p) = (shipped(), GenParams::default());
        assert_eq!(generate(7, &p, c)?, generate(7, &p, c)?);
        assert_ne!(generate(7, &p, c)?, generate(8, &p, c)?);
        Ok(())
    }

    #[test]
    fn land_share_matches_request_and_planes_differ() -> TestResult {
        let (c, p) = (shipped(), GenParams::default());
        let map = generate(1, &p, c)?.map;
        for plane in Plane::all() {
            let pct = land_percent(map.plane(plane), &c.terrains);
            assert!(
                (p.land_percent as u32..=p.land_percent as u32 + 10).contains(&pct),
                "land {pct}%"
            );
        }
        assert_ne!(map.plane(Plane::Arcanus), map.plane(Plane::Myrror));
        Ok(())
    }

    #[test]
    fn rejects_bad_params_and_missing_content() {
        let c = shipped();
        let tiny = GenParams {
            width: 2,
            ..GenParams::default()
        };
        assert!(matches!(generate(1, &tiny, c), Err(GenError::BadParams(_))));

        let mut no_swamp = c.copy_to_change();
        no_swamp.terrains = Terrains::new(
            c.terrains
                .defs()
                .iter()
                .filter(|d| d.class != TerrainClass::Swamp)
                .cloned()
                .collect(),
        );
        assert!(matches!(
            generate(1, &GenParams::default(), &no_swamp),
            Err(GenError::MissingTerrain {
                class: TerrainClass::Swamp,
                ..
            })
        ));

        let mut no_tower = c.copy_to_change();
        no_tower.features = f4x_core::feature::def::Features::new(
            c.features
                .defs()
                .iter()
                .filter(|d| d.kind != FeatureKind::Tower)
                .cloned()
                .collect(),
        );
        assert!(matches!(
            generate(1, &GenParams::default(), &no_tower),
            Err(GenError::MissingFeature {
                kind: FeatureKind::Tower
            })
        ));
    }

    #[test]
    fn rivers_exist_on_gentle_land_and_are_deterministic() -> TestResult {
        let c = shipped();
        let a = generate(7, &GenParams::default(), c)?;
        let b = generate(7, &GenParams::default(), c)?;
        assert_eq!(a, b);
        let mut count = 0;
        for plane in Plane::all() {
            let g = a.map.plane(plane);
            for y in 0..g.height() as i32 {
                for x in 0..g.width() as i32 {
                    if g.has_river(x, y) {
                        count += 1;
                        let class = c
                            .terrains
                            .get(g.get(x, y).ok_or("get is missing")?)
                            .ok_or("get is missing")?
                            .class;
                        assert!(
                            !matches!(
                                class,
                                TerrainClass::Ocean | TerrainClass::Hills | TerrainClass::Mountains
                            ),
                            "river on {class:?}"
                        );
                    }
                }
            }
        }
        assert!(count > 0, "the default map has rivers");
        Ok(())
    }

    #[test]
    fn lakes_are_single_water_squares_away_from_the_sea() -> TestResult {
        let c = shipped();
        let mut lakes = 0;
        for seed in 1..=30 {
            let generated = generate(seed, &GenParams::default(), c)?;
            let m = &generated.map;
            for plane in Plane::all() {
                let g = m.plane(plane);
                for y in 0..g.height() as i32 {
                    for x in 0..g.width() as i32 {
                        if !g.is_lake(x, y) {
                            continue;
                        }
                        lakes += 1;
                        let class = |x, y| {
                            g.get(x, y)
                                .map(|t| c.terrains.get(t).expect("get succeeds").class)
                        };
                        assert_eq!(class(x, y), Some(TerrainClass::Ocean), "a lake is water");
                        assert!(g.mineral(x, y).is_none(), "nothing stands in a lake");
                        assert!(
                            generated
                                .placements
                                .iter()
                                .all(|p| p.at.plane != plane
                                    || (p.at.x as i32, p.at.y as i32) != (x, y)),
                            "nothing stands in a lake"
                        );
                        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                            let n = class(x + dx, y + dy);
                            assert!(
                                n != Some(TerrainClass::Ocean) || g.is_lake(x + dx, y + dy),
                                "seed {seed}: lake at ({x},{y}) touches the sea"
                            );
                        }
                    }
                }
            }
        }
        assert!(lakes >= 20, "30 maps should hold lakes, found {lakes}");
        Ok(())
    }

    #[test]
    fn handles_non_square_and_odd_sizes() -> TestResult {
        let c = shipped();
        for (w, h) in [(8, 8), (61, 37), (120, 20), (20, 120)] {
            let p = GenParams {
                width: w,
                height: h,
                land_percent: 40,
                ..GenParams::default()
            };
            let map = generate(3, &p, c)?.map;
            assert_eq!((map.width(), map.height()), (w, h));
        }
        Ok(())
    }

    #[test]
    fn the_counts_of_a_map_are_those_of_the_settings_in_proportion_to_its_area() {
        let counts = GenParams::default().counts;
        for (width, height) in [(45, 30), (60, 40), (90, 60)] {
            let p = GenParams::sized(width, height);
            let on_map = |count| counts.on_map(count, width, height);
            assert_eq!(u32::from(p.tower_count), on_map(counts.towers));
            assert_eq!(p.strong_sites, on_map(counts.strong_sites));
            assert_eq!(p.weak_sites, on_map(counts.weak_sites));
            assert_eq!(u32::from(p.planes[0].node_count), on_map(counts.nodes.0));
            assert_eq!(u32::from(p.planes[1].node_count), on_map(counts.nodes.1));
        }
    }

    #[test]
    fn every_size_of_the_range_generates_a_valid_map() -> TestResult {
        let c = shipped();
        for (width, h) in [(45, 30), (75, 50), (90, 60)] {
            let p = GenParams::sized(width, h);
            let g = generate(5, &p, c)?;
            assert_eq!((g.map.width(), g.map.height()), (width, h));
            let towers = g
                .placements
                .iter()
                .filter(|p| {
                    c.features
                        .try_get(p.feature)
                        .is_some_and(|f| f.kind == FeatureKind::Tower)
                })
                .count();
            assert!(
                towers <= usize::from(p.tower_count),
                "{width}x{h}: {towers} towers"
            );
            assert!(
                towers + 3 >= usize::from(p.tower_count),
                "{width}x{h}: {towers} towers"
            );
        }
        Ok(())
    }
}
