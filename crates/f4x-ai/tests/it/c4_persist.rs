//! Class 4: the same inputs give another play.

use f4x_ai::{computer_ais, Ai};
use f4x_core::world::save::ContentCheck;
use f4x_def::testdir::shipped;
use f4x_master::SaveFile;

use crate::support::{cut, play, play_all, played, Played};

fn beside(other: impl Fn(&crate::support::Spec) -> Played + Sync) -> Vec<Played> {
    std::thread::scope(|s| {
        let mine = s.spawn(|| play_all(&other));
        played();
        mine.join().expect("the other play")
    })
}

#[test]
fn the_same_game_played_again_is_the_same_game() {
    // In the normal run the game saved and loaded every round and the pinned games show a play that differs.
    if !f4x_def::testdir::deep() {
        eprintln!("SKIPPED: a deep run (F4X_DEEP=1) plays the games again");
        return;
    }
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
            game.set_battle_brain(Some(f4x_ai::battle::brain()));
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

#[test]
fn no_lever_override_is_set_in_the_environment() {
    let set: Vec<String> = std::env::vars()
        .map(|(k, _)| k)
        .filter(|k| k.starts_with("AIS_") || k.starts_with("AIK_"))
        .collect();
    assert!(set.is_empty(), "lever overrides are set: {set:?}");
}
