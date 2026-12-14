//! The picture of a city on the city screen: a port of the original's procedural layout
//! (`Cityscape_Make_Buildings_Array` and `Cityscape_Draw_Buildings` in ReMoM `CITYSCAP.c`).
//!
//! The city is a 15 by 23 grid of cells drawn sheared, with roads between fixed rows and
//! columns, buildings placed by footprint (2x2, 2x3, 3x2, 3x3) around the middle, houses
//! (eight to a thousand citizens), trees and rocks scattered by terrain, the fortress and the
//! magic buildings in fixed places. The layout is seeded by the city's position, so a city
//! looks the same every time it is opened.

#![allow(clippy::needless_range_loop)]

use f4x_core::world::rng::random;
use rand::SeedableRng;
use rand_pcg::Pcg64Mcg;

pub const ROWS: usize = 15;
pub const COLS: usize = 23;

/// What a cell of the city picture holds. A footprint's picture stands in one cell; the rest of it
/// is `Taken`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Cell {
    #[default]
    Open,
    Taken,
    Unusable,
    Road,
    House,
    Tree,
    Rock,
    /// A building of the rules, by its number.
    Building(u16),
    /// The summoning circle and what a spell builds: the entry of `cityscap.lbx`.
    Circle(usize),
    Magic(usize),
    Fortress(usize),
}

/// What the layout needs to know about a city.
#[derive(Debug, Clone, Default)]
pub struct CityInfo {
    /// Citizens in thousands.
    pub population: u32,
    /// The buildings in the town, each with its shape: neither the walls nor those by the water.
    pub buildings: Vec<(u16, u8)>,
    /// The building by the water, if the city has one.
    pub port: Option<u16>,
    /// The summoning circle and the buildings spells made, each with its shape, in the order they
    /// are placed.
    pub magic: Vec<(Cell, u8)>,
    /// The picture of the fortress, if the city holds it.
    pub fortress: Option<usize>,
    /// Tree houses or forest ground: many trees.
    pub many_trees: bool,
    /// Mountain or hills under the city: many rocks.
    pub many_rocks: bool,
    pub seed: u64,
}

pub type Grid = [[Cell; COLS]; ROWS];

/// Where footprints of one shape went, in the order placed.
struct Spots {
    rows: Vec<usize>,
    cols: Vec<usize>,
}

/// Place `count` footprints of `rows` by `cols` cells around the middle of the grid.
fn place(
    grid: &mut Grid,
    rng: &mut Pcg64Mcg,
    rows: usize,
    cols: usize,
    mut count: usize,
    always_widen: bool,
) -> Spots {
    let mut spots = Spots {
        rows: Vec::new(),
        cols: Vec::new(),
    };
    let mut rnd_loc = 3i32;
    let mut tries = 0;
    while spots.rows.len() < count {
        let col = 10 + random(rng, rnd_loc + 1) - rnd_loc / 2;
        let row = 6 + random(rng, rnd_loc + 1) - rnd_loc / 2;
        if col >= 0
            && (col as usize) < COLS - (cols - 1)
            && row >= 0
            && (row as usize) < ROWS - (rows - 1)
        {
            let (r, c) = (row as usize, col as usize);
            let free = (0..rows).all(|dr| (0..cols).all(|dc| grid[r + dr][c + dc] == Cell::Open));
            if free {
                tries = 0;
                spots.rows.push(r);
                spots.cols.push(c);
                for dr in 0..rows {
                    for dc in 0..cols {
                        grid[r + dr][c + dc] = Cell::Taken;
                    }
                }
            }
            tries += 1;
            if tries > 500 {
                tries = 0;
                count -= 1;
            }
        }
        if rnd_loc < 30 && (always_widen || random(rng, 3) == 1) {
            rnd_loc += 1;
        }
    }
    spots
}

