//! Class 5: a battle does not end, or panics. Every random play of the matrix ends by the turn limit
//! at the latest; ending turns alone ends a battle; a fuzz of commands from the whole range of their
//! fields, at random points of played battles, is refused or played and never panics, and the checker
//! holds after each; extreme units fight without breaking anything.

use std::panic::{catch_unwind, AssertUnwindSafe};

use f4x_battle::battle::{Battle, BattleCommand, SpellAim};
use f4x_battle::testutil::{
    act, battle_problems, battle_spells, every_unit, random_play, step_problems, Case, StubWorld,
};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::stats::Stat;
use f4x_def::rules::{Ability, SpellId};
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg64Mcg;

use crate::support::{cut, matrix, play_battle_and_check, play_limit};

#[test]
fn every_random_play_of_the_matrix_ends_by_the_turn_limit() {
    let mut endless = Vec::new();
    for case in cut(matrix()) {
        let (mut b, _) = case.build();
        let world = StubWorld::sourced(&b);
        let limit = b.rules().turn_limit;
        let steps = play_limit(&b);
        let play = random_play(&mut b, &world, case.seed ^ 0x5, steps, |_, _, _| {});
        // Two sides end a turn each round; the last round is the one past the limit.
        if b.winner.is_none() || play.turns_ended > 2 * limit as usize + 2 {
            endless.push(format!(
                "{}: winner {:?} after {} commands and {} ends of turn",
                case.describe(),
                b.winner,
                play.steps,
                play.turns_ended
            ));
        }
    }
    assert!(endless.is_empty(), "{}", endless.join("\n"));
}

#[test]
fn ending_turns_alone_ends_every_battle_of_the_matrix_in_time() {
    for case in cut(matrix()).into_iter().step_by(7) {
        let (mut b, _) = case.build();
        let limit = b.rules().turn_limit as usize;
        let mut ends = 0;
        while b.winner.is_none() && ends <= 2 * limit + 2 {
            let before = (b.turn, b.active);
            b.apply(BattleCommand::EndTurn)
                .expect("a battle that is on ends a turn");
            ends += 1;
            assert_ne!(
                (b.turn, b.active),
                before,
                "{}: the turn did not move",
                case.describe()
            );
        }
        assert!(b.winner.is_some(), "{}: no end", case.describe());
    }
}

/// A command built from the whole range of its fields.
fn fuzzed(b: &Battle, rng: &mut Pcg64Mcg, spells: &[SpellId]) -> BattleCommand {
    let units = b.units.len();
    let unit = |rng: &mut Pcg64Mcg| -> usize {
        *[
            0,
            units.saturating_sub(1),
            units,
            units + 1,
            usize::MAX,
            rng.random_range(0..units.max(1)),
        ]
        .choose(rng)
        .expect("not empty")
    };
    let coord = |rng: &mut Pcg64Mcg| -> i32 {
        *[
            i32::MIN,
            -1,
            0,
            11,
            23,
            24,
            i32::MAX,
            rng.random_range(-2..26),
        ]
        .choose(rng)
        .expect("not empty")
    };
    let cell = |rng: &mut Pcg64Mcg| (coord(rng), coord(rng));
    let aim = |rng: &mut Pcg64Mcg| match rng.random_range(0..4) {
        0 => SpellAim::None,
        1 => SpellAim::Unit(unit(rng)),
        2 => SpellAim::Tile(cell(rng)),
        _ => SpellAim::UnitTo(
            unit(rng),
            f4x_def::map::Position {
                plane: f4x_def::map::Plane::Arcanus,
                x: rng.random_range(0..=u32::MAX),
                y: rng.random_range(0..=u32::MAX),
            },
        ),
    };
    let mana = |rng: &mut Pcg64Mcg| -> u32 {
        *[0, 1, u32::MAX, 1 << 31, rng.random_range(0..200)]
            .choose(rng)
            .expect("not empty")
    };
    match rng.random_range(0..14) {
        0 => BattleCommand::Move {
            unit: unit(rng),
            to: cell(rng),
        },
        1 => BattleCommand::Attack {
            unit: unit(rng),
            target: unit(rng),
        },
        2 => BattleCommand::Shoot {
            unit: unit(rng),
            target: unit(rng),
        },
        3 => BattleCommand::AttackWall {
            unit: unit(rng),
            cell: cell(rng),
        },
        4 => BattleCommand::ShootWall {
            unit: unit(rng),
            cell: cell(rng),
        },
        5 => BattleCommand::Cast {
            spell: *spells.choose(rng).expect("spells"),
            aim: aim(rng),
            mana: mana(rng),
        },
        6 => BattleCommand::UnitCast {
            unit: unit(rng),
            spell: SpellId::new(rng.random_range(0..=u16::MAX)),
            aim: aim(rng),
            mana: mana(rng),
        },
        7 => BattleCommand::UnitCast {
            unit: unit(rng),
            spell: *spells.choose(rng).expect("spells"),
            aim: aim(rng),
            mana: mana(rng),
        },
        8 => BattleCommand::SummonDemon { unit: unit(rng) },
        9 => BattleCommand::MoveVortex {
            index: unit(rng),
            to: cell(rng),
        },
        10 => BattleCommand::Merge { unit: unit(rng) },
        11 => BattleCommand::Surface {
            unit: unit(rng),
            to: cell(rng),
        },
        12 => BattleCommand::Done { unit: unit(rng) },
        _ => BattleCommand::EndTurn,
    }
}

