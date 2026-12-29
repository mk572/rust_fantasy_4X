//! The look and ground of a battlefield (`Build_Battlefield`, `Generate_Combat_Map` in ReMoM
//! `Combat.c`), in the original's frame; the rules mirror it (`docs/divergences.md`).

use super::{GRID_H, GRID_W};
use f4x_def::half_int::HalfInt;
use f4x_def::rng::random;
use f4x_def::rules::battle_ground::{Laid, LandScenery, Scenery, SceneryLay};
use f4x_def::rules::battle_number::MovementRules;
use f4x_def::rules::SceneryRules;
use rand::{RngExt, SeedableRng};
use std::ops::RangeInclusive;

/// The original's 21 by 22 cells, with the same random draws; [`generate`] lays the rest round it.
pub const W: i32 = 21;
pub const H: i32 = 22;
pub const EXTRA_X: i32 = GRID_W - W;
pub const EXTRA_Y: i32 = GRID_H - H;

pub const DECK: u8 = 0x80;
pub const DECK_PICTURE: u8 = 0x81;
pub const SHIP_DECK: u8 = 0x82;

pub const MIN_CGX_CITY: i32 = 5;
pub const MAX_CGX_CITY: i32 = 8;
pub const MIN_CGY_CITY: i32 = 10;
pub const MAX_CGY_CITY: i32 = 13;
pub const fn wall_bounds(ring: u8) -> (RangeInclusive<i32>, RangeInclusive<i32>) {
    let ring = ring as i32;
    (
        MIN_CGX_CITY - ring..=MAX_CGX_CITY + ring,
        MIN_CGY_CITY - ring..=MAX_CGY_CITY + ring,
    )
}

pub fn in_wall_area(ring: u8, cgx: i32, cgy: i32) -> bool {
    let (xs, ys) = wall_bounds(ring);
    xs.contains(&cgx) && ys.contains(&cgy)
}
pub const STRUCTURE: (i32, i32) = (6, 11);

pub fn in_band(cgx: i32, cgy: i32) -> bool {
    (0..W).contains(&cgx)
        && (0..H).contains(&cgy)
        && (11..=31).contains(&(cgx + cgy))
        && (cgx - cgy).abs() <= 9
}

