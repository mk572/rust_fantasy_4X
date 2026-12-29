//! The options for the shape of a new world, its climates, its guards and its neutral cities
//! (`docs/game-settings.md` 4.12), each on and off, in both generators.

use f4x_core::map::layer::{Layer, Size};
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::Plane;
use f4x_core::rules::lair::RealmsOff;
use f4x_core::world::setting::GameSettings;
use f4x_core::world::World;
use f4x_def::rules::Realm;
use f4x_newgame::mapgen::shape::parts;
use f4x_newgame::mapgen::{generate, GenParams, Generated};
use f4x_newgame::setup::{gen_params, new_game, NewGame};
use f4x_newgame::testutil::standard;

use crate::support::content;

const SEEDS: std::ops::RangeInclusive<u64> = 1..=4;

fn settings(original: bool) -> GameSettings {
    let mut s = standard().settings();
    s.basic.original_map_generator = original;
    s
}

/// The land alone: islands grow round nodes and towers whatever the shape.
fn bare(s: &GameSettings, seed: u64) -> (GenParams, Generated) {
    let mut params = gen_params(s);
    params.tower_count = 0;
    for plane in &mut params.planes {
        plane.node_count = 0;
    }
    let made = generate(seed, &params, content()).unwrap_or_else(|e| panic!("seed {seed}: {e}"));
    (params, made)
}

fn class(g: &Generated, plane: Plane, (x, y): (u32, u32)) -> TerrainClass {
    let grid = g.map.plane(plane);
    let id = grid.get(x as i32, y as i32).expect("on the plane");
    content().terrains.get(id).expect("a terrain").class
}

/// The sizes of the continents without the polar caps, and of the waters without the greatest sea.
fn sizes(params: &GenParams, g: &Generated, plane: Plane) -> (Vec<usize>, Vec<usize>) {
    let size = Size::new(params.width, params.height);
    let caps = if params.polar_caps { 2 } else { 0 };
    let (mut land, mut water) = (Layer::new(size, false), Layer::new(size, false));
    for at in size.all() {
        let sea = class(g, plane, at) == TerrainClass::Ocean;
        let polar = at.1 < caps || at.1 + caps >= size.height;
        // A lake is water on a continent, not a gap in it.
        let lake = g.map.plane(plane).is_lake(at.0 as i32, at.1 as i32);
        land[at] = (!sea || lake) && !polar;
        water[at] = sea;
    }
    let of = |mask| parts(mask, size).iter().map(Vec::len).collect::<Vec<_>>();
    (of(&land), of(&water).split_off(1))
}

fn each(mut check: impl FnMut(bool, u64, Plane)) {
    for original in [false, true] {
        for seed in SEEDS {
            for plane in Plane::all() {
                check(original, seed, plane);
            }
        }
    }
}

fn asked_land(params: &GenParams) -> usize {
    (params.width * params.height * u32::from(params.land_percent) / 100) as usize + 1
}

#[test]
fn a_single_continent_is_one_and_has_the_land_that_was_asked_for() {
    let mut many = 0;
    each(|original, seed, plane| {
        let mut s = settings(original);
        many += sizes_of(&s, seed, plane).0.len();
        s.world.single_continent = true;
        let (params, g) = bare(&s, seed);
        let (land, _) = sizes(&params, &g, plane);
        assert_eq!(land.len(), 1, "{original} {seed} {plane:?}: {land:?}");
        let asked = asked_land(&params);
        assert!(
            land[0] * 10 >= asked * 9,
            "{original} {seed} {plane:?}: {} of {asked}",
            land[0]
        );
    });
    assert!(many > 2 * 2 * 4, "without the option there are more");
}

fn sizes_of(s: &GameSettings, seed: u64, plane: Plane) -> (Vec<usize>, Vec<usize>) {
    let (params, g) = bare(s, seed);
    sizes(&params, &g, plane)
}

