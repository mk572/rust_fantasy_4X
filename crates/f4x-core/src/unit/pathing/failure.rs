//! Why a stack has no way to a square.

use crate::map::Position;
use crate::unit::pathing::grid::Known;
use crate::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Blocker {
    Water,
    Land,
    Terrain,
    Hostile,
    Lair,
    Full { present: u32, limit: u32 },
}

impl Blocker {
    pub fn key(self) -> &'static str {
        match self {
            Self::Water => "refuse_map.blocker_water",
            Self::Land => "refuse_map.blocker_land",
            Self::Terrain => "refuse_map.blocker_terrain",
            Self::Hostile => "refuse_map.blocker_hostile",
            Self::Lair => "refuse_map.blocker_lair",
            Self::Full { .. } => "refuse_map.blocker_full",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoPath {
    NoUnits,
    AlreadyThere,
    OtherPlane,
    Target(Blocker),
    OnlyThroughFullSquares,
    CutOff {
        stopped: Position,
        region: u32,
        beyond: Option<(Position, Blocker)>,
    },
}

impl NoPath {
    pub fn name(self) -> &'static str {
        match self {
            Self::NoUnits => "NoUnits",
            Self::AlreadyThere => "AlreadyThere",
            Self::OtherPlane => "OtherPlane",
            Self::Target(_) => "Target",
            Self::OnlyThroughFullSquares => "OnlyThroughFullSquares",
            Self::CutOff { .. } => "CutOff",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::NoUnits => "refuse_map.no_path_no_units",
            Self::AlreadyThere => "refuse_map.no_path_already_there",
            Self::OtherPlane => "refuse_map.no_path_other_plane",
            Self::Target(_) => "refuse_map.no_path_target",
            Self::OnlyThroughFullSquares => "refuse_map.no_path_only_through_full_squares",
            Self::CutOff { .. } => "refuse_map.no_path_cut_off",
        }
    }
}

fn square(p: Position) -> String {
    format!("({}, {})", p.x, p.y)
}

impl std::fmt::Display for Blocker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Water => write!(f, "water"),
            Self::Land => write!(f, "land for a ship"),
            Self::Terrain => write!(f, "terrain the units cannot enter"),
            Self::Hostile => write!(f, "enemy"),
            Self::Lair => write!(f, "guarded site"),
            Self::Full { present, limit } => write!(f, "full ({present} of {limit})"),
        }
    }
}

impl std::fmt::Display for NoPath {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoUnits => write!(f, "no units on the map"),
            Self::AlreadyThere => write!(f, "already on the target square"),
            Self::OtherPlane => write!(f, "target on the other plane"),
            Self::Target(b) => write!(f, "target is {b}"),
            Self::OnlyThroughFullSquares => write!(f, "only through full squares"),
            Self::CutOff {
                stopped,
                region,
                beyond,
            } => {
                write!(f, "cut off at {} after {region} squares", square(*stopped))?;
                if let Some((at, b)) = beyond {
                    write!(f, ", {} is {b}", square(*at))?;
                }
                Ok(())
            }
        }
    }
}

impl World {
    pub fn blocker_at(&self, units: &[hecs::Entity], at: Position) -> Option<Blocker> {
        let economy = self.economy();
        let owner = units.first().and_then(|&u| self.units().unit_owner(u))?;
        let traits = economy.stack_traits(units);
        for profile in economy.step_profiles(units)? {
            if economy.step_entry(&profile, at, traits).is_err() {
                return Some(if economy.is_sea(at) {
                    Blocker::Water
                } else if economy.terrain_class_at(at).is_some() && !traits.flies && traits.sea_lift
                {
                    Blocker::Land
                } else {
                    Blocker::Terrain
                });
            }
        }
        if economy.hostile_at(at, owner).is_some() {
            return Some(Blocker::Hostile);
        }
        if owner != crate::player::MONSTERS
            && economy.lair_at(at).is_some_and(|l| !l.guards.is_empty())
        {
            return Some(Blocker::Lair);
        }
        let present = economy.army_at(at).len();
        (present + units.len() > economy.tile_limit(at)).then_some(Blocker::Full {
            present: present as u32,
            limit: economy.tile_limit(at) as u32,
        })
    }

