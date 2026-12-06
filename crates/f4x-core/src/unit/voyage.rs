//! What the ship handling reads: the voyages recorded in the army ledger (a ship, the units tied
//! to it, the shore tile where they board and the squares), the choice of that tile, and where a
//! ship drops its load. A player's [`PlayerView`] gives all it knows (`docs/ai-unit-registry.md`,
//! "Ships"). Nothing here changes the world.
//!
//! Tests: in `tests/it/c9_voyage.rs`, and the voyages of the computer player in `f4x-ai`,
//! `pickup.rs`.

use crate::map::terrain::TerrainClass;
use crate::map::Position;
use crate::player::view::PlayerView;
use crate::unit::task::{Registry, Role};
use crate::world::serial::Serial;
use crate::world::World;
use f4x_def::rules::ai_strategy::TransportLevers;
use f4x_def::rules::Stat;

/// A ship on its way to fetch units waiting at `tile`, as the registry gives it back.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Pickup {
    pub ship: Serial,
    /// The shore tile where the units board.
    pub tile: Position,
    /// The sea square the ship is sent to: beside the tile while it fetches, then beside the
    /// destination.
    pub sea: Position,
    /// Where the units want to go.
    pub dest: Position,
    /// The units it came for.
    pub group: Vec<Serial>,
}

/// The ships on their way to fetch units, with the units each came for.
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
            // The destination the voyage was planned for (task 933: read from the group, it was
            // another group's, with no landing the ship could reach). Plans from before it was
            // kept read it from the group: a settler's, else the first unit's.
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

/// The units a ship comes for, in serial order.
pub(crate) fn tied_to(roles: &Registry, ship: Serial) -> Vec<Serial> {
    roles
        .tied_with(ship)
        .into_iter()
        .filter(|&s| roles.boarding_of(s).is_some())
        .collect()
}

/// The turns the unit takes to get to `to` (0 when it is there), by the game's own path.
pub fn turns(view: &PlayerView, unit: hecs::Entity, to: Position) -> Option<u32> {
    if view.own_position(unit) == Some(to) {
        return Some(0);
    }
    let steps = view.path(&[unit], to)?.len() as u32;
    let moves = view.unit_stat(unit, Stat::Moves).max(1) as u32;
    Some(steps.div_ceil(moves))
}

/// The square and the eight around it.
fn around<'a>(view: &'a PlayerView, at: Position) -> impl Iterator<Item = Position> + 'a {
    (-1i32..=1)
        .flat_map(|dy| (-1i32..=1).map(move |dx| (dx, dy)))
        .filter_map(move |(dx, dy)| view.shift(at, dx, dy))
}

/// The sea squares beside `land` that nobody hostile holds.
fn seas_beside<'a>(view: &'a PlayerView, land: Position) -> impl Iterator<Item = Position> + 'a {
    around(view, land).filter(|&sea| {
        view.terrain_class(sea) == Some(TerrainClass::Ocean) && view.hostile_at(sea).is_none()
    })
}

/// The first of [`seas_beside`].
pub fn sea_beside(view: &PlayerView, land: Position) -> Option<Position> {
    seas_beside(view, land).next()
}

/// A land square walkers can step onto: no guarded site and nobody hostile. A walk onto either
/// moves nobody, and the order ends without a refusal.
pub fn can_walk_onto(view: &PlayerView, p: Position) -> bool {
    view.terrain_class(p)
        .is_some_and(|t| t != TerrainClass::Ocean)
        && !view.has_lair(p)
        && view.hostile_at(p).is_none()
}

/// Where units aboard a ship at `sea` step ashore: the square beside it nearest to `dest`.
pub fn shore_of(view: &PlayerView, sea: Position, dest: Position) -> Option<Position> {
    around(view, sea)
        .filter(|&p| can_walk_onto(view, p))
        .min_by_key(|&p| (view.distance(p, dest).unwrap_or(u32::MAX), p.y, p.x))
}

/// Where a ship drops units bound for `dest`: the city itself when it is a port the ship can
/// sail into, else a sea square beside it.
pub fn drop_for(view: &PlayerView, ship: hecs::Entity, dest: Position) -> Option<Position> {
    if view.city_at(dest).is_some()
        && (view.own_position(ship) == Some(dest) || view.can_reach(&[ship], dest))
    {
        return Some(dest);
    }
    // A destination inland (a tower, a far city) is reached from the nearest coast: the units
    // walk the rest.
    let at = view.own_position(ship);
    let sea = seas_beside(view, dest)
        .find(|&sea| shore_of(view, sea, dest).is_some())
        .or_else(|| landing(view, dest).map(|(_, sea)| sea))?;
    if at == Some(sea) || view.can_reach(&[ship], sea) {
        return Some(sea);
    }
    // That water is not the ship's (a lake beside an inland target, task 934): the waters it
    // reaches, in one search, and the nearest coast on them.
    let waters = view.reachable(&[ship]);
    let reached = |sea: Position| at == Some(sea) || waters.contains(&sea);
    seas_beside(view, dest)
        .filter(|&sea| shore_of(view, sea, dest).is_some())
        .find(|&sea| reached(sea))
        .or_else(|| landing_where(view, dest, reached).map(|(_, sea)| sea))
}

