//! What each player has explored.

use std::collections::BTreeMap;

use crate::map::layer::{Layer, Size};
use crate::map::{Plane, Position};
use crate::player::PlayerId;
use f4x_def::half_int::HalfInt;

const BOTTOM_LEFT: u8 = 1;
const TOP_LEFT: u8 = 2;
const TOP_RIGHT: u8 = 4;
const BOTTOM_RIGHT: u8 = 8;
const ALL: u8 = 15;

const AT_CORNER: &[(u8, [(i32, i32); 3])] = &[
    (BOTTOM_LEFT, [(-1, 0), (-1, 1), (0, 1)]),
    (TOP_LEFT, [(-1, 0), (-1, -1), (0, -1)]),
    (TOP_RIGHT, [(0, -1), (1, -1), (1, 0)]),
    (BOTTOM_RIGHT, [(1, 0), (1, 1), (0, 1)]),
];

pub const fn sight_for(squares: u32) -> HalfInt {
    HalfInt::from_int(squares as i32).plus_half()
}

pub const fn squares_seen(sight: HalfInt) -> u32 {
    let squares = sight.floor();
    if squares < 0 {
        0
    } else {
        squares as u32
    }
}

fn sight_cost(dx: i32, dy: i32, diagonal_extra: bool) -> HalfInt {
    let (long, short) = (dx.abs().max(dy.abs()), dx.abs().min(dy.abs()));
    HalfInt::from_int(long) + HalfInt::HALF * if diagonal_extra { short } else { 0 }
}

pub fn in_sight(dx: i32, dy: i32, sight: HalfInt, diagonal_extra: bool) -> bool {
    sight_cost(dx, dy, diagonal_extra) <= sight
}

pub fn block_offsets(width: u32, height: u32) -> impl Iterator<Item = (i32, i32)> {
    let (left, top) = (-(width as i32 / 2), -(height as i32 / 2));
    (top..top + height as i32)
        .flat_map(move |dy| (left..left + width as i32).map(move |dx| (dx, dy)))
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Fog {
    size: Size,
    explored: BTreeMap<PlayerId, [Layer<bool>; 2]>,
}

impl Fog {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            size: Size::new(width, height),
            explored: BTreeMap::new(),
        }
    }

    #[allow(clippy::type_complexity)]
    pub fn to_parts(&self) -> (u32, u32, Vec<(PlayerId, [Vec<bool>; 2])>) {
        let rows = |l: &[Layer<bool>; 2]| [l[0].rows().to_vec(), l[1].rows().to_vec()];
        let players = self.explored.iter().map(|(p, l)| (*p, rows(l))).collect();
        (self.size.width, self.size.height, players)
    }

    pub fn from_parts(
        width: u32,
        height: u32,
        players: Vec<(PlayerId, [Vec<bool>; 2])>,
    ) -> Option<Self> {
        let size = Size::new(width, height);
        let explored = players
            .into_iter()
            .map(|(p, [a, m])| {
                let layers = [Layer::from_rows(size, a)?, Layer::from_rows(size, m)?];
                Some((p, layers))
            })
            .collect::<Option<_>>()?;
        Some(Self { size, explored })
    }

    pub fn is_empty(&self) -> bool {
        self.size.width == 0
    }

    fn layer(&mut self, player: PlayerId, plane: Plane) -> &mut Layer<bool> {
        let size = self.size;
        &mut self
            .explored
            .entry(player)
            .or_insert_with(|| [Layer::new(size, false), Layer::new(size, false)])[plane.index()]
    }

    pub fn explore(
        &mut self,
        player: PlayerId,
        at: Position,
        sight: HalfInt,
        diagonal_extra: bool,
    ) {
        if self.is_empty() {
            return;
        }
        let layer = self.layer(player, at.plane);
        let r = squares_seen(sight) as i32;
        for dy in -r..=r {
            for dx in (-r..=r).filter(|&dx| in_sight(dx, dy, sight, diagonal_extra)) {
                if let Some(known) = layer.wrapped_mut(at.x as i32 + dx, at.y as i32 + dy) {
                    *known = true;
                }
            }
        }
    }

    pub fn forget(&mut self, player: PlayerId) {
        self.explored.remove(&player);
    }

    pub fn share(&mut self, a: PlayerId, b: PlayerId) {
        if self.is_empty() {
            return;
        }
        for plane in Plane::all() {
            let of_a = self.layer(a, plane).clone();
            let of_b = self.layer(b, plane);
            for (square, known) in of_b.iter_mut().zip(&of_a) {
                *square |= *known;
            }
            let both = of_b.clone();
            *self.layer(a, plane) = both;
        }
    }

    pub fn news(&self, from: PlayerId, to: PlayerId) -> usize {
        let Some(of_from) = self.explored.get(&from) else {
            return 0;
        };
        let of_to = self.explored.get(&to);
        Plane::all()
            .map(|plane| {
                let i = plane.index();
                of_from[i]
                    .with_squares()
                    .filter(|&(square, &known)| known && !of_to.is_some_and(|l| l[i][square]))
                    .count()
            })
            .sum()
    }

    pub fn explore_block(&mut self, player: PlayerId, at: Position, width: u32, height: u32) {
        if self.is_empty() {
            return;
        }
        let layer = self.layer(player, at.plane);
        for (dx, dy) in block_offsets(width, height) {
            if let Some(known) = layer.wrapped_mut(at.x as i32 + dx, at.y as i32 + dy) {
                *known = true;
            }
        }
    }

    pub fn is_explored(&self, player: PlayerId, plane: Plane, x: u32, y: u32) -> bool {
        self.explored
            .get(&player)
            .and_then(|p| p[plane.index()].get(x, y))
            .copied()
            .unwrap_or(false)
    }

    pub fn corners(&self, player: PlayerId, plane: Plane, x: u32, y: u32) -> u8 {
        if !self.is_explored(player, plane, x, y) {
            return 0;
        }
        let unexplored = |dx: i32, dy: i32| {
            self.size
                .wrap(x as i32 + dx, y as i32 + dy)
                .is_some_and(|(x, y)| !self.is_explored(player, plane, x, y))
        };
        let lit = AT_CORNER
            .iter()
            .filter(|(_, near)| !near.iter().any(|&(dx, dy)| unexplored(dx, dy)))
            .fold(0, |bits, (corner, _)| bits | corner);
        if lit == 0 {
            ALL
        } else {
            lit
        }
    }

    pub fn explored_count(&self, player: PlayerId, plane: Plane) -> usize {
        self.explored
            .get(&player)
            .map_or(0, |p| p[plane.index()].iter().filter(|&&b| b).count())
    }
}
