//! Neutral cities: the independent cities a new world starts with, each owned by the player of its
//! race (`player::race_player`). Where they go (`Generate_Neutral_Cities`) is `f4x_newgame::neutral`;
//! this is how one starts: its population, which grows with the difficulty, like lair guards
//! (design.md section 8), the buildings a population brings and a garrison of the best soldiers its
//! race can recruit. After that a neutral city plays by the ordinary rules: it grows and can be
//! taken in battle. Its decisions (farmers, taxes, what it builds) are its race's player's AI
//! (`f4x_ai::AiController`, at the player's own seat), not the turn's. The cities of a race share
//! their player's treasury: its taxes pay for their buildings and garrisons, and a garrison it
//! cannot pay for is disbanded. Monsters, lair guards and the undead raised for them stay with the
//! shared `player::MONSTERS`.
//!
//! Tests: `tests/it/c9_city.rs` (one city founded); where they go in `f4x_newgame::neutral`.

use crate::world::rng::GameRng;
use std::collections::VecDeque;

use crate::city::growth::Founding;
use crate::map::terrain::TerrainClass;
use crate::map::{Plane, Position};

use crate::rules::RaceId;
use crate::world::World;
use f4x_def::rules::NeutralGarrison;

// What a city's population gives it is `starting_buildings` of `rules.ron`.

impl World {
    /// The landmass a square is on (0 for sea); two squares are on the same land when the
    /// numbers match. Walks the whole plane, so ask for events, not for every square.
    pub fn landmass_of(&self, at: Position) -> u32 {
        let Some(map) = self.map.as_ref() else {
            return 0;
        };
        let width = map.plane(at.plane).width();
        self.landmasses(at.plane)
            .get((at.y * width + at.x) as usize)
            .copied()
            .unwrap_or(0)
    }

    /// A number for every land square telling which landmass it belongs to (0 for sea).
    pub fn landmasses(&self, plane: Plane) -> Vec<u32> {
        let Some(map) = self.map.as_ref() else {
            return Vec::new();
        };
        let grid = map.plane(plane);
        let (w, h) = (grid.width() as i32, grid.height() as i32);
        let land = |x: i32, y: i32| {
            grid.get(x, y)
                .and_then(|t| self.content.terrains.get(t))
                .is_some_and(|t| t.class != TerrainClass::Ocean)
        };
        let mut ids = vec![0u32; (w * h) as usize];
        let mut next = 0;
        for y in 0..h {
            for x in 0..w {
                if ids[(y * w + x) as usize] != 0 || !land(x, y) {
                    continue;
                }
                next += 1;
                ids[(y * w + x) as usize] = next;
                let mut queue = VecDeque::from([(x, y)]);
                while let Some((cx, cy)) = queue.pop_front() {
                    for dy in -1..=1 {
                        for dx in -1..=1 {
                            let (nx, ny) = ((cx + dx).rem_euclid(w), cy + dy);
                            if !(0..h).contains(&ny) || !land(nx, ny) {
                                continue;
                            }
                            let slot = &mut ids[(ny * w + nx) as usize];
                            if *slot == 0 {
                                *slot = next;
                                queue.push_back((nx, ny));
                            }
                        }
                    }
                }
            }
        }
        ids
    }

    /// The first name of the race's list that no city has, or a numbered one past its end.
    fn unused_city_name(&self, race: RaceId) -> String {
        let used: Vec<String> = self
            .economy()
            .cities()
            .into_iter()
            .map(|(_, c, _)| c.name)
            .collect();
        // The race's list in order, the first name nobody has; past its end, a numbered name.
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

    /// One neutral city with its population, buildings and garrison, for the race's player. It
    /// starts on what every new city starts on (`World::found_city`); the race's player chooses
    /// what it builds on its turn.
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
        if d >= size.big_from_difficulty {
            population += size.big_level_bonus;
        }
        // No more people than the land holds (1.60: neutral cities respect the terrain's
        // maximum population).
        population = population.min(self.economy().site_max_size(pos).max(1));
        let name = self.unused_city_name(race);
        let owner = self.race_player(race);

        let rules = &self.content.rules;
        // The race's own list counts citizens, the shared one citizens past the second.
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
            .filter(|&&(from, _)| level >= from)
            .map(|&(_, id)| id)
            .filter(|&b| {
                let def = rules.buildings.get(b);
                def.buildable_by(race)
            })
            .collect();
        // A building whose requirements fell away goes too.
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
        // The city pays its garrison like anyone, in food and in gold (it has no free upkeep), so
        // it keeps only as many as its land and taxes support.
        let garrison = match size.garrison {
            NeutralGarrison::PerCitizens => {
                let count = (population / size.citizens_per_defender.max(1)).min(room);
                // A race without a ranged soldier doubles its melee ones (and dark elves, with
                // no melee ones, get half a garrison).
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

    /// The melee and the ranged soldier of `race` that a city at `at` with `figures` citizens and
    /// the buildings `built` puts in its garrison, as `NeutralGarrison` has it: the last of the
    /// race's list or the dearest (of equals the first for `OneKind`, the last for `Halves`).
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
            // The original's own test (`MAPGEN.c`, the garrison of a neutral city): no settlers,
            // engineers or transports; the choice is the last of the race's list the city has the
            // buildings for, one melee and one ranged, so it does not move to the rating.
            if !def.is_fighter()
                || self
                    .economy()
                    .can_build_unit_at(race, at, figures, built, id)
                    .is_err()
            {
                continue;
            }
            let shoots = def
                .stats
                .get(&crate::rules::Stat::Ranged)
                .map_or(0, |v| v.floor())
                > 0
                && crate::battle::world::weapon_shot_of(&def.abilities, rules)
                    != Some(crate::battle::RangedKind::Short);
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
