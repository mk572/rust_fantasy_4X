//! Class 13: the field.

use f4x_battle::map::layout::{Set, Spec};
use f4x_battle::map::squares::Squares;
use f4x_battle::map::*;
use f4x_battle::testutil::{movement, open_map};
use f4x_def::half_int::HalfInt;
use f4x_def::map::TerrainClass;
use f4x_def::testdir::TestResult;
use rand::SeedableRng;
use rand_pcg::Pcg64Mcg;

fn none(_: Pos) -> bool {
    false
}

#[test]
fn the_field_holds_the_originals_squares_where_they_were_and_squares_beyond_them() {
    let m = open_map();
    const { assert!(GRID_W >= layout::W && GRID_H >= layout::H) };
    assert_eq!(m.get((0, 0)), Some(Cell::Open));
    assert_eq!(m.get((GRID_W - 1, GRID_H - 1)), Some(Cell::Open));
    assert_eq!(m.get((GRID_W, 0)), None);
    assert_eq!(m.get((0, -1)), None);
    for cg in [(0, 0), (layout::W - 1, layout::H - 1), layout::STRUCTURE] {
        assert_eq!(pos_of_cg(cg), (layout::W - 1 - cg.0, cg.1));
        assert_eq!(cg_of(pos_of_cg(cg)), cg);
        assert!(BattleMap::in_bounds(pos_of_cg(cg)));
    }
    assert!(BattleMap::in_bounds(pos_of_cg((-1, layout::H))));
}

#[test]
fn walkers_pay_by_ground_and_flyers_pay_the_flying_cost_everywhere() {
    let mut m = open_map();
    m.set((5, 5), Cell::Rough);
    m.set((6, 5), Cell::Blocked);
    let cost = movement();
    assert_eq!(m.enter_cost((4, 5), false), Some(cost.open));
    assert_eq!(m.enter_cost((5, 5), false), Some(cost.rough));
    assert_eq!(m.enter_cost((6, 5), false), None);
    assert_eq!(m.enter_cost((5, 5), true), Some(cost.flying));
    assert_eq!(m.enter_cost((6, 5), true), Some(cost.flying));
    assert_eq!(m.enter_cost((-1, 5), true), None, "nobody leaves the map");
}

#[test]
fn the_generated_map_is_playable_everywhere_and_follows_the_terrain() {
    let counts = |t, seed| {
        let mut r = Pcg64Mcg::seed_from_u64(seed);
        let m = BattleMap::generate(t, movement(), &mut r);
        let mut playable = 0;
        let mut dear = 0;
        for y in 0..GRID_H {
            for x in 0..GRID_W {
                assert!(m.is_playable((x, y)), "({x},{y})");
                if m.is_playable((x, y)) {
                    playable += 1;
                    if m.enter_cost((x, y), false)
                        .is_some_and(|c| c > movement().open)
                    {
                        dear += 1;
                    }
                }
            }
        }
        (playable, dear)
    };
    assert_eq!(counts(None, 1).0, (GRID_W * GRID_H) as u32);
    let mountains: u32 = (0..20)
        .map(|s| counts(Some(TerrainClass::Mountains), s).1)
        .sum();
    let grass: u32 = (0..20)
        .map(|s| counts(Some(TerrainClass::Grassland), s).1)
        .sum();
    assert!(mountains > grass * 2, "{mountains} vs {grass}");
    let a = BattleMap::generate(
        Some(TerrainClass::Hills),
        movement(),
        &mut Pcg64Mcg::seed_from_u64(5),
    );
    let b = BattleMap::generate(
        Some(TerrainClass::Hills),
        movement(),
        &mut Pcg64Mcg::seed_from_u64(5),
    );
    assert_eq!(a, b);
}

#[test]
fn the_corners_the_original_shuts_can_be_entered_by_walkers_and_fliers() {
    let m = BattleMap::generate(
        Some(TerrainClass::Grassland),
        movement(),
        &mut Pcg64Mcg::seed_from_u64(1),
    );
    assert!(m.enter_cost((20, 0), true).is_some());
    assert!(m.enter_cost((20, 0), false).is_some());
    assert!(m.enter_cost((10, 10), true).is_some());
}

#[test]
fn the_distance_counts_diagonals_as_one() {
    assert_eq!(distance((0, 0), (3, 2)), 3);
}

fn city_wall() -> f4x_def::rules::CityWallRules {
    f4x_def::testdir::shipped().rules.battle.city_wall
}

