//! What the domains ask of the game, in plain data.

use crate::map::Position;
use crate::player::PlayerId;

use crate::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sighting {
    pub owner: PlayerId,
    pub pos: Position,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnitInfo {
    pub pos: Position,
    pub cost: u32,
}

impl World {
    pub fn difficulty(&self) -> u8 {
        self.content.settings.rank(self.settings.basic.difficulty)
    }

    pub fn difficulty_level(&self) -> u8 {
        self.settings.basic.difficulty
    }

    pub fn personality(&self, id: PlayerId) -> crate::wizard::objective::Personality {
        self.wizard(id).map(|w| w.personality()).unwrap_or_default()
    }

    pub fn is_wizard(&self, id: PlayerId) -> bool {
        self.has_player(id) && !self.is_neutral_player(id)
    }

    pub fn takes_part_in_diplomacy(&self, id: PlayerId) -> bool {
        self.is_wizard(id) || self.race_of_player(id).is_some()
    }

    pub fn out_of_diplomacy(&self, id: PlayerId) -> bool {
        self.is_dormant(id) || self.player(id).is_some_and(|p| p.is_defeated())
    }

    pub fn foreign_sightings(&self, viewer: PlayerId) -> Vec<Sighting> {
        let Some(map) = self.map.as_ref() else {
            return Vec::new();
        };
        let width = map.width() as usize;
        let seen: Vec<Vec<bool>> = crate::map::Plane::all()
            .map(|plane| self.economy().visibility(viewer, plane))
            .collect();
        let sees = |p: Position| {
            seen.get(p.plane.index())
                .and_then(|grid| grid.get(p.y as usize * width + p.x as usize))
                .copied()
                .unwrap_or(false)
        };
        self.sightings_where(viewer, sees)
    }

    pub fn foreign_sightings_near(
        &self,
        viewer: PlayerId,
        at: Position,
        radius: u32,
    ) -> Vec<Sighting> {
        let Some(map) = self.map.as_ref() else {
            return Vec::new();
        };
        let grid = map.plane(at.plane);
        self.sightings_where(viewer, |p| {
            p.plane == at.plane && grid.chebyshev((p.x, p.y), (at.x, at.y)) <= radius
        })
    }

    pub fn foreign_owners_near(
        &self,
        viewer: PlayerId,
        at: Position,
        radius: u32,
    ) -> Vec<PlayerId> {
        let Some(map) = self.map.as_ref() else {
            return Vec::new();
        };
        let grid = map.plane(at.plane);
        let near = |p: &Position| {
            p.plane == at.plane && grid.chebyshev((p.x, p.y), (at.x, at.y)) <= radius
        };
        let mut met: Vec<PlayerId> = Vec::new();
        let (width, height) = (grid.width(), grid.height());
        let xs: Vec<u32> = if radius.saturating_mul(2) + 1 >= width {
            (0..width).collect()
        } else {
            (0..=2 * radius)
                .map(|i| (at.x + width + i - radius) % width)
                .collect()
        };
        let (units, economy) = (self.units(), self.economy());
        for y in at.y.saturating_sub(radius)..=(at.y + radius).min(height.saturating_sub(1)) {
            for &x in &xs {
                let square = Position { x, y, ..at };
                if !near(&square) {
                    continue;
                }
                if let Some(owner) = economy
                    .city_at(square)
                    .and_then(|city| units.unit_owner(city))
                    .filter(|&id| id != viewer && !met.contains(&id))
                {
                    met.push(owner);
                }
                for unit in units.units_at(square) {
                    let Some(id) = units.unit_owner(unit) else {
                        continue;
                    };
                    if id != viewer && !met.contains(&id) && economy.unit_visible_to(unit, viewer) {
                        met.push(id);
                    }
                }
            }
        }
        met.sort();
        met
    }

    pub fn units_of(&self, player: PlayerId) -> Vec<UnitInfo> {
        self.units()
            .player_units(player)
            .into_iter()
            .filter_map(|u| {
                Some(UnitInfo {
                    pos: self.units().unit_position(u)?,
                    cost: self.units().unit_def(u)?.cost,
                })
            })
            .collect()
    }

    pub fn city_count(&self, player: PlayerId) -> usize {
        self.economy().city_count(player)
    }

    fn sightings_where(&self, viewer: PlayerId, keep: impl Fn(Position) -> bool) -> Vec<Sighting> {
        let mut out = Vec::new();
        for (_, city, pos) in self.economy().cities() {
            if city.owner != viewer && keep(pos) {
                out.push(Sighting {
                    owner: city.owner,
                    pos,
                });
            }
        }
        let units = self.units();
        let mut near: Vec<(hecs::Entity, PlayerId, Position)> = Vec::new();
        for owner in self.player_ids().into_iter().filter(|&o| o != viewer) {
            for unit in units.player_units(owner) {
                if let Some(pos) = units.unit_position(unit).filter(|&p| keep(p)) {
                    near.push((unit, owner, pos));
                }
            }
        }
        near.sort_by_key(|&(unit, ..)| self.units().serial_of(unit));
        for (unit, owner, pos) in near {
            if self.economy().unit_visible_to(unit, viewer) {
                out.push(Sighting { owner, pos });
            }
        }
        out
    }
}
