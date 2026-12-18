//! Class 13: behaviour, one rule and its outcome (`docs/f4x-battle-test-design.md`), from the old
//! suite's `tests/it/wall.rs` without the tests classes 1 to 12 replace (the table in the design), on `testutil`.
//!
//! The walls and the enchantments of a city in a battle on real units of the shipped content: wall
//! crushers, the wall of fire and of darkness, a flying fortress, and what the walls do to damage
//! and defence.
//!
//! Tests: this is the test file; the units come from `f4x_battle::testutil`.

use f4x_battle::battle::{Battle, BattleCommand, BattleError, BattleEvent};
use f4x_battle::map;
use f4x_battle::map::{BattleMap, Pos};
use f4x_battle::testutil::*;
use f4x_battle::Side;
use f4x_def::half_int::HalfInt;
use f4x_def::testdir::TestResult;

/// Squares round one section of a city's wall, asked from the map: a wall section that is neither a
/// tower nor the gate, the square outside it, the squares behind it (inside the city area) and a
/// square far outside, in line. Nothing here knows where the city stands or how big it is.
struct WallSpot {
    wall: Pos,
    outside: Pos,
    behind: Pos,
    deeper: Pos,
    two_out: Pos,
    distant: Pos,
}

/// A battle of the real game at a city, walled or not: `ours` attack, `theirs` defend.
fn siege(ours: &[(u16, Pos)], theirs: &[(u16, Pos)], walled: bool, seed: u64) -> Battle {
    let mut b = battle_of(ours, theirs, seed);
    b.map = open_map().with_city(walled, b.content.rules.battle.city_wall);
    b.note_invisibility();
    b
}

fn wall_spot() -> WallSpot {
    let m = open_map().with_city(true, f4x_def::testdir::shipped().rules.battle.city_wall);
    let wall = (0..map::GRID_H)
        .flat_map(|y| (0..map::GRID_W).map(move |x| (x, y)))
        .find(|&p| m.is_wall_site(p) && !m.is_wall_corner(p) && !m.is_gate(p))
        .expect("a wall has a plain section");
    let (outside, dir) = [(-1, 0), (1, 0), (0, -1), (0, 1)]
        .into_iter()
        .map(|d| ((wall.0 + d.0, wall.1 + d.1), d))
        .find(|&(p, _)| !m.in_city_area(p))
        .expect("a section has an outside");
    let step = |n: i32| (wall.0 - n * dir.0, wall.1 - n * dir.1);
    let spot = WallSpot {
        wall,
        outside,
        behind: step(1),
        deeper: step(2),
        two_out: step(-2),
        distant: step(-4),
    };
    for p in [spot.behind, spot.deeper] {
        assert!(m.in_city_area(p) && !m.has_wall(p), "{p:?} is inside");
    }
    assert!(BattleMap::in_bounds(spot.distant) && !m.in_city_area(spot.distant));
    spot
}

/// Whether `count` successes in `tries` fit a chance of `percent`, give or take five standard deviations.
fn fits_percent(count: i32, tries: i32, percent: u32) -> bool {
    let p = f64::from(percent) / 100.0;
    let n = f64::from(tries);
    (f64::from(count) - n * p).abs() <= 5.0 * (n * p * (1.0 - p)).sqrt()
}

fn city_map() -> BattleMap {
    open_map().with_city(false, f4x_def::testdir::shipped().rules.battle.city_wall)
}

/// A battle of the real game at an open city, `ours` against `theirs`.
fn city_battle(ours: &[(u16, Pos)], theirs: &[(u16, Pos)]) -> Battle {
    let mut b = battle_of(ours, theirs, 5);
    b.map = city_map();
    b
}