fn walled() -> BattleMap {
    open_map().with_city(true, city_wall())
}

fn walker() -> Mover {
    Mover::walker()
}

fn flier() -> Mover {
    Mover {
        flying: true,
        through_walls: true,
        ..Mover::default()
    }
}

fn corners() -> (i32, i32, i32, i32) {
    let (x0, y0, size) = walled().city_bounds();
    (x0, y0, x0 + size - 1, y0 + size - 1)
}

#[test]
fn a_city_has_wall_sites_round_its_inner_squares() {
    let (x0, y0, x1, y1) = corners();
    let size = x1 - x0 + 1;
    let m = walled();
    assert!(m.is_city() && m.is_walled());
    assert_eq!(m.standing_walls().len() as i32, 4 * (size - 1));
    assert!(
        m.has_wall(m.gate().expect("the map has wall rules")),
        "the gate square has a wall section too"
    );
    assert!(!m.has_wall((x0 + 2, y0 + 2)), "the inside has none");
    assert!(
        m.is_wall_corner((x1, y1))
            && !m.is_wall_corner((x1, m.gate().expect("the map has wall rules").1))
    );
    assert!(m.in_city_area((x0, y0)) && !m.in_city_area((x0 - 1, y0)));
    let open = open_map().with_city(false, city_wall());
    assert!(open.is_city() && !open.is_walled());
    assert!(open.standing_walls().is_empty());
    assert!(!open_map().is_city());
}

#[test]
fn a_standing_wall_section_is_entered_as_the_battle_rules_say() {
    let rule = f4x_def::testdir::shipped().rules.battle.city_wall;
    let teleporter = Mover {
        through_walls: true,
        ..Mover::default()
    };
    let mut m = open_map().with_city(true, rule);
    let sections: Vec<Pos> = m
        .standing_walls()
        .into_iter()
        .filter(|&p| !m.is_wall_corner(p))
        .collect();
    assert!(sections.contains(&m.gate().expect("the map has wall rules")) && sections.len() > 1);
    let enters = |m: &BattleMap, section: Pos, mover: Mover| {
        let from = (-1..=1)
            .flat_map(|dy| (-1..=1).map(move |dx| (section.0 + dx, section.1 + dy)))
            .find(|&p| BattleMap::in_bounds(p) && !m.in_city_area(p))
            .expect("a wall section has a square outside it");
        m.reachable_as(from, HalfInt::from_int(3), mover, &none)
            .contains_key(&section)
    };
    for &section in &sections {
        let walkers_may = if section == m.gate().expect("the map has wall rules") {
            rule.gate_enterable
        } else {
            rule.section_enterable
        };
        let passers_may = rule.passers_cross || walkers_may;
        assert_eq!(
            enters(&m, section, walker()),
            walkers_may,
            "{section:?} on foot"
        );
        assert_eq!(
            enters(&m, section, flier()),
            passers_may,
            "{section:?} flying"
        );
        assert_eq!(
            enters(&m, section, teleporter),
            passers_may,
            "{section:?} teleporting"
        );
    }
    for &section in &sections {
        m.break_wall(section);
        assert!(
            enters(&m, section, walker()),
            "a broken section {section:?}"
        );
    }
}

#[test]
fn a_broken_wall_can_be_walked_over() {
    let (x0, y0, x1, _) = corners();
    let size = x1 - x0 + 1;
    let mut m = walled();
    assert!(!m.is_breached());
    let (to, from) = (
        (x0, m.gate().expect("the map has wall rules").1 - 1),
        (x0 - 1, m.gate().expect("the map has wall rules").1 - 1),
    );
    assert!(!m
        .reachable_as(from, HalfInt::from_int(2), walker(), &none)
        .contains_key(&to));
    m.break_wall(to);
    assert!(m.is_breached());
    assert!(m
        .reachable_as(from, HalfInt::from_int(2), walker(), &none)
        .contains_key(&to));
    m.break_wall((x0 + 2, y0 + 2));
    assert_eq!(m.wall((x0 + 2, y0 + 2)), Wall::None);
    assert_eq!(m.standing_walls().len() as i32, 4 * (size - 1) - 1);
}

