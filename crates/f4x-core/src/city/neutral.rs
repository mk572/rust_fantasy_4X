//! How a neutral city starts.

use crate::world::rng::GameRng;
use std::collections::VecDeque;

use crate::city::growth::Founding;
use crate::map::layer::Layer;
use crate::map::terrain::TerrainClass;
use crate::map::{Plane, Position};

use crate::rules::RaceId;
use crate::world::World;
use f4x_def::rules::NeutralGarrison;

impl World {
    pub fn landmass_of(&self, at: Position) -> u32 {
        let landmasses = self.landmasses(at.plane);
        landmasses.at(at).copied().unwrap_or(0)
    }

    /// The landmass of each square of a plane; 0 at sea.
    pub fn landmasses(&self, plane: Plane) -> Layer<u32> {
        let Some(map) = self.map.as_ref() else {
            return Layer::default();
        };
        let size = map.plane(plane).size();
        let land = map.plane(plane).tiles().map(|&t| {
            let terrain = self.content.terrains.get(t);
            terrain.is_some_and(|t| t.class != TerrainClass::Ocean)
        });
        let mut ids = Layer::new(size, 0u32);
        let mut next = 0;
        for start in size.all() {
            if ids[start] != 0 || !land[start] {
                continue;
            }
            next += 1;
            ids[start] = next;
            let mut queue = VecDeque::from([start]);
            while let Some((x, y)) = queue.pop_front() {
                for (dx, dy) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))) {
                    let Some(beside) = size.wrap(x as i32 + dx, y as i32 + dy) else {
                        continue;
                    };
                    if land[beside] && ids[beside] == 0 {
                        ids[beside] = next;
                        queue.push_back(beside);
                    }
                }
            }
        }
        ids
    }

    fn unused_city_name(&self, race: RaceId) -> String {
        let used: Vec<String> = self
            .economy()
            .cities()
            .into_iter()
            .map(|(_, c, _)| c.name)
            .collect();
        let def = self.content.rules.races.get(race);
        let listed = self.names.cities.get(&def.num);
        listed
            .into_iter()
            .flatten()
            .find(|n| !used.contains(n))
            .cloned()
            .unwrap_or_else(|| {
                (used.len()..)
                    .map(|i| format!("{}_city_{i:02}", def.id))
                    .find(|n| !used.contains(n))
                    .unwrap_or_default()
            })
    }

    pub fn found_neutral_city(
        &mut self,
        pos: Position,
        race: RaceId,
        rng: &mut GameRng,
    ) -> hecs::Entity {
        let d = u32::from(self.difficulty());
        let bonus = u32::from(self.settings.world.neutral_city_size_bonus);
        let size = self.content.rules.config.city.neutral;
        let mut population = size.base + bonus + rng.roll(size.die);
        if d >= size.big_from_difficulty && rng.roll(size.big_chance_die) == 1 {
            population = size.big_base + bonus + rng.roll(size.big_die);
            if d < size.big_bonus_below {
                population += size.big_bonus;
            }
        }
        let below = size.big_level_bonus_below;
        if d >= size.big_from_difficulty && (below == 0 || d < below) {
            population += size.big_level_bonus;
        }
        let world = &self.settings.world;
        population = population
            .min(world.neutral_city_most.into())
            .max(world.neutral_city_least.into());
        population = population.min(self.economy().site_max_size(pos).max(1));
        let name = self.unused_city_name(race);
        let owner = self.race_player(race);

        let rules = &self.content.rules;
        let own = &rules.races.get(race).neutral_buildings;
        let shared: Vec<(u32, crate::rules::BuildingId)>;
        let (list, level) = if own.is_empty() {
            let mut from_up: Vec<_> = rules
                .buildings
                .iter()
                .filter_map(|(b, d)| d.neutral_from.map(|from| (from, b)))
                .collect();
            from_up.sort();
            shared = from_up;
            (&shared, population.saturating_sub(2))
        } else {
            (own, population)
        };
        let mut built: Vec<crate::rules::BuildingId> = list
            .iter()
            .filter(|&&(from, _)| level >= from || self.settings.world.neutral_advanced_buildings)
            .map(|&(_, id)| id)
            .filter(|&b| {
                let def = rules.buildings.get(b);
                def.buildable_by(race)
            })
            .collect();
        loop {
            let before = built.len();
            let keep: Vec<_> = built
                .iter()
                .copied()
                .filter(|&b| {
                    rules
                        .buildings
                        .get(b)
                        .requires
                        .iter()
                        .all(|r| built.contains(r))
                })
                .collect();
            built = keep;
            if built.len() == before {
                break;
            }
        }

        let (melee, ranged) = self.garrison_units(race, pos, population, &built);
        let room = self.max_battle_side() as u32;
        let garrison = match size.garrison {
            NeutralGarrison::PerCitizens => {
                let count = (population / size.citizens_per_defender.max(1)).min(room);
                (0..count)
                    .filter_map(|_| melee)
                    .chain((0..count).filter_map(|_| ranged.or(melee)))
                    .collect()
            }
            NeutralGarrison::OneKind { min, max } => {
                let count = population.max(min).min(max).min(room);
                (0..count).filter_map(|_| ranged.or(melee)).collect()
            }
            NeutralGarrison::Halves { max } => {
                let total = population.min(max).min(room);
                let front = match (melee, ranged) {
                    (_, None) => total,
                    (None, _) => 0,
                    _ => (population / 2).min(total),
                };
                (0..total)
                    .filter_map(|i| if i < front { melee } else { ranged })
                    .collect()
            }
        };
        self.found_city(Founding {
            owner,
            pos,
            name,
            race: Some(race),
            population,
            buildings: built,
            garrison,
        })
    }

    fn garrison_units(
        &self,
        race: RaceId,
        at: Position,
        figures: u32,
        built: &[crate::rules::BuildingId],
    ) -> (Option<crate::rules::UnitId>, Option<crate::rules::UnitId>) {
        let rules = &self.content.rules;
        let (mut melee, mut ranged) = (None, None);
        for &id in &rules.races.get(race).units {
            let def = rules.units.get(id);
            // `MAPGEN.c`, the garrison of a neutral city.
            if !def.is_fighter()
                || self
                    .economy()
                    .can_build_unit_at(race, at, figures, built, id)
                    .is_err()
            {
                continue;
            }
            let shoots = def.stat(crate::rules::Stat::Ranged) > 0.0;
            let best = if shoots { &mut ranged } else { &mut melee };
            let takes = |held: crate::rules::UnitId| {
                let held = rules.units.get(held).cost;
                match rules.config.city.neutral.garrison {
                    NeutralGarrison::PerCitizens => true,
                    NeutralGarrison::OneKind { .. } => def.cost > held,
                    NeutralGarrison::Halves { .. } => def.cost >= held,
                }
            };
            if best.is_none_or(takes) {
                *best = Some(id);
            }
        }
        (melee, ranged)
    }
}