/// The grid of cells for a city.
pub fn make_layout(info: &CityInfo) -> Grid {
    let mut rng = Pcg64Mcg::seed_from_u64(info.seed);
    let mut g: Grid = [[Cell::Open; COLS]; ROWS];

    // Corners nobody can build in.
    for r in 4..ROWS {
        g[r][0] = Cell::Unusable;
    }
    for r in 7..ROWS {
        g[r][1] = Cell::Unusable;
    }
    for r in 10..ROWS {
        g[r][2] = Cell::Unusable;
    }
    for r in 12..ROWS {
        g[r][3] = Cell::Unusable;
    }
    for c in 19..COLS {
        for r in 0..5 {
            g[r][c] = Cell::Unusable;
        }
    }
    g[6][21] = Cell::Unusable;
    g[6][22] = Cell::Unusable;
    g[7][22] = Cell::Unusable;
    g[0][18] = Cell::Unusable;
    if info.fortress.is_some() {
        for c in 10..13 {
            for r in 6..9 {
                g[r][c] = Cell::Taken;
            }
        }
        for r in 1..=2 {
            g[r][7] = Cell::Unusable;
            g[r][8] = Cell::Unusable;
        }
        for r in 3..=4 {
            g[r][10] = Cell::Unusable;
        }
    }
    g[7][22] = Cell::Unusable;
    g[8][22] = Cell::Unusable;
    g[7][21] = Cell::Unusable;
    g[8][21] = Cell::Unusable;
    // Roads: four across, four down.
    for c in 0..18 {
        g[0][c] = Cell::Road;
    }
    for c in 1..23 {
        g[5][c] = Cell::Road;
    }
    for c in 3..23 {
        g[9][c] = Cell::Road;
    }
    for c in 4..23 {
        g[14][c] = Cell::Road;
    }
    for r in 0..15 {
        g[r][4] = Cell::Road;
        g[r][9] = Cell::Road;
        g[r][13] = Cell::Road;
    }
    for r in 1..15 {
        g[r][18] = Cell::Road;
    }

    // How many footprints of each shape are needed (the port and the walls are placed by hand).
    let mut counts = [0usize; 4];
    for shape in info
        .buildings
        .iter()
        .map(|b| b.1)
        .chain(info.magic.iter().map(|m| m.1))
    {
        counts[usize::from(shape.min(3))] += 1;
    }
    // The port takes a fixed place.
    if info.port.is_some() {
        for r in 6..9 {
            for c in 2..4 {
                g[r][c] = Cell::Taken;
            }
        }
    }

    let s33 = place(&mut g, &mut rng, 3, 3, counts[3], true);
    let s23 = place(&mut g, &mut rng, 2, 3, counts[1], false);
    let s32 = place(&mut g, &mut rng, 3, 2, counts[2], false);
    let s22 = place(&mut g, &mut rng, 2, 2, counts[0], false);

    // Houses: eight to a thousand citizens, near the middle.
    let houses = (info.population * 8).max(1);
    let mut rnd_loc = 3i32;
    let mut h = 0;
    while h < houses {
        let col = 10 + random(&mut rng, rnd_loc + 1) - rnd_loc / 2;
        let row = 6 + random(&mut rng, rnd_loc + 1) - rnd_loc / 2;
        if (0..COLS as i32).contains(&col)
            && (0..ROWS as i32).contains(&row)
            && g[row as usize][col as usize] == Cell::Open
        {
            g[row as usize][col as usize] = Cell::House;
            h += 1;
        } else {
            if rnd_loc < 30 && random(&mut rng, 4) == 1 {
                rnd_loc += 1;
            }
            if random(&mut rng, 4) == 1 {
                h += 1; // gives up on this one now and then
            }
        }
    }

    // Trees and rocks.
    let trees = if info.many_trees {
        80 + random(&mut rng, 20)
    } else {
        5 + random(&mut rng, 8) + random(&mut rng, 8)
    };
    let rocks = if info.many_rocks {
        20 + random(&mut rng, 10)
    } else {
        random(&mut rng, 8) + random(&mut rng, 8)
    };
    for (count, kind) in [(trees, Cell::Tree), (rocks, Cell::Rock)] {
        let mut rnd_loc = 6i32;
        let mut i = 0;
        let mut guard = 0;
        while i < count && guard < 4000 {
            guard += 1;
            let col = 10 + random(&mut rng, rnd_loc + 1) - rnd_loc / 2;
            let row = 6 + random(&mut rng, rnd_loc + 1) - rnd_loc / 2;
            if (0..COLS as i32).contains(&col)
                && (0..ROWS as i32).contains(&row)
                && g[row as usize][col as usize] == Cell::Open
            {
                g[row as usize][col as usize] = kind;
                i += 1;
            } else {
                if rnd_loc < 30 && random(&mut rng, 4) == 1 {
                    rnd_loc += 1;
                }
                if random(&mut rng, 2) != 1 {
                    // keep trying this one
                } else {
                    i += 1;
                }
            }
        }
    }

    // Now the buildings go on their footprints: the anchor is the bottom-left cell.
    let mut used = [0usize; 4];
    let mut put = |g: &mut Grid, shape: u8, cell: Cell| {
        let shape = usize::from(shape.min(3));
        let (spots, rows) = [(&s22, 2), (&s23, 2), (&s32, 3), (&s33, 3)][shape];
        let i = used[shape];
        if i < spots.rows.len() {
            g[spots.rows[i] + rows - 1][spots.cols[i]] = cell;
        }
        used[shape] += 1;
    };
    for &(cell, shape) in &info.magic {
        put(&mut g, shape, cell);
    }
    let mut ordered = info.buildings.clone();
    ordered.sort_by_key(|&(n, _)| n);
    for (num, shape) in ordered {
        put(&mut g, shape, Cell::Building(num));
    }
    if let Some(picture) = info.fortress {
        g[8][10] = Cell::Fortress(picture);
    }
    if let Some(p) = info.port {
        g[8][2] = Cell::Building(p);
    }
    g
}