#[test]
fn a_standing_tower_is_entered_as_the_battle_rules_say() {
    let rule = f4x_def::testdir::shipped().rules.battle.city_wall;
    let teleporter = Mover {
        through_walls: true,
        ..Mover::default()
    };
    let enters = |m: &BattleMap, tower: Pos, mover: Mover| {
        let from = (-1..=1)
            .flat_map(|dy| (-1..=1).map(move |dx| (tower.0 + dx, tower.1 + dy)))
            .find(|&p| p != tower && BattleMap::in_bounds(p) && !m.has_wall(p))
            .expect("a tower has a free square beside it");
        m.reachable_as(from, HalfInt::from_int(3), mover, &none)
            .contains_key(&tower)
    };
    let mut m = open_map().with_city(true, rule);
    let towers = m.towers();
    assert!(!towers.is_empty(), "a walled city has towers");
    for &tower in &towers {
        for mover in [walker(), flier(), teleporter] {
            assert_eq!(
                enters(&m, tower, mover),
                rule.tower_enterable || (mover.flying && rule.flyers_over_towers),
                "{tower:?} {mover:?}"
            );
        }
    }
    for &tower in &towers {
        m.break_wall(tower);
        assert!(enters(&m, tower, walker()), "a broken tower {tower:?}");
    }
}

fn path_to(reach: &Squares<(HalfInt, Pos)>, from: Pos, to: Pos) -> Vec<Pos> {
    let mut path = vec![to];
    while *path.last().expect("not empty") != from {
        path.push(
            reach
                .get(path.last().expect("not empty"))
                .expect("reached")
                .1,
        );
    }
    path
}

#[test]
fn a_unit_inside_the_unbroken_walls_leaves_only_through_a_gate() {
    let mut m = walled();
    let squares = || (0..GRID_H).flat_map(|y| (0..GRID_W).map(move |x| (x, y)));
    let inside = squares()
        .find(|&p| m.in_city_area(p) && !m.is_wall_site(p))
        .expect("a city has an inside");
    let on_wall = squares()
        .find(|&p| m.has_wall(p) && !m.is_gate(p) && !m.is_wall_corner(p))
        .expect("a wall has sections");
    let far = HalfInt::from_int(40);
    for from in [inside, on_wall] {
        let reach = m.reachable_as(from, far, walker(), &none);
        let outside: Vec<Pos> = reach.keys().filter(|&p| !m.in_city_area(p)).collect();
        assert!(!outside.is_empty(), "from {from:?} the way out is found");
        for out in outside {
            assert!(
                path_to(&reach, from, out).iter().any(|&p| m.is_gate(p)),
                "from {from:?} to {out:?} not through a gate: {:?}",
                path_to(&reach, from, out)
            );
        }
    }
    let gate = m.gate().expect("the map has wall rules");
    let gate_exit = (gate.0 - 1, gate.1);
    let reach_all = m.reachable_as(inside, far, walker(), &none);
    for corner in squares().filter(|&p| m.has_wall(p) && m.is_wall_corner(p)) {
        for (dx, dy) in [(-1, -1), (1, -1), (-1, 1), (1, 1)] {
            let beside = (corner.0 + dx, corner.1 + dy);
            assert!(
                m.in_city_area(beside) || beside == gate_exit || !reach_all.contains_key(&beside),
                "{beside:?} beside the standing corner {corner:?} is reached from inside"
            );
        }
    }
    let reach = m.reachable_as(inside, far, walker(), &none);
    for wall in squares().filter(|&p| m.has_wall(p) && !m.is_gate(p)) {
        for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let beside = (wall.0 + dx, wall.1 + dy);
            assert!(
                m.in_city_area(beside) || !reach.contains_key(&beside),
                "{beside:?} beside the standing wall {wall:?} is reached from inside"
            );
        }
    }
    let gates_blocked = |p: Pos| m.is_gate(p);
    let reach = m.reachable_as(inside, far, walker(), &gates_blocked);
    assert!(reach.keys().all(|p| m.in_city_area(p)), "walled in");
    m.break_wall(on_wall);
    let gates_blocked = |p: Pos| m.is_gate(p);
    let reach = m.reachable_as(inside, far, walker(), &gates_blocked);
    assert!(
        reach.keys().any(|p| !m.in_city_area(p)),
        "out through the breach"
    );
}

