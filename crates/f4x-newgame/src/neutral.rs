//! Neutral cities of a new world, after the original's `Generate_Neutral_Cities`, except that a race
//! with a favoured terrain (`home_terrain`) is put where that terrain is.

use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::{Plane, Position};
use f4x_core::rules::RaceId;
use f4x_core::world::rng::GameRng;
use f4x_core::world::World;

pub use f4x_def::settings::NEUTRAL_CITIES_PER_PLANE;

pub fn neutral_city_count(width: u32, height: u32) -> u32 {
    crate::mapgen::scaled_count(NEUTRAL_CITIES_PER_PLANE, width, height)
}

/// The original's `Range`: longer side plus half the shorter; the map wraps east and west.
pub fn range(width: u32, x1: u32, y1: u32, x2: u32, y2: u32) -> u32 {
    let dx = x1.abs_diff(x2);
    let (dx, dy) = (dx.min(width - dx), y1.abs_diff(y2));
    dx.max(dy) + dx.min(dy) / 2
}

pub fn clear_of_sites(world: &World, pos: Position, distance: u32) -> bool {
    let Some(width) = world.map().map(|m| m.width()) else {
        return false;
    };
    !world
        .economy()
        .site_squares()
        .iter()
        .any(|s| s.plane == pos.plane && range(width, s.x, s.y, pos.x, pos.y) < distance)
}

fn scan_rows(height: u32, polar: u32) -> Vec<u32> {
    let equator = height / 2;
    let mut rows = vec![equator];
    for d in 1..height {
        for y in [equator + d, equator.saturating_sub(d)] {
            if (polar..height.saturating_sub(polar)).contains(&y) && !rows.contains(&y) {
                rows.push(y);
            }
        }
    }
    rows
}

const MAX_TRIES: u32 = 1000;

fn neutral_site_ok(world: &World, pos: Position, strict: bool, chosen: &[Position]) -> bool {
    if world.can_found_city(pos).is_err() {
        return false;
    }
    let width = world.map().map_or(1, |m| m.width());
    let min_distance = u32::from(world.settings().rules.min_city_distance);
    if world.map().is_some_and(|m| {
        chosen.iter().any(|c| {
            c.plane == pos.plane
                && m.plane(pos.plane).chebyshev((c.x, c.y), (pos.x, pos.y)) < min_distance
        })
    }) {
        return false;
    }
    let near = |x: u32, y: u32, d: u32| range(width, x, y, pos.x, pos.y) < d;
    let numbers = &world.content().rules.config.map;
    let clearance = if strict {
        numbers.neutral_city_clearance
    } else {
        numbers.original_city_clearance
    };
    if world
        .player_ids()
        .into_iter()
        .filter_map(|p| world.wizard(p)?.fortress())
        .any(|f| near(f.x, f.y, clearance.fortress))
    {
        return false;
    }
    if strict
        && (world
            .economy()
            .cities()
            .iter()
            .any(|(_, _, c)| c.plane == pos.plane && near(c.x, c.y, clearance.city))
            || chosen
                .iter()
                .any(|c| c.plane == pos.plane && near(c.x, c.y, clearance.city)))
    {
        return false;
    }
    clear_of_sites(world, pos, clearance.site)
}

/// One slot per race (the original gave High Men two and made the second High Elves in forest).
fn neutral_races(world: &World, plane: Plane) -> Vec<RaceId> {
    let rules = &world.content().rules;
    rules
        .races
        .defs()
        .iter()
        .filter(|r| r.myrror == (plane == Plane::Myrror))
        .filter_map(|r| rules.races.id_numbered(r.num))
        .collect()
}