pub const DRAWS_PER_SECOND: f64 = 18.0;

/// The animation counter after `draws` draws (`cityscape_bldg_anim_ctr` and the others): the
/// counter is the draw count over six, and when the count reaches `wrap` it goes back to six.
/// Buildings and walls wrap at 60 (counter 1 to 9), the water at 84 (1 to 13).
pub fn anim_counter(draws: u64, wrap: u64) -> usize {
    let itr = if draws < wrap {
        draws
    } else {
        6 + (draws - 6) % (wrap - 6)
    };
    (itr / 6) as usize
}

/// The frame a counter shows of a picture with `frames` frames: past the last it loops back to
/// the first (`Set_Animation_Frame`).
pub fn looped_frame(counter: usize, frames: usize) -> usize {
    if frames == 0 {
        0
    } else {
        counter % frames
    }
}

/// How many times the water is drawn over the ground: the layers add up from the first frame
/// of the river or ocean picture, each draw taking the next frame (`FLIC_Draw` moves on).
pub fn water_layers(water_counter: usize) -> usize {
    water_counter / 2 + 1
}

/// Where the pictures of the Spell Wards stand along the bottom, left to right, by realm. The
/// pictures are the spell table's, as are those of the spells beside them.
pub const REALM_WARDS: &[(&str, f32)] = &[
    ("death", 8.0),
    ("chaos", 29.0),
    ("nature", 50.0),
    ("life", 71.0),
    ("sorcery", 92.0),
];
/// The height of the ward row below the top of the picture.
pub const WARD_ROW: f32 = 83.0;

/// Rubble of a sold building, by the building's shape (`cityscap.lbx` 105 to 108).
pub fn rubble_picture(shape: u8) -> usize {
    105 + usize::from(shape.min(3))
}