#[test]
fn ships_sail_the_ocean_swimmers_take_either_way_and_walkers_stay_ashore() {
    let ocean = BattleMap::generate(None, movement(), &mut Pcg64Mcg::seed_from_u64(1));
    let ship = Mover {
        sails: true,
        ..Mover::default()
    };
    let swimmer = Mover {
        swims: true,
        ..Mover::default()
    };
    let cell = (10, 10);
    assert_eq!(ocean.enter_cost_as(cell, ship), Some(movement().sail));
    assert_eq!(ocean.enter_cost_as(cell, swimmer), Some(movement().sail));
    assert_eq!(ocean.enter_cost_as(cell, walker()), None);
    assert_eq!(ocean.enter_cost_as(cell, flier()), Some(movement().flying));
    assert_eq!(
        ocean.enter_cost_as((20, 0), flier()),
        Some(movement().flying)
    );
    let land = BattleMap::generate(
        Some(TerrainClass::Grassland),
        movement(),
        &mut Pcg64Mcg::seed_from_u64(1),
    );
    assert_eq!(land.enter_cost_as(cell, ship), None);
    assert!(land.enter_cost_as(cell, swimmer).is_some());
    let reach = ocean.reachable_as((14, 10), HalfInt::from_int(10), ship, &|_| false);
    assert!(reach.len() > 30);
    assert!(
        ocean
            .reachable_as((14, 10), HalfInt::from_int(10), walker(), &|_| false)
            .len()
            == 1
    );
}

#[test]
fn a_node_square_is_fought_on_the_ground_of_its_kind() {
    assert_eq!(set_of(Some(TerrainClass::NatureNode)), Set::Forest);
    assert_eq!(set_of(Some(TerrainClass::ChaosNode)), Set::Mountains);
    assert_eq!(set_of(Some(TerrainClass::SorceryNode)), Set::Plains);
}

fn sea_with_two_decks() -> (BattleMap, Vec<Pos>, Vec<Pos>) {
    let decks = layout::ship_decks(&[(3, 7)], &[(3, 7)]);
    let (a, d) = (
        decks.attackers[0].clone().expect("clone succeeds"),
        decks.defenders[0].clone().expect("clone succeeds"),
    );
    let mut spec = Spec::open(Set::Water, movement());
    spec.ship_decks = a.iter().chain(&d).map(|&(x, y)| (20 - x, y)).collect();
    let mut rng = Pcg64Mcg::seed_from_u64(1);
    (
        BattleMap::from_layout(layout::generate(&spec, &mut rng)),
        a,
        d,
    )
}

#[test]
fn a_walker_jumps_the_water_between_two_decks_at_the_jump_cost() -> TestResult {
    let (m, a, d) = sea_with_two_decks();
    let (from, to) = a
        .iter()
        .flat_map(|&p| d.iter().map(move |&q| (p, q)))
        .find(|&(p, q)| {
            distance(p, q) == 2 && (p.0 - q.0).abs() != 1 && (p.1 - q.1).abs() != 1
                || (distance(p, q) == 2 && (p.0 - q.0).abs() == 2 && p.1 == q.1)
        })
        .ok_or("find is missing")?;
    assert!(m.is_ship_deck(from) && m.is_ship_deck(to));
    let gap = ((from.0 + to.0) / 2, (from.1 + to.1) / 2);
    assert_eq!(m.enter_cost(gap, false), None);
    let reach = m.reachable_as(from, movement().jump, Mover::default(), &none);
    assert_eq!(reach.get(&to).map(|c| c.0), Some(movement().jump));
    assert!(m
        .reachable_as(from, HalfInt::from_raw(1), Mover::default(), &none)
        .contains_key(&to));
    assert!(!m
        .reachable_as(from, HalfInt::from_int(0), Mover::default(), &none)
        .contains_key(&to));
    assert!(!reach.contains_key(&gap));
    let ship = Mover {
        sails: true,
        ..Mover::default()
    };
    assert!(!m
        .reachable_as(from, HalfInt::from_int(2), ship, &none)
        .contains_key(&to));
    assert!(m
        .reachable_as(from, HalfInt::from_int(2), flier(), &none)
        .contains_key(&gap));
    Ok(())
}

#[test]
fn every_square_of_an_ocean_map_is_open_to_ships_and_to_nobody_on_foot() {
    for seed in 0..5 {
        let m = BattleMap::generate(None, movement(), &mut Pcg64Mcg::seed_from_u64(seed));
        let ship = Mover {
            sails: true,
            ..Mover::default()
        };
        for y in 0..GRID_H {
            for x in 0..GRID_W {
                let sails = m.enter_cost_as((x, y), ship);
                let walks = m.enter_cost_as((x, y), walker());
                if m.get((x, y)) == Some(Cell::Void) {
                    continue;
                }
                assert!(sails.is_some(), "({x},{y}) seed {seed} is shut to ships");
                assert!(walks.is_none(), "({x},{y}) seed {seed} can be walked");
            }
        }
    }
}

