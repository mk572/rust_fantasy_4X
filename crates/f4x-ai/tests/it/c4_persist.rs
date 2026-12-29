//! Class 4: the same inputs give another play.

use f4x_ai::{computer_ais, Ai};
use f4x_core::world::save::ContentCheck;
use f4x_def::testdir::shipped;
use f4x_master::SaveFile;

use crate::support::{cut, play_all, play_to_compare, played, Played};

fn beside(other: impl Fn(&crate::support::Spec) -> Played + Sync) -> Vec<Played> {
    std::thread::scope(|s| {
        let mine = s.spawn(|| play_all(&other));
        played();
        mine.join().expect("the other play")
    })
}

// This also shows that the same game played again is the same game: the straight play was made by another process
// or thread, with other hashers.
#[test]
fn a_game_saved_and_loaded_every_round_plays_as_the_straight_one() {
    let reloaded = beside(|spec| {
        play_to_compare(spec, |game, ais| {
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
        if straight.end == reloaded.end && straight.plans == reloaded.plans {
            continue;
        }
        let again = play_to_compare(spec, |_, _| {});
        let why = if again.end == straight.end && again.plans == straight.plans {
            "the save or the load changes the play"
        } else {
            "the play is not the same twice, saved or not"
        };
        let parted = (straight.end.lines().zip(reloaded.end.lines())).find(|(a, b)| a != b);
        let cut = |s: &str| s.chars().take(300).collect::<String>();
        let parted = parted.map(|(a, b)| (cut(a), cut(b)));
        panic!("{}: {why}; the ends part at {parted:?}", spec.name);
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
