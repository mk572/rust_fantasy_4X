//! Class 9: the field (`docs/combat.md` sections 3 and 7). The deployment squares of every field are
//! open ground and as many as a side may bring; a walker from either side can reach the other's; the
//! squares a unit can reach are those its moves pay for, step by step (a diagonal its extra, mud all
//! that is left, the last step on any move left), and no more or fewer; a teleporter goes to every
//! free square; the towers of a wall are shut to everyone, at a Flying Fortress too.
//! (The same draws as the original's generator: `c12_drift` pins the fields.)

use std::collections::HashMap;

use f4x_battle::battle::Battle;
use f4x_battle::map::{
    cg_of, city_deployment, deployment, distance, layout, BattleMap, Mover, Pos, GRID_H, GRID_W,
};
use f4x_battle::testutil::{random_play, Case, Ground, StubWorld};
use f4x_def::half_int::HalfInt;

use crate::support::{cut, matrix, play_limit, seeds};

fn deployment_of(b: &Battle, ground: Ground, attacker: bool) -> Vec<Pos> {
    let rules = &b.content.rules.battle.deployment;
    let fortress = matches!(ground, Ground::City { fortress: true, .. });
    if ground.is_city() {
        let wall = &b.content.rules.battle.city_wall;
        city_deployment(rules, wall, attacker, b.max_side, fortress)
    } else {
        deployment(rules, attacker, b.max_side)
    }
}

