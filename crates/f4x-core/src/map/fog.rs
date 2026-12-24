//! What each player has explored.

use std::collections::BTreeMap;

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
    width: u32,
    height: u32,
    explored: BTreeMap<PlayerId, [Vec<bool>; 2]>,
}

impl Fog {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            explored: BTreeMap::new(),
        }
    }

    #[allow(clippy::type_complexity)]
    pub fn to_parts(&self) -> (u32, u32, Vec<(PlayerId, [Vec<bool>; 2])>) {
        let players = self.explored.iter().map(|(p, l)| (*p, l.clone())).collect();
        (self.width, self.height, players)
    }

    pub fn from_parts(
        width: u32,
        height: u32,
        players: Vec<(PlayerId, [Vec<bool>; 2])>,
    ) -> Option<Self> {
        let len = (width as usize).checked_mul(height as usize)?;
        if players
            .iter()
            .any(|(_, l)| l[0].len() != len || l[1].len() != len)
        {
            return None;
        }
        Some(Self {
            width,
            height,
            explored: players.into_iter().collect(),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.width == 0
    }

    fn layer(&mut self, player: PlayerId, plane: Plane) -> &mut Vec<bool> {
        let len = (self.width * self.height) as usize;
        &mut self
            .explored
            .entry(player)
            .or_insert_with(|| [vec![false; len], vec![false; len]])[plane.index()]
    }

    pub fn explore(
        &mut self,
        player: PlayerId,
        at: Position,
        sight: HalfInt,
        diagonal_extra: bool,
    ) {
        if self.width == 0 {
            return;
        }
        let (w, h) = (self.width as i32, self.height as i32);
        let layer = self.layer(player, at.plane);
        let r = squares_seen(sight) as i32;
        for dy in -r..=r {
            let y = at.y as i32 + dy;
            if !(0..h).contains(&y) {
                continue;
            }
            for dx in (-r..=r).filter(|&dx| in_sight(dx, dy, sight, diagonal_extra)) {
                let x = (at.x as i32 + dx).rem_euclid(w);
                layer[(y * w + x) as usize] = true;
            }
        }
    }

    pub fn forget(&mut self, player: PlayerId) {
        self.explored.remove(&player);
    }

    pub fn share(&mut self, a: PlayerId, b: PlayerId) {
        if self.width == 0 {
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
                    .iter()
                    .enumerate()
                    .filter(|&(square, &known)| known && !of_to.is_some_and(|l| l[i][square]))
                    .count()
            })
            .sum()
    }

    pub fn explore_block(&mut self, player: PlayerId, at: Position, width: u32, height: u32) {
        if self.width == 0 {
            return;
        }
        let (w, h) = (self.width as i32, self.height as i32);
        let layer = self.layer(player, at.plane);
        for (dx, dy) in block_offsets(width, height) {
            let y = at.y as i32 + dy;
            if (0..h).contains(&y) {
                layer[(y * w + (at.x as i32 + dx).rem_euclid(w)) as usize] = true;
            }
        }
    }

    pub fn is_explored(&self, player: PlayerId, plane: Plane, x: u32, y: u32) -> bool {
        self.explored
            .get(&player)
            .is_some_and(|p| p[plane.index()][(y * self.width + x) as usize])
    }

    pub fn corners(&self, player: PlayerId, plane: Plane, x: u32, y: u32) -> u8 {
        if !self.is_explored(player, plane, x, y) {
            return 0;
        }
        let (w, h) = (self.width as i32, self.height as i32);
        let unexplored = |dx: i32, dy: i32| {
            let ny = y as i32 + dy;
            (0..h).contains(&ny)
                && !self.is_explored(
                    player,
                    plane,
                    (x as i32 + dx).rem_euclid(w) as u32,
                    ny as u32,
                )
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