#[test]
fn a_wall_crusher_brings_a_wall_down_as_often_as_the_rules_say_in_melee() -> TestResult {
    let (spot, chance) = (wall_spot(), rules().city_wall.crush_melee_percent);
    let mut fell = 0;
    for seed in 0..400 {
        let mut b = siege(
            &[(153 /* troll_war_mammoths */, spot.outside)],
            &[(104 /* high_men_spearmen */, spot.deeper)],
            true,
            seed,
        );
        let events = b
            .apply(BattleCommand::AttackWall {
                unit: 0,
                cell: spot.wall,
            })
            .map_err(|e| format!("{e:?}"))?;
        let BattleEvent::WallAttacked { destroyed, .. } = events[0] else {
            panic!("{events:?}")
        };
        assert_eq!(destroyed, !b.map.has_wall(spot.wall));
        fell += i32::from(destroyed);
        // The blow costs half the allowance, as a blow on a unit does.
        let me = b.unit(0).ok_or("unit is missing")?;
        assert!(!me.attacked);
        assert_eq!(me.moves_left, me.moves - me.moves.half());
    }
    assert!(
        fits_percent(fell, 400, chance),
        "{fell} of 400 at {chance}%"
    );
    Ok(())
}

#[test]
fn shooting_a_wall_brings_it_down_as_often_as_the_rules_say_and_costs_a_shot() -> TestResult {
    let (spot, chance) = (wall_spot(), rules().city_wall.crush_ranged_percent);
    let mut fell = 0;
    for seed in 0..400 {
        let mut b = siege(
            &[(37 /* catapult */, spot.distant)],
            &[(104 /* high_men_spearmen */, spot.deeper)],
            true,
            seed,
        );
        let shots = b.units[0].ammo;
        b.apply(BattleCommand::ShootWall {
            unit: 0,
            cell: spot.wall,
        })
        .map_err(|e| format!("{e:?}"))?;
        assert_eq!(b.unit(0).ok_or("unit is missing")?.ammo, shots - 1);
        fell += i32::from(!b.map.has_wall(spot.wall));
    }
    assert!(
        fits_percent(fell, 400, chance),
        "{fell} of 400 at {chance}%"
    );
    Ok(())
}

#[test]
fn only_attacking_wall_crushers_may_strike_a_standing_wall() -> TestResult {
    let spot = wall_spot();
    let mut b = siege(
        &[
            (105 /* high_men_swordsmen */, spot.outside),
            (110 /* high_men_engineers */, spot.distant),
        ],
        &[(104 /* high_men_spearmen */, spot.deeper)],
        true,
        1,
    );
    assert_eq!(
        b.apply(BattleCommand::AttackWall {
            unit: 0,
            cell: spot.wall
        }),
        Err(BattleError::NotWallCrusher)
    );
    // Not next to the wall.
    assert_eq!(
        b.apply(BattleCommand::AttackWall {
            unit: 1,
            cell: spot.wall
        }),
        Err(BattleError::NotAdjacent)
    );
    // No wall on the square.
    assert_eq!(
        b.apply(BattleCommand::AttackWall {
            unit: 1,
            cell: spot.distant
        }),
        Err(BattleError::NoWall)
    );
    assert_eq!(
        b.apply(BattleCommand::ShootWall {
            unit: 1,
            cell: spot.wall
        }),
        Err(BattleError::NoRangedAttack)
    );
    // Once the defenders' turn comes, a defending crusher is no wall breaker.
    let mut b2 = siege(
        &[(104 /* high_men_spearmen */, spot.distant)],
        &[(110 /* high_men_engineers */, spot.behind)],
        true,
        1,
    );
    b2.apply(BattleCommand::EndTurn)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        b2.apply(BattleCommand::AttackWall {
            unit: 1,
            cell: spot.wall
        }),
        Err(BattleError::NotWallCrusher)
    );
    // And a city without walls has none to strike.
    let mut open = siege(
        &[(110 /* high_men_engineers */, spot.outside)],
        &[(104 /* high_men_spearmen */, spot.deeper)],
        false,
        1,
    );
    assert_eq!(
        open.apply(BattleCommand::AttackWall {
            unit: 0,
            cell: spot.wall
        }),
        Err(BattleError::NoWall)
    );
    Ok(())
}