    pub(crate) fn why_no_path_for(&self, units: &[hecs::Entity], to: Position) -> NoPath {
        match units.first().and_then(|&u| self.units().unit_owner(u)) {
            Some(owner) if owner != crate::player::MONSTERS => {
                crate::player::view::PlayerView::new(self, owner).why_no_path(units, to)
            }
            _ => self.why_no_path(units, to),
        }
    }

    pub(crate) fn blocker_at_known(
        &self,
        units: &[hecs::Entity],
        at: Position,
        known: &Known,
    ) -> Option<Blocker> {
        if !(known.explored)(at) {
            return None;
        }
        match self.blocker_at(units, at) {
            Some(Blocker::Hostile) if !(known.sees)(at) && self.economy().city_at(at).is_none() => {
                None
            }
            blocker => blocker,
        }
    }

    pub(crate) fn why_no_path_known(
        &self,
        units: &[hecs::Entity],
        to: Position,
        known: &Known,
    ) -> NoPath {
        self.why_no_path_with(units, to, Some(known))
    }

    fn cut_off(
        &self,
        map: &crate::map::Map,
        start: Position,
        to: Position,
        region: crate::fast::FastSet<Position>,
        blocker: impl Fn(Position) -> Option<Blocker>,
    ) -> NoPath {
        let apart = |p: &Position| map.plane(to.plane).chebyshev((p.x, p.y), (to.x, to.y));
        let stopped = region
            .iter()
            .copied()
            .min_by_key(|p| (apart(p), p.y, p.x))
            .unwrap_or(start);
        let beyond = crate::unit::pathing::neighbours(self, stopped)
            .into_iter()
            .filter(|p| !region.contains(p))
            .min_by_key(|p| (apart(p), p.y, p.x))
            .and_then(|p| blocker(p).map(|b| (p, b)));
        NoPath::CutOff {
            stopped,
            region: region.len() as u32,
            beyond,
        }
    }

    pub fn why_no_path(&self, units: &[hecs::Entity], to: Position) -> NoPath {
        self.why_no_path_with(units, to, None)
    }

    /// Why there is no path; none when the way is cut off. Where it is cut off takes a walk over all the
    /// squares in reach, so who need not know asks this.
    pub(crate) fn no_path_but_cut_off(
        &self,
        units: &[hecs::Entity],
        to: Position,
        known: Option<&Known>,
    ) -> Option<NoPath> {
        let Some(start) = units.first().and_then(|&u| self.units().unit_position(u)) else {
            return Some(NoPath::NoUnits);
        };
        if start == to {
            return Some(NoPath::AlreadyThere);
        }
        if start.plane != to.plane {
            return Some(NoPath::OtherPlane);
        }
        let blocker = match known {
            Some(known) => self.blocker_at_known(units, to, known),
            None => self.blocker_at(units, to),
        };
        if let Some(blocker) = blocker {
            if !matches!(blocker, Blocker::Hostile | Blocker::Lair) {
                return Some(NoPath::Target(blocker));
            }
        }
        self.grid_path(units, start, to, false, known)
            .map(|_| NoPath::OnlyThroughFullSquares)
    }

    fn why_no_path_with(
        &self,
        units: &[hecs::Entity],
        to: Position,
        known: Option<&Known>,
    ) -> NoPath {
        if let Some(why) = self.no_path_but_cut_off(units, to, known) {
            return why;
        }
        let blocker = |at| match known {
            Some(known) => self.blocker_at_known(units, at, known),
            None => self.blocker_at(units, at),
        };
        let (Some(start), Some(map)) = (
            units.first().and_then(|&u| self.units().unit_position(u)),
            self.map.as_ref(),
        ) else {
            return NoPath::NoUnits;
        };
        let region = match known {
            Some(known) => self.reachable_squares_known(units, known),
            None => self.reachable_squares(units),
        };
        self.cut_off(map, start, to, region, blocker)
    }
}