#[test]
fn no_command_from_the_whole_range_of_its_fields_panics_or_breaks_a_battle() {
    let spells = battle_spells();
    let tries = f4x_def::testdir::sample(200, 25);
    let mut found = Vec::new();
    let quiet = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    for case in cut(matrix()).into_iter().step_by(3) {
        let (mut b, _) = case.build();
        let world = StubWorld::sourced(&b);
        let mut rng = Pcg64Mcg::seed_from_u64(case.seed);
        let mut step = 0;
        let steps = play_limit(&b);
        random_play(&mut b, &world, case.seed ^ 0xf, steps, |_, _, after| {
            step += 1;
            if step % 9 != 1 {
                return;
            }
            for _ in 0..tries {
                let command = fuzzed(after, &mut rng, &spells);
                let mut copy = after.clone();
                let result =
                    catch_unwind(AssertUnwindSafe(|| act(&mut copy, &world, command.clone())));
                match result {
                    Err(_) => found.push(format!(
                        "{} step {step}: {command:?} panicked",
                        case.describe()
                    )),
                    Ok(result) => {
                        let mut problems = step_problems(after, &command, &result, &copy);
                        problems.extend(battle_problems(&copy));
                        for p in problems {
                            found
                                .push(format!("{} step {step}: {command:?}: {p}", case.describe()));
                        }
                    }
                }
            }
        });
    }
    std::panic::set_hook(quiet);
    found.truncate(40);
    assert!(found.is_empty(), "{}", found.join("\n"));
}

/// The highest value of `stat` among the shipped units.
fn highest(stat: Stat) -> i32 {
    let c = f4x_battle::testutil::content();
    c.rules
        .units
        .iter()
        .filter_map(|(_, d)| d.stats.get(&stat))
        .map(|v| v.floor())
        .max()
        .unwrap_or(0)
}

#[test]
fn units_at_the_extremes_fight_without_breaking_a_battle() {
    let units = every_unit();
    let abilities: Vec<Ability> = {
        let c = f4x_battle::testutil::content();
        c.rules.abilities.iter().map(|(id, _)| id).collect()
    };
    let mut found = Vec::new();
    for (k, &n) in units
        .iter()
        .enumerate()
        .step_by(f4x_def::testdir::sample(units.len(), 12).max(1))
    {
        let foe = units[(k * 7 + 3) % units.len()];
        for variant in 0..4 {
            let case = Case::new(&[n, foe], &[foe, n], k as u64);
            let (mut b, _) = case.build();
            for u in b.units.iter_mut() {
                match variant {
                    // Every ability the content has.
                    0 => abilities.iter().for_each(|&a| u.grant(a)),
                    // No moves, no shots, no mana.
                    1 => {
                        u.force_moves(HalfInt::ZERO);
                        u.set_ammo(0);
                        u.set_mana(0);
                    }
                    // The highest numbers a unit may carry.
                    // Twice the highest numbers of any shipped unit.
                    2 => {
                        for stat in [
                            Stat::Melee,
                            Stat::Ranged,
                            Stat::Defense,
                            Stat::Resistance,
                            Stat::MaxHp,
                        ] {
                            u.force(stat, 2 * highest(stat));
                        }
                    }
                    // Nothing at all to fight with.
                    _ => {
                        for stat in [Stat::Melee, Stat::Ranged, Stat::Defense, Stat::Resistance] {
                            u.force(stat, 0);
                        }
                        u.force(Stat::MaxHp, 1);
                    }
                }
            }
            b.bind_units();
            let mut what = case.clone();
            what.seed = case.seed * 4 + variant;
            let quiet = std::panic::take_hook();
            std::panic::set_hook(Box::new(|_| {}));
            let label = format!("{} variant {variant}", what.describe());
            let result = catch_unwind(AssertUnwindSafe(|| {
                play_battle_and_check(b, &label, what.seed)
            }));
            std::panic::set_hook(quiet);
            match result {
                Err(_) => found.push(format!("{} variant {variant}: panicked", what.describe())),
                Ok(p) => found.extend(p.into_iter().map(|p| format!("variant {variant}: {p}"))),
            }
        }
    }
    found.truncate(40);
    assert!(found.is_empty(), "{}", found.join("\n"));
}