/// 1.50 note 476: a wall crusher can strike a wall section with an enemy standing right behind it:
/// the wall has its own target path, not the one of a unit hit.
#[test]
fn a_wall_crusher_strikes_a_wall_with_a_defender_standing_behind_it() -> TestResult {
    let spot = wall_spot();
    let mut b = siege(
        &[(110 /* high_men_engineers */, spot.outside)],
        &[(104 /* high_men_spearmen */, spot.behind)],
        true,
        1,
    );
    let events = b
        .apply(BattleCommand::AttackWall {
            unit: 0,
            cell: spot.wall,
        })
        .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        events.first(),
        Some(BattleEvent::WallAttacked { unit: 0, .. })
    ));
    assert!(
        !events.iter().any(|e| matches!(
            e,
            BattleEvent::Attacked { .. } | BattleEvent::UnitDied { .. }
        )),
        "no unit is hit: {events:?}"
    );
    Ok(())
}

#[test]
fn a_wall_crusher_hitting_a_unit_on_the_wall_may_bring_the_wall_down_too() -> TestResult {
    let (spot, chance) = (wall_spot(), rules().city_wall.crush_melee_percent);
    let mut fell = 0;
    for seed in 0..300 {
        let mut b = siege(
            &[(153 /* troll_war_mammoths */, spot.outside)],
            &[(104 /* high_men_spearmen */, spot.wall)],
            true,
            seed,
        );
        b.apply(BattleCommand::Attack { unit: 0, target: 1 })
            .map_err(|e| format!("{e:?}"))?;
        fell += i32::from(!b.map.has_wall(spot.wall));
    }
    assert!(
        fits_percent(fell, 300, chance),
        "{fell} of 300 at {chance}%"
    );
    Ok(())
}

#[test]
fn walls_lower_the_damage_a_unit_on_them_takes_from_attackers_outside_and_nothing_else(
) -> TestResult {
    let spot = wall_spot();
    // Hit points a defender loses over many fights against swordsmen that stand at `from`.
    let lost = |target: Pos, from: Pos, walled: bool| {
        let mut total = 0;
        for seed in 0..300 {
            let mut b = siege(
                &[(105 /* high_men_swordsmen */, from)],
                &[(79 /* dwarven_hammerhands */, target)],
                walled,
                seed,
            );
            let _ = b.apply(BattleCommand::Attack { unit: 0, target: 1 });
            total += b.unit(1).expect("unit succeeds").max_hit_points()
                - b.unit(1).expect("unit succeeds").hit_points();
        }
        total
    };
    // A defender on the wall, struck from outside: the walls help it by what the rules give.
    let on_wall = lost(spot.wall, spot.outside, true);
    let on_open_ground = lost(spot.wall, spot.outside, false);
    assert_eq!(
        on_wall < on_open_ground,
        rules().wall_defence > 0,
        "{on_wall} vs {on_open_ground}"
    );
    // Struck by an attacker that is inside the city area too, the walls give nothing.
    assert_eq!(
        lost(spot.behind, spot.deeper, true),
        lost(spot.behind, spot.deeper, false)
    );
    Ok(())
}

#[test]
fn the_defence_the_walls_give_follows_the_rules_for_the_wall_and_behind_it() {
    let (spot, rules) = (wall_spot(), rules());
    let (wall, city) = (rules.wall_defence, rules.city_defence);
    // An attacker outside the city area, a target on the wall and one behind it.
    let mut b = siege(
        &[(105 /* high_men_swordsmen */, spot.outside)],
        &[
            (104 /* high_men_spearmen */, spot.wall),
            (104 /* high_men_spearmen */, spot.behind),
        ],
        true,
        1,
    );
    assert_eq!(
        (b.city_defense_bonus(1, 0), b.city_defense_bonus(2, 0)),
        (wall, city)
    );
    b.walls_cover_city = true;
    assert_eq!(
        (b.city_defense_bonus(1, 0), b.city_defense_bonus(2, 0)),
        (wall, wall)
    );
    // Still nothing against an attacker inside, or without walls.
    b.units[0].cell = spot.deeper;
    assert_eq!(b.city_defense_bonus(2, 0), 0);
    let mut open = siege(
        &[(105 /* high_men_swordsmen */, spot.outside)],
        &[(104 /* high_men_spearmen */, spot.behind)],
        false,
        1,
    );
    open.walls_cover_city = true;
    assert_eq!(open.city_defense_bonus(1, 0), 0);
}

