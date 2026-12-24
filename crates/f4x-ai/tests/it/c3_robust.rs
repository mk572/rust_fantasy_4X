//! Class 3: a turn panics, hangs or grows without bound.

use crate::support::played;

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

const CEILING_FIXED: usize = 68;

const CEILING_PER_THING: usize = 2;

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

const SLOWEST: usize = 10;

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