#[test]
fn no_continent_is_greater_than_the_setting_says() {
    let least = *GameSettings::range_of::<u8>("world.max_continent_percent").start();
    let mut greater = false;
    each(|original, seed, plane| {
        let mut s = settings(original);
        let most = |p: &GenParams, percent: u8| asked_land(p) * usize::from(percent) / 100;
        let (params, g) = bare(&s, seed);
        greater |= sizes(&params, &g, plane).0[0] > most(&params, least);
        for percent in [least, 25, 50] {
            s.world.max_continent_percent = percent;
            let (params, g) = bare(&s, seed);
            let (land, _) = sizes(&params, &g, plane);
            assert!(
                land[0] <= most(&params, percent),
                "{original} {seed} {plane:?} {percent}: {land:?}"
            );
        }
    });
    assert!(greater, "without the option a continent is greater");
}

#[test]
fn a_world_without_lakes_has_no_small_water_inside_the_land() {
    let most = content().rules.config.map.lake_most_squares;
    let mut lakes = 0;
    each(|original, seed, plane| {
        let mut s = settings(original);
        lakes += sizes_of(&s, seed, plane).1.len();
        for single in [false, true] {
            s.world.inland_lakes = false;
            s.world.single_continent = single;
            let (params, g) = bare(&s, seed);
            let grid = g.map.plane(plane);
            let marked = Size::new(params.width, params.height)
                .all()
                .filter(|&(x, y)| grid.is_lake(x as i32, y as i32))
                .count();
            let (_, waters) = sizes(&params, &g, plane);
            assert_eq!(marked, 0, "{original} {seed} {plane:?}");
            assert!(
                waters.iter().all(|&n| n > most),
                "{original} {seed} {plane:?}: {waters:?}"
            );
        }
    });
    assert!(lakes > 0, "with the option there are some");
}

#[test]
fn the_poles_are_land_or_open_sea() {
    each(|original, seed, plane| {
        let mut s = settings(original);
        for caps in [true, false] {
            s.world.polar_caps = caps;
            s.world.single_continent = true;
            let (params, g) = bare(&s, seed);
            for row in [0, params.height - 1] {
                let sea = |x| class(&g, plane, (x, row)) == TerrainClass::Ocean;
                let all = (0..params.width).all(|x| sea(x) != caps);
                assert!(all, "{original} {seed} {plane:?} caps {caps}, row {row}");
            }
        }
    });
}

#[test]
fn each_plane_has_its_own_climate() {
    let config = &content().rules.config;
    let of = |id: &str| {
        let at = (0..config.climate_level_count() as u8).find(|&i| config.climate(i).id == id);
        at.unwrap_or_else(|| panic!("the shipped content has the climate {id}"))
    };
    let (dry, wet) = (of("dry"), of("wet"));
    for original in [false, true] {
        let swamps = |arcanus: u8, myrror: Option<u8>| {
            let mut s = settings(original);
            s.world.climate = arcanus;
            s.world.climate_myrror = myrror;
            Plane::all()
                .map(|plane| {
                    SEEDS
                        .map(|seed| {
                            let (params, g) = bare(&s, seed);
                            Size::new(params.width, params.height)
                                .all()
                                .filter(|&at| class(&g, plane, at) == TerrainClass::Swamp)
                                .count()
                        })
                        .sum::<usize>()
                })
                .collect::<Vec<_>>()
        };
        let (split, both_dry) = (swamps(dry, Some(wet)), swamps(dry, None));
        assert_eq!(split[0], both_dry[0], "Arcanus is as dry as before");
        assert!(split[1] > both_dry[1] * 2, "{split:?} {both_dry:?}");
        assert_eq!(swamps(dry, Some(dry)), both_dry);
    }
}

fn guards(s: &GameSettings, seed: u64) -> (usize, usize, Vec<Realm>) {
    let g = generate(seed, &gen_params(s), content()).expect("a map");
    let (mut towers, mut sites, mut realms) = (0, 0, Vec::new());
    for p in &g.placements {
        let def = content().features.try_get(p.feature).expect("a feature");
        let count = p.guards.iter().map(|&(_, n)| n as usize).sum::<usize>();
        match def.kind {
            f4x_core::feature::def::FeatureKind::Tower => towers += count,
            f4x_core::feature::def::FeatureKind::Encounter => sites += count,
            _ => continue,
        }
        let units = &content().rules.units;
        realms.extend(p.guards.iter().filter_map(|&(u, _)| units.get(u).realm));
    }
    (towers, sites, realms)
}

