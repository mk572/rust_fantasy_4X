//! Raids from the sea (setting `sea_raids`).

use crate::map::terrain::TerrainClass;
use crate::map::{Plane, Position};
use crate::rules::{RaceId, Stat, UnitId};
use crate::unit::{Experience, Unpaid};
use crate::world::rng::GameRng;
use crate::world::{Event, World};

const AROUND: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Landing {
    pub land: Position,
    pub sea: Position,
}

impl World {
    pub(super) fn sea_raid_comes(&mut self, rng: &mut GameRng) -> bool {
        self.settings.world.sea_raids
            && rng.roll(100) <= self.content.rules.config.threat.sea_raid.chance_percent
    }

    pub(super) fn make_sea_raid(&mut self, rng: &mut GameRng) -> Option<Vec<Event>> {
        let round = self.turn_progress();
        let plane = if rng.roll(2) == 1 {
            Plane::Arcanus
        } else {
            Plane::Myrror
        };
        let race = self.sea_raid_race(plane, rng)?;
        let landing = self.sea_raid_landing(plane, rng)?;
        let (fighters, settler) = self.sea_raid_troops(race, rng)?;
        let ship = self.sea_raid_ship()?;
        let owner = self.race_player(race);
        let ship = self.spawn_unit(owner, landing.sea, ship);
        self.put(ship, Unpaid);
        let xp_level = super::raider::raider_level(&self.content.rules.config.threat, round);
        let mut count = 0;
        for kind in fighters.into_iter().chain(std::iter::once(settler)) {
            let unit = self.spawn_unit(owner, landing.land, kind);
            self.put(unit, Unpaid);
            if kind != settler {
                if let Some(xp) = self.level_xp(unit, xp_level) {
                    self.put(unit, Experience(xp));
                }
                count += 1;
            }
        }
        Some(vec![Event::SeaRaidLanded {
            owner,
            at: landing.land,
            count,
        }])
    }

    fn sea_raid_race(&mut self, plane: Plane, rng: &mut GameRng) -> Option<RaceId> {
        let rules = &self.content.rules;
        let weights: Vec<(RaceId, u32)> = rules
            .races
            .defs()
            .iter()
            .filter_map(|r| {
                let w = match plane {
                    Plane::Arcanus => r.neutral_weight.arcanus,
                    Plane::Myrror => r.neutral_weight.myrror,
                };
                Some((rules.races.id_numbered(r.num)?, w)).filter(|&(_, w)| w > 0)
            })
            .collect();
        let total: u32 = weights.iter().map(|&(_, w)| w).sum();
        if total == 0 {
            return None;
        }
        let mut left = rng.roll(total);
        for (race, w) in weights {
            if left <= w {
                return Some(race);
            }
            left -= w;
        }
        None
    }

    fn sea_raid_ship(&self) -> Option<UnitId> {
        let round = self.turn_progress();
        let rules = &self.content.rules;
        rules
            .config
            .threat
            .sea_raid
            .ships
            .iter()
            .rfind(|&&(from, _)| round >= from)
            .and_then(|&(_, id)| rules.units.try_get(id).map(|_| id))
    }

    fn sea_raid_troops(
        &mut self,
        race: RaceId,
        rng: &mut GameRng,
    ) -> Option<(Vec<UnitId>, UnitId)> {
        let round = self.turn_progress();
        let rules = &self.content.rules;
        let mut fighters: Vec<(u32, UnitId)> = Vec::new();
        let mut settler = None;
        for &u in &rules.races.get(race).units {
            let def = rules.units.get(u);
            if !def.kind.is_normal() {
                continue;
            }
            if def.is_settler() {
                settler = settler.or(Some(u));
            } else if def.stat(Stat::Transport) == 0.0
                && def.stat(Stat::Melee).max(def.stat(Stat::Ranged)) > 0.0
            {
                fighters.push((def.cost, u));
            }
        }
        fighters.sort_by_key(|&(cost, _)| cost);
        let settler = settler?;
        if fighters.is_empty() {
            return None;
        }
        let (_, base, dice, pool) = rules
            .config
            .threat
            .sea_raid
            .parties
            .iter()
            .rfind(|&&(from, ..)| round >= from)
            .copied()?;
        let pool = if pool == 0 {
            fighters.len()
        } else {
            pool.min(fighters.len())
        };
        let count = base + rng.roll(dice);
        let party = (0..count)
            .map(|_| fighters[rng.roll(pool as u32) as usize - 1].1)
            .collect();
        Some((party, settler))
    }

    pub(super) fn sea_raid_landing(&mut self, plane: Plane, rng: &mut GameRng) -> Option<Landing> {
        let coast = self.free_coast(plane);
        if coast.is_empty() {
            return None;
        }
        let towns: Vec<Position> = self
            .economy()
            .cities()
            .into_iter()
            .map(|(.., p)| p)
            .filter(|p| p.plane == plane)
            .collect();
        let rolls = self.content.rules.config.threat.sea_raid.coast_rolls.max(1);
        let picks: Vec<Landing> = (0..rolls)
            .map(|_| coast[rng.roll(coast.len() as u32) as usize - 1])
            .collect();
        let grid = self.map.as_ref()?.plane(plane);
        let far = |l: &Landing| {
            towns
                .iter()
                .map(|t| grid.chebyshev((t.x, t.y), (l.land.x, l.land.y)))
                .min()
                .unwrap_or(u32::MAX)
        };
        let mut best: Option<(u32, Landing)> = None;
        for pick in picks {
            let d = far(&pick);
            if best.is_none_or(|(b, _)| d > b) {
                best = Some((d, pick));
            }
        }
        best.map(|(_, l)| l)
    }

    pub(super) fn free_coast(&self, plane: Plane) -> Vec<Landing> {
        let Some(map) = self.map.as_ref() else {
            return Vec::new();
        };
        let grid = map.plane(plane);
        let sites = self.economy().site_squares();
        let class = |x: i32, y: i32| {
            grid.get(x, y)
                .and_then(|t| self.content.terrains.get(t))
                .map(|t| t.class)
        };
        let mut out = Vec::new();
        for y in 0..grid.height() {
            for x in 0..grid.width() {
                let land = Position { plane, x, y };
                if class(x as i32, y as i32).is_none_or(|c| c == TerrainClass::Ocean)
                    || sites.contains(&land)
                    || !self.units().units_at(land).is_empty()
                    || self.economy().city_at(land).is_some()
                {
                    continue;
                }
                let sea = AROUND.iter().find_map(|&(dx, dy)| {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    (class(nx, ny) == Some(TerrainClass::Ocean) && !grid.is_lake(nx, ny)).then(
                        || Position {
                            plane,
                            x: grid.wrap_x(nx),
                            y: ny as u32,
                        },
                    )
                });
                if let Some(sea) = sea {
                    out.push(Landing { land, sea });
                }
            }
        }
        out
    }
}
