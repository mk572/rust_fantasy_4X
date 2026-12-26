//! The events that bring something to the map: a Monster Invasion and an island from the sea (`Game.pas`).

use crate::feature::lair::{create, guard_cost, Hoard};
use crate::map::terrain::TerrainClass;
use crate::map::{Plane, Position};
use crate::player::MONSTERS;
use crate::rules::{Stat, UnitId, UnitKind};
use crate::world::rng::{GameRng, Rng as _};
use crate::world::World;
use f4x_def::rules::lair::LairRules;
use f4x_def::rules::{InvasionRules, IslandRules};
use rand::SeedableRng as _;
use rand_pcg::Pcg64Mcg;

impl World {
    /// Stacks of one creature on the free land around the wizards' cities: which it was, and how many.
    pub(super) fn invade(
        &mut self,
        rules: &InvasionRules,
        rng: &mut GameRng,
    ) -> Option<(UnitId, u32)> {
        let kind = self.invader(rules, rng)?;
        let mut dice = Pcg64Mcg::seed_from_u64(rng.next_u64());
        let mut count = 0;
        for at in self.land_near_wizards(rules.squares) {
            let mut roll = rng.roll(rules.out_of);
            let stack = rules.stacks.iter().find(|s| {
                let hit = roll <= s.chance;
                roll = roll.saturating_sub(s.chance);
                hit
            });
            let Some(stack) = stack else {
                continue;
            };
            for _ in 0..create::roll_budget(&mut dice, stack.size) {
                let unit = self.spawn_unit(MONSTERS, at, kind);
                let sight = self.units().unit_sight(unit);
                self.explore(MONSTERS, at, sight);
                count += 1;
            }
        }
        (count > 0).then_some((kind, count))
    }

    fn invader(&self, rules: &InvasionRules, rng: &mut GameRng) -> Option<UnitId> {
        let most =
            (self.turn_progress(self.round()) as i32 - rules.turns_less) * rules.cost_per_turn;
        let least = most / rules.least_part;
        let kinds: Vec<UnitId> = (self.content.rules.units.iter())
            .filter(|(_, d)| d.kind == UnitKind::Summoned && d.is_fighter())
            .filter(|(_, d)| d.stat(Stat::Transport) <= 0.0)
            .filter(|(_, d)| (least.max(1)..=most).contains(&guard_cost(d)))
            .map(|(id, _)| id)
            .collect();
        (!kinds.is_empty()).then(|| kinds[rng.roll(kinds.len() as u32) as usize - 1])
    }

    fn land_near_wizards(&self, squares: u32) -> Vec<Position> {
        let Some(map) = self.map.as_ref() else {
            return Vec::new();
        };
        let economy = self.economy();
        let cities: Vec<Position> = (economy.cities().into_iter())
            .filter(|(_, c, _)| !self.is_neutral_player(c.owner) && c.owner != MONSTERS)
            .map(|(_, _, at)| at)
            .collect();
        let mut found = Vec::new();
        for plane in Plane::all() {
            let grid = map.plane(plane);
            let here: Vec<_> = cities.iter().filter(|c| c.plane == plane).collect();
            for (x, y) in grid.size().all() {
                let at = Position { plane, x, y };
                let near = (here.iter()).any(|c| grid.chebyshev((x, y), (c.x, c.y)) <= squares);
                if near && self.is_bare(at, false) {
                    found.push(at);
                }
            }
        }
        found
    }

    /// Land, or sea, with nobody and nothing on it.
    fn is_bare(&self, at: Position, sea: bool) -> bool {
        let economy = self.economy();
        (economy.terrain_class_at(at)).is_some_and(|c| (c == TerrainClass::Ocean) == sea)
            && economy.feature_entity_at(at).is_none()
            && economy.city_at(at).is_none()
            && self.units().units_at(at).is_empty()
    }

    /// The squares an island could have its middle on: open sea all round it, and nobody where the land will be.
    pub(super) fn island_sites(&self, rules: &IslandRules) -> Vec<Position> {
        let Some(map) = self.map.as_ref() else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for plane in Plane::all() {
            for (x, y) in map.plane(plane).size().all() {
                let at = Position { plane, x, y };
                let sea = self.square_around(at, rules.land + rules.sea);
                let side = 2 * (rules.land + rules.sea) + 1;
                if sea.len() as i32 == side * side
                    && sea
                        .iter()
                        .all(|&p| self.economy().terrain_class_at(p) == Some(TerrainClass::Ocean))
                    && (self.square_around(at, rules.land).iter()).all(|&p| self.is_bare(p, true))
                {
                    found.push(at);
                }
            }
        }
        found
    }

    /// Mountains around a volcano, with guarded ruins on some of them.
    pub(super) fn raise_island(
        &mut self,
        rules: &IslandRules,
        at: Position,
        rng: &mut GameRng,
    ) -> bool {
        let mountains = (self.content.terrains).first_of_class(TerrainClass::Mountains, at.plane);
        let Some(mountains) = mountains else {
            return false;
        };
        let mut land = self.square_around(at, rules.land);
        if let Some(map) = self.map.as_mut() {
            for p in &land {
                map.plane_mut(p.plane).set(p.x, p.y, mountains);
            }
        }
        self.spawn_volcano(MONSTERS, at);
        land.retain(|&p| p != at);
        let mut dice = Pcg64Mcg::seed_from_u64(rng.next_u64());
        for site in 0..rules.sites {
            if land.is_empty() {
                break;
            }
            let spot = land.swap_remove(rng.roll(land.len() as u32) as usize - 1);
            let budget = create::roll_budget(&mut dice, rules.guards);
            let weights = &rules.guard_realms;
            let roll = rng.roll(LairRules::total(weights));
            let realm = LairRules::realm_for(weights, roll);
            self.raise_lair_of(spot, rules.site, Some(realm), budget, &mut dice);
            let hoard = if site == 0 || rules.hoards.is_empty() {
                &rules.first_hoard
            } else {
                &rules.hoards[rng.roll(rules.hoards.len() as u32) as usize - 1]
            };
            let hoard = Hoard {
                mana: hoard
                    .mana
                    .map_or(0, |r| create::roll_budget(&mut dice, r) as u32),
                spell: hoard.spell,
                items: (hoard.items.iter())
                    .map(|&r| create::roll_budget(&mut dice, r) as u32)
                    .collect(),
                ..Hoard::default()
            };
            if let Some(entity) = self.economy().feature_entity_at(spot) {
                self.set_hoard(entity, hoard);
            }
        }
        true
    }
}