#[test]
fn attackers_inside_the_city_hurt_it_each_turn() -> TestResult {
    let spot = wall_spot();
    let mut b = siege(
        &[
            (105 /* high_men_swordsmen */, spot.behind),
            (105, spot.outside),
        ],
        &[(104 /* high_men_spearmen */, spot.deeper)],
        true,
        1,
    );
    // Each new turn of the attackers counts the unit that stands inside (not the one outside).
    b.apply(BattleCommand::EndTurn)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(b.city_damage, 0, "the defenders' turn adds nothing");
    b.apply(BattleCommand::EndTurn)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(b.city_damage, 1);
    for _ in 0..2 {
        b.apply(BattleCommand::EndTurn)
            .map_err(|e| format!("{e:?}"))?;
    }
    assert_eq!(b.city_damage, 2);
    // A battle in the open has no city to hurt.
    let b = battle_of(
        &[(104 /* high_men_spearmen */, (13, 11))],
        &[(104 /* high_men_spearmen */, (15, 11))],
        1,
    );
    assert_eq!(b.city_damage, 0);
    Ok(())
}

#[test]
fn a_wall_of_fire_burns_walkers_that_step_into_the_city_but_not_fliers() -> TestResult {
    let spot = wall_spot();
    let far = (104 /* high_men_spearmen */, spot.distant);
    for (number, burned) in [
        (107 /* high_men_cavalry */, true),
        (103 /* high_elf_pegasai */, false),
    ] {
        let mut b = city_battle(&[(number, spot.two_out)], &[far]);
        let figures = b.units[0].figures;
        b.wall_of_fire = true;
        let events = b
            .apply(BattleCommand::Move {
                unit: 0,
                to: spot.wall,
            })
            .map_err(|e| format!("{e:?}"))?;
        let hurt = events
            .iter()
            .any(|e| matches!(e, BattleEvent::SpellDamaged { unit: 0, .. }));
        assert_eq!(hurt, burned, "unit {number}");
        assert_eq!(
            b.unit(0).ok_or("unit is missing")?.figures < figures,
            burned
        );
    }
    // Walking about outside, or inside once there, costs nothing; so does a city without it.
    let mut b = city_battle(&[(107 /* high_men_cavalry */, spot.behind)], &[far]);
    b.wall_of_fire = true;
    let events = b
        .apply(BattleCommand::Move {
            unit: 0,
            to: spot.deeper,
        })
        .map_err(|e| format!("{e:?}"))?;
    assert!(!events
        .iter()
        .any(|e| matches!(e, BattleEvent::SpellDamaged { .. })));
    let mut b = city_battle(&[(107 /* high_men_cavalry */, spot.two_out)], &[far]);
    let events = b
        .apply(BattleCommand::Move {
            unit: 0,
            to: spot.wall,
        })
        .map_err(|e| format!("{e:?}"))?;
    assert!(!events
        .iter()
        .any(|e| matches!(e, BattleEvent::SpellDamaged { .. })));
    Ok(())
}

#[test]
fn striking_into_a_city_behind_a_wall_of_fire_burns_the_attacker() -> TestResult {
    let spot = wall_spot();
    let mut b = city_battle(
        &[(104 /* high_men_spearmen */, spot.outside)],
        &[(104 /* high_men_spearmen */, spot.wall)],
    );
    b.wall_of_fire = true;
    let events = b
        .apply(BattleCommand::Attack { unit: 0, target: 1 })
        .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        events.first(),
        Some(BattleEvent::SpellDamaged { unit: 0, .. })
    ));
    Ok(())
}