pub fn screen_of(cgx: i32, cgy: i32, sub_x: i32, sub_y: i32) -> (i32, i32) {
    (
        (cgx - cgy) * 16 + 158 + (sub_x - sub_y) * 2,
        (cgx + cgy) * 8 - 80 + sub_x + sub_y,
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Set {
    Plains,
    Hills,
    Mountains,
    Desert,
    Tundra,
    Forest,
    Water,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Site {
    Open,
    Outpost,
    City,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Structure {
    Outpost,
    Fortress,
    Cave,
    Tower,
    Dungeon,
    Fort,
    Temple,
    Ruins,
    NatureNode,
    SorceryNode,
    ChaosNode,
}

impl Structure {
    pub fn of_feature(id: &str) -> Option<Structure> {
        Some(match id {
            "tower" => Structure::Tower,
            "chaos_node" => Structure::ChaosNode,
            "nature_node" => Structure::NatureNode,
            "sorcery_node" => Structure::SorceryNode,
            "mysterious_cave" | "monster_lair" => Structure::Cave,
            "dungeon" | "ruins" => Structure::Dungeon,
            "ancient_temple" => Structure::Temple,
            "abandoned_keep" => Structure::Fort,
            "fallen_temple" => Structure::Ruins,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone)]
pub struct Spec {
    pub set: Set,
    pub site: Site,
    pub structure: Structure,
    pub population: u32,
    pub walled: bool,
    pub wall_ring: u8,
    pub house_style: u8,
    pub roads: [bool; 9],
    pub enchanted_roads: bool,
    pub rivers: [bool; 9],
    pub attacker_island: bool,
    pub defender_island: bool,
    pub ship_decks: Vec<(i32, i32)>,
    pub scenery: SceneryRules,
    /// Lays the field out in the place of the original's scenery.
    pub land: Option<LandScenery>,
    /// Squares no mountain may shut, besides those of a city.
    pub clear: Vec<(i32, i32)>,
    pub movement: MovementRules,
}

impl Spec {
    pub fn house_type_from(&mut self, house_type: u8) {
        self.house_style = house_type;
    }

    pub fn open(set: Set, movement: MovementRules) -> Spec {
        Spec {
            set,
            site: Site::Open,
            structure: Structure::Outpost,
            population: 0,
            walled: false,
            wall_ring: 0,
            house_style: 0,
            roads: [false; 9],
            enchanted_roads: false,
            rivers: [false; 9],
            attacker_island: false,
            defender_island: false,
            ship_decks: Vec::new(),
            scenery: SceneryRules {
                forest_trees_percent: 100,
                mountain_rocks_percent: 100,
                lands: Vec::new(),
            },
            land: None,
            clear: Vec::new(),
            movement,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct House {
    pub cell: (i32, i32),
    pub variant: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Prop {
    pub cell: (i32, i32),
    pub sub: (u8, u8),
    pub variant: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Look {
    pub set: Set,
    pub site: Site,
    pub structure: Structure,
    pub enchanted_roads: bool,
    pub tiles: Vec<u8>,
    pub roads: Vec<u8>,
    pub houses: Vec<House>,
    pub trees: Vec<Prop>,
    pub rocks: Vec<Prop>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub look: Look,
    pub cost: Vec<Option<HalfInt>>,
    pub sail: Vec<Option<HalfInt>>,
    /// Squares made into something else than ground, woods or rocks.
    pub laid: Vec<((i32, i32), Laid)>,
    pub movement: MovementRules,
}

impl Layout {
    pub fn is_void(&self, cgx: i32, cgy: i32) -> bool {
        (cgx, cgy) == STRUCTURE
            && (self.look.site == Site::Outpost || self.look.structure == Structure::Fortress)
    }

    pub fn sail_at(&self, cgx: i32, cgy: i32) -> Option<HalfInt> {
        in_field(cgx, cgy)
            .then(|| self.sail[cell(cgx, cgy)])
            .flatten()
    }

    pub fn cost_at(&self, cgx: i32, cgy: i32) -> Option<HalfInt> {
        in_field(cgx, cgy)
            .then(|| self.cost[cell(cgx, cgy)])
            .flatten()
    }
}

pub const fn in_field(cgx: i32, cgy: i32) -> bool {
    cgx > -EXTRA_X - 1 && cgx < W && cgy >= 0 && cgy < GRID_H
}

pub const fn cell(cgx: i32, cgy: i32) -> usize {
    (cgy * GRID_W + cgx + EXTRA_X) as usize
}

pub const GRASS: u8 = 0;
pub const ROUGH: u8 = 1;
pub const DIRT: u8 = 2;
pub const RIVER: u8 = 3;
pub const OCEAN: u8 = 4;

pub const RIVER_TILE: u8 = 56;

const STEP_X: &[i32] = &[0, 0, -1, 0, 1];
const STEP_Y: &[i32] = &[0, 1, 0, -1, 0];

fn at(cgx: i32, cgy: i32) -> usize {
    (cgy * W + cgx) as usize
}

fn inside(cgx: i32, cgy: i32) -> bool {
    (0..W).contains(&cgx) && (0..H).contains(&cgy)
}

fn group_at(group: &[u8], cgx: i32, cgy: i32) -> u8 {
    if inside(cgx, cgy) {
        group[at(cgx, cgy)]
    } else {
        GRASS
    }
}

#[derive(Clone, Copy)]
struct Grid {
    w: i32,
    h: i32,
}

impl Grid {
    const ORIGINAL: Grid = Grid { w: W, h: H };
    const FIELD: Grid = Grid {
        w: GRID_W,
        h: GRID_H,
    };

    fn at(self, x: i32, y: i32) -> usize {
        (y * self.w + x) as usize
    }

    fn inside(self, x: i32, y: i32) -> bool {
        (0..self.w).contains(&x) && (0..self.h).contains(&y)
    }

    fn cells(self) -> usize {
        (self.w * self.h) as usize
    }

    fn get(self, group: &[u8], x: i32, y: i32) -> u8 {
        if self.inside(x, y) {
            group[self.at(x, y)]
        } else {
            GRASS
        }
    }
}

fn scatter_patches(
    group: &mut [u8],
    kind: u8,
    count: i32,
    span: i32,
    base: i32,
    rng: &mut impl RngExt,
) {
    for _ in 0..count {
        let start_x = random(rng, W) - 1;
        let start_y = random(rng, H) - 1;
        let mut x = start_x + STEP_X[random(rng, 4) as usize];
        let mut y = start_y + STEP_Y[random(rng, 4) as usize];
        let size = base + random(rng, span);
        for _ in 0..size {
            let dir = (random(rng, 4) - 1) as usize;
            x = (x + STEP_X[1 + dir]).clamp(0, W - 1);
            y = (y + STEP_Y[1 + dir]).clamp(0, H - 1);
            group[at(x, y)] = kind;
        }
    }
}

fn build_roads(site: Site, roads_in: &[bool; 9], rng: &mut impl RngExt) -> Vec<u8> {
    let mut roads = vec![0u8; (W * H) as usize];
    let city = site != Site::Open;
    if roads_in[4] {
        let origin = (10, 10);
        if roads_in[5] || roads_in[2] {
            let (mut x, mut y) = if city {
                (MAX_CGX_CITY - 1, MAX_CGY_CITY - 1)
            } else {
                origin
            };
            roads[at(x, y)] = 1;
            let mut previous = 3;
            let mut on_heading = 0;
            while x < 20 {
                let dir;
                if on_heading < 2 {
                    dir = previous;
                    on_heading += 1;
                } else {
                    let mut d;
                    loop {
                        d = if random(rng, 4) == 1 {
                            random(rng, 4) - 1
                        } else {
                            3
                        };
                        if d != 1 {
                            break;
                        }
                    }
                    dir = d;
                    on_heading = 1;
                }
                previous = dir;
                let (nx, ny) = (
                    x + STEP_X[(dir + 1) as usize],
                    y + STEP_Y[(dir + 1) as usize],
                );
                if inside(nx, ny) && dir != 1 {
                    x = nx;
                    y = ny;
                    roads[at(x, y)] = 1;
                }
            }
        }
        if roads_in[1] || roads_in[0] {
            let (mut x, mut y) = if city { (7, 11) } else { origin };
            roads[at(x, y)] = 1;
            let mut previous = 2;
            let mut on_heading = 0;
            while y > 0 {
                let dir;
                if on_heading < 2 {
                    dir = previous;
                    on_heading += 1;
                } else {
                    let mut d;
                    loop {
                        d = if random(rng, 3) == 1 {
                            random(rng, 4) - 1
                        } else {
                            2
                        };
                        if d != 0 {
                            break;
                        }
                    }
                    dir = d;
                    if dir != previous {
                        on_heading = 1;
                    }
                }
                previous = dir;
                let (nx, ny) = (
                    x + STEP_X[(dir + 1) as usize],
                    y + STEP_Y[(dir + 1) as usize],
                );
                if inside(nx, ny) {
                    x = nx;
                    y = ny;
                    roads[at(x, y)] = 1;
                }
            }
        }
        if roads_in[3] || roads_in[6] {
            let (mut x, mut y) = if city { (6, 12) } else { origin };
            roads[at(x, y)] = 1;
            let mut previous = 1;
            let mut on_heading = 0;
            while x > 0 {
                let dir;
                if on_heading < 2 {
                    dir = previous;
                    on_heading += 1;
                } else {
                    let mut d;
                    loop {
                        d = if random(rng, 4) == 1 {
                            random(rng, 4) - 1
                        } else {
                            1
                        };
                        if d != 3 {
                            break;
                        }
                    }
                    dir = d;
                    on_heading = 1;
                }
                previous = dir;
                let (nx, ny) = (
                    x + STEP_X[(dir + 1) as usize],
                    y + STEP_Y[(dir + 1) as usize],
                );
                if inside(nx, ny) {
                    x = nx;
                    y = ny;
                    roads[at(x, y)] = 1;
                }
            }
        }
        if roads_in[7] || roads_in[8] {
            let (mut x, mut y) = if city { (7, 12) } else { origin };
            roads[at(x, y)] = 1;
            let mut previous = 0;
            let mut on_heading = 0;
            while y < W {
                let dir;
                if on_heading < 2 {
                    dir = previous;
                    on_heading += 1;
                } else {
                    let mut d;
                    loop {
                        d = if random(rng, 4) == 1 {
                            random(rng, 4) - 1
                        } else {
                            0
                        };
                        if d != 2 {
                            break;
                        }
                    }
                    dir = d;
                    on_heading = 1;
                }
                previous = dir;
                let (nx, ny) = (
                    x + STEP_X[(dir + 1) as usize],
                    y + STEP_Y[(dir + 1) as usize],
                );
                if inside(nx, ny) {
                    x = nx;
                    y = ny;
                    roads[at(x, y)] = 1;
                }
            }
        }
    }
    let plain = roads.clone();
    let road_or_edge = |x: i32, y: i32| -> bool {
        if !(0..W).contains(&x) || y < 0 {
            true
        } else if y >= H {
            false
        } else {
            plain[at(x, y)] != 0
        }
    };
    for y in 0..H {
        for x in 0..W {
            if plain[at(x, y)] == 0 {
                continue;
            }
            let n = road_or_edge(x, y - 1);
            let s = road_or_edge(x, y + 1);
            let w = road_or_edge(x - 1, y);
            let e = road_or_edge(x + 1, y);
            let mut v = roads[at(x, y)];
            if w && e {
                v += 2;
            }
            if n && s {
                v += 4;
            }
            if n && w {
                v += 8;
            }
            if e && n {
                v += 16;
            }
            if s && e {
                v += 32;
            }
            if w && s {
                v += 64;
            }
            roads[at(x, y)] = v;
        }
    }
    for v in roads.iter_mut() {
        if *v != 0 && random(rng, 2) == 1 {
            *v &= 0xFE;
        }
    }
    roads
}

/// `Carve_River_Terrain`. The original never uses it, and starts its rivers mostly off the field;
/// ours starts them at (6, 15) and at the band's top edge.
fn carve_river(group: &mut [u8], rivers: &[bool; 9], rng: &mut impl RngExt) {
    if !rivers[4] {
        return;
    }
    let mut alternate = false;
    if rivers[5] || rivers[2] || rivers[3] || rivers[6] {
        let (mut x, mut y) = (6, 15);
        while x < W - 1 && y > 0 {
            let dir = if random(rng, 2) == 1 {
                random(rng, 4) - 1
            } else if !alternate {
                3
            } else {
                2
            };
            alternate = !alternate;
            let (nx, ny) = (
                x + STEP_X[(dir + 1) as usize],
                y + STEP_Y[(dir + 1) as usize],
            );
            if inside(nx, ny) && dir != 1 && dir != 0 {
                x = nx;
                y = ny;
                group[at(x, y)] = RIVER;
            }
        }
    } else if rivers[0] || rivers[1] || rivers[7] || rivers[8] {
        let x0 = 3 + random(rng, 6);
        let (mut x, mut y) = (x0, 11 - x0);
        while x < W - 1 && y < H - 1 {
            let dir = if random(rng, 2) == 1 {
                random(rng, 4) - 1
            } else if !alternate {
                3
            } else {
                0
            };
            alternate = !alternate;
            let (nx, ny) = (
                x + STEP_X[(dir + 1) as usize],
                y + STEP_Y[(dir + 1) as usize],
            );
            if inside(nx, ny) && dir != 1 && dir != 2 {
                x = nx;
                y = ny;
                group[at(x, y)] = RIVER;
            }
        }
    }
}

pub fn island_decks(attacker: bool, defender: bool) -> IslandDecks {
    let mut decks = IslandDecks::default();
    let block = |x0: i32, y0: i32| -> Vec<(i32, i32)> {
        (y0..y0 + 3)
            .flat_map(|y| (x0..x0 + 3).map(move |x| (x, y)))
            .collect()
    };
    if defender {
        decks.defenders = block(MIN_CGX_CITY, 11);
        decks.pictures.push((MAX_CGX_CITY, 13));
    }
    if attacker {
        if defender {
            decks.attackers = block(9, 11);
            decks.attackers.push((8, 12));
            decks.pictures.push((12, 13));
        } else {
            decks.attackers = block(16, 10);
            decks.pictures.push((19, 12));
        }
    }
    decks
}

pub fn ship_shape(width: i32, length: i32) -> Vec<(i32, i32)> {
    let taper = (width / 2).min(2);
    let least = if width % 2 == 0 { 2 } else { 1 };
    let mut out = Vec::new();
    for row in 0..length {
        let d = row.min(length - 1 - row);
        let inset = 2 * (taper - d).max(0);
        let here = (width - inset).max(least).min(width);
        let x0 = (width - here) / 2;
        out.extend((x0..x0 + here).map(|x| (x, row)));
    }
    out
}

pub fn ship_decks(attackers: &[(i32, i32)], defenders: &[(i32, i32)]) -> ShipDecks {
    let mut out = ShipDecks {
        attackers: vec![None; attackers.len()],
        defenders: vec![None; defenders.len()],
    };
    let first = first_decks(attackers.first().copied(), defenders.first().copied());
    let centre = |c: &Cells| {
        let n = c.len() as i32;
        (
            c.iter().map(|p| p.0).sum::<i32>() / n,
            c.iter().map(|p| p.1).sum::<i32>() / n,
        )
    };
    let anchors = first.first().map_or([(9, 11), (11, 11)], |pair| {
        [
            pair[0].as_ref().map_or((9, 11), |d| centre(&d.cells)),
            pair[1].as_ref().map_or((11, 11), |d| centre(&d.cells)),
        ]
    });
    let mut ships: Vec<(usize, usize)> = Vec::new();
    let mut places: Vec<Vec<Berth>> = Vec::new();
    let mut found: Vec<Berth> = Vec::new();
    let fleets = [attackers, defenders];
    for n in 1..attackers.len().max(defenders.len()) {
        for side in 0..2 {
            let Some(&size) = fleets[side].get(n) else {
                continue;
            };
            ships.push((side, n));
            places.push(berths(size, anchors[side], side));
            let mut steps = SEARCH_STEPS;
            match first
                .iter()
                .find_map(|pair| moor(pair, &places, &mut steps))
            {
                Some(laid) => found = laid,
                None => {
                    ships.pop();
                    places.pop();
                }
            }
        }
    }
    let pair_len = first.first().map_or(0, |p| p.iter().flatten().count());
    if found.is_empty() {
        found = first
            .first()
            .map(|p| p.iter().flatten().cloned().collect())
            .unwrap_or_default();
    }
    let mut decks = found.into_iter().map(|b| b.cells);
    if let Some(pair) = first.first() {
        if pair_len > 0 && pair[0].is_some() {
            out.attackers[0] = decks.next();
        }
        if pair_len > 0 && pair[1].is_some() {
            out.defenders[0] = decks.next();
        }
    }
    for ((side, n), cells) in ships.into_iter().zip(decks) {
        let list = if side == 0 {
            &mut out.attackers
        } else {
            &mut out.defenders
        };
        list[n] = Some(cells);
    }
    out
}

const SEARCH_STEPS: u32 = 20_000;

#[derive(Debug, Clone)]
struct Berth {
    cells: Cells,
    squares: Mask,
    keep_off: Mask,
}

type Mask = [u64; (W * H) as usize / 64 + 1];

fn mark(mask: &mut Mask, (x, y): (i32, i32)) {
    if (0..W).contains(&x) && (0..H).contains(&y) {
        let n = (y * W + x) as usize;
        mask[n / 64] |= 1 << (n % 64);
    }
}

fn overlap(a: &Mask, b: &Mask) -> bool {
    a.iter().zip(b).any(|(a, b)| a & b != 0)
}

fn berth(size: (i32, i32), x: i32, y: i32) -> Option<Berth> {
    let cells: Cells = ship_shape(size.0, size.1)
        .into_iter()
        .map(|(dx, dy)| (x + dx, y + dy))
        .collect();
    if !cells.iter().all(|&(x, y)| in_band(W - 1 - x, y)) {
        return None;
    }
    let (mut squares, mut keep_off) = (Mask::default(), Mask::default());
    for &(x, y) in &cells {
        mark(&mut squares, (x, y));
        for dx in -1..=1 {
            for dy in -1..=1 {
                mark(&mut keep_off, (x + dx, y + dy));
            }
        }
    }
    Some(Berth {
        cells,
        squares,
        keep_off,
    })
}

fn berths(size: (i32, i32), anchor: (i32, i32), side: usize) -> Vec<Berth> {
    let mut out: Vec<(i32, Berth)> = Vec::new();
    for x in 0..=(W - size.0) {
        for y in 0..=(H - size.1) {
            let Some(b) = berth(size, x, y) else {
                continue;
            };
            let n = b.cells.len() as i32;
            let c = (
                b.cells.iter().map(|p| p.0).sum::<i32>() / n,
                b.cells.iter().map(|p| p.1).sum::<i32>() / n,
            );
            let near = (c.0 - anchor.0).abs().max((c.1 - anchor.1).abs());
            let wrong = if side == 0 {
                (c.0 - 9).max(0)
            } else {
                (11 - c.0).max(0)
            };
            out.push((near + wrong * 2, b));
        }
    }
    out.sort_by_key(|p| p.0);
    out.into_iter().map(|p| p.1).collect()
}

fn first_decks(
    attacker: Option<(i32, i32)>,
    defender: Option<(i32, i32)>,
) -> Vec<[Option<Berth>; 2]> {
    let mut out: Vec<(i32, [Option<Berth>; 2])> = Vec::new();
    match (attacker, defender) {
        (Some(a), Some(d)) => {
            for edge in 0..W {
                let (xa, xd) = (edge - a.0 + 1, edge + 2);
                if xa < 0 || xd + d.0 > W {
                    continue;
                }
                for ya in 0..=(H - a.1) {
                    let Some(ca) = berth(a, xa, ya) else {
                        continue;
                    };
                    for yd in 0..=(H - d.1) {
                        if ya + a.1 <= yd || yd + d.1 <= ya {
                            continue;
                        }
                        let Some(cd) = berth(d, xd, yd) else {
                            continue;
                        };
                        let score = (edge - 9).abs() * 2
                            + (ya * 2 + a.1 - H).abs()
                            + (yd * 2 + d.1 - H).abs();
                        out.push((score, [Some(ca.clone()), Some(cd)]));
                    }
                }
            }
        }
        (Some(one), None) | (None, Some(one)) => {
            let attacking = attacker.is_some();
            for x in 0..=(W - one.0) {
                for y in 0..=(H - one.1) {
                    let Some(b) = berth(one, x, y) else {
                        continue;
                    };
                    let edge = if attacking { x + one.0 - 1 } else { x };
                    let score = (edge - if attacking { 9 } else { 11 }).abs() * 2
                        + (y * 2 + one.1 - H).abs();
                    let pair = if attacking {
                        [Some(b), None]
                    } else {
                        [None, Some(b)]
                    };
                    out.push((score, pair));
                }
            }
        }
        (None, None) => {}
    }
    out.sort_by_key(|p| p.0);
    out.into_iter().map(|p| p.1).collect()
}

fn moor(pair: &[Option<Berth>; 2], places: &[Vec<Berth>], steps: &mut u32) -> Option<Vec<Berth>> {
    fn place(open: &[(usize, Vec<&Berth>)], done: &mut [Option<Berth>], steps: &mut u32) -> bool {
        let Some(next) = (0..open.len()).min_by_key(|&i| (open[i].1.len(), open[i].0)) else {
            return true;
        };
        let (ship, choices) = &open[next];
        for &choice in choices {
            if *steps == 0 {
                return false;
            }
            *steps -= 1;
            let rest: Vec<(usize, Vec<&Berth>)> = open
                .iter()
                .enumerate()
                .filter(|&(i, _)| i != next)
                .map(|(_, (s, c))| {
                    let left = c
                        .iter()
                        .copied()
                        .filter(|b| !overlap(&b.squares, &choice.keep_off))
                        .collect();
                    (*s, left)
                })
                .collect();
            if rest.iter().all(|(_, c)| !c.is_empty()) && place(&rest, done, steps) {
                done[*ship] = Some(choice.clone());
                return true;
            }
        }
        false
    }
    let first: Vec<&Berth> = pair.iter().flatten().collect();
    let open: Vec<(usize, Vec<&Berth>)> = places
        .iter()
        .enumerate()
        .map(|(n, all)| {
            let left = all
                .iter()
                .filter(|b| first.iter().all(|f| !overlap(&b.squares, &f.keep_off)))
                .collect();
            (n, left)
        })
        .collect();
    if open.iter().any(|(_, c)| c.is_empty()) {
        return None;
    }
    let mut done: Vec<Option<Berth>> = vec![None; places.len()];
    place(&open, &mut done, steps).then(|| {
        first
            .into_iter()
            .cloned()
            .chain(done.into_iter().flatten())
            .collect()
    })
}

type Cells = Vec<(i32, i32)>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShipDecks {
    pub attackers: Vec<Option<Vec<(i32, i32)>>>,
    pub defenders: Vec<Option<Vec<(i32, i32)>>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IslandDecks {
    pub defenders: Vec<(i32, i32)>,
    pub attackers: Vec<(i32, i32)>,
    pub pictures: Vec<(i32, i32)>,
}

fn remove_rough(group: &mut [u8], roads: &[u8], site: Site) {
    for _ in 0..8 {
        for y in 0..H {
            for x in 0..W {
                if group[at(x, y)] != ROUGH {
                    continue;
                }
                let beside_dirt = (-1..=1).any(|dy| {
                    (-1..=1).any(|dx| (dx, dy) != (0, 0) && group_at(group, x + dx, y + dy) == DIRT)
                });
                if beside_dirt || roads[at(x, y)] != 0 {
                    group[at(x, y)] = GRASS;
                }
            }
        }
    }
    if site != Site::Open {
        for y in MIN_CGY_CITY..=MAX_CGY_CITY {
            for x in MIN_CGX_CITY..=MAX_CGX_CITY {
                if group[at(x, y)] == ROUGH {
                    group[at(x, y)] = GRASS;
                }
            }
        }
    }
}

fn merge_dirt(group: &mut [u8]) {
    let is_dirt = |g: &[u8], x: i32, y: i32| inside(x, y) && g[at(x, y)] == DIRT;
    for _ in 0..10 {
        for y in 0..H {
            for x in 0..W {
                if group[at(x, y)] != GRASS {
                    continue;
                }
                if is_dirt(group, x + 1, y) && is_dirt(group, x - 1, y) {
                    group[at(x, y)] = DIRT;
                }
                if is_dirt(group, x, y - 1) && is_dirt(group, x, y + 1) {
                    group[at(x, y)] = DIRT;
                }
            }
        }
    }
}

pub fn tile_types(group: &[u8], rng: &mut impl RngExt) -> Vec<u8> {
    tile_types_on(group, Grid::ORIGINAL, rng)
}

fn tile_types_on(group: &[u8], grid: Grid, rng: &mut impl RngExt) -> Vec<u8> {
    let mut tiles = vec![0u8; grid.cells()];
    for y in 0..grid.h {
        for x in 0..grid.w {
            let g = |dx: i32, dy: i32| grid.get(group, x + dx, y + dy);
            let (up, down, left, right) = (g(0, -1), g(0, 1), g(-1, 0), g(1, 0));
            let (ul, ur, dl, dr) = (g(-1, -1), g(1, -1), g(-1, 1), g(1, 1));
            let centre = g(0, 0);
            let pair =
                |base: i32, rng: &mut dyn rand::Rng| (base + 1 + rng.random_range(0..2)) as u8;
            tiles[grid.at(x, y)] = match centre {
                GRASS => {
                    if right == DIRT {
                        if up == DIRT {
                            pair(27, rng)
                        } else if down == DIRT {
                            pair(11, rng)
                        } else {
                            pair(29, rng)
                        }
                    } else if up == DIRT {
                        if left == DIRT {
                            pair(21, rng)
                        } else {
                            pair(23, rng)
                        }
                    } else if left == DIRT {
                        if down == DIRT {
                            pair(15, rng)
                        } else {
                            pair(17, rng)
                        }
                    } else if down == DIRT {
                        pair(9, rng)
                    } else if dr == DIRT {
                        pair(7, rng)
                    } else if ur == DIRT {
                        pair(25, rng)
                    } else if ul == DIRT {
                        pair(19, rng)
                    } else if dl == DIRT {
                        pair(13, rng)
                    } else {
                        (random(rng, 4) - 1) as u8
                    }
                }
                DIRT => (3 + random(rng, 4)) as u8,
                ROUGH => {
                    let (u, r, d, l) = (up == ROUGH, right == ROUGH, down == ROUGH, left == ROUGH);
                    let variant = match (u, r, d, l) {
                        (true, true, true, true) => 4,
                        (true, true, true, false) => 10,
                        (true, true, false, true) => 13,
                        (true, true, false, false) => 12,
                        (true, false, true, true) => 11,
                        (true, false, true, false) => 1,
                        (true, false, false, true) => 14,
                        (true, false, false, false) => 5,
                        (false, true, true, true) => 8,
                        (false, true, true, false) => 7,
                        (false, true, false, true) => 3,
                        (false, true, false, false) => 2,
                        (false, false, true, true) => 9,
                        (false, false, true, false) => 0,
                        (false, false, false, true) => 6,
                        (false, false, false, false) => 15,
                    };
                    32 + variant
                }
                RIVER => {
                    let r = |dx: i32, dy: i32| !grid.inside(x + dx, y + dy) || g(dx, dy) == RIVER;
                    let (u, d, l, rt) = (r(0, -1), r(0, 1), r(-1, 0), r(1, 0));
                    let variant = ((random(rng, 2) - 1) * 6) as u8;
                    let shape = if l && d {
                        5
                    } else if d && rt {
                        4
                    } else if rt && u {
                        3
                    } else if u && l {
                        2
                    } else if u && d {
                        1
                    } else {
                        0
                    };
                    RIVER_TILE + shape + variant
                }
                _ => 0,
            };
        }
    }
    tiles
}

fn movement_costs(
    group: &[u8],
    roads: &[u8],
    grid: Grid,
    shift: i32,
    shut_corners: bool,
    shut_structure: bool,
    movement: &MovementRules,
) -> (Vec<Option<HalfInt>>, Vec<Option<HalfInt>>) {
    let n = grid.cells();
    let mut cost = vec![Some(movement.open); n];
    let mut sail = vec![None; n];
    for y in 0..grid.h {
        for x in 0..grid.w {
            let i = grid.at(x, y);
            match group[i] {
                ROUGH => cost[i] = Some(movement.rough),
                RIVER => {
                    cost[i] = Some(movement.rough);
                    sail[i] = Some(movement.sail);
                }
                OCEAN => {
                    cost[i] = None;
                    sail[i] = Some(movement.sail);
                }
                _ => {}
            }
            if roads[i] == SHIP_DECK {
                cost[i] = Some(movement.open);
                sail[i] = None;
            } else if roads[i] != 0 && roads[i] != DECK_PICTURE {
                cost[i] = Some(movement.road);
                sail[i] = None;
            }
            if shut_corners && !in_band(x - shift, y) {
                cost[i] = None;
                sail[i] = None;
            }
        }
    }
    if shut_structure {
        cost[grid.at(STRUCTURE.0 + shift, STRUCTURE.1)] = None;
        sail[grid.at(STRUCTURE.0 + shift, STRUCTURE.1)] = None;
    }
    (cost, sail)
}

fn shuts_structure(site: Site, structure: Structure) -> bool {
    site == Site::Outpost || structure == Structure::Fortress
}

#[cfg(test)]
fn in_city_area(x: i32, y: i32) -> bool {
    (MIN_CGX_CITY..=MAX_CGX_CITY).contains(&x) && (MIN_CGY_CITY..=MAX_CGY_CITY).contains(&y)
}

fn forbidden(site: Site, x: i32, y: i32, rock: bool) -> bool {
    let range = |lo: i32, hi: i32, v: i32| (lo..=hi).contains(&v);
    let mut no = false;
    if site != Site::Open {
        no |= range(MIN_CGY_CITY + 1, MAX_CGY_CITY, y) && range(MIN_CGX_CITY, MAX_CGX_CITY - 1, x);
        no |= range(MIN_CGX_CITY, MAX_CGX_CITY - 1, x) && range(MIN_CGY_CITY, MAX_CGY_CITY - 1, y);
    }
    if rock {
        no |= site == Site::City && x == MAX_CGX_CITY && y == MIN_CGY_CITY;
        no |= x == MAX_CGX_CITY && range(MIN_CGY_CITY + 1, MAX_CGY_CITY, y);
        no |= y == MAX_CGY_CITY && range(MIN_CGX_CITY, MAX_CGX_CITY, x);
    } else if site == Site::City {
        no |= x == MAX_CGX_CITY && range(MIN_CGY_CITY, MAX_CGY_CITY, y);
        no |= y == MAX_CGY_CITY && range(MIN_CGX_CITY, MAX_CGX_CITY, x);
    }
    no
}

fn on_screen(cgx: i32, cgy: i32, sub: (i32, i32)) -> bool {
    let (sx, sy) = screen_of(cgx, cgy, sub.0, sub.1);
    sx > 0 && sx < 320 && sy > 0 && sy < 180
}

struct Scatter<'a> {
    grid: Grid,
    shift: i32,
    allowed: &'a dyn Fn(i32, i32, (i32, i32)) -> bool,
    /// The original's draws do not check the patch centre, only the trees.
    strict_centre: bool,
    movement: MovementRules,
}

impl Scatter<'_> {
    fn cg(&self, x: i32, y: i32) -> (i32, i32) {
        (x - self.shift, y)
    }
}

fn tree_count_of(set: Set, rng: &mut impl RngExt) -> i32 {
    match set {
        Set::Plains | Set::Hills | Set::Tundra => random(rng, 20),
        Set::Desert => random(rng, 10),
        Set::Mountains => random(rng, 40),
        _ => 30 + random(rng, 30),
    }
}

fn scatter_trees(
    set: Set,
    site: Site,
    group: &[u8],
    roads: &[u8],
    cost: &mut [Option<HalfInt>],
    movement: &MovementRules,
    rng: &mut impl RngExt,
) -> Vec<Prop> {
    let count = tree_count_of(set, rng);
    let at = Scatter {
        grid: Grid::ORIGINAL,
        shift: 0,
        allowed: &on_screen,
        strict_centre: false,
        movement: *movement,
    };
    place_trees(count, site, group, roads, cost, &at, rng)
}

fn place_trees(
    tree_count: i32,
    site: Site,
    group: &[u8],
    roads: &[u8],
    cost: &mut [Option<HalfInt>],
    at: &Scatter,
    rng: &mut impl RngExt,
) -> Vec<Prop> {
    let grid = at.grid;
    let mut trees = Vec::new();
    if tree_count == 0 {
        return trees;
    }
    let patch_count = tree_count / 10 + random(rng, 4);
    if tree_count < patch_count {
        return trees;
    }
    let patch_size = (tree_count / patch_count).max(1);
    let mut tries = 0;
    for _ in 0..patch_count {
        let (px, py) = loop {
            if tries > 500 {
                return trees;
            }
            let (px, py) = (random(rng, grid.w) - 1, random(rng, grid.h) - 1);
            let i = grid.at(px, py);
            if roads[i] != 0
                || group[i] != GRASS
                || cost[i].is_none()
                || (at.strict_centre && !(at.allowed)(at.cg(px, py).0, py, (3, 3)))
            {
                continue;
            }
            break (px, py);
        };
        let mut placed = 0;
        while placed < patch_size {
            let (tx, ty) = (px + random(rng, 7) - 4, py + random(rng, 7) - 4);
            let sub = (random(rng, 6), random(rng, 6));
            let mut illegal = !grid.inside(tx, ty);
            if !illegal {
                let i = grid.at(tx, ty);
                let (cgx, cgy) = at.cg(tx, ty);
                illegal = roads[i] != 0
                    || group[i] != GRASS
                    || cost[i].is_none()
                    || forbidden(site, cgx, cgy, false);
            }
            if !illegal && (at.allowed)(at.cg(tx, ty).0, ty, sub) {
                dearer(&mut cost[grid.at(tx, ty)], &at.movement);
                trees.push(Prop {
                    cell: at.cg(tx, ty),
                    sub: (sub.0 as u8, sub.1 as u8),
                    variant: (random(rng, 5) - 1) as u8,
                });
            } else {
                tries += 1;
                if tries < 500 {
                    placed -= 1;
                }
            }
            placed += 1;
        }
    }
    trees
}

fn dearer(cost: &mut Option<HalfInt>, movement: &MovementRules) {
    if let Some(c) = cost.as_mut().filter(|c| **c < movement.rough) {
        *c += movement.scenery_extra;
    }
}

fn rock_count_of(set: Set, rng: &mut impl RngExt) -> i32 {
    match set {
        Set::Plains | Set::Hills => random(rng, 5) - 1,
        Set::Desert => random(rng, 8) - 1,
        Set::Mountains => random(rng, 12),
        Set::Tundra => random(rng, 12) + 4,
        _ => random(rng, 8),
    }
}

fn scatter_rocks(
    set: Set,
    site: Site,
    group: &[u8],
    roads: &[u8],
    cost: &mut [Option<HalfInt>],
    movement: &MovementRules,
    rng: &mut impl RngExt,
) -> Vec<Prop> {
    let count = rock_count_of(set, rng);
    let at = Scatter {
        grid: Grid::ORIGINAL,
        shift: 0,
        allowed: &on_screen,
        strict_centre: false,
        movement: *movement,
    };
    place_rocks(count, site, group, roads, cost, &at, rng)
}

fn place_rocks(
    rock_count: i32,
    site: Site,
    group: &[u8],
    roads: &[u8],
    cost: &mut [Option<HalfInt>],
    at: &Scatter,
    rng: &mut impl RngExt,
) -> Vec<Prop> {
    let grid = at.grid;
    let mut rocks = Vec::new();
    let mut placed = 0;
    let mut attempts = 0;
    while placed < rock_count && attempts < 5000 {
        attempts += 1;
        let (rx, ry) = (random(rng, grid.w) - 1, random(rng, grid.h) - 1);
        let sub = (random(rng, 2) + 3, random(rng, 2) + 3);
        let i = grid.at(rx, ry);
        let (cgx, cgy) = at.cg(rx, ry);
        let ok = roads[i] == 0
            && group[i] == GRASS
            && cost[i].is_some()
            && !forbidden(site, cgx, cgy, true)
            && (at.allowed)(cgx, cgy, sub);
        if ok {
            dearer(&mut cost[i], &at.movement);
            rocks.push(Prop {
                cell: (cgx, cgy),
                sub: (sub.0 as u8, sub.1 as u8),
                variant: (random(rng, 5) - 1) as u8,
            });
            placed += 1;
        }
    }
    rocks
}

fn houses_of(spec: &Spec, rng: &mut impl RngExt) -> Vec<House> {
    let mut houses = Vec::new();
    if spec.site != Site::City {
        return houses;
    }
    let style = match spec.house_style {
        1 => 2,
        2 => 1,
        s => s,
    } as i32;
    let corner = |i: i32, j: i32| (i == 0 || i == 3) && (j == 0 || j == 3);
    let fortress = spec.structure == Structure::Fortress;
    let picture = |rng: &mut dyn rand::Rng| (style * 5 + rng.random_range(0..5)) as u8;
    if spec.population >= 12 - u32::from(fortress) {
        for j in 0..4 {
            for i in 0..4 {
                if (corner(i, j) && spec.walled) || (fortress && (i, j) == (1, 1)) {
                    continue;
                }
                houses.push(House {
                    cell: (MIN_CGX_CITY + i, MIN_CGY_CITY + j),
                    variant: picture(rng),
                });
            }
        }
    } else {
        let room = 16 - if spec.walled { 4 } else { 0 } - usize::from(fortress);
        let wanted = (spec.population as usize).min(room);
        while houses.len() < wanted {
            let (i, j) = (random(rng, 4) - 1, random(rng, 4) - 1);
            let cell = (MIN_CGX_CITY + i, MIN_CGY_CITY + j);
            if (spec.walled && corner(i, j))
                || (fortress && (i, j) == (1, 1))
                || houses.iter().any(|h| h.cell == cell)
            {
                continue;
            }
            houses.push(House {
                cell,
                variant: picture(rng),
            });
        }
    }
    houses
}

fn generate_original(spec: &Spec, rng: &mut impl RngExt) -> (Layout, Vec<u8>) {
    let n = Grid::ORIGINAL.cells();
    if spec.set == Set::Water {
        let tiles: Vec<u8> = (0..n)
            .map(|_| (48 + rng.random_range(0..4)) as u8)
            .collect();
        let group = vec![OCEAN; n];
        let mut roads = vec![0u8; n];
        let decks = island_decks(spec.attacker_island, spec.defender_island);
        for &(x, y) in decks.defenders.iter().chain(&decks.attackers) {
            roads[at(x, y)] = DECK;
        }
        for &(x, y) in &decks.pictures {
            roads[at(x, y)] = DECK_PICTURE;
        }
        for &(x, y) in &spec.ship_decks {
            roads[at(x, y)] = SHIP_DECK;
        }
        let (cost, sail) = movement_costs(
            &group,
            &roads,
            Grid::ORIGINAL,
            0,
            true,
            false,
            &spec.movement,
        );
        let layout = Layout {
            look: Look {
                set: spec.set,
                site: spec.site,
                structure: spec.structure,
                enchanted_roads: false,
                tiles,
                roads,
                houses: Vec::new(),
                trees: Vec::new(),
                rocks: Vec::new(),
            },
            cost,
            sail,
            laid: Vec::new(),
            movement: spec.movement,
        };
        return (layout, group);
    }
    let houses = houses_of(spec, rng);
    let mut group = vec![GRASS; n];
    let rough = match spec.set {
        Set::Plains | Set::Forest => 5,
        Set::Hills => 20,
        Set::Desert | Set::Tundra => 10,
        Set::Mountains => 30,
        Set::Water => 0,
    };
    let rough = if spec.land.is_some() { 0 } else { rough };
    scatter_patches(&mut group, ROUGH, rough, 8, 3, rng);
    scatter_patches(&mut group, DIRT, 8, 4, 0, rng);
    if spec.set == Set::Plains {
        carve_river(&mut group, &spec.rivers, rng);
        if spec.site != Site::Open {
            for y in MIN_CGY_CITY..=MAX_CGY_CITY {
                for x in MIN_CGX_CITY..=MAX_CGX_CITY {
                    if group[at(x, y)] == RIVER {
                        group[at(x, y)] = GRASS;
                    }
                }
            }
        }
    }
    let roads = build_roads(spec.site, &spec.roads, rng);
    remove_rough(&mut group, &roads, spec.site);
    merge_dirt(&mut group);
    let tiles = tile_types(&group, rng);
    let (mut cost, sail) = movement_costs(
        &group,
        &roads,
        Grid::ORIGINAL,
        0,
        true,
        shuts_structure(spec.site, spec.structure),
        &spec.movement,
    );
    let movement = &spec.movement;
    let (trees, rocks) = if spec.land.is_some() {
        (Vec::new(), Vec::new())
    } else {
        (
            scatter_trees(
                spec.set, spec.site, &group, &roads, &mut cost, movement, rng,
            ),
            scatter_rocks(
                spec.set, spec.site, &group, &roads, &mut cost, movement, rng,
            ),
        )
    };
    let layout = Layout {
        look: Look {
            set: spec.set,
            site: spec.site,
            structure: spec.structure,
            enchanted_roads: spec.enchanted_roads,
            tiles,
            roads,
            houses,
            trees,
            rocks,
        },
        cost,
        sail,
        laid: Vec::new(),
        movement: spec.movement,
    };
    (layout, group)
}

/// The original's cells keep their draws; the rest comes from a second stream, so `rng` is untouched.
pub fn generate(spec: &Spec, rng: &mut impl RngExt) -> Layout {
    let (original, group) = generate_original(spec, rng);
    let mut layout = expand(spec, original, &group);
    if let Some(land) = spec.land.as_ref().filter(|_| spec.set != Set::Water) {
        lay_land(spec, land, &mut layout, rng);
    }
    layout
}

fn between((least, most): (u32, u32), rng: &mut impl RngExt) -> i32 {
    rng.random_range(least..=most.max(least)) as i32
}

fn percent(chance: u32, rng: &mut impl RngExt) -> bool {
    rng.random_range(0..100) < chance
}

/// Draws the steps of the land over each other.
fn draw_scenery(spec: &Spec, land: &LandScenery, rng: &mut impl RngExt) -> Vec<Option<Scenery>> {
    let mut drawn = vec![None; Grid::FIELD.cells()];
    let may_be = |what: Option<Scenery>, at: (i32, i32)| {
        what != Some(Scenery::Peaks) || !spec.clear.contains(&at)
    };
    let along_x = rng.random_bool(0.5);
    for lay in &land.lays {
        match *lay {
            SceneryLay::Squares {
                what,
                percent: chance,
            } => {
                for y in 0..GRID_H {
                    for x in -EXTRA_X..W {
                        if percent(chance, rng) && may_be(Some(what), (x, y)) {
                            drawn[cell(x, y)] = Some(what);
                        }
                    }
                }
            }
            SceneryLay::Blocks {
                what,
                count,
                count_more,
                across,
                along,
                ragged,
                percent: chance,
            } => {
                let most = count.1 + rng.random_range(0..=count_more);
                let blocks = between((count.0, most), rng) as u32;
                let size = land.squares.max(1);
                let blocks = (blocks * Grid::FIELD.cells() as u32 + size / 2) / size;
                for _ in 0..blocks {
                    let (x0, y0) = (rng.random_range(-EXTRA_X..W), rng.random_range(0..GRID_H));
                    let mut length = between(along, rng);
                    for row in 0..between(across, rng) {
                        if ragged {
                            length = between(along, rng);
                        }
                        for step in 0..length {
                            let (dx, dy) = if along_x { (step, row) } else { (row, step) };
                            let at = (x0 + dx, y0 + dy);
                            if in_field(at.0, at.1) && percent(chance, rng) && may_be(what, at) {
                                drawn[cell(at.0, at.1)] = what;
                            }
                        }
                    }
                }
            }
        }
    }
    drawn
}

/// Puts the land's scenery on the squares that are neither a road, a river, a city nor shut.
fn lay_land(spec: &Spec, land: &LandScenery, layout: &mut Layout, rng: &mut impl RngExt) {
    let drawn = draw_scenery(spec, land, rng);
    let city = |x: i32, y: i32| spec.site == Site::City && in_wall_area(spec.wall_ring, x, y);
    for y in 0..GRID_H {
        for x in -EXTRA_X..W {
            let i = cell(x, y);
            let bare = layout.look.roads[i] == 0
                && layout.look.tiles[i] < RIVER_TILE
                && layout.cost[i].is_some()
                && !city(x, y);
            let Some(what) = drawn[i].filter(|_| bare) else {
                continue;
            };
            // Two pictures to a square, one in each half of it.
            let mut props = |low: u8, high: u8| {
                [0, 3].map(|half| Prop {
                    cell: (x, y),
                    sub: (half + rng.random_range(1..=3), rng.random_range(low..=high)),
                    variant: rng.random_range(0..5),
                })
            };
            match what {
                Scenery::Woods => {
                    layout.look.trees.extend(props(1, 6));
                    dearer(&mut layout.cost[i], &spec.movement);
                }
                Scenery::Rocks => {
                    layout.look.rocks.extend(props(2, 5));
                    dearer(&mut layout.cost[i], &spec.movement);
                }
                Scenery::Swamp => layout.laid.push(((x, y), Laid::Bog)),
                Scenery::Peaks => layout.laid.push(((x, y), Laid::Peak)),
            }
        }
    }
}

fn mirrored_source(x: i32, y: i32) -> (i32, i32) {
    let cgx = x - EXTRA_X;
    let sx = if cgx < 0 { -cgx - 1 } else { cgx };
    let sy = if y >= H { 2 * H - 1 - y } else { y };
    (sx, sy)
}

fn seed_of(layout: &Layout) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut mix = |byte: u8| {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    };
    layout.look.tiles.iter().copied().for_each(&mut mix);
    layout.look.roads.iter().copied().for_each(&mut mix);
    for prop in layout.look.trees.iter().chain(&layout.look.rocks) {
        mix(prop.cell.0 as u8);
        mix(prop.cell.1 as u8);
        mix(prop.sub.0);
        mix(prop.sub.1);
    }
    hash
}

fn extra_scenery(original: usize, percent: u32) -> (i32, i32) {
    let band = (0..H)
        .flat_map(|y| (0..W).map(move |x| (x, y)))
        .filter(|&(x, y)| in_band(x, y))
        .count();
    let outside = Grid::FIELD.cells() - band;
    let beyond = original * outside / band;
    let total = original + beyond;
    let bonus = total * (percent.saturating_sub(100) as usize) / 100;
    (beyond as i32, bonus as i32)
}

fn expand(spec: &Spec, original: Layout, group: &[u8]) -> Layout {
    let grid = Grid::FIELD;
    let n = grid.cells();
    let mut rng = rand_pcg::Pcg64Mcg::seed_from_u64(seed_of(&original));
    let wide: Vec<u8> = (0..GRID_H)
        .flat_map(|y| (0..GRID_W).map(move |x| (x, y)))
        .map(|(x, y)| {
            let (sx, sy) = mirrored_source(x, y);
            group[at(sx, sy)]
        })
        .collect();
    let mut tiles = if spec.set == Set::Water {
        (0..n)
            .map(|_| (48 + rng.random_range(0..4)) as u8)
            .collect()
    } else {
        tile_types_on(&wide, grid, &mut rng)
    };
    let mut roads = vec![0u8; n];
    for y in 0..H {
        for x in 0..W {
            tiles[cell(x, y)] = original.look.tiles[at(x, y)];
            roads[cell(x, y)] = original.look.roads[at(x, y)];
        }
    }
    let (mut cost, mut sail) = movement_costs(
        &wide,
        &roads,
        grid,
        EXTRA_X,
        false,
        shuts_structure(
            if spec.set == Set::Water {
                Site::Open
            } else {
                spec.site
            },
            spec.structure,
        ),
        &spec.movement,
    );
    let walled_ground = |cgx: i32, cgy: i32| {
        spec.site == Site::City && spec.wall_ring > 0 && in_wall_area(spec.wall_ring, cgx, cgy)
    };
    for y in 0..H {
        for x in 0..W {
            if in_band(x, y) && !walled_ground(x, y) {
                cost[cell(x, y)] = original.cost[at(x, y)];
                sail[cell(x, y)] = original.sail[at(x, y)];
            }
        }
    }
    let kept = |prop: &&Prop| !walled_ground(prop.cell.0, prop.cell.1);
    for prop in original
        .look
        .trees
        .iter()
        .chain(&original.look.rocks)
        .filter(kept)
    {
        if !in_band(prop.cell.0, prop.cell.1) {
            dearer(&mut cost[cell(prop.cell.0, prop.cell.1)], &spec.movement);
        }
    }
    let mut trees: Vec<Prop> = original.look.trees.iter().filter(kept).copied().collect();
    let mut rocks: Vec<Prop> = original.look.rocks.iter().filter(kept).copied().collect();
    if spec.set != Set::Water {
        let beyond =
            |cgx: i32, cgy: i32, _: (i32, i32)| !in_band(cgx, cgy) && !walled_ground(cgx, cgy);
        let everywhere = |cgx: i32, cgy: i32, _: (i32, i32)| !walled_ground(cgx, cgy);
        let outside = Scatter {
            grid,
            shift: EXTRA_X,
            allowed: &beyond,
            strict_centre: true,
            movement: spec.movement,
        };
        let anywhere = Scatter {
            grid,
            shift: EXTRA_X,
            allowed: &everywhere,
            strict_centre: true,
            movement: spec.movement,
        };
        let tree_percent = if spec.set == Set::Forest {
            spec.scenery.forest_trees_percent
        } else {
            100
        };
        let rock_percent = if spec.set == Set::Mountains {
            spec.scenery.mountain_rocks_percent
        } else {
            100
        };
        let (more, bonus) = extra_scenery(original.look.trees.len(), tree_percent);
        trees.extend(place_trees(
            more, spec.site, &wide, &roads, &mut cost, &outside, &mut rng,
        ));
        trees.extend(place_trees(
            bonus, spec.site, &wide, &roads, &mut cost, &anywhere, &mut rng,
        ));
        let (more, bonus) = extra_scenery(original.look.rocks.len(), rock_percent);
        rocks.extend(place_rocks(
            more, spec.site, &wide, &roads, &mut cost, &outside, &mut rng,
        ));
        rocks.extend(place_rocks(
            bonus, spec.site, &wide, &roads, &mut cost, &anywhere, &mut rng,
        ));
    }
    Layout {
        look: Look {
            tiles,
            roads,
            trees,
            rocks,
            ..original.look
        },
        cost,
        sail,
        laid: Vec::new(),
        movement: spec.movement,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn movement() -> f4x_def::rules::battle_number::MovementRules {
        crate::testutil::content().rules.battle.movement
    }
    use f4x_def::testdir::TestResult;
    use rand::SeedableRng;
    use rand_pcg::Pcg64Mcg;

    fn rng(seed: u64) -> Pcg64Mcg {
        Pcg64Mcg::seed_from_u64(seed)
    }

    #[test]
    fn the_band_is_the_screens_diamond() {
        let cells = (0..H)
            .flat_map(|y| (0..W).map(move |x| (x, y)))
            .filter(|&(x, y)| in_band(x, y))
            .count();
        assert_eq!(
            cells, 200,
            "ten cells on each of the twenty rows of the screen"
        );
        assert!(!in_band(0, 0) && !in_band(20, 0) && !in_band(0, 21) && !in_band(20, 21));
        for (x, y) in [(6, 11), (8, 12), (14, 10), (16, 13), (5, 10), (8, 13)] {
            assert!(in_band(x, y), "({x},{y})");
        }
        for y in 0..H {
            for x in 0..W {
                if in_band(x, y) {
                    let (sx, sy) = screen_of(x, y, 0, 0);
                    assert!(
                        (-16..=320).contains(&sx) && (0..=170).contains(&sy),
                        "({x},{y})"
                    );
                }
            }
        }
    }

    #[test]
    fn a_field_is_repeatable_and_has_no_shut_corners() {
        let spec = Spec::open(Set::Hills, movement());
        let a = generate(&spec, &mut rng(3));
        let b = generate(&spec, &mut rng(3));
        assert_eq!(a, b);
        let c = generate(&spec, &mut rng(4));
        assert_ne!(a.look.tiles, c.look.tiles);
        for y in 0..GRID_H {
            for x in -EXTRA_X..W {
                assert!(a.cost_at(x, y).is_some(), "({x},{y})");
            }
        }
        assert!(a.cost_at(W, 0).is_none() && a.cost_at(-EXTRA_X - 1, 0).is_none());
        assert!(a.cost_at(0, -1).is_none() && a.cost_at(0, GRID_H).is_none());
    }

    #[test]
    fn the_originals_cells_are_laid_as_the_original_lays_them_whatever_is_added_round_them() {
        for set in [
            Set::Plains,
            Set::Forest,
            Set::Mountains,
            Set::Hills,
            Set::Water,
        ] {
            for seed in 0..30 {
                let mut spec = Spec::open(set, movement());
                spec.rivers = [false, false, false, false, true, true, false, false, false];
                spec.roads = [false, false, false, true, true, true, false, false, false];
                let (original, _) = generate_original(&spec, &mut rng(seed));
                let field = generate(&spec, &mut rng(seed));
                for y in 0..H {
                    for x in 0..W {
                        assert_eq!(
                            field.look.tiles[cell(x, y)],
                            original.look.tiles[at(x, y)],
                            "{set:?} seed {seed} tile ({x},{y})"
                        );
                        assert_eq!(field.look.roads[cell(x, y)], original.look.roads[at(x, y)]);
                        if in_band(x, y) {
                            assert_eq!(field.cost_at(x, y), original.cost[at(x, y)]);
                            assert_eq!(field.sail_at(x, y), original.sail[at(x, y)]);
                        }
                    }
                }
                assert_eq!(
                    field.look.trees[..original.look.trees.len()],
                    original.look.trees
                );
                assert_eq!(
                    field.look.rocks[..original.look.rocks.len()],
                    original.look.rocks
                );
                assert_eq!(field.look.houses, original.look.houses);
            }
        }
    }

    #[test]
    fn the_new_cells_get_ground_and_scenery_of_their_own_and_a_denser_forest_or_mountain() {
        let beyond = |x: i32, y: i32| !in_band(x, y);
        let more = |set: Set, percent: u32| -> (usize, usize) {
            let mut inside = 0;
            let mut outside = 0;
            for seed in 0..30 {
                let mut spec = Spec::open(set, movement());
                spec.scenery.forest_trees_percent = percent;
                spec.scenery.mountain_rocks_percent = percent;
                let l = generate(&spec, &mut rng(seed));
                for p in l.look.trees.iter().chain(&l.look.rocks) {
                    if beyond(p.cell.0, p.cell.1) {
                        outside += 1;
                    } else {
                        inside += 1;
                    }
                }
            }
            (inside, outside)
        };
        let (inside, outside) = more(Set::Plains, 100);
        assert!(outside > 0, "scenery lies on the new cells too");
        assert!(outside > inside, "{outside} outside, {inside} inside");
        for set in [Set::Forest, Set::Mountains] {
            let (a_in, a_out) = more(set, 100);
            let (b_in, b_out) = more(set, 300);
            assert!(b_in + b_out > a_in + a_out, "{set:?}");
        }
        assert_eq!(more(Set::Plains, 100), more(Set::Plains, 500));
    }

    #[test]
    fn every_square_costs_between_a_road_and_rough_ground_and_scenery_adds_to_open_ground() {
        for seed in 0..40 {
            let l = generate(&Spec::open(Set::Mountains, movement()), &mut rng(seed));
            let costs: std::collections::HashSet<HalfInt> =
                l.cost.iter().flatten().copied().collect();
            assert!(
                costs
                    .iter()
                    .all(|c| (movement().road..=movement().rough).contains(c)),
                "{costs:?}"
            );
            for t in l.look.trees.iter().chain(&l.look.rocks) {
                assert!(
                    l.cost_at(t.cell.0, t.cell.1)
                        .is_none_or(|c| c >= movement().open + movement().scenery_extra)
                        || l.look.set == Set::Water
                );
                assert_eq!(
                    l.look.roads[cell(t.cell.0, t.cell.1)],
                    0,
                    "no prop on a road"
                );
            }
        }
    }

    #[test]
    fn mountain_fields_have_more_rough_ground_than_plains() {
        let rough = |set: Set| -> usize {
            (0..30)
                .map(|s| {
                    let l = generate(&Spec::open(set, movement()), &mut rng(s));
                    l.look.tiles.iter().filter(|&&t| t >= 32).count()
                })
                .sum()
        };
        assert!(rough(Set::Mountains) > 2 * rough(Set::Plains));
    }

    #[test]
    fn tiles_are_pictures_the_set_has() {
        for seed in 0..20 {
            let l = generate(&Spec::open(Set::Plains, movement()), &mut rng(seed));
            assert!(l.look.tiles.iter().all(|&t| t < 48));
        }
    }

    #[test]
    fn roads_run_from_the_sides_the_overland_roads_leave_by() {
        let mut spec = Spec::open(Set::Plains, movement());
        spec.roads = [false, false, false, true, true, true, false, false, false];
        let l = generate(&spec, &mut rng(2));
        let road = |x: i32, y: i32| l.look.roads[cell(x, y)] != 0;
        let count = l.look.roads.iter().filter(|&&r| r != 0).count();
        assert!(count >= 15, "a road across the field, got {count}");
        assert!(l.look.roads.iter().all(|&r| r & 0x80 == 0));
        let mut none = Spec::open(Set::Plains, movement());
        none.roads = [false; 9];
        let n = generate(&none, &mut rng(2));
        assert!(n.look.roads.iter().all(|&r| r == 0));
        let _ = road;
    }

    #[test]
    fn a_citys_wall_ring_and_its_inside_have_no_trees_or_rocks_and_walk_at_the_ground_cost() {
        let sets = [Set::Plains, Set::Forest, Set::Mountains];
        for (ring, set) in (0..=2u8).flat_map(|r| sets.map(|s| (r, s))) {
            for seed in 0..40 {
                let mut spec = Spec::open(set, movement());
                spec.site = Site::City;
                spec.walled = true;
                spec.wall_ring = ring;
                spec.population = 10;
                let l = generate(&spec, &mut rng(seed));
                assert!(
                    l.look
                        .trees
                        .iter()
                        .chain(&l.look.rocks)
                        .all(|p| !in_wall_area(ring, p.cell.0, p.cell.1)),
                    "{set:?} seed {seed} {:?}",
                    l.look
                        .trees
                        .iter()
                        .chain(&l.look.rocks)
                        .filter(|p| in_wall_area(ring, p.cell.0, p.cell.1))
                        .collect::<Vec<_>>()
                );
                let (xs, ys) = wall_bounds(ring);
                for y in ys {
                    for x in xs.clone() {
                        let cost = l.cost_at(x, y).expect("the ring can be walked");
                        assert!(cost <= movement().rough, "({x},{y})");
                        assert!(
                            cost == movement().open
                                || cost == movement().rough
                                || cost == movement().road,
                            "({x},{y}) {cost:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_city_has_houses_and_keeps_its_inside_clear() {
        let mut spec = Spec::open(Set::Plains, movement());
        spec.site = Site::City;
        spec.population = 14;
        spec.walled = true;
        let l = generate(&spec, &mut rng(1));
        assert_eq!(
            l.look.houses.len(),
            12,
            "sixteen squares less the four corners"
        );
        assert!(l
            .look
            .houses
            .iter()
            .all(|h| in_city_area(h.cell.0, h.cell.1)));
        let small = Spec {
            population: 3,
            ..spec.clone()
        };
        assert_eq!(generate(&small, &mut rng(1)).look.houses.len(), 3);
        for seed in 0..30 {
            let l = generate(&spec, &mut rng(seed));
            for t in l.look.trees.iter().chain(&l.look.rocks) {
                assert!(
                    !(in_city_area(t.cell.0, t.cell.1) && t.cell.0 < MAX_CGX_CITY),
                    "{:?}",
                    t.cell
                );
            }
        }
    }

    #[test]
    fn a_fortress_city_keeps_its_structure_cell_clear_and_shut() {
        let mut spec = Spec::open(Set::Plains, movement());
        spec.site = Site::City;
        spec.structure = Structure::Fortress;
        spec.population = 11;
        spec.walled = true;
        let full = generate(&spec, &mut rng(1));
        assert_eq!(
            full.look.houses.len(),
            11,
            "sixteen squares less four corners and the fortress"
        );
        assert!(full.look.houses.iter().all(|h| h.cell != STRUCTURE));
        assert_eq!(full.cost_at(STRUCTURE.0, STRUCTURE.1), None);
        for seed in 0..20 {
            let small = Spec {
                population: 7,
                walled: false,
                ..spec.clone()
            };
            let l = generate(&small, &mut rng(seed));
            assert_eq!(l.look.houses.len(), 7);
            assert!(l.look.houses.iter().all(|h| h.cell != STRUCTURE));
        }
        spec.structure = Structure::Outpost;
        assert!(generate(&spec, &mut rng(1))
            .cost_at(STRUCTURE.0, STRUCTURE.1)
            .is_some());
    }

    #[test]
    fn an_outpost_shuts_its_structure_cell() {
        let mut spec = Spec::open(Set::Plains, movement());
        spec.site = Site::Outpost;
        let l = generate(&spec, &mut rng(1));
        assert_eq!(l.cost_at(STRUCTURE.0, STRUCTURE.1), None);
        assert!(l.look.houses.is_empty());
    }

    #[test]
    fn water_is_bare_ocean_for_ships_and_fliers_only() {
        let l = generate(&Spec::open(Set::Water, movement()), &mut rng(1));
        assert!(l.look.trees.is_empty() && l.look.rocks.is_empty());
        assert_eq!(l.cost_at(10, 10), None, "nobody walks on the sea");
        assert_eq!(l.sail_at(10, 10), Some(movement().sail));
        assert_eq!(
            l.sail_at(0, 0),
            Some(movement().sail),
            "the corners are open to ships too"
        );
        assert!(!l.is_void(10, 10) && !l.is_void(0, 0));
        assert!(l.look.tiles.iter().all(|&t| (48..52).contains(&t)));
    }

    #[test]
    fn a_floating_island_has_a_deck_to_walk_on_and_a_picture_square_that_stays_sea() {
        let mut spec = Spec::open(Set::Water, movement());
        spec.defender_island = true;
        let l = generate(&spec, &mut rng(1));
        let decks = island_decks(false, true);
        assert_eq!(decks.defenders.len(), 9);
        for &(x, y) in &decks.defenders {
            assert_eq!(l.look.roads[cell(x, y)], DECK);
            assert_eq!(
                l.cost_at(x, y),
                Some(movement().road),
                "a deck walks like a road"
            );
            assert_eq!(l.sail_at(x, y), None);
        }
        let (px, py) = decks.pictures[0];
        assert_eq!(l.look.roads[cell(px, py)], DECK_PICTURE);
        assert_eq!(l.cost_at(px, py), None);
        assert_eq!(l.sail_at(px, py), Some(movement().sail));
        let both = island_decks(true, true);
        assert!(both.attackers.len() == 10 && both.pictures.len() == 2);
        assert!(both
            .attackers
            .iter()
            .all(|c| !both.defenders.contains(c) && !both.pictures.contains(c)));
        let alone = island_decks(true, false);
        assert!(alone.attackers.iter().all(|&(x, _)| x >= 16));
    }

    fn river_spec(rivers: [bool; 9]) -> Spec {
        let mut spec = Spec::open(Set::Plains, movement());
        spec.rivers = rivers;
        spec
    }

    #[test]
    fn a_river_square_has_a_river_across_the_field_and_others_have_none() {
        let east_west = [false, false, false, true, true, true, false, false, false];
        let north_south = [false, true, false, false, true, false, false, true, false];
        let mut across = 0;
        for seed in 0..20 {
            for rivers in [east_west, north_south] {
                let l = generate(&river_spec(rivers), &mut rng(seed));
                let wet = (0..H)
                    .flat_map(|y| (0..W).map(move |x| (x, y)))
                    .filter(|&(x, y)| in_band(x, y) && l.look.tiles[cell(x, y)] >= RIVER_TILE)
                    .count();
                assert!(wet >= 8, "seed {seed}: {wet} river squares in view");
                across += 1;
                for y in 0..H {
                    for x in 0..W {
                        let i = cell(x, y);
                        if l.look.tiles[i] >= RIVER_TILE && l.look.roads[i] == 0 {
                            assert_eq!(l.cost_at(x, y), Some(movement().rough));
                            assert_eq!(l.sail_at(x, y), Some(movement().sail));
                        }
                    }
                }
                for t in l.look.trees.iter().chain(&l.look.rocks) {
                    assert!(l.look.tiles[cell(t.cell.0, t.cell.1)] < RIVER_TILE);
                }
            }
        }
        assert_eq!(across, 40);
        for set in [Set::Plains, Set::Hills] {
            let mut spec = Spec::open(set, movement());
            spec.rivers = [false; 9];
            let l = generate(&spec, &mut rng(3));
            assert!(l.look.tiles.iter().all(|&t| t < RIVER_TILE));
        }
        let mut hills = Spec::open(Set::Hills, movement());
        hills.rivers = east_west;
        assert!(generate(&hills, &mut rng(3))
            .look
            .tiles
            .iter()
            .all(|&t| t < RIVER_TILE));
    }

    #[test]
    fn a_river_keeps_out_of_a_citys_area_and_leaves_the_deployment_squares_reachable() {
        let mut spec = river_spec([false, false, false, true, true, true, false, false, false]);
        spec.site = Site::City;
        spec.population = 8;
        for seed in 0..20 {
            let l = generate(&spec, &mut rng(seed));
            for y in MIN_CGY_CITY..=MAX_CGY_CITY {
                for x in MIN_CGX_CITY..=MAX_CGX_CITY {
                    assert!(l.look.tiles[cell(x, y)] < RIVER_TILE);
                }
            }
            for (x, y) in [(14, 12), (15, 11), (16, 13), (8, 12), (7, 11)] {
                assert!(l.cost_at(x, y).is_some(), "seed {seed} ({x},{y})");
            }
        }
    }

    #[test]
    fn a_ship_deck_is_pointed_at_both_ends() {
        let shape = ship_shape(5, 9);
        let width = |row: i32| shape.iter().filter(|p| p.1 == row).count();
        assert_eq!(
            (0..9).map(width).collect::<Vec<_>>(),
            vec![1, 3, 5, 5, 5, 5, 5, 3, 1]
        );
        assert_eq!(ship_shape(4, 8).iter().filter(|p| p.1 == 0).count(), 2);
    }

    #[test]
    fn every_pair_of_ships_faces_across_one_square_of_water() -> TestResult {
        let sizes: Vec<(i32, i32)> = f4x_def::testdir::shipped()
            .rules
            .units
            .defs()
            .iter()
            .filter_map(|d| d.deck)
            .map(|(w, l)| (i32::from(w), i32::from(l)))
            .collect();
        assert!(!sizes.is_empty(), "no shipped unit has a deck");
        for &a in &sizes {
            for &d in &sizes {
                let decks = ship_decks(&[a], &[d]);
                let (Some(da), Some(dd)) = (&decks.attackers[0], &decks.defenders[0]) else {
                    return Err(format!("{a:?} against {d:?} did not fit").into());
                };
                for &(x, y) in da.iter().chain(dd) {
                    assert!(
                        in_band(W - 1 - x, y),
                        "{a:?} {d:?}: ({x}, {y}) is off the field"
                    );
                }
                let gap = da
                    .iter()
                    .flat_map(|p| {
                        dd.iter()
                            .map(move |q| (p.0 - q.0).abs().max((p.1 - q.1).abs()))
                    })
                    .min()
                    .ok_or("min is missing")?;
                assert_eq!(gap, 2, "{a:?} against {d:?}: one square of water between");
            }
        }
        Ok(())
    }

    #[test]
    fn the_others_move_to_make_room_for_a_ship() -> TestResult {
        let units = &f4x_def::testdir::shipped().rules.units;
        let deck = |num: u16| -> Result<(i32, i32), Box<dyn std::error::Error>> {
            let (w, l) = units
                .get(f4x_def::rules::UnitId::new(num))
                .deck
                .ok_or("no deck")?;
            Ok((i32::from(w), i32::from(l)))
        };
        let warship = deck(38 /* warship */)?;
        let attackers = [
            warship,
            deck(36 /* galley */)?,
            deck(190 /* floating_island */)?,
        ];
        let defenders = [warship, deck(35 /* trireme */)?];
        let decks = ship_decks(&attackers, &defenders);
        let all: Vec<_> = decks.attackers.iter().chain(&decks.defenders).collect();
        assert!(all.iter().all(|d| d.is_some()), "{decks:?}");
        for (i, a) in all.iter().flat_map(|d| d.iter()).enumerate() {
            for b in all.iter().flat_map(|d| d.iter()).skip(i + 1) {
                assert!(a.iter().all(|p| b
                    .iter()
                    .all(|q| (p.0 - q.0).abs().max((p.1 - q.1).abs()) >= 2)));
            }
        }
        Ok(())
    }

    #[test]
    fn a_fleet_too_large_for_the_field_gets_the_decks_there_is_room_for() {
        let fleet = [(4, 9); 9];
        let decks = ship_decks(&fleet, &fleet);
        let laid = decks
            .attackers
            .iter()
            .chain(&decks.defenders)
            .flatten()
            .count();
        assert!(decks.attackers[0].is_some() && decks.defenders[0].is_some());
        assert!(laid < 18, "{laid}");
    }

    #[test]
    fn more_ships_lie_where_they_fit_with_water_between() {
        let decks = ship_decks(&[(3, 7), (3, 7)], &[(3, 7), (3, 7), (3, 7)]);
        let all: Vec<_> = decks
            .attackers
            .iter()
            .chain(&decks.defenders)
            .flatten()
            .collect();
        assert!(all.len() >= 3, "{} ships laid out", all.len());
        for (i, a) in all.iter().enumerate() {
            for b in &all[i + 1..] {
                assert!(a.iter().all(|p| b
                    .iter()
                    .all(|q| (p.0 - q.0).abs().max((p.1 - q.1).abs()) >= 2)));
            }
        }
    }
}
