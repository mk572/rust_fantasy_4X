//! A plane as it is or with one square changed, to preview land spells (`docs/ai-design.md` 14).

use super::{FeatureId, Grid, Position, TerrainId};
use crate::player::PlayerId;

pub trait Ground {
    fn get(&self, x: i32, y: i32) -> Option<TerrainId>;
    fn mineral(&self, x: i32, y: i32) -> Option<FeatureId>;
    fn is_corrupted(&self, x: i32, y: i32) -> bool;
    fn has_river(&self, x: i32, y: i32) -> bool;
    fn is_lake(&self, x: i32, y: i32) -> bool;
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SquareChange {
    pub at: Position,
    pub terrain: Option<TerrainId>,
    pub mineral: Option<Option<FeatureId>>,
    pub corrupted: bool,
    pub volcano: Option<Option<PlayerId>>,
    pub warped: bool,
}

impl SquareChange {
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

    pub fn reaches(&self, radius: u32, width: u32, city: Position) -> bool {
        use crate::city::economy::works;
        if works(radius, width, city, self.at) {
            return true;
        }
        self.terrain.is_some()
            && (-1i32..=1).any(|dy| {
                (-1i32..=1).any(|dx| {
                    let y = self.at.y as i32 + dy;
                    y >= 0
                        && works(
                            radius,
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

    pub fn spoils(&self) -> bool {
        self.corrupted || matches!(self.volcano, Some(Some(_)))
    }
}

pub struct Changed<'a> {
    pub(crate) grid: &'a Grid,
    pub(crate) change: Option<SquareChange>,
}

impl Changed<'_> {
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

    #[test]
    fn a_new_terrain_reaches_one_square_beyond_the_area() {
        let width = 60;
        let at = Position {
            plane: Plane::Arcanus,
            x: 30,
            y: 20,
        };
        let radius = f4x_def::testdir::shipped().rules.config.city.area_radius;
        let reach = area_offsets(radius).map(|(dx, _)| dx).max().unwrap_or(0) as u32;
        let city = |d: u32| Position { x: at.x + d, ..at };
        let mut corrupted = SquareChange::at(at);
        corrupted.corrupted = true;
        let mut changed = corrupted;
        changed.terrain = Some(TerrainId(0));
        assert!(works(radius, width, city(reach), at));
        assert!(corrupted.reaches(radius, width, city(reach)));
        assert!(!corrupted.reaches(radius, width, city(reach + 1)));
        assert!(changed.reaches(radius, width, city(reach + 1)));
        assert!(!changed.reaches(radius, width, city(reach + 2)));
    }
}