/// The burn may kill the striker before it strikes: when it was its side's last unit, that command
/// ends the battle (`docs/f4x-battle-test-design.md`, "Seen while writing this", 1).
#[test]
fn a_last_attacker_burned_to_death_at_a_wall_of_fire_ends_the_battle_at_once() -> TestResult {
    let spot = wall_spot();
    let mut killed = false;
    for seed in 0..200 {
        let mut b = city_battle(
            &[(104 /* high_men_spearmen */, spot.outside)],
            &[(104 /* high_men_spearmen */, spot.wall)],
        );
        b = reseeded(&b, seed);
        b.units[0].set_hit_points(1);
        b.wall_of_fire = true;
        let events = b
            .apply(BattleCommand::Attack { unit: 0, target: 1 })
            .map_err(|e| format!("{e:?}"))?;
        if b.unit(0).ok_or("unit is missing")?.is_active() {
            continue;
        }
        killed = true;
        assert_eq!(b.winner, Some(Side::Defender), "seed {seed}");
        assert!(
            matches!(
                events.last(),
                Some(BattleEvent::Ended {
                    winner: Side::Defender
                })
            ),
            "seed {seed}: {events:?}"
        );
        break;
    }
    assert!(killed, "no seed let the wall burn the last point away");
    Ok(())
}

#[test]
fn a_wall_of_darkness_stops_shots_into_the_city_unless_the_shooter_sees_through() {
    let spot = wall_spot();
    // Longbowmen shoot into the city; shadow demons (illusion immune) see through the darkness.
    let shoot = |shooter: u16, from: Pos, dark: bool| {
        let mut b = city_battle(
            &[(shooter, from)],
            &[(104 /* high_men_spearmen */, spot.behind)],
        );
        b.wall_of_darkness = dark;
        b.apply(BattleCommand::Shoot { unit: 0, target: 1 })
    };
    let longbowmen = 101;
    assert_eq!(
        shoot(longbowmen, spot.distant, true),
        Err(BattleError::WallOfDarkness)
    );
    assert!(
        shoot(171 /* shadow_demons */, spot.distant, true).is_ok(),
        "illusion immunity sees through"
    );
    assert!(
        shoot(longbowmen, spot.distant, false).is_ok(),
        "no wall, no darkness"
    );
    assert!(
        shoot(longbowmen, spot.deeper, true).is_ok(),
        "shooters inside the city are not stopped"
    );
}

#[test]
fn a_flying_fortress_shuts_the_city_to_walkers_and_its_walkers_in() {
    let map = city_map().with_flying_fortress();
    let mut b = battle_of(
        &[
            (107 /* high_men_cavalry */, (10, 11)),
            (103 /* high_elf_pegasai */, (10, 12)),
        ],
        &[(107 /* high_men_cavalry */, (13, 11)), (103, (13, 12))],
        5,
    );
    b.map = map.clone();
    for u in &mut b.units {
        u.force_moves(HalfInt::from_int(10));
        u.refill_moves();
    }
    let area = |reach: &std::collections::HashMap<Pos, HalfInt>| {
        reach.keys().any(|&p| b.map.in_city_area(p))
    };
    let ring = |reach: &std::collections::HashMap<Pos, HalfInt>| {
        reach.keys().any(|&p| b.map.in_city_surround(p))
    };
    // A walker outside reaches the ring but not the city; a flier gets in.
    let (out, fly) = (b.reachable(0), b.reachable(1));
    assert!(ring(&out) && !area(&out));
    assert!(area(&fly));
    // A walker inside is kept in: it never reaches the ring; a flier inside gets out.
    let (inn, fly_in) = (b.reachable(2), b.reachable(3));
    assert!(area(&inn) && !ring(&inn));
    assert!(ring(&fly_in));
    assert!(map.is_flying_fortress());
}

/// A walker sent from two squares out onto the wall section, through a Wall of Fire, with `left`
/// hit points: where it stands after, the events, and whether it lived.
fn walk_into_fire(left: Option<i32>, seed: u64) -> (Battle, Vec<BattleEvent>, WallSpot) {
    let spot = wall_spot();
    let mut b = city_battle(
        &[(107 /* high_men_cavalry */, spot.two_out)],
        &[(104 /* high_men_spearmen */, spot.distant)],
    );
    b = reseeded(&b, seed);
    b.wall_of_fire = true;
    if let Some(left) = left {
        let all = b.units[0].hit_points();
        b.units[0].set_lost(all - left);
    }
    let events = b
        .apply(BattleCommand::Move {
            unit: 0,
            to: spot.wall,
        })
        .expect("the walk is allowed");
    (b, events, spot)
}

