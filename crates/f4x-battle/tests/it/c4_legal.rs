//! Class 4: the list of legal commands disagrees with `apply`. At every step of the random plays of
//! the matrix: every listed command is accepted (on a copy), a sample of the commands not listed is
//! refused (all of them now and then), the list is the same on a copy, and it holds `EndTurn` and
//! `Flee` while the battle is on and nothing once it is over.

use f4x_battle::battle::{Battle, BattleCommand};
use f4x_battle::map::{GRID_H, GRID_W};
use f4x_battle::testutil::{random_play, Case, StubWorld};
use rand::seq::SliceRandom;
use rand::SeedableRng;
use rand_pcg::Pcg64Mcg;

use crate::support::{cut, matrix, play_limit};

/// Every command that could be written for the units and squares of a battle (and one unit past the
/// end), the spells aside.
fn every_command(b: &Battle) -> Vec<BattleCommand> {
    let mut all = vec![BattleCommand::EndTurn, BattleCommand::Flee];
    for unit in 0..=b.units.len() {
        all.push(BattleCommand::Done { unit });
        all.push(BattleCommand::Merge { unit });
        for target in 0..=b.units.len() {
            all.push(BattleCommand::Attack { unit, target });
            all.push(BattleCommand::Shoot { unit, target });
        }
        for y in 0..GRID_H {
            for x in 0..GRID_W {
                all.push(BattleCommand::Move { unit, to: (x, y) });
                all.push(BattleCommand::Surface { unit, to: (x, y) });
                if b.map.has_wall((x, y)) {
                    all.push(BattleCommand::AttackWall { unit, cell: (x, y) });
                    all.push(BattleCommand::ShootWall { unit, cell: (x, y) });
                }
            }
        }
    }
    all
}

/// One command that could be written, at random: of a unit (or one past the end), at a target or a
/// square of the field.
fn random_command(b: &Battle, rng: &mut Pcg64Mcg) -> BattleCommand {
    use rand::RngExt;
    let unit = rng.random_range(0..=b.units.len());
    let target = rng.random_range(0..=b.units.len());
    let cell = (rng.random_range(0..GRID_W), rng.random_range(0..GRID_H));
    match rng.random_range(0..8) {
        0 => BattleCommand::Move { unit, to: cell },
        1 => BattleCommand::Attack { unit, target },
        2 => BattleCommand::Shoot { unit, target },
        3 => BattleCommand::AttackWall { unit, cell },
        4 => BattleCommand::ShootWall { unit, cell },
        5 => BattleCommand::Merge { unit },
        6 => BattleCommand::Surface { unit, to: cell },
        _ => BattleCommand::Done { unit },
    }
}

/// What is wrong with the list of `b`; `all` compares every command that could be written,
/// otherwise a sample of them.
fn list_problems(b: &Battle, rng: &mut Pcg64Mcg, all: bool) -> Vec<String> {
    let mut out = Vec::new();
    let legal = b.legal_commands();
    if legal != b.clone().legal_commands() {
        out.push("the list differs on a copy".to_string());
    }
    if b.winner.is_some() {
        if !legal.is_empty() {
            out.push(format!("{} commands listed after the end", legal.len()));
        }
        return out;
    }
    for must in [BattleCommand::EndTurn, BattleCommand::Flee] {
        if !legal.contains(&must) {
            out.push(format!("{must:?} is not listed"));
        }
    }
    // Every listed command in the deep run, a sample in the normal one.
    let mut listed = legal.clone();
    if !all && !f4x_def::testdir::deep() {
        listed.shuffle(rng);
        listed.truncate(6);
    }
    for c in &listed {
        if let Err(e) = b.clone().apply(c.clone()) {
            out.push(format!("listed {c:?} is refused: {e:?}"));
        }
    }
    let others: Vec<BattleCommand> = if all {
        every_command(b)
            .into_iter()
            .filter(|c| !legal.contains(c))
            .collect()
    } else {
        (0..12)
            .map(|_| random_command(b, rng))
            .filter(|c| !legal.contains(c))
            .collect()
    };
    for c in others {
        if b.clone().apply(c.clone()).is_ok() {
            out.push(format!("{c:?} is accepted and not listed"));
        }
    }
    out
}

#[test]
fn the_legal_list_is_what_apply_accepts_at_every_step_of_the_matrix() {
    // Each case plays with its own generator, so the cases run on every core (`par_map`); what each
    // found is put together in the order of the cases, the first 40 kept as the loop kept them.
    let cases = cut(matrix());
    let per_case = f4x_def::testdir::par_map(&cases, |case| {
        let mut found = Vec::new();
        let (mut b, _) = case.build();
        let world = StubWorld::sourced(&b);
        let mut rng = Pcg64Mcg::seed_from_u64(case.seed);
        let mut step = 0;
        let limit = play_limit(&b);
        let mut check = |b: &Battle, step: usize, rng: &mut Pcg64Mcg| {
            let all = (step == 0 && (f4x_def::testdir::deep() || case.seed % 8 == 0))
                || (f4x_def::testdir::deep() && step.is_multiple_of(25));
            for p in list_problems(b, rng, all) {
                if found.len() < 40 {
                    found.push(format!("{} step {step}: {p}", case.describe()));
                }
            }
        };
        check(&b, 0, &mut rng);
        random_play(&mut b, &world, case.seed ^ 0x4, limit, |_, _, after| {
            step += 1;
            check(after, step, &mut rng);
        });
        found
    });
    let found: Vec<String> = per_case.into_iter().flatten().take(40).collect();
    assert!(found.is_empty(), "{}", found.join("\n"));
}

#[test]
fn the_list_is_empty_once_the_battle_is_over() {
    let (mut b, _) = Case::new(&[104 /* high_men_spearmen */], &[104], 0).build();
    b.apply(BattleCommand::Flee)
        .expect("a side may always flee");
    assert!(b.legal_commands().is_empty());
}
