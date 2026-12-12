//! The AIs in games with the mods the game ships (`mods/`, task 1009): whole turns are played and the
//! world stays sound.

use f4x_ai::{computer_ais, play_round};
use f4x_core::check::world_problems;
use f4x_def::load::load_content_layers;
use f4x_def::modding::{ModList, Part, GAME_VERSION};
use f4x_def::testdir::{mods_dir, sample, shipped_dir, TestResult};
use f4x_master::Game;
use f4x_newgame::setup::{new_game, NewGame};

#[test]
fn the_ais_play_on_with_every_mod_of_the_game_on() -> TestResult {
    let dirs: Vec<_> = std::fs::read_dir(mods_dir())?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    let list = ModList::load(&dirs, GAME_VERSION)?;
    assert!(!list.is_empty());
    let layers = list.layers(Part::Content);
    let shipped = shipped_dir();
    let mut all: Vec<&std::path::Path> = layers.iter().map(|p| p.as_path()).collect();
    all.push(&shipped);
    let content = load_content_layers(&all)?;
    let spec = NewGame {
        seed: 3,
        all_ai: true,
        ..NewGame::with_wizards(4)
    };
    let mut game = Game::from(new_game(&content, &spec)?);
    let mut ais = computer_ais(&game);
    for _ in 0..sample(150, 40) {
        play_round(&mut game, &mut ais);
        let problems = world_problems(&game);
        assert!(problems.is_empty(), "round {}: {problems:?}", game.round());
    }
    Ok(())
}
