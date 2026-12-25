//! What the ship handling reads.

use crate::map::terrain::TerrainClass;
use crate::map::Position;
use crate::player::view::PlayerView;
use crate::unit::task::{Registry, Role};
use crate::world::serial::Serial;
use crate::world::World;
use f4x_def::rules::ai_strategy::TransportLevers;
use f4x_def::rules::Stat;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Pickup {
    pub ship: Serial,
    pub tile: Position,
    pub sea: Position,
    pub dest: Position,
    pub group: Vec<Serial>,
}

pub fn voyages(roles: &Registry) -> Vec<Pickup> {
    let mut ships = roles.members(Role::TransportSpace);
    ships.extend(roles.members(Role::TransportReady));
    ships.extend(roles.members(Role::Transporting));
    ships.sort();
    ships
        .into_iter()
        .filter_map(|ship| {
            let sea = roles.get(ship).and_then(|a| a.to)?;
            let group = tied_to(roles, ship);
            let first = *group.first()?;
            let planned = roles.get(ship).and_then(|a| a.objective);
            let dest = planned.or_else(|| {
                roles.destination_of(
                    group
                        .iter()
                        .copied()
                        .find(|&s| roles.is(s, Role::Settle))
                        .unwrap_or(first),
                )
            })?;
            Some(Pickup {
                ship,
                tile: roles.boarding_of(first)?,
                sea,
                dest,
                group,
            })
        })
        .collect()
}

pub(crate) fn tied_to(roles: &Registry, ship: Serial) -> Vec<Serial> {
    roles
        .tied_with(ship)
        .into_iter()
        .filter(|&s| roles.boarding_of(s).is_some())
        .collect()
}

pub fn turns(view: &PlayerView, unit: hecs::Entity, to: Position) -> Option<u32> {
    if view.own_position(unit) == Some(to) {
        return Some(0);
    }
    let steps = view.path(&[unit], to)?.len() as u32;
    let moves = view.unit_stat(unit, Stat::Moves).max(1) as u32;
    Some(steps.div_ceil(moves))
}

fn around<'a>(view: &'a PlayerView, at: Position) -> impl Iterator<Item = Position> + 'a {
    (-1i32..=1)
        .flat_map(|dy| (-1i32..=1).map(move |dx| (dx, dy)))
        .filter_map(move |(dx, dy)| view.shift(at, dx, dy))
}

fn seas_beside<'a>(view: &'a PlayerView, land: Position) -> impl Iterator<Item = Position> + 'a {
    around(view, land).filter(|&sea| {
        view.terrain_class(sea) == Some(TerrainClass::Ocean) && view.hostile_at(sea).is_none()
    })
}

pub fn sea_beside(view: &PlayerView, land: Position) -> Option<Position> {
    seas_beside(view, land).next()
}

pub fn can_walk_onto(view: &PlayerView, p: Position) -> bool {
    view.terrain_class(p)
        .is_some_and(|t| t != TerrainClass::Ocean)
        && !view.has_lair(p)
        && view.hostile_at(p).is_none()
}

pub fn shore_of(view: &PlayerView, sea: Position, dest: Position) -> Option<Position> {
    around(view, sea)
        .filter(|&p| can_walk_onto(view, p))
        .min_by_key(|&p| (view.distance(p, dest).unwrap_or(u32::MAX), p.y, p.x))
}

pub fn drop_for(view: &PlayerView, ship: hecs::Entity, dest: Position) -> Option<Position> {
    if view.city_at(dest).is_some()
        && (view.own_position(ship) == Some(dest) || view.can_reach(&[ship], dest))
    {
        return Some(dest);
    }
    let at = view.own_position(ship);
    let sea = seas_beside(view, dest)
        .find(|&sea| shore_of(view, sea, dest).is_some())
        .or_else(|| landing(view, dest).map(|(_, sea)| sea))?;
    if at == Some(sea) || view.can_reach(&[ship], sea) {
        return Some(sea);
    }
    let waters = view.reachable(&[ship]);
    let reached = |sea: Position| at == Some(sea) || waters.contains(&sea);
    seas_beside(view, dest)
        .filter(|&sea| shore_of(view, sea, dest).is_some())
        .find(|&sea| reached(sea))
        .or_else(|| landing_where(view, dest, reached).map(|(_, sea)| sea))
}

type PlanCost = (u32, u32, u32, u8, u32, u32);

#[derive(Debug, Clone)]
pub struct Plan {
    pub tile: Position,
    pub sea: Position,
    pub ship: hecs::Entity,
    pub units: Vec<hecs::Entity>,
}

pub fn candidates(
    view: &PlayerView,
    units: &[hecs::Entity],
    settings: &TransportLevers,
) -> Vec<Position> {
    let mut found: Vec<Position> = Vec::new();
    for &u in units {
        let Some(at) = view.own_position(u) else {
            continue;
        };
        let range = settings.shore_range;
        for dy in -range..=range {
            for dx in -range..=range {
                let Some(p) = view.shift(at, dx, dy) else {
                    continue;
                };
                if found.contains(&p) || !can_walk_onto(view, p) || sea_beside(view, p).is_none() {
                    continue;
                }
                found.push(p);
            }
        }
    }
    let spread = |p: &Position| -> u32 {
        units
            .iter()
            .filter_map(|&u| view.own_position(u))
            .map(|q| view.distance(q, *p).unwrap_or(1000))
            .sum()
    };
    found.sort_by_key(|p| (spread(p), p.y, p.x));
    found.truncate(settings.candidates);
    found
}

