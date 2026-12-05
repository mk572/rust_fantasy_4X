//! Class 4 (`docs/f4x-ai-test-design.md`): the same inputs give another play. The games of the cut
//! (`support.rs`) are played again, straight or through a save at every round, and compared with
//! the shared play command for command.

use f4x_ai::{computer_ais, Ai};
use f4x_core::world::save::ContentCheck;
use f4x_def::testdir::shipped;
use f4x_master::SaveFile;

use crate::support::{cut, play, played, Played};

/// The games of the cut played in another way, each in a thread of its own, beside the shared
/// play (which another process may be playing, or this one).
fn beside(other: impl Fn(&crate::support::Spec) -> Played + Sync) -> Vec<Played> {
    let specs = cut();
    std::thread::scope(|s| {
        let mine: Vec<_> = specs.iter().map(|spec| s.spawn(|| other(spec))).collect();
        played();
        mine.into_iter()
            .map(|h| h.join().expect("the other play"))
            .collect()
    })
}

/// Determinism: the same game played again sends the same commands, ends the same and leaves the
/// same plans. Each `HashMap` has its own random hasher, so an order of iteration that reaches a
/// choice shows here.
#[test]
fn the_same_game_played_again_is_the_same_game() {
    let again = beside(|spec| play(spec, |_, _| {}));
    for ((spec, first), again) in cut().iter().zip(played()).zip(&again) {
        let entries = |p: &Played| {
            p.replay
                .as_ref()
                .map(|r| r.entries.clone())
                .unwrap_or_else(|| panic!("{}: a record", p.name))
        };
        let (a, b) = (entries(first), entries(again));
        if let Some(i) = (0..a.len().min(b.len())).find(|&i| a[i] != b[i]) {
            panic!(
                "{}: the plays part at entry {i}:\n first {:?}\n again {:?}",
                spec.name, a[i], b[i]
            );
        }
        assert_eq!(a.len(), b.len(), "{}: one play sent more", spec.name);
        assert!(first.end == again.end, "{}: the games end apart", spec.name);
        assert_eq!(first.plans, again.plans, "{}: the plans", spec.name);
    }
}

/// Plans in a save: saved with the AIs' plans and loaded at the end of every round, with new AIs
/// that recall them, the game plays as the straight play did and leaves the same plans.
#[test]
fn a_game_saved_and_loaded_every_round_plays_as_the_straight_one() {
    let reloaded = beside(|spec| {
        play(spec, |game, ais| {
            let plans = Ai::plans_of(ais);
            let text = game.save_file(plans).to_text().expect("the game saves");
            let restored = SaveFile::from_text(&text)
                .expect("the save reads")
                .restore(shipped().clone(), ContentCheck::Strict)
                .expect("the save loads");
            *game = restored.game;
            let mut fresh = computer_ais(game);
            Ai::recall(&restored.plans, &mut fresh);
            *ais = fresh;
        })
    });
    for ((spec, straight), reloaded) in cut().iter().zip(played()).zip(&reloaded) {
        assert!(
            straight.end == reloaded.end,
            "{}: the game saved and loaded every round ends apart from the straight one",
            spec.name
        );
        assert_eq!(straight.plans, reloaded.plans, "{}: the plans", spec.name);
    }
}

/// The environment: no lever override (`AIS_<NAME>`, `AIK_<NAME>`) is set, so one left in a shell
/// cannot make the suite pass or fail. The overrides are tested through the override function.
#[test]
fn no_lever_override_is_set_in_the_environment() {
    let set: Vec<String> = std::env::vars()
        .map(|(k, _)| k)
        .filter(|k| k.starts_with("AIS_") || k.starts_with("AIK_"))
        .collect();
    assert!(set.is_empty(), "lever overrides are set: {set:?}");
}
