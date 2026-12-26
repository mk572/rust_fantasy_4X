//! Class 5 (`docs/f4x-newgame-test-design.md`): the small algorithms against their definitions.

use crate::support::*;

fn stream(seed: u64) -> rand_pcg::Pcg64Mcg {
    <rand_pcg::Pcg64Mcg as rand::SeedableRng>::seed_from_u64(seed)
}
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::{Grid, Map, Plane, Position};
use f4x_core::rules::Realm;
use f4x_core::wizard::magic::Retort;
use f4x_core::wizard::objective::{Objective, Personality};
use f4x_newgame::island::{growth, land_mass, land_near};
use f4x_newgame::neutral::range;
use f4x_newgame::setup::parse_retort;
use f4x_newgame::temperament::{objective_weights, personality_weights, pick};

#[test]
fn the_range_between_squares_is_a_distance_on_a_map_that_wraps() {
    for width in [8u32, 45, 60, 90] {
        let at = |i: u32| (i * 7919) % width;
        for i in 0..40u32 {
            let (x1, y1, x2, y2) = (at(i), i % 11, at(i * 3 + 1), (i * 5) % 13);
            let r = range(width, x1, y1, x2, y2);
            assert_eq!(r, range(width, x2, y2, x1, y1), "symmetric");
            assert_eq!(range(width, x1, y1, x1, y1), 0, "zero on itself");
            let d = x1.abs_diff(x2);
            let dx = d.min(width - d);
            let dy = y1.abs_diff(y2);
            assert_eq!(r, dx.max(dy) + dx.min(dy) / 2);
            assert!(r >= dx.max(dy) && r <= dx.max(dy) * 3 / 2 + 1);
        }
    }
}

#[test]
fn a_map_wraps_east_and_west_in_the_range() {
    assert_eq!(range(60, 0, 5, 59, 5), 1);
    assert_eq!(range(60, 2, 5, 58, 5), 4);
}

#[test]
fn a_bigger_map_never_has_fewer_neutral_cities() {
    let count = |width: u16, height: u16| {
        let mut basic = f4x_def::settings::GameSettings::default().basic;
        (basic.map_width, basic.map_height) = (width, height);
        basic.neutral_city_count()
    };
    for width in 40u16..90 {
        for height in 30u16..60 {
            assert!(count(width + 1, height) >= count(width, height));
            assert!(count(width, height + 1) >= count(width, height));
        }
    }
}

#[test]
fn every_retort_is_found_by_its_name_whatever_the_case_and_punctuation() {
    let rules = &content().rules;
    for def in rules.retorts.defs() {
        let want = Some(rules.retorts.id_numbered(def.num).expect("the row"));
        let id = def.id.clone();
        for spelling in [
            id.clone(),
            id.to_uppercase(),
            id.replace('_', ""),
            id.replace('_', " "),
            id.replace('_', "-"),
            format!("  {id}  "),
            id.replace('_', ".").to_uppercase(),
        ] {
            assert_eq!(parse_retort(rules, &spelling), want, "{spelling:?}");
        }
    }
    for nothing in ["", "   ", "not a retort", "myrran2", "💥"] {
        assert_eq!(parse_retort(rules, nothing), None, "{nothing:?}");
    }
}

fn realms() -> Vec<Realm> {
    f4x_def::rules::BOOK_REALMS.to_vec()
}

fn influential_retorts() -> Vec<Retort> {
    let rules = &content().rules;
    let known = rules.retorts.iter();
    known
        .filter(|(_, d)| d.temperament != Default::default())
        .map(|(id, _)| id)
        .collect()
}

type Shape = (Vec<(Realm, i32)>, Vec<Retort>);

fn shapes() -> Vec<Shape> {
    let mut out = Vec::new();
    let all = influential_retorts();
    let realms = realms();
    for i in 0..realms.len() {
        for second in [None, Some((i + 1) % realms.len())] {
            let mut books: Vec<(Realm, i32)> = realms.iter().map(|&r| (r, 0)).collect();
            books[i].1 = 5;
            if let Some(j) = second {
                books[j].1 = 5;
            }
            for mask in 0u32..(1 << all.len().min(10)) {
                let held = all.iter().enumerate();
                let held = held.filter(|(b, _)| mask >> b & 1 == 1).map(|(_, r)| *r);
                out.push((books.clone(), held.collect()));
            }
        }
    }
    out
}

