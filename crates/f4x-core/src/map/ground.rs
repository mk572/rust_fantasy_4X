//! The ground a city's land is read from (task 888, `docs/overland-spell-ai.md`, "The land"): a
//! plane of the map as it is ([`Grid`]), or as it would be with one square changed by a land spell
//! ([`Changed`]), so the economy can preview the spell on the one square without a copy of the
//! world.
//! Tests: the previews at the end of `spell/suppose.rs`.

use super::{FeatureId, Grid, Position, TerrainId};
use crate::player::PlayerId;

/// What the economy reads of a square: its terrain, mineral, corruption, river and lake.
pub trait Ground {
    fn get(&self, x: i32, y: i32) -> Option<TerrainId>;
    fn mineral(&self, x: i32, y: i32) -> Option<FeatureId>;
    fn is_corrupted(&self, x: i32, y: i32) -> bool;
    fn has_river(&self, x: i32, y: i32) -> bool;
    fn is_lake(&self, x: i32, y: i32) -> bool;
    /// What a supposed change says of the volcano on a square: `Some(owner)` where it sets one
    /// (`Some(None)`: none), `None` where the ground says nothing and the world's volcanoes stand.
    fn volcano_change(&self, _x: i32, _y: i32) -> Option<Option<PlayerId>> {
        None
    }
}

impl Ground for Grid {
    fn get(&self, x: i32, y: i32) -> Option<TerrainId> {
        Grid::get(self, x, y)
    }
    fn mineral(&self, x: i32, y: i32) -> Option<FeatureId> {
        Grid::mineral(self, x, y)
    }
    fn is_corrupted(&self, x: i32, y: i32) -> bool {
        Grid::is_corrupted(self, x, y)
    }
    fn has_river(&self, x: i32, y: i32) -> bool {
        Grid::has_river(self, x, y)
    }
    fn is_lake(&self, x: i32, y: i32) -> bool {
        Grid::is_lake(self, x, y)
    }
}

/// What a land spell does to its one square (`World::square_change`): each field `None` (or
/// `false`) where the spell leaves it as it is. Rivers stay: no land spell is cast on a river but
/// Change Terrain, which keeps it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SquareChange {
    pub at: Position,
    /// The new terrain (Change Terrain, Raise Volcano).
    pub terrain: Option<TerrainId>,
    /// The new mineral (Transmute; Raise Volcano destroys the old one).
    pub mineral: Option<Option<FeatureId>>,
    /// The square becomes corrupted (Corruption).
    pub corrupted: bool,
    /// The volcano's new owner (Raise Volcano), or `Some(None)` where it goes out (Change Terrain
    /// on a volcano).
    pub volcano: Option<Option<PlayerId>>,
    /// The node on the square is warped (Warp Node).
    pub warped: bool,
}

impl SquareChange {
    /// No change yet on `at`.
    pub fn at(at: Position) -> Self {
        SquareChange {
            at,
            terrain: None,
            mineral: None,
            corrupted: false,
            volcano: None,
            warped: false,
        }
    }

    /// Whether the change reaches what a city at `city` makes: the city works the square, or, for
    /// a new terrain, a square next to it (a shore's food reads the land around it).
    pub fn reaches(&self, width: u32, city: Position) -> bool {
        use crate::city::economy::works;
        if works(width, city, self.at) {
            return true;
        }
        self.terrain.is_some()
            && (-1i32..=1).any(|dy| {
                (-1i32..=1).any(|dx| {
                    let y = self.at.y as i32 + dy;
                    y >= 0
                        && works(
                            width,
                            city,
                            Position {
                                plane: self.at.plane,
                                x: (self.at.x as i32 + dx).rem_euclid(width as i32) as u32,
                                y: y as u32,
                            },
                        )
                })
            })
    }

    /// Whether the square spoils the land of a city that works it: corrupted, or a volcano rises.
    pub fn spoils(&self) -> bool {
        self.corrupted || matches!(self.volcano, Some(Some(_)))
    }
}

/// A plane of the map with a supposed change of one square (none when the change is on the
/// other plane).
pub struct Changed<'a> {
    pub(crate) grid: &'a Grid,
    pub(crate) change: Option<SquareChange>,
}

impl Changed<'_> {
    /// The change, where `(x, y)` is its square (x wraps).
    fn here(&self, x: i32, y: i32) -> Option<&SquareChange> {
        self.change
            .as_ref()
            .filter(|c| c.at.y as i32 == y && self.grid.wrap_x(x) == c.at.x)
    }
}

impl Ground for Changed<'_> {
    fn get(&self, x: i32, y: i32) -> Option<TerrainId> {
        match self.here(x, y).and_then(|c| c.terrain) {
            Some(t) => Some(t),
            None => self.grid.get(x, y),
        }
    }
    fn mineral(&self, x: i32, y: i32) -> Option<FeatureId> {
        match self.here(x, y).and_then(|c| c.mineral) {
            Some(m) => m,
            None => self.grid.mineral(x, y),
        }
    }
    fn is_corrupted(&self, x: i32, y: i32) -> bool {
        self.here(x, y).is_some_and(|c| c.corrupted) || self.grid.is_corrupted(x, y)
    }
    fn has_river(&self, x: i32, y: i32) -> bool {
        self.grid.has_river(x, y)
    }
    fn is_lake(&self, x: i32, y: i32) -> bool {
        // A lake raised to land is no lake.
        self.here(x, y).is_none_or(|c| c.terrain.is_none()) && self.grid.is_lake(x, y)
    }
    fn volcano_change(&self, x: i32, y: i32) -> Option<Option<PlayerId>> {
        self.here(x, y).and_then(|c| c.volcano)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::economy::{area_offsets, works};
    use crate::map::Plane;

    /// A new terrain reaches a city one square beyond its area (the shore around it); a
    /// corruption only the cities that work the square.
    #[test]
    fn a_new_terrain_reaches_one_square_beyond_the_area() {
        let width = 60;
        let at = Position {
            plane: Plane::Arcanus,
            x: 30,
            y: 20,
        };
        let reach = area_offsets().map(|(dx, _)| dx).max().unwrap_or(0) as u32;
        let city = |d: u32| Position { x: at.x + d, ..at };
        let mut corrupted = SquareChange::at(at);
        corrupted.corrupted = true;
        let mut changed = corrupted;
        changed.terrain = Some(TerrainId(0));
        assert!(works(width, city(reach), at));
        assert!(corrupted.reaches(width, city(reach)));
        assert!(!corrupted.reaches(width, city(reach + 1)));
        assert!(changed.reaches(width, city(reach + 1)));
        assert!(!changed.reaches(width, city(reach + 2)));
    }
}