/// What a boarding plan costs: the later of the last unit and the ship, the walking turns in all,
/// the sail to the destination, and the tile's place for a stable order.
type PlanCost = (u32, u32, u32, u8, u32, u32);

/// A boarding plan for a group: the tile, the sea square beside it, the ship and the units that
/// go aboard.
#[derive(Debug, Clone)]
pub struct Plan {
    pub tile: Position,
    pub sea: Position,
    pub ship: hecs::Entity,
    pub units: Vec<hecs::Entity>,
}

/// The coastal tiles near the units that a ship could lie beside, the best few by the squares the
/// units must cover to get there.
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

/// The best boarding plan for the units bound for `dest`, with the ships free to take them (each
/// with its room): the tile and ship where the last unit or the ship arrives soonest, then the
/// fewest walking turns in all, then the shortest sail to the destination.
pub fn plan_group(
    view: &PlayerView,
    units: &[hecs::Entity],
    lead: &[hecs::Entity],
    dest: Position,
    ships: &[(hecs::Entity, usize)],
    settings: &TransportLevers,
) -> Option<Plan> {
    let mut best: Option<(PlanCost, Plan)> = None;
    for tile in candidates(view, units, settings) {
        let Some(sea) = sea_beside(view, tile) else {
            continue;
        };
        let mut walks: Vec<(u32, hecs::Entity)> = units
            .iter()
            .filter_map(|&u| Some((turns(view, u, tile)?, u)))
            .collect();
        // The lead group's units come first, whatever they walk: they are why the ship sails.
        walks.sort_by_key(|&(t, u)| (!lead.contains(&u), t, view.serial_of(u)));
        let Some(fastest) = walks.iter().map(|&(t, _)| t).min() else {
            continue;
        };
        for &(ship, room) in ships {
            if view
                .own_position(ship)
                .is_none_or(|p| p.plane != tile.plane)
            {
                continue;
            }
            let (Some(arrive), Some(drop)) = (turns(view, ship, sea), drop_for(view, ship, dest))
            else {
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
            // The longer the group waits for the slowest unit or the ship, the worse; a plan that
            // takes more units is better than one that leaves them for another ship.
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

/// Whether a walker at its square needs a ship to reach `to`: no way on land, the sea cuts it off.
/// A way blocked by full squares only, another plane or a hostile square is no sea.
pub(crate) fn needs_the_sea(world: &World, unit: hecs::Entity, to: Position) -> bool {
    use crate::unit::pathing::failure::NoPath;
    world.find_path_for(&[unit], to).is_none()
        && matches!(world.why_no_path_for(&[unit], to), NoPath::CutOff { .. })
}

/// The places of a boarding tile still to give: the limit of a square less the units on it and
/// the passengers walking to it under an order.
pub(crate) fn places_at(
    roles: &Registry,
    view: &PlayerView,
    world: &World,
    tile: Position,
) -> usize {
    let walking = view
        .my_units()
        .into_iter()
        .filter(|&u| {
            walks_to(view, u, tile)
                && view.own_position(u) != Some(tile)
                && roles.boarding_of(view.serial_of(u)) == Some(tile)
        })
        .count();
    world
        .max_tile()
        .saturating_sub(world.economy().army_at(tile).len() + walking)
}

/// Whether the unit holds a walk to `tile`. An order to another square is no walk to its boarding
/// tile: it was given before the unit was booked there (task 915: a unit booked on another ship and
/// tile kept its walk to the old one, was passed over by the walk to boarding and dropped).
pub(crate) fn walks_to(view: &PlayerView, unit: hecs::Entity, tile: Position) -> bool {
    matches!(view.unit_order(unit), Some(crate::unit::Order::GoTo(path)) if path.last() == Some(&tile))
}

/// Whether the only ways to `tile` lead through full squares: the traffic moves on.
pub(crate) fn behind_full_squares(world: &World, units: &[hecs::Entity], tile: Position) -> bool {
    use crate::unit::pathing::failure::NoPath;
    world.find_path_for(units, tile).is_none()
        && world.why_no_path_for(units, tile) == NoPath::OnlyThroughFullSquares
}

/// Whether a unit of the group stands at `at`.
pub(crate) fn any_at(view: &PlayerView, group: &[Serial], at: Position) -> bool {
    view.my_units()
        .into_iter()
        .any(|u| view.own_position(u) == Some(at) && group.contains(&view.serial_of(u)))
}

/// A landing for `city`: the land square nearest to it (by steps over land) that touches the sea,
/// and a sea square beside that. The troops walk the rest of the way. `None` if no coast is
/// known on its land mass.
pub fn landing(view: &PlayerView, city: Position) -> Option<(Position, Position)> {
    landing_where(view, city, |_| true)
}

/// [`landing`] with a sea square beside the coast that `accept` takes: the nearest coast on the
/// waters a ship reaches (task 934).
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