fn terrain_round(world: &World, at: Position, class: TerrainClass) -> u32 {
    let Some(grid) = world.map().map(|m| m.plane(at.plane)) else {
        return 0;
    };
    let mut count = 0;
    for (dx, dy) in f4x_core::city::economy::area_offsets() {
        let y = at.y as i32 + dy;
        if y < 0 || y >= grid.height() as i32 {
            continue;
        }
        let x = grid.wrap_x(at.x as i32 + dx) as i32;
        if grid
            .get(x, y)
            .and_then(|t| world.content().terrains.get(t))
            .is_some_and(|t| t.class == class)
        {
            count += 1;
        }
    }
    count
}

fn weighted_races(world: &World, plane: Plane) -> Option<Vec<(RaceId, u32)>> {
    if !world.settings().rules.mix_neutral_races {
        return None;
    }
    let rules = &world.content().rules;
    let list: Vec<(RaceId, u32)> = rules
        .races
        .defs()
        .iter()
        .filter_map(|r| {
            let weight = match plane {
                Plane::Arcanus => r.neutral_weight.arcanus,
                Plane::Myrror => r.neutral_weight.myrror,
            };
            Some((rules.races.id_numbered(r.num)?, weight)).filter(|&(_, w)| w > 0)
        })
        .collect();
    (!list.is_empty()).then_some(list)
}

/// # Panics
///
/// For an empty list: a caller has something to choose from.
#[expect(
    clippy::expect_used,
    reason = "every caller passes a list it has checked"
)]
fn pick_weighted<T: Copy>(weights: &[(T, u32)], roll: u32) -> T {
    let mut left = roll;
    for &(item, weight) in weights {
        if left <= weight {
            return item;
        }
        left -= weight;
    }
    weights
        .last()
        .map(|&(item, _)| item)
        .expect("a weight to roll on")
}

#[expect(
    clippy::expect_used,
    reason = "as many races are rolled as there are sites"
)]
fn assign_races<T: Copy>(
    rolled: &[(T, Vec<TerrainClass>)],
    sites: usize,
    score: impl Fn(usize, TerrainClass) -> u32,
) -> Vec<T> {
    let mut at: Vec<Option<T>> = vec![None; sites];
    let mut placed = vec![false; rolled.len()];
    for (i, (race, terrains)) in rolled.iter().enumerate() {
        if terrains.is_empty() {
            continue;
        }
        let best = (0..sites)
            .filter(|&s| at[s].is_none())
            .map(|s| (terrains.iter().map(|&c| score(s, c)).sum::<u32>(), s))
            .filter(|&(points, _)| points > 0)
            .max_by_key(|&(points, s)| (points, std::cmp::Reverse(s)));
        if let Some((_, site)) = best {
            at[site] = Some(*race);
            placed[i] = true;
        }
    }
    let mut rest = rolled
        .iter()
        .enumerate()
        .filter(|(i, _)| !placed[*i])
        .map(|(_, (race, _))| *race);
    at.into_iter()
        .map(|slot| slot.or_else(|| rest.next()))
        .map(|race| race.expect("a race for every site: as many were rolled as there are sites"))
        .collect()
}

fn choose_sites(world: &mut World, plane: Plane, target: u32, rng: &mut GameRng) -> Vec<Position> {
    let Some(map) = world.map() else {
        return Vec::new();
    };
    let (w, h) = (map.width(), map.height());
    let mut chosen: Vec<Position> = Vec::new();
    let original = world.settings().basic.original_map_generator;
    let max_tries = crate::mapgen::scaled_count(MAX_TRIES, w, h).max(MAX_TRIES);
    let numbers = world.content().rules.config.map;
    let rows = scan_rows(h, numbers.city_margin);
    let (mut row, mut x, mut tries) = (0, 2, 0);
    while (chosen.len() as u32) < target {
        let pos = loop {
            if original {
                tries += 1;
                if tries >= max_tries {
                    return chosen;
                }
                let pos = Position {
                    plane,
                    x: 2 + rng.roll(w - 6),
                    y: 2 + rng.roll(h - 6),
                };
                if neutral_site_ok(world, pos, false, &chosen) {
                    break pos;
                }
                continue;
            }
            let Some(&y) = rows.get(row) else {
                return chosen;
            };
            if x >= w - 2 {
                (row, x) = (row + 1, 2);
                continue;
            }
            let here = Position { plane, x, y };
            x += 1;
            if neutral_site_ok(world, here, true, &chosen)
                && world.economy().site_max_size(here) >= numbers.neutral_city_least_size
            {
                let best = best_site_near(world, here, h, &chosen);
                x = x.max(best.x + 1);
                break best;
            }
        };
        chosen.push(pos);
    }
    chosen
}

