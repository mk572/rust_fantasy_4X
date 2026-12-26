//! Raiders and monsters.

mod monster;
mod raider;
mod sea_raid;

use crate::world::rng::GameRng;
use serde::{Deserialize, Serialize};

use crate::map::terrain::TerrainClass;
use crate::map::{Plane, Position};
use crate::world::{Event, World};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Threat {
    pub raider_clock: u32,
    pub monster_clock: u32,
    /// The clocks of the wizards, where each has its own (`monster_clock_each`).
    #[serde(default)]
    pub monster_clocks: std::collections::BTreeMap<crate::player::PlayerId, u32>,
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

    pub fn threat(&self) -> &Threat {
        &self.threat
    }

    fn same_land(lands: &[crate::map::layer::Layer<u32>; 2], a: Position, b: Position) -> bool {
        let land = |p: Position| lands[p.plane.index()].at(p).copied().unwrap_or(0);
        a.plane == b.plane && land(a) != 0 && land(a) == land(b)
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

    fn all_landmasses(&self) -> [crate::map::layer::Layer<u32>; 2] {
        [Plane::Arcanus, Plane::Myrror].map(|p| self.landmasses(p))
    }
}
