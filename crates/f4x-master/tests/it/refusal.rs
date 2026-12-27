//! Class 1: a refused command changes nothing and leaves nothing in the replay or undo history.

use f4x_core::world::testutil::sweep::commands;
use f4x_core::world::Event;

use crate::support::{busy_round, games, state};

fn sweep(every: usize, warm: usize) -> (usize, usize) {
    let mut tried = 0;
    let mut refused = 0;
    let mut recorded = 0;
    for (name, mut w) in games().into_iter().step_by(every) {
        for _ in 0..warm {
            busy_round(&mut w, 6);
        }
        w.start_recording();
        w.set_undo(true);
        // Accepted commands change the game, so later ones also try stale handles. Nothing changed after a refusal,
        // so what was read then is what the next command starts from.
        let mut known = None;
        for command in commands(&w) {
            let label = format!("{command:?}");
            let before = known.take().unwrap_or_else(|| state(&w));
            let history = (
                w.replay_so_far().ok().map(|r| r.entries.len()),
                w.can_undo(),
                w.undo_label().map(str::to_owned),
            );
            let events =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.command(command)))
                    .unwrap_or_else(|_| panic!("{name}: {label} panicked"));
            tried += 1;
            if events.iter().any(|e| matches!(e, Event::Rejected(_))) {
                refused += 1;
                let after = state(&w);
                assert_eq!(
                    after, before,
                    "{name}: {label} was refused, and changed the game"
                );
                // A command that cannot be written down ends the recording.
                if let (Some(was), Ok(now)) = (history.0, w.replay_so_far()) {
                    recorded += 1;
                    assert_eq!(
                        now.entries.len(),
                        was,
                        "{name}: {label} was refused and recorded"
                    );
                }
                assert_eq!(
                    (w.can_undo(), w.undo_label().map(str::to_owned)),
                    (history.1, history.2),
                    "{name}: {label} was refused and changed the undo history"
                );
                known = Some(after);
            }
        }
    }
    assert!(
        recorded > 300,
        "the recording was checked only {recorded} times in {tried}"
    );
    (tried, refused)
}

#[test]
fn a_refused_command_leaves_no_trace_in_the_replay_or_the_undo_history() {
    let every = if f4x_def::testdir::deep() { 1 } else { 4 };
    sweep(every, 0);
}

#[test]
#[ignore]
fn a_refused_command_changes_nothing_in_a_game_under_way() {
    for warm in [4, 12, 25] {
        let (tried, refused) = sweep(1, warm);
        assert!(
            refused > tried / 4,
            "after {warm} rounds: only {refused} of {tried} were refused"
        );
    }
}
