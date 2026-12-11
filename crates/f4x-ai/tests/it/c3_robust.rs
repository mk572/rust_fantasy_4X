//! Class 3 (`docs/f4x-ai-test-design.md`): a turn panics, does not end, or grows without bound.
//! Over the played games of the cut (`support.rs`); a panic fails every test that plays them.

use crate::support::played;

/// The world stays whole: after every call of every computer player, core's checker finds
/// nothing wrong.
#[test]
fn the_world_stays_whole_after_every_turn() {
    for game in played() {
        for call in &game.calls {
            assert!(
                call.problems.is_empty(),
                "{}: after {:?} of player {} in round {}: {:?}",
                game.name,
                call.asked,
                call.player.0,
                call.round,
                call.problems
            );
        }
    }
}

/// The turn ends: every round played moves the round on by one, but the one in which the game
/// ends.
#[test]
fn every_round_moves_the_round_on() {
    for game in played() {
        assert!(!game.rounds.is_empty(), "{}: no round played", game.name);
        for &(before, after, over) in &game.rounds {
            assert!(
                after == before + 1 || over,
                "{}: round {before} went on to {after}",
                game.name
            );
        }
    }
}

/// A defeated wizard or a race with nothing left sends nothing, and nobody sends anything once
/// the game is over.
#[test]
fn the_defeated_and_the_finished_send_nothing() {
    for game in played() {
        for call in game.calls.iter().filter(|c| c.defeated || c.over) {
            assert_eq!(
                call.sent, 0,
                "{}: player {} sent in round {} ({:?}), defeated {} over {}",
                game.name, call.player.0, call.round, call.asked, call.defeated, call.over
            );
        }
    }
}

/// The most commands a call may send whatever the player holds: twice the turn's housekeeping as
/// measured (6 December 2026, once the writer sent nothing that changes nothing, task 929: at most
/// 34 by a player with up to three units and cities). A ceiling to
/// catch a loop that sends without end, not a measure of the play: no figure of the game bounds the
/// AI's bookkeeping commands.
const CEILING_FIXED: usize = 68;

/// The most commands a call may send for each unit and city of the player, on top of
/// [`CEILING_FIXED`]: twice what was measured (6 December 2026: about one each).
const CEILING_PER_THING: usize = 2;

/// The turn does not grow without bound: no call sends more commands than the ceiling for what
/// its player holds. The battle orders are not counted (task 981): both sides' orders of a battle
/// fought in the call go into the record with it, and they grow with the battle, not with the turn.
#[test]
fn a_turn_sends_no_more_than_its_player_holds_can_call_for() {
    for game in played() {
        for call in &game.calls {
            let ceiling = CEILING_FIXED + CEILING_PER_THING * (call.units + call.cities);
            assert!(
                call.own <= ceiling,
                "{}: player {} sent {} commands in round {} ({:?}) with {} units and {} cities",
                game.name,
                call.player.0,
                call.own,
                call.round,
                call.asked,
                call.units,
                call.cities
            );
        }
    }
}

/// Every score a module ranks by goes through the one helper (`rank.rs`): it sorts with
/// `total_cmp` and asserts, in a debug build, that the score is finite. A `total_cmp` or a
/// `partial_cmp` anywhere else in the AI's source is a ranking the helper does not see.
#[test]
fn scores_are_ranked_only_through_the_shared_helper() {
    let src = crate::c1_seat::crate_dir().join("src");
    let mut found = Vec::new();
    for path in crate::c1_seat::sources(&src) {
        if path.file_name().is_some_and(|n| n == "rank.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("a source file");
        for (n, line) in text.lines().enumerate() {
            if line.contains("total_cmp") || line.contains("partial_cmp") {
                found.push(format!("{}:{}: {}", path.display(), n + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "rank scores with `Rank::rank_cmp` (`src/rank.rs`), not by hand:\n{}",
        found.join("\n")
    );
}

/// How many of the slowest turns the deep run reports.
const SLOWEST: usize = 10;

/// The deep run reports its slowest calls, so that one path search too many shows up
/// (`headless-ai-performance.md`). No wall clock is asserted: the report is printed (run with
/// `--no-capture`: `scripts/test_deep.sh --no-capture`) and the test passes whatever it shows.
#[test]
fn the_deep_run_reports_its_slowest_turns() {
    if !f4x_def::testdir::deep() {
        return;
    }
    let mut all: Vec<_> = played()
        .iter()
        .flat_map(|g| g.calls.iter().map(move |c| (g.name.as_str(), c)))
        .collect();
    all.sort_by_key(|&(_, c)| std::cmp::Reverse(c.micros));
    eprintln!("the {SLOWEST} slowest calls of {} played:", all.len());
    for (name, c) in all.into_iter().take(SLOWEST) {
        eprintln!(
            "  {:>9.1} ms  {name}: player {} round {} ({:?}), {} units {} cities",
            c.micros as f64 / 1000.0,
            c.player.0,
            c.round,
            c.asked,
            c.units,
            c.cities
        );
    }
}