type Weights<T> = Vec<(T, i32)>;

fn weights(shape: &Shape) -> (Weights<Personality>, Weights<Objective>) {
    let (books, held) = shape;
    let books = |r: Realm| books.iter().find(|x| x.0 == r).map_or(0, |x| x.1);
    let (rules, held) = (&content().rules, held.iter().copied());
    (
        personality_weights(rules, books, held.clone()),
        objective_weights(rules, books, held),
    )
}

fn total<T>(weights: &[(T, i32)]) -> i32 {
    weights.iter().map(|(_, w)| w).sum()
}

#[test]
fn the_weights_are_never_negative_and_always_leave_somewhere_for_a_roll_to_land() {
    for shape in shapes() {
        let (p, o) = weights(&shape);
        assert!(p.iter().all(|w| w.1 >= 0) && total(&p) > 0, "{p:?}");
        assert!(o.iter().all(|w| w.1 >= 0) && total(&o) > 0, "{o:?}");
    }
}

#[test]
fn a_roll_lands_on_each_kind_as_often_as_its_weight_and_never_on_a_weight_of_nothing() {
    fn check<T: Copy + PartialEq + std::fmt::Debug>(weights: &[(T, i32)]) {
        for &(kind, weight) in weights {
            let hits = (1..=total(weights)).filter(|&r| pick(weights, r) == Some(kind));
            assert_eq!(hits.count() as i32, weight, "{kind:?} of {weights:?}");
        }
    }
    for shape in shapes().into_iter().step_by(37) {
        let (p, o) = weights(&shape);
        check(&p);
        check(&o);
    }
}

#[test]
fn a_roll_outside_the_weights_still_gives_a_kind() {
    let weights = [('a', 0), ('b', 1), ('c', 5)];
    for roll in [-100, -1, 0, 1, 6, 7, 1000, i32::MAX] {
        assert!(pick(&weights, roll).is_some(), "{roll}");
    }
    assert_eq!(pick::<char>(&[], 1), None);
}

#[test]
fn a_personality_a_realm_never_has_is_never_rolled_whatever_the_retorts() {
    let mut barred = 0;
    for shape in shapes().into_iter().step_by(13) {
        let most = shape.0.iter().map(|b| b.1).max();
        let first = shape.0.iter().find(|b| Some(b.1) == most).expect("a realm");
        let realm = content()
            .rules
            .realms
            .get(f4x_core::rules::Id::from(first.0));
        let (p, _) = weights(&shape);
        for kind in &realm.temperament.never {
            barred += 1;
            assert!(p.contains(&(*kind, 0)), "{:?}: {p:?}", first.0);
        }
    }
    assert!(barred > 0, "no realm bars a personality");
}

#[test]
fn a_retort_adds_its_weights_to_those_of_the_realm() {
    for (books, held) in shapes().into_iter().step_by(11) {
        let (p, o) = weights(&(books.clone(), held.clone()));
        for extra in influential_retorts() {
            if held.contains(&extra) {
                continue;
            }
            let more = [held.clone(), vec![extra]].concat();
            let (p2, o2) = weights(&(books.clone(), more));
            let adds = &content().rules.retorts.get(extra).temperament;
            for ((kind, before), (_, after)) in o.iter().zip(&o2) {
                let added = adds.objective.iter().filter(|(k, _)| k == kind);
                let added: i32 = added.map(|(_, w)| w).sum();
                assert_eq!(after - before, added, "{extra:?} {kind:?}");
            }
            for ((kind, before), (_, after)) in p.iter().zip(&p2) {
                let added = adds.personality.iter().filter(|(k, _)| k == kind);
                let added: i32 = added.map(|(_, w)| w).sum();
                let gain = after - before;
                assert!(gain == added || *after == 0, "{extra:?} {kind:?}: {gain}");
            }
        }
    }
}

