//! The played battles every class checks.

use f4x_battle::battle::Battle;
use f4x_battle::testutil::{
    battle_problems, random_play, step_problems, Case, Problem, Step, StubWorld,
};
use f4x_def::testdir::sample;

pub use f4x_battle::testutil::matrix::{matrix, play_limit, seeds};

pub fn play_and_check(case: &Case, play_seed: u64) -> Vec<String> {
    let (b, _) = case.build();
    play_battle_and_check(b, &case.describe(), play_seed)
}

pub fn play_battle_and_check(mut b: Battle, label: &str, play_seed: u64) -> Vec<String> {
    let world = StubWorld::sourced(&b);
    let mut found: Vec<String> = Vec::new();
    let mut note = |when: String, problems: Vec<Problem>| {
        for p in problems {
            if found.len() < 20 {
                found.push(format!("{label} [{when}] {p}"));
            }
        }
    };
    note("start".into(), battle_problems(&b));
    let limit = play_limit(&b);
    random_play(
        &mut b,
        &world,
        play_seed,
        limit,
        |before, step: &Step, after| {
            let when = format!("play {play_seed}, {:?}", step.command);
            note(
                when.clone(),
                step_problems(before, &step.command, &step.result, after),
            );
            note(when, battle_problems(after));
        },
    );
    found
}

pub fn cut(cases: Vec<Case>) -> Vec<Case> {
    let n = sample(cases.len(), cases.len());
    cases.into_iter().take(n).collect()
}