#[test]
fn every_field_gives_each_side_its_full_count_of_open_squares_and_the_sides_can_meet() {
    let mut wrong = Vec::new();
    for ground in Ground::all() {
        if matches!(
            ground,
            Ground::Sea | Ground::Islands | Ground::Terrain(layout::Set::Water)
        ) {
            continue;
        }
        for seed in seeds() {
            let (b, _) = Case::new(&[], &[], seed).on(ground).build();
            let sides = [
                deployment_of(&b, ground, true),
                deployment_of(&b, ground, false),
            ];
            for (k, cells) in sides.iter().enumerate() {
                if cells.len() != b.max_side {
                    wrong.push(format!(
                        "{ground:?} seed {seed}: side {k} has {} squares",
                        cells.len()
                    ));
                }
                for &c in cells {
                    if b.map.enter_cost(c, false).is_none() || b.map.is_shut_tower(c) {
                        wrong.push(format!("{ground:?} seed {seed}: side {k}'s {c:?} is shut"));
                    }
                }
            }
            // A Flying Fortress is shut to walkers: that is its rule.
            if matches!(ground, Ground::City { flying: true, .. }) {
                continue;
            }
            for &from in &sides[0] {
                let reach =
                    b.map
                        .reachable_as(from, HalfInt::from_int(1000), Mover::walker(), &|_| false);
                for &to in &sides[1] {
                    // A unit on a standing wall section is met from beside it.
                    let beside = b.map.has_wall(to) && reach.keys().any(|&p| distance(p, to) == 1);
                    if !reach.contains_key(&to) && !beside {
                        wrong.push(format!(
                            "{ground:?} seed {seed}: a walker on {from:?} cannot reach {to:?}"
                        ));
                    }
                }
            }
        }
    }
    wrong.truncate(30);
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// What is wrong with the squares unit `id` of `b` can reach.
fn reach_problems(b: &Battle, id: usize) -> Vec<String> {
    let mut out = Vec::new();
    let u = &b.units[id];
    let listed = b.reachable(id);
    if u.moves_instantly() {
        if u.moves_left <= HalfInt::ZERO {
            if !listed.is_empty() {
                out.push(format!(
                    "teleporter {id} with no move left lists {} squares",
                    listed.len()
                ));
            }
            return out;
        }
        let mut free = b.free_squares();
        free.retain(|&p| p != u.cell);
        let cost = b.map.movement().teleport;
        let want: HashMap<Pos, HalfInt> = free.into_iter().map(|p| (p, cost)).collect();
        if listed != want {
            out.push(format!(
                "teleporter {id}: {} squares listed, {} free",
                listed.len(),
                want.len()
            ));
        }
        return out;
    }
    let mover = u.mover();
    let points = u.moves_left;
    let moves = *b.map.movement();
    let occupied = |p: Pos| b.is_occupied(p);
    let search = b.map.reachable_as(u.cell, points, mover, &occupied);
    let cost_of = |p: Pos| {
        if p == u.cell {
            Some(HalfInt::ZERO)
        } else {
            search.get(&p).map(|c| c.0)
        }
    };
    // The cost of one step from `q` to `p`: what `p` costs to enter, a diagonal's extra, or mud's
    // all; a jump between decks.
    let step = |q: Pos, p: Pos| -> Option<HalfInt> {
        if distance(q, p) == 2 {
            return Some(moves.jump);
        }
        let enter = b.map.enter_cost_as(p, mover)?;
        if b.map.is_mud(p) && !mover.flying && !mover.ignores_mud {
            return Some(moves.mud);
        }
        let diagonal = q.0 != p.0 && q.1 != p.1;
        Some(
            enter
                + if diagonal {
                    moves.diagonal_extra
                } else {
                    HalfInt::ZERO
                },
        )
    };
    for (&p, &(cost, from)) in &search {
        if p == u.cell {
            continue;
        }
        let Some(before) = cost_of(from) else {
            out.push(format!(
                "unit {id}: {p:?} reached from {from:?}, which is not reached"
            ));
            continue;
        };
        if before >= points {
            out.push(format!(
                "unit {id}: a step to {p:?} from {from:?} with no move left"
            ));
        }
        if occupied(p) {
            out.push(format!("unit {id}: {p:?} is occupied"));
        }
        let jump = distance(from, p) == 2 && b.map.is_ship_deck(from) && b.map.is_ship_deck(p);
        if distance(from, p) != 1 && !jump {
            out.push(format!("unit {id}: {from:?} to {p:?} is no step"));
        }
        match step(from, p) {
            Some(s) if before + s == cost => {}
            s => out.push(format!(
                "unit {id}: {from:?} ({before}) to {p:?} costs {cost}, a step {s:?}"
            )),
        }
        if listed.get(&p) != Some(&cost) {
            out.push(format!(
                "unit {id}: {p:?} at {cost} is not in the battle's list"
            ));
        }
    }
    if listed.len() != search.len().saturating_sub(1) {
        out.push(format!(
            "unit {id}: the battle lists {} squares, the search {}",
            listed.len(),
            search.len()
        ));
    }
    // None missing, where no wall decides: every free neighbour of a square with moves left.
    if !b.map.is_city() {
        let mut from: Vec<(Pos, HalfInt)> = search.iter().map(|(&p, &(c, _))| (p, c)).collect();
        from.push((u.cell, HalfInt::ZERO));
        for (q, c) in from {
            if c >= points {
                continue;
            }
            for dy in -1..=1 {
                for dx in -1..=1 {
                    let p = (q.0 + dx, q.1 + dy);
                    if p == q || p == u.cell || occupied(p) || !BattleMap::in_bounds(p) {
                        continue;
                    }
                    if let Some(s) = step(q, p) {
                        if search.get(&p).is_none_or(|&(have, _)| have > c + s) {
                            out.push(format!("unit {id}: {p:?} is missing or dear from {q:?}"));
                        }
                    }
                }
            }
        }
    }
    out
}

#[test]
fn every_unit_reaches_the_squares_its_moves_pay_for_on_the_fields_of_the_matrix() {
    let mut wrong = Vec::new();
    for case in cut(matrix()).into_iter().step_by(2) {
        let (mut b, _) = case.build();
        let world = StubWorld::sourced(&b);
        let mut check = |b: &Battle| {
            for u in b.active_units(b.active) {
                for p in reach_problems(b, u.id) {
                    if wrong.len() < 30 {
                        wrong.push(format!("{}: {p}", case.describe()));
                    }
                }
            }
        };
        check(&b);
        let limit = play_limit(&b);
        let mut n = 0;
        random_play(&mut b, &world, case.seed ^ 0x9, limit, |_, _, after| {
            n += 1;
            if n % 4 == 0 {
                check(after);
            }
        });
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_towers_of_a_wall_are_shut_to_every_unit_at_a_flying_fortress_too() {
    for (fortress, flying) in [(false, false), (true, false), (false, true)] {
        let ground = Ground::City {
            walled: true,
            fortress,
            flying,
        };
        let (b, _) = Case::new(
            &[196 /* sky_drake */, 104 /* high_men_spearmen */],
            &[
                104, /* high_men_spearmen */
                196, /* sky_drake */
                189, /* great_wyrm */
            ],
            1,
        )
        .on(ground)
        .build();
        let towers = b.map.towers();
        assert!(!towers.is_empty(), "{ground:?} has towers");
        for side in [f4x_battle::Side::Attacker, f4x_battle::Side::Defender] {
            for u in b.active_units(side) {
                // Moves enough to cross the field.
                let reach = b
                    .map
                    .reachable_as(u.cell, HalfInt::from_int(100), u.mover(), &|_| false);
                for t in &towers {
                    assert!(
                        !reach.contains_key(t),
                        "{ground:?}: unit {} reaches the tower {t:?}",
                        u.id
                    );
                }
            }
        }
        for t in &towers {
            assert!(!b.free_squares().contains(t));
        }
    }
}

#[test]
fn the_playable_squares_are_the_original_band_or_the_whole_field_as_the_setting_says() {
    for ground in Ground::all() {
        for original in [true, false] {
            for seed in seeds() {
                let mut case = Case::new(&[], &[], seed).on(ground);
                case.settings.original_battlefield = original;
                let map = case.build().0.map;
                let mut wrong = Vec::new();
                for y in 0..GRID_H {
                    for x in 0..GRID_W {
                        let (cgx, cgy) = cg_of((x, y));
                        // The square of a node's or a fortress's structure is shut always.
                        let structure = (cgx, cgy) == layout::STRUCTURE
                            && matches!(
                                ground,
                                Ground::Node(_) | Ground::City { fortress: true, .. }
                            );
                        let shut_by_band =
                            original && ground != Ground::Open && !layout::in_band(cgx, cgy);
                        let want = !structure && !shut_by_band;
                        if map.is_playable((x, y)) != want {
                            wrong.push((x, y));
                        }
                    }
                }
                assert!(
                    wrong.is_empty(),
                    "{ground:?} seed {seed}, original field {original}: wrong at {wrong:?}"
                );
                assert!(!BattleMap::in_bounds((GRID_W, 0)) && !BattleMap::in_bounds((0, -1)));
            }
        }
    }
}
