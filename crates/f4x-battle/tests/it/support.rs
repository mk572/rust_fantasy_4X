//! The battle matrix and its cut (`docs/f4x-battle-test-design.md`, "The battle matrix"), and the
//! played battles every class checks: each case played at random with the checker after every
//! command.

use f4x_battle::battle::Battle;
use f4x_battle::testutil::{
    battle_problems, random_play, step_problems, Case, Problem, Step, StubWorld,
};
use f4x_def::testdir::sample;

pub use f4x_battle::testutil::matrix::{matrix, play_limit, seeds};

/// Play a case at random and give every problem the checker finds, after every command, with the
/// case to repeat it.
pub fn play_and_check(case: &Case, play_seed: u64) -> Vec<String> {
    let (b, _) = case.build();
    play_battle_and_check(b, &case.describe(), play_seed)
}

/// Play a battle at random and give every problem the checker finds, after every command, each
/// named by `label` and the play.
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

/// How many of the matrix's cases the normal run plays: all of them (each is a battle of a few
/// units), or fewer if `F4X_BATTLE_CUT` asks.
pub fn cut(cases: Vec<Case>) -> Vec<Case> {
    let n = sample(cases.len(), cases.len());
    cases.into_iter().take(n).collect()
}