/// Whether the build-in effect hides the pixel `(x, y)` of the new building at `percent`
/// (`Vanish_Bitmap`): each pixel has a threshold from one to a hundred that changes with every
/// draw, and it shows once the percent reaches it.
pub fn vanished(x: u32, y: u32, draw: u64, percent: u32) -> bool {
    let mut h = u64::from(x) << 32 ^ u64::from(y) ^ draw.wrapping_mul(0x9e37_79b9_7f4a_7c15);
    h ^= h >> 30;
    h = h.wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h ^= h >> 27;
    h = h.wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^= h >> 31;
    (h % 100) as u32 + 1 > percent
}

/// Screen position of a cell relative to the cityscape's top-left, as in
/// `Cityscape_Draw_Buildings`: rows slant to the left, and each road takes two pixels.
pub fn cell_position(row: usize, col: usize) -> (f32, f32) {
    let r = row as i32;
    let c = col as i32;
    let mut y = (r - 1) * 5;
    for edge in [4, 8, 13] {
        if r > edge {
            y -= 2;
        }
    }
    y += 27;
    let mut x = c * 10;
    for edge in [3, 8, 13, 18] {
        if c > edge {
            x -= 2;
        }
    }
    x += 27 - (y - 27);
    (x as f32, y as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(population: u32, buildings: &[(u16, u8)]) -> CityInfo {
        CityInfo {
            population,
            buildings: buildings.to_vec(),
            seed: 0x2895 + 10 * 12,
            ..Default::default()
        }
    }

    fn count(g: &Grid, v: Cell) -> usize {
        g.iter().flatten().filter(|&&c| c == v).count()
    }

    #[test]
    fn the_layout_is_the_same_every_time_and_follows_the_seed() {
        let i = info(6, &[(3, 2), (16, 1)]);
        assert_eq!(make_layout(&i), make_layout(&i));
        let other = CityInfo {
            seed: i.seed + 1,
            ..i.clone()
        };
        assert_ne!(make_layout(&i), make_layout(&other));
    }

    #[test]
    fn roads_and_corners_are_reserved() {
        let g = make_layout(&info(3, &[]));
        assert_eq!(g[0][3], Cell::Road);
        assert_eq!(g[5][8], Cell::Road);
        assert_eq!(g[14][10], Cell::Road);
        assert_eq!(g[4][4], Cell::Road);
        assert_eq!(g[14][0], Cell::Unusable);
        assert_eq!(g[2][20], Cell::Unusable);
        assert_eq!(g[0][18], Cell::Unusable);
    }

    #[test]
    fn every_building_gets_a_cell_with_its_own_footprint() {
        // One of each footprint: 3x2, 2x3, 3x3 and 2x2.
        let built = [(3, 2), (16, 1), (9, 3), (11, 0)];
        let g = make_layout(&info(8, &built));
        for (num, _) in built {
            assert_eq!(count(&g, Cell::Building(num)), 1, "building {num}");
        }
    }

    #[test]
    fn a_typical_city_fits_everything_and_a_huge_one_fits_most() {
        // Ten ordinary buildings of mixed shapes always find room.
        let some: Vec<(u16, u8)> = (0..10).map(|i| (i, (i % 4) as u8)).collect();
        // Far more than the grid holds: the placer gives up on what does not fit.
        let all: Vec<(u16, u8)> = (0..40).map(|i| (i, (i % 4) as u8)).collect();
        for seed in 0..40 {
            let typical = make_layout(&CityInfo {
                population: 12,
                buildings: some.clone(),
                seed,
                ..Default::default()
            });
            for &(num, _) in &some {
                assert_eq!(
                    count(&typical, Cell::Building(num)),
                    1,
                    "seed {seed}: building {num} was lost"
                );
            }
            let huge = make_layout(&CityInfo {
                population: 20,
                buildings: all.clone(),
                seed,
                ..Default::default()
            });
            assert_eq!(huge[0][4], Cell::Road);
            assert_eq!(huge[14][0], Cell::Unusable);
            let placed = all
                .iter()
                .filter(|&&(num, _)| count(&huge, Cell::Building(num)) == 1)
                .count();
            assert!(
                placed >= 10,
                "seed {seed}: only {placed} of {} placed",
                all.len()
            );
        }
    }

    #[test]
    fn houses_follow_the_population_and_trees_the_terrain() {
        // Placement gives up on a house, a tree or a rock now and then, so one layout proves
        // nothing: the claims are about the sum over many seeds (any seed, not a lucky one).
        let total = |make: &dyn Fn(u64) -> CityInfo, v: Cell| -> usize {
            (0..40)
                .map(|seed| count(&make_layout(&make(seed)), v))
                .sum()
        };
        let with = |population, seed| CityInfo {
            seed,
            ..info(population, &[])
        };
        for seed in 0..40 {
            assert!(
                count(&make_layout(&with(1, seed)), Cell::House) >= 1,
                "seed {seed}: the smallest city has no house"
            );
        }
        assert!(total(&|s| with(20, s), Cell::House) > total(&|s| with(1, s), Cell::House));
        let forest = |seed| CityInfo {
            many_trees: true,
            ..with(3, seed)
        };
        assert!(total(&forest, Cell::Tree) > total(&|s| with(3, s), Cell::Tree));
        let rocky = |seed| CityInfo {
            many_rocks: true,
            ..with(3, seed)
        };
        assert!(total(&rocky, Cell::Rock) > total(&|s| with(3, s), Cell::Rock));
    }

    #[test]
    fn the_fortress_and_the_port_take_fixed_places() {
        let g = make_layout(&CityInfo {
            fortress: Some(1),
            port: Some(13),
            ..info(3, &[])
        });
        assert_eq!(g[8][10], Cell::Fortress(1));
        assert_eq!(
            g[8][2],
            Cell::Building(13),
            "the port sits at the water's edge"
        );
        let magic = vec![(Cell::Circle(2), 1), (Cell::Magic(3), 0)];
        let g = make_layout(&CityInfo {
            magic: magic.clone(),
            ..info(3, &[])
        });
        for (cell, _) in magic {
            assert_eq!(count(&g, cell), 1, "{cell:?}");
        }
    }

    #[test]
    fn cells_are_drawn_sheared_with_gaps_at_the_roads() {
        assert_eq!(cell_position(1, 0), (27.0, 27.0));
        // One row down moves five pixels down and five left.
        assert_eq!(cell_position(2, 0), (22.0, 32.0));
        // Crossing a road column costs two pixels.
        assert_eq!(cell_position(1, 3), (57.0, 27.0));
        assert_eq!(cell_position(1, 4), (65.0, 27.0));
    }
    #[test]
    fn counters_loop_like_the_originals() {
        // The first draw shows counter 0; after that the counter is the draw count over six.
        assert_eq!(anim_counter(0, 60), 0);
        assert_eq!(anim_counter(5, 60), 0);
        assert_eq!(anim_counter(6, 60), 1);
        assert_eq!(anim_counter(59, 60), 9);
        // At the wrap the count goes back to six, so counter 1 again, never 0.
        assert_eq!(anim_counter(60, 60), 1);
        assert_eq!(anim_counter(113, 60), 9);
        assert_eq!(anim_counter(114, 60), 1);
        assert_eq!(anim_counter(83, 84), 13);
        assert_eq!(anim_counter(84, 84), 1);
        assert_eq!(looped_frame(9, 9), 0);
        assert_eq!(looped_frame(4, 9), 4);
        assert_eq!(water_layers(0), 1);
        assert_eq!(water_layers(13), 7);
    }

    #[test]
    fn the_new_building_fades_in() {
        let shown = |p| {
            (0..40u32)
                .flat_map(|x| (0..40u32).map(move |y| (x, y)))
                .filter(|&(x, y)| !vanished(x, y, 3, p))
                .count()
        };
        assert!(shown(0) < 40, "{}", shown(0));
        assert_eq!(shown(100), 1600);
        assert!(shown(30) < shown(60) && shown(60) < shown(90));
    }
}