pub fn generate_neutral_cities(world: &mut World, plane: Plane, rng: &mut GameRng) -> u32 {
    let Some(map) = world.map() else {
        return 0;
    };
    let (w, h) = (map.width(), map.height());
    if w < 8 || h < 8 {
        return 0;
    }
    let races = neutral_races(world, plane);
    if races.is_empty() {
        return 0;
    }
    let target = if world.settings().basic.neutral_cities.is_some() {
        world.settings().basic.neutral_city_count()
    } else {
        let per_plane = world.content().settings.neutral_cities_per_plane;
        crate::mapgen::scaled_count(per_plane, w, h)
    };
    let sites = choose_sites(world, plane, target, rng);
    if world.settings().rules.extend_tiny_islands {
        for &site in &sites {
            crate::island::build_out(world, site, rng);
        }
    }
    let weights = weighted_races(world, plane);
    let rolled: Vec<(RaceId, Vec<TerrainClass>)> = sites
        .iter()
        .map(|_| {
            let race = match &weights {
                Some(w) => pick_weighted(w, rng.roll(w.iter().map(|&(_, n)| n).sum())),
                None => races[rng.roll(races.len() as u32) as usize - 1],
            };
            let home = world.content().rules.races.get(race).home_terrain.clone();
            (race, home)
        })
        .collect();
    let assigned = assign_races(&rolled, sites.len(), |site, class| {
        terrain_round(world, sites[site], class)
    });
    for (&pos, &race) in sites.iter().zip(&assigned) {
        world.found_neutral_city(pos, race, rng);
    }
    sites.len() as u32
}