#[test]
fn a_walker_that_lives_through_a_wall_of_fire_walks_on_and_one_that_dies_stops_before_it() {
    let mut lived = 0;
    for seed in 0..20 {
        let (b, _, spot) = walk_into_fire(None, seed);
        if b.units[0].is_active() {
            lived += 1;
            assert_eq!(b.units[0].cell, spot.wall, "seed {seed}: it walks on");
        }
    }
    assert!(lived > 0, "some cavalry live through the fire");
    // One hit point left: it dies at the wall, and the walk it made up to there is told.
    let mut died = 0;
    for seed in 0..20 {
        let (b, events, spot) = walk_into_fire(Some(1), seed);
        if b.units[0].is_active() {
            continue;
        }
        died += 1;
        let moved: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                BattleEvent::Moved { unit: 0, path } => Some(path.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(moved, vec![vec![spot.outside]], "seed {seed}: {events:?}");
    } // Dying on its first step it has made no walk: nothing is told of one.
    let spot = wall_spot();
    for seed in 0..20 {
        let mut b = city_battle(
            &[(107 /* high_men_cavalry */, spot.outside)],
            &[(104 /* high_men_spearmen */, spot.distant)],
        );
        b = reseeded(&b, seed);
        b.wall_of_fire = true;
        let all = b.units[0].hit_points();
        b.units[0].set_lost(all - 1);
        let events = b
            .apply(BattleCommand::Move {
                unit: 0,
                to: spot.wall,
            })
            .expect("the walk is allowed");
        if b.units[0].is_active() {
            continue;
        }
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, BattleEvent::Moved { .. })),
            "seed {seed}: {events:?}"
        );
        assert_eq!(b.units[0].cell, spot.outside);
    }
    assert!(
        died > 0,
        "a walker with one hit point dies at its first step"
    );
}

#[test]
fn a_wall_of_fire_burns_every_figure_of_a_walker_not_one() {
    let spot = wall_spot();
    let strength = rules().wall_of_fire_strength;
    let mut most = 0;
    for seed in 0..40 {
        let mut b = city_battle(
            &[(107 /* high_men_cavalry */, spot.two_out)],
            &[(104 /* high_men_spearmen */, spot.distant)],
        );
        b = reseeded(&b, seed);
        let was = b.units[0].hit_points();
        b.burn(0);
        most = most.max(was - b.units[0].hit_points());
    }
    assert!(
        most > strength,
        "one burn took {most}, a single blow takes at most {strength}"
    );
}

/// Caster of Magic: the city's own units gain the mod's `garrison_defense` in a fight at a city
/// that has walls or a Wall of Fire, whoever hits them; the attackers and an open city's units
/// gain nothing, and the shipped rules give nothing at all (task 1106).
#[test]
fn the_defenders_of_a_walled_city_gain_the_mods_garrison_defence() {
    let dirs = [f4x_def::testdir::mods_dir().join("caster_of_magic")];
    let list = f4x_def::modding::ModList::load(&dirs, f4x_def::modding::GAME_VERSION)
        .unwrap_or_else(|e| panic!("{e}"));
    let layers = list.layers(f4x_def::modding::Part::Content);
    let shipped = f4x_def::testdir::shipped_dir();
    let mut all: Vec<&std::path::Path> = layers.iter().map(std::path::PathBuf::as_path).collect();
    all.push(&shipped);
    let content = std::sync::Arc::new(
        f4x_def::load::load_content_layers(&all).unwrap_or_else(|e| panic!("{e}")),
    );
    let gain = content.rules.battle.changes.garrison_defense;
    let mut b = battle_of(
        &[(105 /* high_men_swordsmen */, (3, 3))],
        &[(104 /* high_men_spearmen */, (8, 8))],
        1,
    );
    let (att, def) = (0, 1);
    assert_eq!(
        (b.units[att].side, b.units[def].side),
        (Side::Attacker, Side::Defender)
    );
    let seen = |b: &Battle| (b.garrison_defense_bonus(att), b.garrison_defense_bonus(def));
    assert_eq!(seen(&b), (0, 0), "shipped rules");
    b.content = f4x_battle::battle::content_ref::ContentRef::new(content.clone());
    // No city: nothing.
    assert_eq!(seen(&b), (0, 0), "no city");
    // Walls.
    b.map = open_map().with_city(true, content.rules.battle.city_wall);
    assert_eq!(seen(&b), (0, gain), "walls");
    // An open city with a Wall of Fire.
    b.map = open_map().with_city(false, content.rules.battle.city_wall);
    assert_eq!(seen(&b), (0, 0), "an open city");
    b.wall_of_fire = true;
    assert_eq!(seen(&b), (0, gain), "wall of fire");
}