struct Sea {
    map: Map,
    land: f4x_core::map::TerrainId,
}

fn sea(w: u32, h: u32, land: &[(u32, u32)]) -> Sea {
    let c = content();
    let ocean = c
        .terrains
        .first_of_class(TerrainClass::Ocean, Plane::Arcanus)
        .expect("ocean");
    let grass = c
        .terrains
        .first_of_class(TerrainClass::Grassland, Plane::Arcanus)
        .expect("grass");
    let mut a = Grid::new(w, h, ocean);
    for &(x, y) in land {
        a.set(x, y, grass);
    }
    let b = a.clone();
    Sea {
        map: Map::new(a, b),
        land: grass,
    }
}

fn blob(seed: u64, w: u32, h: u32, at: (u32, u32), steps: u32) -> Vec<(u32, u32)> {
    let mut z = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
    let mut next = move || {
        z ^= z << 13;
        z ^= z >> 7;
        z ^= z << 17;
        z
    };
    let mut cells = vec![at];
    let mut here = at;
    for _ in 0..steps {
        let (dx, dy) = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)][(next() % 4) as usize];
        here = (
            (here.0 as i32 + dx).rem_euclid(w as i32) as u32,
            (here.1 as i32 + dy).clamp(1, h as i32 - 2) as u32,
        );
        cells.push(here);
    }
    cells
}

#[test]
fn growth_gives_an_island_its_ground_and_touches_nothing_it_may_not() {
    let c = content();
    let (w, h) = (24u32, 20u32);
    let at = Position {
        plane: Plane::Arcanus,
        x: 12,
        y: 10,
    };
    for seed in 0..300u64 {
        let steps = (seed % 14) as u32;
        let cells = blob(seed, w, h, (at.x, at.y), steps);
        let mut s = sea(w, h, &cells);
        let taken = |x: i32, y: i32| (x, y) == (at.x as i32 + 2, at.y as i32);
        let before = land_mass(&s.map, c, at, map_rules().start_land as usize);
        let added = growth(&s.map, c, &mut stream(seed), at, &taken);
        assert_eq!(
            added,
            growth(&s.map, c, &mut stream(seed), at, &taken),
            "deterministic"
        );
        let mut once = added.clone();
        once.sort_unstable();
        once.dedup();
        assert_eq!(once.len(), added.len(), "a square twice");
        for &(x, y) in &added {
            assert!(y < h && x < w);
            assert_ne!(
                (x as i32, y as i32),
                (at.x as i32 + 2, at.y as i32),
                "a taken square"
            );
            assert!(!cells.contains(&(x, y)), "land that was land");
            s.map.plane_mut(Plane::Arcanus).set(x, y, s.land);
        }
        let after = land_mass(&s.map, c, at, map_rules().start_land as usize);
        assert!(after.len() >= before.len());
        assert!(
            after.len() >= (map_rules().start_land as usize).min(w as usize * h as usize / 4),
            "{seed}: {}",
            after.len()
        );
        assert!(
            land_near(&s.map, c, at) >= map_rules().start_land_near as usize,
            "seed {seed}: the town has no ground to work"
        );
        for &(x, y) in &added {
            assert!(
                after.contains(&(x, y)) || after.len() >= map_rules().start_land as usize,
                "{seed}: ({x},{y}) is cut off"
            );
        }
    }
}

#[test]
fn an_island_that_is_big_enough_is_left_alone_and_the_sea_has_nothing_to_grow() {
    let c = content();
    let at = Position {
        plane: Plane::Arcanus,
        x: 10,
        y: 10,
    };
    let side = 5;
    let block: Vec<(u32, u32)> = (0..side)
        .flat_map(|y| (0..side).map(move |x| (8 + x, 8 + y)))
        .collect();
    let s = sea(24, 20, &block);
    assert!(block.len() >= map_rules().start_land as usize);
    assert!(growth(&s.map, c, &mut stream(1), at, &|_, _| false).is_empty());
    let s = sea(24, 20, &[]);
    assert!(growth(&s.map, c, &mut stream(1), at, &|_, _| false).is_empty());
}

