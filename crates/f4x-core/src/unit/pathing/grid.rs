//! The movement cost grids of the pathing.

use std::cell::RefCell;
use std::rc::Rc;

use f4x_def::half_int::HalfInt;

use crate::city::economy::Economy;
use crate::fast::FastSet;
use crate::map::{Plane, Position};
use crate::path_grid::{Costs, PathGrid, Road, Searcher, Square};
use crate::player::PlayerId;
use crate::unit::movement::{MoveError, StackTraits, StepEntry, StepProfile, ROAD_MOVE};
use crate::world::World;

impl Economy<'_> {
    pub(crate) fn unit_grid(
        &self,
        profile: &StepProfile,
        traits: StackTraits,
        plane: Plane,
    ) -> Result<PathGrid, MoveError> {
        let map = self.map.ok_or(MoveError::NoMap)?;
        let ground = map.plane(plane);
        let (width, height) = (ground.width(), ground.height());
        let squares = width as usize * height as usize;
        let mut roads = Vec::with_capacity(squares);
        let mut costs = Costs {
            enter: Vec::with_capacity(squares),
            by_road: Vec::with_capacity(squares),
            by_enchanted_road: Vec::with_capacity(squares),
        };
        for y in 0..height {
            for x in 0..width {
                roads.push(match (ground.has_road(x as i32, y as i32), plane) {
                    (false, _) => Road::None,
                    (true, Plane::Myrror) => Road::Enchanted,
                    (true, _) if ground.has_enchanted_road(x as i32, y as i32) => Road::Enchanted,
                    (true, _) => Road::Plain,
                });
                let (enter, by_road, by_enchanted_road) =
                    match self.step_entry(profile, Position { plane, x, y }, traits) {
                        Ok(StepEntry::Flat(cost)) => (Some(cost), Some(cost), Some(cost)),
                        Ok(StepEntry::Land(cost)) => {
                            (Some(cost), Some(ROAD_MOVE), Some(HalfInt::ZERO))
                        }
                        Err(_) => (None, None, None),
                    };
                costs.enter.push(enter);
                costs.by_road.push(by_road);
                costs.by_enchanted_road.push(by_enchanted_road);
            }
        }
        let grid = PathGrid::new(width, height, costs, roads, self.diagonal_extra)
            .map_err(|_| MoveError::OffMap)?;
        Ok(if self.river_roads {
            grid.with_rivers(ground.rivers())
        } else {
            grid
        })
    }
}

thread_local! {
    static SEARCHER: RefCell<Searcher> = RefCell::new(Searcher::new());
}

fn with_searcher<R>(search: impl FnOnce(&mut Searcher) -> R) -> R {
    SEARCHER.with(|cell| match cell.try_borrow_mut() {
        Ok(mut searcher) => search(&mut searcher),
        Err(_) => search(&mut Searcher::new()),
    })
}

#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) struct GridKey {
    owner: PlayerId,
    plane: Plane,
    profiles: Vec<(u16, Vec<crate::rules::Ability>)>,
    traits: StackTraits,
}

pub(crate) struct CachedGrid {
    grid: Rc<PathGrid>,
    room: FastSet<Position>,
}

pub(crate) struct Known<'a> {
    pub explored: &'a dyn Fn(Position) -> bool,
    pub sees: &'a dyn Fn(Position) -> bool,
    pub unexplored: Unexplored,
}

#[derive(Clone, Copy)]
struct Stoppers<'a> {
    hostile: &'a crate::unit::kept::Register,
    ships: &'a FastSet<Position>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unexplored {
    Closed,
    Flat,
}

impl World {
    pub fn stack_grid(&self, units: &[hecs::Entity]) -> Option<Rc<PathGrid>> {
        let plane = self.units().unit_position(*units.first()?)?.plane;
        self.stack_grid_on(units, plane)
    }

