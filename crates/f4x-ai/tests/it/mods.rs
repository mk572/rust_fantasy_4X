//! AI games with the shipped mods.

use f4x_ai::{computer_ais, play_round};
use f4x_core::check::world_problems;
use f4x_def::modding::{ModList, Part, GAME_VERSION};
use f4x_def::testdir::{mods_dir, sample, shipped_dir, with_required, TestResult};
use f4x_master::Game;
use f4x_newgame::setup::{new_game, NewGame};
use std::path::PathBuf;

fn mod_sets() -> Result<Vec<Vec<PathBuf>>, Box<dyn std::error::Error>> {
    let mut dirs: Vec<_> = std::fs::read_dir(mods_dir())?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    dirs.sort();
    let goes = |set: &[PathBuf], dir: &PathBuf| {
        let mut with = set.to_vec();
        with.extend(with_required(dir).into_iter().filter(|d| !set.contains(d)));
        ModList::load(&with, GAME_VERSION).is_ok()
    };
    let mut sets: Vec<Vec<PathBuf>> = Vec::new();
    while let Some(first) = dirs
        .iter()
        .find(|d| !sets.iter().any(|set| set.contains(d)))
    {
        let mut set = with_required(first);
        for dir in &dirs {
            if !set.contains(dir) && goes(&set, dir) {
                set.push(dir.clone());
            }
        }
        sets.push(set);
    }
    Ok(sets)
}

#[test]
fn the_ais_play_on_with_every_mod_of_the_game_on() -> TestResult {
    let sets = mod_sets()?;
    assert!(!sets.is_empty());
    for dirs in sets {
        let list = ModList::load(&dirs, GAME_VERSION)?;
        let layers = list.layers(Part::Content);
        let shipped = shipped_dir();
        let mut all: Vec<&std::path::Path> = layers.iter().map(|p| p.as_path()).collect();
        all.push(&shipped);
        let content = std::sync::Arc::new(f4x_ai::setting::load_game(
            &all,
            &f4x_ai::setting::layers(&list),
        )?);
        let spec = NewGame {
            seed: 3,
            all_ai: true,
            ..NewGame::with_wizards(4)
        };
        let mut game = Game::from(new_game(&content, &spec)?);
        let mut ais = computer_ais(&game);
        for _ in 0..sample(150, 15) {
            play_round(&mut game, &mut ais);
            let problems = world_problems(&game);
            assert!(
                problems.is_empty(),
                "{dirs:?} round {}: {problems:?}",
                game.round()
            );
        }
    }
    Ok(())
}
