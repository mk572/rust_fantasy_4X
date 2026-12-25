//! Raiders and monsters.

mod monster;
mod raider;
mod sea_raid;

use crate::world::rng::GameRng;
use serde::{Deserialize, Serialize};

use crate::map::terrain::TerrainClass;
use crate::map::{Plane, Position};
use crate::world::{Event, World};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Threat {
    pub raider_clock: u32,
    pub monster_clock: u32,
}

impl World {
    pub(crate) fn process_threats(&mut self, round: u32, rng: &mut GameRng) -> Vec<Event> {
        let mut events = Vec::new();
        if self.settings.world.raiders_enabled {
            events.extend(self.make_raiders(round, rng));
        }
        if self.settings.monsters_roam() {
            events.extend(self.make_monsters(round, rng));
            events.extend(self.node_raids(round, rng));
        }
        events
    }

    pub fn threat(&self) -> Threat {
        self.threat
    }

    fn landmass_at(&self, lands: &[Vec<u32>; 2], at: Position) -> u32 {
        let Some(map) = self.map.as_ref() else {
            return 0;
        };
        let width = map.plane(at.plane).width();
        lands[at.plane.index()]
            .get((at.y * width + at.x) as usize)
            .copied()
            .unwrap_or(0)
    }

    fn same_land(&self, lands: &[Vec<u32>; 2], a: Position, b: Position) -> bool {
        let land = self.landmass_at(lands, a);
        a.plane == b.plane && land != 0 && self.landmass_at(lands, b) == land
    }

    pub(crate) fn adjacent_free_square(&self, at: Position) -> Option<Position> {
        let map = self.map.as_ref()?;
        let grid = map.plane(at.plane);
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                let y = at.y as i32 + dy;
                if (dx, dy) == (0, 0) || !(0..grid.height() as i32).contains(&y) {
                    continue;
                }
                let sq = Position {
                    plane: at.plane,
                    x: grid.wrap_x(at.x as i32 + dx),
                    y: y as u32,
                };
                let land = self
                    .economy()
                    .terrain_class_at(sq)
                    .is_some_and(|c| c != TerrainClass::Ocean);
                if land
                    && self.units().units_at(sq).is_empty()
                    && self.economy().city_at(sq).is_none()
                    && self.economy().feature_entity_at(sq).is_none()
                {
                    return Some(sq);
                }
            }
        }
        None
    }

    fn all_landmasses(&self) -> [Vec<u32>; 2] {
        [Plane::Arcanus, Plane::Myrror].map(|p| self.landmasses(p))
    }
}
