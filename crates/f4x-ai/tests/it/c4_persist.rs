//! Class 4: the same inputs give another play.

use f4x_ai::{computer_ais, Ai};
use f4x_core::world::save::ContentCheck;
use f4x_def::testdir::shipped;
use f4x_master::SaveFile;

use crate::support::{cut, play, play_all, played, rounds, Played};

fn beside(other: impl Fn(&crate::support::Spec) -> Played + Sync) -> Vec<Played> {
    std::thread::scope(|s| {
        let mine = s.spawn(|| play_all(&other));
        played();
        mine.join().expect("the other play")
    })
}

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

#[test]
fn plans_with_the_tasks_of_an_older_save_play_as_the_straight_one() {
    use f4x_core::unit::task::{Change, Tasks};
    use f4x_core::world::Command;

    #[allow(clippy::disallowed_methods)]
    fn clear(
        game: &mut f4x_master::Game,
        player: f4x_core::player::PlayerId,
    ) -> Vec<f4x_core::world::Event> {
        game.apply(
            player,
            Command::Task {
                player,
                change: Change::Import(Box::default()),
            },
        )
    }

    let out: std::sync::Mutex<Vec<(&str, f4x_core::player::PlayerId)>> = Default::default();
    let older = beside(|spec| {
        let mut done = 0;
        let mut taken: std::collections::BTreeMap<f4x_core::player::PlayerId, Tasks> =
            Default::default();
        play(spec, |game, ais| {
            done += 1;
            let over = game.game_over().is_some();
            if over {
                for ai in ais.iter() {
                    let gone = f4x_core::player::view::PlayerView::new(game.world(), ai.player)
                        .out_of_diplomacy();
                    let empty = !gone && *game.world().player_tasks(ai.player) == Tasks::default();
                    if let Some(tasks) = taken.get(&ai.player).filter(|_| empty) {
                        let command = Command::Task {
                            player: ai.player,
                            change: Change::Import(Box::new(tasks.clone())),
                        };
                        let round = game.round();
                        let (world, rng) = game.world_and_rng();
                        world.apply(command, round, rng);
                    }
                }
            }
            if done == rounds() || over {
                for ai in ais.iter() {
                    let gone = f4x_core::player::view::PlayerView::new(game.world(), ai.player)
                        .out_of_diplomacy();
                    if gone || over {
                        out.lock().expect("the list").push((spec.name, ai.player));
                    }
                }
                return;
            }
            for ai in ais.iter_mut() {
                let player = ai.player;
                if f4x_core::player::view::PlayerView::new(game.world(), player).out_of_diplomacy()
                {
                    continue;
                }
                let tasks: Tasks = (*game.world().player_tasks(player)).clone();
                if tasks == Tasks::default() {
                    continue;
                }
                taken.insert(player, tasks.clone());
                let text = ai.to_text().expect("the plans write");
                let open = text.find('(').expect("a plan is a struct") + 1;
                let old = format!(
                    "roles:{},assemblies:{},",
                    ron::ser::to_string(&tasks.roles).expect("the roles write"),
                    ron::ser::to_string(&tasks.assemblies).expect("the gatherings write"),
                );
                let spliced = format!("{}{old}{}", &text[..open], &text[open..]);
                *ai = Ai::from_text(&spliced).expect("plans of an older save read");
                let events = clear(game, player);
                assert!(!events
                    .iter()
                    .any(|e| matches!(e, f4x_core::world::Event::Rejected(_))));
            }
        })
    });
    for ((spec, straight), older) in cut().iter().zip(played()).zip(&older) {
        assert!(
            straight.end == older.end,
            "{}: the game with its tasks in the plans ends apart from the straight one",
            spec.name
        );
        let gone = out.lock().expect("the list").clone();
        let kept = |p: &Played| {
            p.plans
                .iter()
                .filter(|(who, _)| !gone.contains(&(spec.name, *who)))
                .cloned()
                .collect::<Vec<_>>()
        };
        assert_eq!(kept(straight), kept(older), "{}: the plans", spec.name);
    }
}
