//! Travel on foot or through doors.

use std::collections::HashMap;

use crate::city::gate::{ASTRAL_GATE, EARTH_GATE};
use crate::map::terrain::TerrainClass;
use crate::map::{Plane, Position};
use crate::player::view::PlayerView;
use crate::player::PlayerId;
use crate::unit::pathing::ReachSignature;
use crate::world::{Command, World};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::unit_flag::UnitFlag;

pub type Way = Vec<(Position, u32)>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passage {
    EarthGate,
    Plane,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Door {
    pub entry: Position,
    pub exit: Position,
    pub passage: Passage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trip {
    pub turns: u32,
    pub way: Way,
    pub door: Option<Door>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Walk(Position),
    EarthGate(Position),
    Shift(Position),
}

impl Step {
    pub fn to(self) -> Position {
        match self {
            Step::Walk(p) | Step::EarthGate(p) | Step::Shift(p) => p,
        }
    }

    pub fn command(self, units: Vec<hecs::Entity>) -> Command {
        match self {
            Step::Walk(to) => Command::GoTo { units, to },
            Step::EarthGate(to) => Command::EarthGate { units, to },
            Step::Shift(_) => Command::ShiftPlane { units },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TravelError {
    NoUnits,
    Unreachable,
}

pub fn mirror(p: Position) -> Position {
    let plane = match p.plane {
        Plane::Arcanus => Plane::Myrror,
        Plane::Myrror => Plane::Arcanus,
    };
    Position { plane, ..p }
}

fn doors(view: &PlayerView, door: Option<Position>) -> Vec<Door> {
    let cities: Vec<Position> = view.my_cities().into_iter().map(|(_, p)| p).collect();
    let has = |p: Position, gate| view.has_gate(p, gate);
    let earth: Vec<Position> = cities
        .iter()
        .copied()
        .filter(|&p| has(p, EARTH_GATE))
        .collect();
    let mut found = Vec::new();
    for &entry in &earth {
        for &exit in &earth {
            if entry != exit && entry.plane == exit.plane {
                found.push(Door {
                    entry,
                    exit,
                    passage: Passage::EarthGate,
                });
            }
        }
    }
    if view.planar_seal_active() {
        return found;
    }
    let astral = cities
        .iter()
        .copied()
        .filter(|&p| has(p, ASTRAL_GATE) && view.city_at(mirror(p)).is_none());
    let towers = view
        .towers()
        .into_iter()
        .filter(|&(_, intact)| !intact)
        .map(|(p, _)| p);
    let mut entries: Vec<Position> = Vec::new();
    for entry in astral.chain(towers).chain(door) {
        if !entries.contains(&entry) {
            entries.push(entry);
        }
    }
    found.extend(entries.into_iter().map(|entry| Door {
        entry,
        exit: mirror(entry),
        passage: Passage::Plane,
    }));
    found
}

pub struct Travel {
    doors: Vec<Door>,
    ways: HashMap<(ReachSignature, HalfInt, HalfInt, Position, Position), Option<Way>>,
}

impl Travel {
    pub fn new(world: &World, player: PlayerId, door: Option<Position>) -> Self {
        Self::of(&PlayerView::new(world, player), door)
    }

    pub fn of(view: &PlayerView, door: Option<Position>) -> Self {
        Self {
            doors: doors(view, door),
            ways: HashMap::new(),
        }
    }

    fn walk(
        &mut self,
        view: &PlayerView,
        units: &[hecs::Entity],
        from: Position,
        to: Position,
    ) -> Option<Way> {
        let Some(signature) = view.reach_signature(units) else {
            return view.planned_way(units, from, to);
        };
        let least = |f: &dyn Fn(hecs::Entity) -> HalfInt| {
            units.iter().map(|&u| f(u)).min().unwrap_or(HalfInt::ZERO)
        };
        let left = least(&|u| view.unit_moves_left(u));
        let full = least(&|u| view.unit_max_moves(u));
        self.ways
            .entry((signature, left, full, from, to))
            .or_insert_with(|| view.planned_way(units, from, to))
            .clone()
    }

    pub fn trip(
        &mut self,
        view: &PlayerView,
        units: &[hecs::Entity],
        to: Position,
    ) -> Option<Trip> {
        let from = view.own_position(*units.first()?)?;
        let turns_of = |way: &Way| way.last().map_or(0, |w| w.1);
        let mut best = self.walk(view, units, from, to).map(|walk| {
            let turns = turns_of(&walk);
            let mut way = vec![(from, 0)];
            way.extend(walk);
            Trip {
                turns,
                way,
                door: None,
            }
        });
        let own = (units
            .iter()
            .all(|&u| view.unit_has_flag(u, UnitFlag::PlanarTravel))
            && view.can_shift_plane(units))
        .then_some(Door {
            entry: from,
            exit: mirror(from),
            passage: Passage::Plane,
        });
        let doors: Vec<Door> = own.into_iter().chain(self.doors.iter().copied()).collect();
        for door in doors {
            if door.entry.plane != from.plane || door.exit.plane != to.plane {
                continue;
            }
            if view.terrain_class(door.exit) == Some(TerrainClass::Ocean)
                && units.iter().any(|&u| view.is_walker(u))
            {
                continue;
            }
            let Some(before) = self.walk(view, units, from, door.entry) else {
                continue;
            };
            let through = turns_of(&before) + 1;
            if best.as_ref().is_some_and(|b| b.turns <= through) {
                continue;
            }
            let Some(after) = self.walk(view, units, door.exit, to) else {
                continue;
            };
            let turns = through + turns_of(&after);
            if best.as_ref().is_some_and(|b| b.turns <= turns) {
                continue;
            }
            let mut way = vec![(door.exit, through)];
            way.extend(after.into_iter().map(|(p, t)| (p, t + through)));
            best = Some(Trip {
                turns,
                way,
                door: Some(door),
            });
        }
        best
    }

    pub fn any_gets_to(
        &self,
        view: &PlayerView,
        units: &[hecs::Entity],
        squares: &[Position],
    ) -> bool {
        let mut asked: Vec<ReachSignature> = Vec::new();
        units.iter().any(|&u| {
            let here = view.own_position(u).map(|p| p.plane);
            let through = |d: &Door| match d.passage {
                Passage::EarthGate => true,
                Passage::Plane => squares.iter().any(|s| Some(s.plane) != here),
            };
            if self.doors.iter().any(through)
                || view.unit_has_flag(u, UnitFlag::PlanarTravel)
                || view.own_position(u).is_some_and(|p| squares.contains(&p))
            {
                return true;
            }
            let Some(signature) = view.reach_signature(&[u]) else {
                return true;
            };
            if asked.contains(&signature) {
                return false;
            }
            asked.push(signature);
            view.reaches_any(&[u], squares)
        })
    }

    pub fn step(
        &mut self,
        view: &PlayerView,
        units: &[hecs::Entity],
        to: Position,
    ) -> Result<Option<Step>, TravelError> {
        let from = units
            .first()
            .and_then(|&u| view.own_position(u))
            .ok_or(TravelError::NoUnits)?;
        if from == to {
            return Ok(None);
        }
        let trip = self.trip(view, units, to).ok_or(TravelError::Unreachable)?;
        Ok(match trip.door {
            Some(door) if door.entry == from => match door.passage {
                Passage::EarthGate => Some(Step::EarthGate(door.exit)),
                Passage::Plane if view.can_shift_plane(units) => Some(Step::Shift(door.exit)),
                Passage::Plane => None,
            },
            door => Some(Step::Walk(door.map_or(to, |d| d.entry))),
        })
    }
}