    fn stack_grid_on(&self, units: &[hecs::Entity], plane: Plane) -> Option<Rc<PathGrid>> {
        let first = *units.first()?;
        let owner = self.units().unit_owner(first)?;
        let traits = self.economy().stack_traits(units);
        let economy = self.economy();
        let room = economy.ship_room_squares_for(owner, units);
        let economy = economy.with_ship_room(owner, &room);
        let profiles = Economy::distinct_step_profiles(economy.step_profiles(units)?);
        let mut signatures: Vec<_> = profiles.iter().map(|p| p.signature()).collect();
        signatures.sort();
        signatures.dedup();
        let key = GridKey {
            owner,
            plane,
            profiles: signatures,
            traits,
        };
        let make = || -> Option<PathGrid> {
            let cities = economy.own_city_squares(owner);
            let economy = economy.with_own_cities(owner, &cities);
            let grids: Vec<PathGrid> = profiles
                .iter()
                .map(|p| economy.unit_grid(p, traits, plane).ok())
                .collect::<Option<_>>()?;
            match <[PathGrid; 1]>::try_from(grids) {
                Ok([only]) => Some(only),
                Err(grids) => PathGrid::slowest(&grids.iter().collect::<Vec<_>>()).ok(),
            }
        };
        if let Some(kept) = crate::unit::kept::grid(&self.ecs, &key) {
            if kept.room == room {
                if crate::unit::kept::checking() {
                    assert!(
                        make().is_some_and(|fresh| fresh == *kept.grid),
                        "a kept grid is stale"
                    );
                }
                return Some(kept.grid.clone());
            }
        }
        let grid = Rc::new(make()?);
        let kept = Rc::new(CachedGrid {
            grid: grid.clone(),
            room,
        });
        crate::unit::kept::keep_grid(&self.ecs, key, &kept);
        Some(grid)
    }

    pub(crate) fn ship_stops(&self, owner: PlayerId, units: &[hecs::Entity]) -> FastSet<Position> {
        let economy = self.economy();
        let traits = economy.stack_traits(units);
        if self.human() == Some(owner)
            || traits.flies
            || traits.sea_lift
            || !units.iter().any(|&u| economy.needs_ship(u, traits.flies))
        {
            return FastSet::default();
        }
        let mut stops = economy.ship_room_squares_for(owner, units);
        for bridge in economy.bridge_squares(owner) {
            stops.remove(&bridge);
        }
        stops
    }