/// Caster of Magic: a dispel of a Wall of Fire that was on the city before the battle meets the
/// difficulty of the overland spell (`city_walls_resist_as_overland`), one raised in the battle
/// that of the battle spell; the shipped rules price both alike (the program's
/// `Combat_Cast_Disenchant`, task 1110).
#[test]
fn a_dispel_finds_a_wall_the_city_had_before_the_battle_harder_in_the_mod() {
    use f4x_battle::battlemagic::caster::SpellAim;
    use f4x_battle::battlemagic::wizard_cast::KnownSpell;
    use f4x_def::rules::SpellId;
    let dirs = [f4x_def::testdir::mods_dir().join("caster_of_magic")];
    let list = f4x_def::modding::ModList::load(&dirs, f4x_def::modding::GAME_VERSION)
        .unwrap_or_else(|e| panic!("{e}"));
    let layers = list.layers(f4x_def::modding::Part::Content);
    let shipped = f4x_def::testdir::shipped_dir();
    let mut all: Vec<&std::path::Path> = layers.iter().map(std::path::PathBuf::as_path).collect();
    all.push(&shipped);
    let modded = std::sync::Arc::new(
        f4x_def::load::load_content_layers(&all).unwrap_or_else(|e| panic!("{e}")),
    );
    let dispel = SpellId::new(201 /* dispel_magic */);
    let trials = 400;
    // How many of the trials take the wall down.
    let taken_down = |modded_content: bool, of_city: bool| {
        (0..trials)
            .filter(|&seed| {
                let mut b = face_to_face(104 /* high_men_spearmen */, 104, seed);
                if modded_content {
                    b.content = f4x_battle::battle::content_ref::ContentRef::new(modded.clone());
                }
                StubWorld::sourced(&b).install(&mut b);
                b.wall_of_fire = true;
                b.wall_of_fire_of_city = of_city;
                let cost = b.content.rules.spells.get(dispel).cost as i32;
                b.magic[Side::Attacker.index()].spells = vec![KnownSpell {
                    spell: dispel,
                    cost,
                    cut: 0,
                }];
                b.magic[Side::Attacker.index()].dispel_power = 15;
                b.cast(dispel, SpellAim::Unit(1), 0).expect("the cast");
                !b.wall_of_fire
            })
            .count()
    };
    let (mod_city, mod_battle) = (taken_down(true, true), taken_down(true, false));
    let (shipped_city, shipped_battle) = (taken_down(false, true), taken_down(false, false));
    // The rule the content has decides: a city's wall is harder, or both walls are alike.
    if modded.rules.battle.changes.city_walls_resist_as_overland {
        assert!(
            mod_city + 40 < mod_battle,
            "mod: {mod_city} vs {mod_battle}"
        );
    } else {
        assert!(
            mod_city.abs_diff(mod_battle) < 60,
            "mod: {mod_city} vs {mod_battle}"
        );
    }
    assert!(
        shipped_city.abs_diff(shipped_battle) < 60,
        "shipped: {shipped_city} vs {shipped_battle}"
    );
}