#[test]
fn the_guards_of_towers_strong_and_weak_sites_follow_their_own_percent() {
    let mut base = settings(false);
    base.rules.stronger_lairs = false;
    for seed in SEEDS {
        let (towers, sites, _) = guards(&base, seed);
        assert!(towers > 0 && sites > 0);
        let mut s = base;
        s.world.tower_guard_percent = 0;
        let got = guards(&s, seed);
        assert!(got.0 == 0 && got.1 > 0, "seed {seed}: {got:?}");
        let mut s = base;
        s.world.weak_guard_percent = 0;
        let strong_only = guards(&s, seed);
        assert!(strong_only.0 > 0 && strong_only.1 > 0 && strong_only.1 < sites);
        s.world.strong_guard_percent = 0;
        let got = guards(&s, seed);
        assert!(got.0 > 0 && got.1 == 0, "seed {seed}: {got:?}");
    }
}

#[test]
fn the_creatures_of_lairs_are_of_the_realms_that_are_on() {
    let all = RealmsOff {
        nature: true,
        sorcery: true,
        chaos: true,
        life: true,
        death: true,
    };
    let only = [
        (
            Realm::Nature,
            RealmsOff {
                nature: false,
                ..all
            },
        ),
        (
            Realm::Sorcery,
            RealmsOff {
                sorcery: false,
                ..all
            },
        ),
        (
            Realm::Chaos,
            RealmsOff {
                chaos: false,
                ..all
            },
        ),
        (Realm::Life, RealmsOff { life: false, ..all }),
        (
            Realm::Death,
            RealmsOff {
                death: false,
                ..all
            },
        ),
    ];
    let mut s = settings(false);
    let before = guards(&s, 1);
    for (realm, off) in only {
        s.world.lair_realms_off = off;
        let (_, _, realms) = guards(&s, 1);
        assert!(!realms.is_empty(), "{realm:?}");
        assert!(realms.iter().all(|&r| r == realm), "{realm:?}: {realms:?}");
    }
    s.world.lair_realms_off = all;
    assert_eq!(guards(&s, 1), before, "with none on the rules stand");
}

fn neutral_cities(s: &GameSettings, seed: u64) -> Vec<(u32, usize)> {
    let spec = NewGame {
        seed,
        all_ai: true,
        settings: *s,
        ..Default::default()
    };
    let w: World = new_game(content(), &spec).expect("a world").0;
    let wizards = w.wizards();
    let economy = w.economy();
    let mut out = Vec::new();
    for (city, c, _) in economy.cities() {
        if !wizards.contains(&c.owner) {
            let built = (content().rules.buildings.iter())
                .filter(|&(b, _)| economy.city_has_building(city, b))
                .count();
            out.push((w.city_population(city).figures, built));
        }
    }
    out
}

#[test]
fn neutral_cities_start_with_the_population_and_the_buildings_asked_for() {
    for original in [false, true] {
        let base = settings(original);
        let plain = neutral_cities(&base, 1);
        assert!(!plain.is_empty());
        let mut s = base;
        s.world.neutral_city_least = 2;
        s.world.neutral_city_most = 2;
        let small = neutral_cities(&s, 1);
        assert!(small.iter().all(|&(n, _)| n <= 2), "{small:?}");
        assert!(small.iter().any(|&(n, _)| n == 2), "{small:?}");
        s.world.neutral_advanced_buildings = true;
        let rich = neutral_cities(&s, 1);
        let total = |cities: &[(u32, usize)]| cities.iter().map(|c| c.1).sum::<usize>();
        assert!(total(&rich) > total(&small), "{rich:?} {small:?}");
        let mut s = base;
        s.world.neutral_city_least = 12;
        let sum = |cities: &[(u32, usize)]| cities.iter().map(|c| c.0).sum::<u32>();
        assert!(sum(&neutral_cities(&s, 1)) > sum(&plain));
    }
}

#[test]
fn where_the_least_population_is_above_the_greatest_the_least_holds() {
    let mut s = settings(false);
    s.world.neutral_city_least = 3;
    s.world.neutral_city_most = 1;
    assert!(s.validate().is_empty());
    let cities = neutral_cities(&s, 1);
    assert!(cities.iter().any(|&(n, _)| n == 3), "{cities:?}");
    assert!(cities.iter().all(|&(n, _)| n <= 3), "{cities:?}");
}