fn best_site_near(world: &World, at: Position, height: u32, chosen: &[Position]) -> Position {
    let polar = world.content().rules.config.map.city_margin as i32;
    let mut best = (world.economy().site_max_size(at), at);
    for dy in -2i32..=2 {
        for dx in -2i32..=2 {
            let (x, y) = (at.x as i32 + dx, at.y as i32 + dy);
            if x < 2 || y < polar || y >= height as i32 - polar {
                continue;
            }
            let pos = Position {
                x: x as u32,
                y: y as u32,
                ..at
            };
            if pos != at && neutral_site_ok(world, pos, true, chosen) {
                let size = world.economy().site_max_size(pos);
                if size > best.0 {
                    best = (size, pos);
                }
            }
        }
    }
    best.1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::NewGameError;
    use crate::setup::{new_game, NewGame};
    use f4x_def::testdir::shipped;
    use f4x_def::testdir::TestResult;

    fn world(seed: u64) -> Result<World, NewGameError> {
        new_game(
            shipped(),
            &NewGame {
                seed,
                all_ai: true,
                ..Default::default()
            },
        )
        .map(|(world, _)| world)
    }

    #[test]
    fn a_plane_of_sixty_by_forty_gets_fifteen_cities_and_a_bigger_one_more() {
        assert_eq!(neutral_city_count(60, 40), NEUTRAL_CITIES_PER_PLANE);
        assert!(neutral_city_count(120, 80) > neutral_city_count(60, 40));
        assert!(neutral_city_count(30, 20) < neutral_city_count(60, 40));
    }

    #[test]
    fn the_scan_starts_at_the_equator_and_leaves_out_the_poles() {
        let polar = f4x_def::testdir::shipped().rules.config.map.city_margin;
        let rows = scan_rows(40, polar);
        assert_eq!(rows[..3], [20, 21, 19], "the equator, one below, one above");
        assert!(rows.iter().all(|y| (polar..40 - polar).contains(y)));
        let mut sorted = rows.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), rows.len(), "no row twice");
        assert_eq!(rows.len() as u32, 40 - 2 * polar, "every other row once");
    }

    #[test]
    fn the_range_between_squares_is_the_short_way_round_a_wrapping_map() {
        assert_eq!(range(60, 5, 5, 5, 5), 0);
        assert_eq!(range(60, 0, 0, 3, 0), 3);
        assert_eq!(range(60, 2, 7, 58, 7), 4);
        assert_eq!(range(60, 0, 0, 4, 2), 5);
    }

    #[test]
    fn a_new_world_has_independent_cities_one_player_for_each_race_and_a_garrison() -> TestResult {
        let w = world(7)?;
        let neutral: Vec<_> = w
            .economy()
            .cities()
            .into_iter()
            .filter(|(_, info, _)| w.is_neutral_player(info.owner))
            .collect();
        let (width, h) = w.map().map(|m| (m.width(), m.height())).ok_or("no map")?;
        let most = 2 * neutral_city_count(width, h) as usize;
        assert!(
            !neutral.is_empty(),
            "a world starts with independent cities"
        );
        assert!(neutral.len() <= most, "{} of at most {most}", neutral.len());
        let mut owners: Vec<_> = neutral.iter().map(|(_, info, _)| info.owner).collect();
        owners.sort();
        owners.dedup();
        let mut races: Vec<_> = neutral
            .iter()
            .filter_map(|(e, ..)| w.city_race(*e))
            .map(f4x_core::player::race_player::race_player_id)
            .collect();
        races.sort();
        races.dedup();
        assert_eq!(owners, races, "the cities of a race are one player");
        assert!(
            !owners.contains(&f4x_core::player::MONSTERS),
            "not the monsters' player"
        );
        let mut squares: Vec<_> = neutral.iter().map(|(_, _, p)| *p).collect();
        squares.sort_by_key(|p| (p.plane as u8, p.x, p.y));
        squares.dedup();
        assert_eq!(squares.len(), neutral.len(), "one city to a square");
        for (_, info, pos) in &neutral {
            let guards = w.units().units_at(*pos);
            assert!(
                guards
                    .iter()
                    .all(|&u| w.units().unit_owner(u) == Some(info.owner)),
                "{} has only its own soldiers",
                info.name
            );
        }
        assert!(
            neutral
                .iter()
                .any(|(_, _, pos)| !w.units().units_at(*pos).is_empty()),
            "some city has a garrison"
        );
        Ok(())
    }

    #[test]
    fn the_same_seed_makes_the_same_independent_cities() -> TestResult {
        let places = |seed| -> Result<Vec<(String, Position)>, String> {
            Ok(world(seed)?
                .economy()
                .cities()
                .into_iter()
                .map(|(_, info, p)| (info.name, p))
                .collect())
        };
        assert_eq!(places(11)?, places(11)?);
        assert_ne!(places(11)?, places(12)?);
        Ok(())
    }

    #[test]
    fn a_new_world_has_roads_between_near_neutral_cities_when_the_setting_is_on() -> TestResult {
        use f4x_core::map::Plane;
        let make = |seed, on: bool| {
            let mut settings = f4x_def::settings::GameSettings::default();
            settings.rules.roads_at_start = on;
            new_game(
                shipped(),
                &NewGame {
                    seed,
                    all_ai: true,
                    settings,
                    ..Default::default()
                },
            )
            .map(|(world, _)| world)
        };
        let off = make(7, false)?;
        for plane in Plane::all() {
            let grid = off.map().ok_or("no map")?.plane(plane);
            assert!(
                grid.roads().iter().all(|&r| !r),
                "no road with the setting off"
            );
        }
        let w = make(7, true)?;
        let map = w.map().ok_or("no map")?;
        let cities = w.economy().cities();
        for (_, _, p) in &cities {
            assert!(map.plane(p.plane).has_road(p.x as i32, p.y as i32), "{p:?}");
        }
        let myrror = map.plane(Plane::Myrror);
        let arcanus = map.plane(Plane::Arcanus);
        let mut roads = 0;
        for plane in Plane::all() {
            let grid = map.plane(plane);
            roads += grid.roads().iter().filter(|&&r| r).count();
            let on_city = |x: i32, y: i32| {
                cities
                    .iter()
                    .any(|(_, _, p)| p.plane == plane && (p.x as i32, p.y as i32) == (x, y))
            };
            for y in 0..grid.height() as i32 {
                for x in 0..grid.width() as i32 {
                    if plane == Plane::Arcanus {
                        assert!(!arcanus.has_enchanted_road(x, y), "Arcanus roads are plain");
                    }
                    if plane == Plane::Myrror && myrror.has_road(x, y) && !on_city(x, y) {
                        assert!(myrror.has_enchanted_road(x, y), "({x},{y}) on Myrror");
                    }
                }
            }
        }
        assert!(
            roads > cities.len(),
            "roads beyond the squares under the cities"
        );
        let mut joined = 0;
        for seed in 1..=6 {
            let w = make(seed, true)?;
            let map = w.map().ok_or("no map")?;
            let cities = w.economy().cities();
            for plane in Plane::all() {
                let land = w.landmasses(plane);
                let width = map.width();
                let near: Vec<_> = cities
                    .iter()
                    .filter(|(_, i, p)| p.plane == plane && w.is_neutral_player(i.owner))
                    .map(|(_, _, p)| *p)
                    .collect();
                for (i, a) in near.iter().enumerate() {
                    for b in &near[i + 1..] {
                        let mass = |p: &Position| land[(p.y * width + p.x) as usize];
                        if mass(a) != mass(b) || range(width, a.x, a.y, b.x, b.y) > 10 {
                            continue;
                        }
                        let line = f4x_core::map::start_road::path_wrap(
                            a.x as i32,
                            a.y as i32,
                            b.x as i32,
                            b.y as i32,
                            width as i32,
                        );
                        let steps = &line[..line.len() - 1];
                        let dry = steps.iter().all(|&(x, y)| {
                            w.economy().terrain_class_at(Position {
                                plane,
                                x: x as u32,
                                y: y as u32,
                            }) != Some(f4x_core::map::terrain::TerrainClass::Ocean)
                        });
                        if dry {
                            joined += 1;
                            assert!(steps.iter().all(|&(x, y)| map.plane(plane).has_road(x, y)));
                        }
                    }
                }
            }
        }
        assert!(
            joined > 0,
            "some neutral cities are near enough to be joined"
        );
        Ok(())
    }

    #[test]
    fn no_independent_city_starts_with_more_people_than_its_land_holds() -> TestResult {
        for seed in 1..8u64 {
            let mut spec = NewGame {
                seed,
                all_ai: true,
                ..Default::default()
            };
            spec.settings.basic.difficulty = shipped().settings.last_level();
            let w = new_game(shipped(), &spec)?.0;
            for (e, info, pos) in w.economy().cities() {
                if w.is_neutral_player(info.owner) {
                    let people = w.city_population(e).figures;
                    let room = w.economy().site_max_size(pos);
                    assert!(
                        people <= room,
                        "seed {seed}: {} has {people} of {room}",
                        info.name
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn a_race_goes_to_the_site_with_most_of_its_terrain_and_the_rest_fill_up_in_order() {
        use TerrainClass::{Forest, Hills};
        let forest = [1, 3, 9, 3];
        let score =
            |site: usize, class: TerrainClass| if class == Forest { forest[site] } else { 0 };
        let rolled = [
            ("orc", vec![]),
            ("elf", vec![Forest]),
            ("dwarf", vec![Hills]),
            ("fey", vec![Forest]),
        ];
        let at = assign_races(&rolled, 4, score);
        assert_eq!(at[2], "elf", "the first race to want forest takes the most");
        assert_eq!(
            at[1], "fey",
            "the next takes the best of what is left, the first of equals"
        );
        assert_eq!(at, ["orc", "fey", "elf", "dwarf"]);
    }

    #[test]
    fn a_race_with_a_terrain_of_its_own_is_found_among_it_more_than_chance_would_have_it(
    ) -> TestResult {
        let (mut among, mut chance) = (0.0, 0.0);
        let mut total = 0.0;
        for seed in 1..7u64 {
            let w = world(seed)?;
            for (e, info, pos) in w.economy().cities() {
                let Some(race) = w.city_race(e).filter(|_| w.is_neutral_player(info.owner)) else {
                    continue;
                };
                let near = |r| {
                    let home = &w.content().rules.races.get(r).home_terrain;
                    home.iter().any(|&c| terrain_round(&w, pos, c) > 0)
                };
                let races = neutral_races(&w, pos.plane);
                total += 1.0;
                among += f64::from(u8::from(near(race)));
                chance += races.iter().filter(|&&r| near(r)).count() as f64 / races.len() as f64;
            }
        }
        assert!(
            among > chance * 1.25,
            "{among} of {total} have their terrain near; chance gives {chance:.1}"
        );
        Ok(())
    }

    #[test]
    fn a_roll_lands_on_the_race_whose_share_of_the_weights_it_is_in() {
        let weights = [("a", 2), ("b", 3), ("c", 1)];
        let picks: Vec<_> = (1..=6).map(|r| pick_weighted(&weights, r)).collect();
        assert_eq!(picks, ["a", "a", "b", "b", "b", "c"]);
    }

    #[test]
    fn the_races_rolled_from_are_those_with_a_weight_on_the_plane_and_only_with_the_mix_setting(
    ) -> TestResult {
        let game = |mix: bool| -> Result<World, NewGameError> {
            let mut spec = NewGame {
                seed: 1,
                all_ai: true,
                ..Default::default()
            };
            spec.settings.rules.mix_neutral_races = mix;
            new_game(shipped(), &spec).map(|(world, _)| world)
        };
        let (off, w) = (game(false)?, game(true)?);
        for plane in [Plane::Arcanus, Plane::Myrror] {
            assert_eq!(weighted_races(&off, plane), None);
            let rules = &w.content().rules;
            let want: Vec<(RaceId, u32)> = rules
                .races
                .iter()
                .filter_map(|(id, r)| {
                    let width = match plane {
                        Plane::Arcanus => r.neutral_weight.arcanus,
                        Plane::Myrror => r.neutral_weight.myrror,
                    };
                    (width > 0).then_some((id, width))
                })
                .collect();
            assert!(!want.is_empty(), "no race has a weight on {plane:?}");
            assert_eq!(weighted_races(&w, plane), Some(want), "{plane:?}");
        }
        Ok(())
    }

    #[test]
    fn races_of_both_planes_appear_on_each_only_with_the_mix_setting() -> TestResult {
        let foreign = |mix: bool| -> Result<u32, String> {
            let mut found = 0;
            for seed in 1..6u64 {
                let mut spec = NewGame {
                    seed,
                    all_ai: true,
                    ..Default::default()
                };
                spec.settings.rules.mix_neutral_races = mix;
                let w = new_game(shipped(), &spec)?.0;
                for (e, info, pos) in w.economy().cities() {
                    let Some(race) = w.city_race(e).filter(|_| w.is_neutral_player(info.owner))
                    else {
                        continue;
                    };
                    let native =
                        w.content().rules.races.get(race).myrror == (pos.plane == Plane::Myrror);
                    found += u32::from(!native);
                }
            }
            Ok(found)
        };
        assert_eq!(foreign(false)?, 0, "each plane keeps to its own races");
        assert!(foreign(true)? > 0, "with the setting the races mix");
        Ok(())
    }
}