#[test]
fn a_field_gets_the_trees_and_rocks_its_terrain_asks_for() {
    for (class, trees, rocks) in [
        (TerrainClass::Grassland, 10.5, 2.0),
        (TerrainClass::Forest, 45.5, 4.5),
        (TerrainClass::Mountains, 20.5, 6.5),
    ] {
        let (mut t, mut r) = (0.0, 0.0);
        for seed in 0..300 {
            let m =
                BattleMap::generate(Some(class), movement(), &mut Pcg64Mcg::seed_from_u64(seed));
            let look = m.look().expect("a generated map has a look");
            let in_band = |p: &&layout::Prop| layout::in_band(p.cell.0, p.cell.1);
            t += look.trees.iter().filter(in_band).count() as f32 / 300.0;
            r += look.rocks.iter().filter(in_band).count() as f32 / 300.0;
        }
        assert!(
            t > trees * 0.8 && t <= trees + 0.5,
            "{class:?}: {t} trees of {trees}"
        );
        assert!((r - rocks).abs() < 0.8, "{class:?}: {r} rocks of {rocks}");
    }
}

fn decks_around(centre: Pos, more: &[Pos]) -> (BattleMap, Vec<Pos>) {
    let around: Vec<Pos> = (-1..=1)
        .flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)))
        .filter(|&d| d != (0, 0))
        .map(|(dx, dy)| (centre.0 + 2 * dx, centre.1 + 2 * dy))
        .collect();
    let mut spec = Spec::open(Set::Water, movement());
    spec.ship_decks = std::iter::once(centre)
        .chain(around.iter().copied())
        .chain(more.iter().copied())
        .map(|(x, y)| (20 - x, y))
        .collect();
    let mut rng = Pcg64Mcg::seed_from_u64(1);
    (
        BattleMap::from_layout(layout::generate(&spec, &mut rng)),
        around,
    )
}

#[test]
fn a_walker_jumps_to_a_deck_two_squares_off_in_every_direction_and_back() {
    let centre: Pos = (10, 10);
    let (m, around) = decks_around(centre, &[]);
    let jump = movement().jump;
    let walker = Mover::default();
    let out = m.reachable_as(centre, jump, walker, &none);
    for &far in &around {
        assert!(m.is_ship_deck(far), "{far:?} is a deck");
        let gap = ((centre.0 + far.0) / 2, (centre.1 + far.1) / 2);
        assert_eq!(m.enter_cost(gap, false), None, "{gap:?} is water");
        assert_eq!(out.get(&far).map(|c| c.0), Some(jump), "out to {far:?}");
        assert!(!out.contains_key(&gap));
        let back = m.reachable_as(far, jump, walker, &none);
        assert_eq!(
            back.get(&centre).map(|c| c.0),
            Some(jump),
            "back from {far:?}"
        );
    }
    let between = (centre.0 + 1, centre.1 + 1);
    let (m, around) = decks_around(centre, &[between]);
    let plenty = HalfInt::from_int(10);
    let out = m.reachable_as(centre, plenty, walker, &none);
    let over = (centre.0 + 2, centre.1 + 2);
    let walk = out
        .get(&between)
        .map(|c| c.0)
        .expect("the deck between is reached");
    let step = m.enter_cost(over, false).expect("a deck") + movement().diagonal_extra;
    assert_eq!(
        out.get(&over).map(|c| (c.0, c.1)),
        Some((walk + step, between))
    );
    for &far in around.iter().filter(|&&p| p != over) {
        assert_eq!(
            out.get(&far).map(|c| (c.0, c.1)),
            Some((jump, centre)),
            "{far:?}"
        );
    }
}