    fn stops_at<'a>(
        economy: &'a Economy<'a>,
        Stoppers { hostile, ships }: Stoppers<'a>,
        owner: PlayerId,
        plane: Plane,
        width: u32,
        known: Option<&'a Known<'a>>,
    ) -> impl Fn(Square) -> bool + 'a {
        use crate::unit::kept::Register;
        let flags = hostile.plane(plane);
        let position = move |s: Square| Position {
            plane,
            x: s % width,
            y: s / width,
        };
        move |s: Square| {
            let flag = flags.get(s as usize).copied().unwrap_or(0);
            if flag == 0 {
                return !ships.is_empty() && ships.contains(&position(s));
            }
            let p = position(s);
            let blocks = flag & Register::HOSTILE != 0
                && match known {
                    None => true,
                    Some(k) => (k.sees)(p) || ((k.explored)(p) && economy.city_at(p).is_some()),
                };
            blocks
                || (!ships.is_empty() && ships.contains(&p))
                || (owner != crate::player::MONSTERS
                    && flag & Register::GUARDED != 0
                    && known.is_none_or(|k| (k.explored)(p)))
        }
    }

    pub(super) fn grid_path(
        &self,
        units: &[hecs::Entity],
        start: Position,
        to: Position,
        avoid_full: bool,
        known: Option<&Known>,
    ) -> Option<Vec<Position>> {
        let owner = self.units().unit_owner(*units.first()?)?;
        if start.plane != to.plane || start == to {
            return None;
        }
        let grid = self.stack_grid_on(units, start.plane)?;
        let width = grid.width();
        let economy = self.economy();
        let hostile = economy.hostile_squares(owner);
        let full = if avoid_full {
            economy.full_squares(units.len())
        } else {
            Default::default()
        };
        let at = |p: Position| p.y * width + p.x;
        let square = |s: Square| Position {
            plane: start.plane,
            x: s % width,
            y: s / width,
        };
        let ships = self.ship_stops(owner, units);
        let stops = Self::stops_at(
            &economy,
            Stoppers {
                hostile: &hostile,
                ships: &ships,
            },
            owner,
            start.plane,
            width,
            known,
        );
        let full_closed =
            |s: Square| full.contains(&square(s)) && known.is_none_or(|k| (k.sees)(square(s)));
        let unexplored = |s: Square| known.is_some_and(|k| !(k.explored)(square(s)));
        let path = with_searcher(|searcher| match known.map(|k| k.unexplored) {
            None => searcher.path(&grid, at(start), at(to), stops, full_closed),
            Some(Unexplored::Closed) => searcher.path(&grid, at(start), at(to), stops, |s| {
                full_closed(s) || unexplored(s)
            }),
            Some(Unexplored::Flat) => {
                searcher.path_flat(&grid, at(start), at(to), stops, full_closed, unexplored)
            }
        })?;
        Some(path.into_iter().map(square).collect())
    }

    pub(super) fn grid_walk(
        &self,
        units: &[hecs::Entity],
        targets: &[Position],
        known: Option<&Known>,
    ) -> (FastSet<Position>, bool) {
        let start = units.first().and_then(|&u| self.units().unit_position(u));
        match start {
            Some(start) => self.grid_walk_from(units, start, targets, known),
            None => (FastSet::default(), false),
        }
    }

    pub(super) fn grid_walk_from(
        &self,
        units: &[hecs::Entity],
        start: Position,
        targets: &[Position],
        known: Option<&Known>,
    ) -> (FastSet<Position>, bool) {
        let mut seen = FastSet::default();
        let Some(&first) = units.first() else {
            return (seen, false);
        };
        let (Some(owner), Some(grid)) = (
            self.units().unit_owner(first),
            self.stack_grid_on(units, start.plane),
        ) else {
            return (seen, false);
        };
        let width = grid.width();
        let economy = self.economy();
        let hostile = economy.hostile_squares(owner);
        let ships = self.ship_stops(owner, units);
        let stops = Self::stops_at(
            &economy,
            Stoppers {
                hostile: &hostile,
                ships: &ships,
            },
            owner,
            start.plane,
            width,
            known,
        );
        let targets: Vec<Square> = targets
            .iter()
            .filter(|t| t.plane == start.plane)
            .map(|t| t.y * width + t.x)
            .collect();
        let unexplored = |s: Square| {
            known.is_some_and(|k| {
                !(k.explored)(Position {
                    plane: start.plane,
                    x: s % width,
                    y: s / width,
                })
            })
        };
        let found = with_searcher(|searcher| {
            let found = searcher.walk_closed(
                &grid,
                start.y * width + start.x,
                &targets,
                stops,
                unexplored,
            );
            seen.extend(searcher.settled().iter().map(|&s| Position {
                plane: start.plane,
                x: s % width,
                y: s / width,
            }));
            found
        });
        (seen, found)
    }

    pub(super) fn grid_reaches_any(
        &self,
        units: &[hecs::Entity],
        targets: &[Position],
        known: Option<&Known>,
    ) -> bool {
        let Some(&first) = units.first() else {
            return false;
        };
        let (Some(start), Some(owner), Some(grid)) = (
            self.units().unit_position(first),
            self.units().unit_owner(first),
            self.stack_grid(units),
        ) else {
            return false;
        };
        let width = grid.width();
        let economy = self.economy();
        let hostile = economy.hostile_squares(owner);
        let ships = self.ship_stops(owner, units);
        let stops = Self::stops_at(
            &economy,
            Stoppers {
                hostile: &hostile,
                ships: &ships,
            },
            owner,
            start.plane,
            width,
            known,
        );
        let targets: Vec<Square> = targets
            .iter()
            .filter(|t| t.plane == start.plane)
            .map(|t| t.y * width + t.x)
            .collect();
        let unexplored = |s: Square| {
            known.is_some_and(|k| {
                !(k.explored)(Position {
                    plane: start.plane,
                    x: s % width,
                    y: s / width,
                })
            })
        };
        with_searcher(|searcher| {
            searcher.reaches_any_closed(
                &grid,
                start.y * width + start.x,
                &targets,
                stops,
                unexplored,
            )
        })
    }
}
