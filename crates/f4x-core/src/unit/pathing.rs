//! A* route finding for stacks.

pub mod failure;
pub(crate) mod grid;

use grid::Known;

use f4x_def::half_int::HalfInt;

use crate::fast::FastSet;

use crate::map::Position;
use crate::world::World;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ReachSignature {
    at: Position,
    profiles: Vec<(u16, Vec<crate::rules::Ability>)>,
    traits: crate::unit::movement::StackTraits,
}

impl ReachSignature {
    pub fn at(&self) -> Position {
        self.at
    }
}

pub(crate) struct Ring {
    plane: crate::map::Plane,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    next: u8,
}

impl Iterator for Ring {
    type Item = Position;

    fn next(&mut self) -> Option<Position> {
        while self.next < 9 {
            let (dx, dy) = (i32::from(self.next % 3) - 1, i32::from(self.next / 3) - 1);
            self.next += 1;
            let y = self.y + dy;
            if (dx == 0 && dy == 0) || !(0..self.h).contains(&y) {
                continue;
            }
            return Some(Position {
                plane: self.plane,
                x: (self.x + dx).rem_euclid(self.w) as u32,
                y: y as u32,
            });
        }
        None
    }
}

pub(crate) fn ring(world: &World, p: Position) -> Ring {
    let (w, h) = world
        .map
        .as_ref()
        .map_or((0, 0), |m| (m.width() as i32, m.height() as i32));
    Ring {
        plane: p.plane,
        x: p.x as i32,
        y: p.y as i32,
        w,
        h,
        next: if w == 0 { 9 } else { 0 },
    }
}

pub(crate) fn neighbours(world: &World, p: Position) -> Vec<Position> {
    ring(world, p).collect()
}

impl World {
    pub fn find_path(&self, units: &[hecs::Entity], to: Position) -> Option<Vec<Position>> {
        let from = self.units().unit_position(*units.first()?)?;
        self.find_path_from(units, from, to, None)
    }

    pub(crate) fn find_path_for(
        &self,
        units: &[hecs::Entity],
        to: Position,
    ) -> Option<Vec<Position>> {
        match units.first().and_then(|&u| self.units().unit_owner(u)) {
            Some(owner) if owner != crate::player::MONSTERS => {
                crate::player::view::PlayerView::new(self, owner).plan_path(units, to)
            }
            _ => self.find_path(units, to),
        }
    }

    pub(crate) fn find_path_known(
        &self,
        units: &[hecs::Entity],
        to: Position,
        known: &Known,
    ) -> Option<Vec<Position>> {
        let from = self.units().unit_position(*units.first()?)?;
        self.find_path_from(units, from, to, Some(known))
    }

    fn find_path_from(
        &self,
        units: &[hecs::Entity],
        from: Position,
        to: Position,
        known: Option<&Known>,
    ) -> Option<Vec<Position>> {
        let path = self.grid_path(units, from, to, false, known)?;
        if self.path_crosses_full_square(units, &path, to) {
            return self.grid_path(units, from, to, true, known);
        }
        Some(path)
    }

    fn path_crosses_full_square(
        &self,
        units: &[hecs::Entity],
        path: &[Position],
        to: Position,
    ) -> bool {
        let view = self.units();
        path.iter()
            .filter(|&&p| p != to)
            .any(|&p| view.units_at(p).len() + units.len() > self.tile_limit(p))
    }

    pub fn reachable_squares(&self, units: &[hecs::Entity]) -> FastSet<Position> {
        self.grid_walk(units, &[], None).0
    }

    pub(crate) fn reachable_squares_known(
        &self,
        units: &[hecs::Entity],
        known: &Known,
    ) -> FastSet<Position> {
        self.grid_walk(units, &[], Some(known)).0
    }

    pub fn reachable_squares_from(
        &self,
        units: &[hecs::Entity],
        from: Position,
    ) -> FastSet<Position> {
        self.grid_walk_from(units, from, &[], None).0
    }

    pub(crate) fn reachable_squares_from_known(
        &self,
        units: &[hecs::Entity],
        from: Position,
        known: &Known,
    ) -> FastSet<Position> {
        self.grid_walk_from(units, from, &[], Some(known)).0
    }