#[test]
fn the_ground_of_a_city_is_turned_by_the_buildings_that_say_so() {
    use f4x_def::rules::{GroundKind, GroundShape};
    let content = f4x_def::testdir::shipped_base();
    let wall = content.rules.battle.city_wall;
    let flying = Mover {
        flying: true,
        through_walls: true,
        ..Mover::default()
    };
    let ghost = Mover {
        swims: true,
        passes_rock: true,
        through_walls: true,
        ignores_mud: true,
        ..Mover::default()
    };
    let swimmer = Mover {
        swims: true,
        ..Mover::default()
    };
    let (mut rings, mut insides) = (0, 0);
    for (_, def) in content.rules.buildings.iter() {
        if def.ground.is_empty() {
            continue;
        }
        let mut map = open_map().with_city(true, wall);
        map.lay_city_ground(&def.ground);
        let (x0, y0, size) = map.city_bounds();
        let (x1, y1) = (x0 + size - 1, y0 + size - 1);
        let gate = map.gate().expect("a city has a gate");
        for (k, g) in def.ground.iter().enumerate() {
            let shut = |p: Pos| match g.kind {
                GroundKind::Cliff => map.is_cliff(p),
                GroundKind::Water => map.is_flooded(p),
            };
            let walk = |p: Pos| map.enter_cost_as(p, walker());
            match &g.shape {
                GroundShape::Ring { gaps, .. } => {
                    rings += 1;
                    let ring: Vec<Pos> = (y0 - 1..=y1 + 1)
                        .flat_map(|y| (x0 - 1..=x1 + 1).map(move |x| (x, y)))
                        .filter(|&(x, y)| x == x0 - 1 || x == x1 + 1 || y == y0 - 1 || y == y1 + 1)
                        .collect();
                    let open: Vec<&Pos> = ring.iter().filter(|&&p| !shut(p)).collect();
                    assert_eq!(open.len(), gaps.len(), "{} ring {k}", def.id);
                    let outside_gate = if gate.0 == x0 {
                        (x0 - 1, gate.1)
                    } else {
                        (x1 + 1, gate.1)
                    };
                    assert!(
                        open.contains(&&outside_gate),
                        "{}: the gate has its gap",
                        def.id
                    );
                    for &p in &ring {
                        if shut(p) {
                            assert_eq!(walk(p), None, "{} {p:?}", def.id);
                            // A cliff is as steep as a mountain.
                            assert_eq!(
                                map.enter_cost_as(p, flying).is_some(),
                                g.kind == GroundKind::Water,
                                "{} {p:?}",
                                def.id
                            );
                            assert!(map.enter_cost_as(p, ghost).is_some(), "{} {p:?}", def.id);
                            assert_eq!(
                                map.enter_cost_as(p, swimmer).is_some(),
                                g.kind == GroundKind::Water,
                                "{} {p:?}",
                                def.id
                            );
                        } else {
                            assert!(walk(p).is_some(), "{} {p:?} is a gap", def.id);
                        }
                    }
                }
                GroundShape::Inside => {
                    insides += 1;
                    for p in map.city_squares() {
                        assert_eq!(shut(p), p != STRUCTURE, "{} {p:?}", def.id);
                        if shut(p) {
                            assert_eq!(walk(p), None, "{} {p:?}", def.id);
                            assert!(map.enter_cost_as(p, swimmer).is_some(), "{} {p:?}", def.id);
                        }
                    }
                }
            }
        }
    }
    assert!(rings > 0 && insides > 0, "the content turns some ground");
}

#[test]
fn the_rings_of_a_city_lie_one_outside_the_other() {
    let content = f4x_def::testdir::shipped_base();
    let all: Vec<_> = content
        .rules
        .buildings
        .iter()
        .flat_map(|(_, d)| d.ground.clone())
        .filter(|g| matches!(g.shape, f4x_def::rules::GroundShape::Ring { .. }))
        .collect();
    assert!(all.len() > 1, "the content has more than one ring");
    let mut map = open_map().with_city(true, content.rules.battle.city_wall);
    map.lay_city_ground(&all);
    let (x0, y0, size) = map.city_bounds();
    let gate = map.gate().expect("a gate");
    let squares = |out: i32| {
        (y0 - out..y0 + size + out)
            .flat_map(move |y| (x0 - out..x0 + size + out).map(move |x| (x, y)))
            .filter(move |&(x, y)| {
                x == x0 - out
                    || x == x0 + size - 1 + out
                    || y == y0 - out
                    || y == y0 + size - 1 + out
            })
            .filter(|&p| !map.is_playable(p) || map.enter_cost_as(p, walker()).is_none())
            .count()
    };
    for out in 1..=all.len() as i32 {
        assert!(squares(out) > 0, "ring {out} is laid");
    }
    assert_eq!(squares(all.len() as i32 + 1), 0, "no ring beyond them");
    let line = (1..=all.len() as i32).map(|out| (gate.0 - out, gate.1));
    for p in line {
        assert!(
            map.enter_cost_as(p, walker()).is_some(),
            "{p:?} on the way in"
        );
    }
}