#[test]
fn growth_does_not_turn_a_lake_into_ground() {
    let c = content();
    let at = Position {
        plane: Plane::Arcanus,
        x: 10,
        y: 10,
    };
    let mut s = sea(24, 20, &[(10, 10)]);
    for (x, y) in [(11, 10), (9, 10), (10, 11), (10, 9)] {
        s.map.plane_mut(Plane::Arcanus).set_lake(x, y, true);
    }
    for seed in 0..50 {
        let added = growth(&s.map, c, &mut stream(seed), at, &|_, _| false);
        for sq in [(11, 10), (9, 10), (10, 11), (10, 9)] {
            assert!(!added.contains(&sq), "seed {seed}: grew over a lake");
        }
    }
}

#[test]
fn growth_on_a_map_that_wraps_reaches_across_the_edge() {
    let c = content();
    let (w, h) = (24u32, 20u32);
    let s = sea(w, h, &[(0, 10), (w - 1, 10)]);
    let at = Position {
        plane: Plane::Arcanus,
        x: 0,
        y: 10,
    };
    assert_eq!(land_mass(&s.map, c, at, 4).len(), 2);
    let added = growth(&s.map, c, &mut stream(3), at, &|_, _| false);
    assert!(!added.is_empty());
}

#[test]
fn a_mass_too_small_is_built_out_even_when_there_is_ground_to_work_round_it() {
    let c = content();
    let at = Position {
        plane: Plane::Arcanus,
        x: 12,
        y: 10,
    };
    let radius = c.rules.config.city.area_radius as i32;
    let mut land = vec![(12, 10), (13, 10)];
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let (x, y) = (12 + dx, 10 + dy);
            if dx % 2 == 0 && dy % 2 == 0 && (dx, dy) != (0, 0) && (dx, dy) != (1, 0) {
                land.push((x as u32, y as u32));
            }
        }
    }
    let s = sea(24, 20, &land);
    assert!(
        land_near(&s.map, c, at) >= map_rules().start_land_near as usize,
        "the test's islets are too few"
    );
    assert!(
        land_mass(&s.map, c, at, map_rules().start_land as usize).len()
            < map_rules().start_land as usize
    );
    assert!(!growth(&s.map, c, &mut stream(1), at, &|_, _| false).is_empty());
}

#[test]
fn ground_to_work_comes_first_and_nothing_more_than_needed_is_added() {
    let c = content();
    let at = Position {
        plane: Plane::Arcanus,
        x: 4,
        y: 10,
    };
    let strip: Vec<(u32, u32)> = (4..4 + map_rules().start_land + 2)
        .map(|x| (x, 10))
        .collect();
    let s = sea(30, 20, &strip);
    let near = land_near(&s.map, c, at);
    assert!(
        near < map_rules().start_land_near as usize,
        "the strip gives {near} squares of ground to work"
    );
    assert!(
        land_mass(&s.map, c, at, map_rules().start_land as usize).len()
            >= map_rules().start_land as usize
    );
    let radius = c.rules.config.city.area_radius;
    for seed in 0..100 {
        let added = growth(&s.map, c, &mut stream(seed), at, &|_, _| false);
        assert_eq!(
            added.len(),
            map_rules().start_land_near as usize - near,
            "seed {seed}: {added:?}"
        );
        for &(x, y) in &added {
            let reach = (x as i32 - at.x as i32)
                .unsigned_abs()
                .max((y as i32 - at.y as i32).unsigned_abs());
            assert!(reach <= radius, "seed {seed}: ({x},{y}) is out of reach");
        }
    }
}

#[test]
fn growth_may_use_the_top_row_of_the_map() {
    let c = content();
    let at = Position {
        plane: Plane::Arcanus,
        x: 10,
        y: 1,
    };
    let s = sea(24, 20, &[(10, 1)]);
    let top = (0..200).any(|seed| {
        growth(&s.map, c, &mut stream(seed), at, &|_, _| false)
            .iter()
            .any(|&(_, y)| y == 0)
    });
    assert!(top, "no seed used the top row");
}