    pub fn reaches_any(&self, units: &[hecs::Entity], targets: &[Position]) -> bool {
        !targets.is_empty() && self.grid_reaches_any(units, targets, None)
    }

    pub(crate) fn reaches_any_known(
        &self,
        units: &[hecs::Entity],
        targets: &[Position],
        known: &Known,
    ) -> bool {
        !targets.is_empty() && self.grid_reaches_any(units, targets, Some(known))
    }

    pub fn unreached_region(
        &self,
        units: &[hecs::Entity],
        targets: &[Position],
    ) -> Option<FastSet<Position>> {
        let (seen, found) = self.grid_walk(units, targets, None);
        (!found).then_some(seen)
    }

    pub(crate) fn unreached_region_known(
        &self,
        units: &[hecs::Entity],
        targets: &[Position],
        known: &Known,
    ) -> Option<FastSet<Position>> {
        let (seen, found) = self.grid_walk(units, targets, Some(known));
        (!found).then_some(seen)
    }

    pub fn reach_signature(&self, units: &[hecs::Entity]) -> Option<ReachSignature> {
        let economy = self.economy();
        let mut profiles: Vec<_> = economy
            .step_profiles(units)?
            .iter()
            .map(|p| p.signature())
            .collect();
        profiles.sort();
        Some(ReachSignature {
            at: self.units().unit_position(*units.first()?)?,
            profiles,
            traits: economy.stack_traits(units),
        })
    }

    pub fn way(
        &self,
        units: &[hecs::Entity],
        from: Position,
        to: Position,
    ) -> Option<Vec<(Position, u32)>> {
        self.way_over(units, from, to, None)
    }

    pub(crate) fn way_known(
        &self,
        units: &[hecs::Entity],
        from: Position,
        to: Position,
        known: &Known,
    ) -> Option<Vec<(Position, u32)>> {
        self.way_over(units, from, to, Some(known))
    }

    fn way_over(
        &self,
        units: &[hecs::Entity],
        from: Position,
        to: Position,
        known: Option<&Known>,
    ) -> Option<Vec<(Position, u32)>> {
        if from == to {
            return Some(Vec::new());
        }
        let path = self.find_path_from(units, from, to, known)?;
        let turns = self.step_turns(units, from, &path);
        Some(path.into_iter().zip(turns).collect())
    }

    pub fn path_turns(&self, units: &[hecs::Entity], path: &[Position]) -> u32 {
        units
            .first()
            .and_then(|&u| self.units().unit_position(u))
            .and_then(|from| self.step_turns(units, from, path).last().copied())
            .unwrap_or(0)
    }

    fn step_turns(&self, units: &[hecs::Entity], from: Position, path: &[Position]) -> Vec<u32> {
        let Some(&first) = units.first() else {
            return Vec::new();
        };
        let Some(stands) = self.units().unit_position(first) else {
            return Vec::new();
        };
        let mut at = from;
        let flies = self.economy().stack_traits(units);
        let economy = self.economy();
        let sails = flies.sea_lift && path.iter().any(|&p| economy.is_sea(p));
        let movers: Vec<hecs::Entity> = units
            .iter()
            .copied()
            .filter(|&u| {
                let rides = economy.carrier_of(u).is_some_and(|c| units.contains(&c));
                let boards = sails && economy.needs_ship(u, flies.flies);
                !(rides || boards)
            })
            .collect();
        let movers = if movers.is_empty() { units } else { &movers };
        let allowance = movers
            .iter()
            .map(|&u| self.units().unit_max_moves(u))
            .min()
            .unwrap_or(self.content.rules.config.step.open)
            .max(HalfInt::HALF);
        let mut left = if from == stands {
            movers
                .iter()
                .map(|&u| self.units().unit_moves_left(u))
                .min()
                .unwrap_or(HalfInt::ZERO)
        } else {
            allowance
        };
        let mut turns = 0;
        path.iter()
            .map(|&next| {
                if left == 0 {
                    turns += 1;
                    left = allowance;
                }
                let cost = movers
                    .iter()
                    .filter_map(|&u| self.economy().step_cost(u, at, next, flies).ok())
                    .max()
                    .unwrap_or(self.content.rules.config.step.open);
                left = left.saturating_sub(cost);
                at = next;
                turns
            })
            .collect()
    }
}