pub fn plan_group(
    view: &PlayerView,
    units: &[hecs::Entity],
    lead: &[hecs::Entity],
    dest: Position,
    ships: &[(hecs::Entity, usize)],
    settings: &TransportLevers,
) -> Option<Plan> {
    let mut best: Option<(PlanCost, Plan)> = None;
    let mut drops: Vec<Option<Option<Position>>> = vec![None; ships.len()];
    for tile in candidates(view, units, settings) {
        let Some(sea) = sea_beside(view, tile) else {
            continue;
        };
        let mut walks: Vec<(u32, hecs::Entity)> = units
            .iter()
            .filter_map(|&u| Some((turns(view, u, tile)?, u)))
            .collect();
        walks.sort_by_key(|&(t, u)| (!lead.contains(&u), t, view.serial_of(u)));
        let Some(fastest) = walks.iter().map(|&(t, _)| t).min() else {
            continue;
        };
        for (&(ship, room), drop) in ships.iter().zip(&mut drops) {
            if view
                .own_position(ship)
                .is_none_or(|p| p.plane != tile.plane)
            {
                continue;
            }
            let Some(drop) = *drop.get_or_insert_with(|| drop_for(view, ship, dest)) else {
                continue;
            };
            let Some(arrive) = turns(view, ship, sea) else {
                continue;
            };
            let chosen: Vec<(u32, hecs::Entity)> = walks
                .iter()
                .copied()
                .filter(|&(t, _)| t <= fastest + settings.straggler_turns)
                .take(room.max(1))
                .collect();
            let last = chosen.iter().map(|&(t, _)| t).max().unwrap_or(0);
            let total: u32 = chosen.iter().map(|&(t, _)| t).sum();
            let key = (
                last.max(arrive),
                total,
                view.distance(sea, drop).unwrap_or(u32::MAX),
                tile.plane as u8,
                tile.y,
                tile.x,
            );
            let better = best.as_ref().is_none_or(|(k, p)| {
                chosen.len() > p.units.len() || (chosen.len() == p.units.len() && key < *k)
            });
            if better {
                best = Some((
                    key,
                    Plan {
                        tile,
                        sea,
                        ship,
                        units: chosen.into_iter().map(|(_, u)| u).collect(),
                    },
                ));
            }
        }
    }
    best.map(|(_, plan)| plan)
}

pub(crate) fn needs_the_sea(world: &World, unit: hecs::Entity, to: Position) -> bool {
    use crate::unit::pathing::failure::NoPath;
    world.find_path_for(&[unit], to).is_none()
        && matches!(world.why_no_path_for(&[unit], to), NoPath::CutOff { .. })
}

pub(crate) fn places_at(
    roles: &Registry,
    view: &PlayerView,
    world: &World,
    tile: Position,
) -> usize {
    let walking = roles
        .boarding_at(tile)
        .into_iter()
        .filter_map(|s| view.my_unit(s))
        .filter(|&u| walks_to(view, u, tile) && view.own_position(u) != Some(tile))
        .count();
    world
        .max_tile()
        .saturating_sub(world.economy().army_at(tile).len() + walking)
}

/// An older order to another square is no walk to the boarding tile.
pub(crate) fn walks_to(view: &PlayerView, unit: hecs::Entity, tile: Position) -> bool {
    matches!(view.unit_order(unit), Some(crate::unit::Order::GoTo(path)) if path.last() == Some(&tile))
}

pub(crate) fn behind_full_squares(world: &World, units: &[hecs::Entity], tile: Position) -> bool {
    use crate::unit::pathing::failure::NoPath;
    world.find_path_for(units, tile).is_none()
        && world.why_no_path_for(units, tile) == NoPath::OnlyThroughFullSquares
}

pub(crate) fn any_at(view: &PlayerView, group: &[Serial], at: Position) -> bool {
    group
        .iter()
        .filter_map(|&s| view.my_unit(s))
        .any(|u| view.own_position(u) == Some(at))
}

pub fn landing(view: &PlayerView, city: Position) -> Option<(Position, Position)> {
    landing_where(view, city, |_| true)
}

fn landing_where(
    view: &PlayerView,
    city: Position,
    accept: impl Fn(Position) -> bool,
) -> Option<(Position, Position)> {
    use crate::map::terrain::TerrainClass;
    use std::collections::{HashSet, VecDeque};
    let mut seen: HashSet<Position> = HashSet::new();
    let mut queue: VecDeque<Position> = VecDeque::new();
    seen.insert(city);
    queue.push_back(city);
    while let Some(here) = queue.pop_front() {
        if seen.len() > 900 {
            break;
        }
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                let Some(next) = view.shift(here, dx, dy) else {
                    continue;
                };
                if !seen.insert(next) {
                    continue;
                }
                if matches!(view.terrain_class(next), Some(TerrainClass::Ocean) | None) {
                    continue;
                }
                queue.push_back(next);
                if view.hostile_at(next).is_some() || view.has_lair(next) || view.in_node(next) {
                    continue;
                }
                for sy in -1i32..=1 {
                    for sx in -1i32..=1 {
                        let Some(sea) = view.shift(next, sx, sy) else {
                            continue;
                        };
                        if view.terrain_class(sea) == Some(TerrainClass::Ocean)
                            && view.hostile_at(sea).is_none()
                            && accept(sea)
                        {
                            return Some((next, sea));
                        }
                    }
                }
            }
        }
    }
    None
}
