//! What the score options of a mod do to the flow of a game (`docs/game-settings.md` section 5.4).

use std::sync::Arc;

use f4x_core::player::{PlayerId, MONSTERS};
use f4x_core::world::save::ContentCheck;
use f4x_core::world::Command;
use f4x_def::content::Content;
use f4x_def::modding::{ModList, Part, GAME_VERSION};
use f4x_def::settings::score_option::{ChosenOptions, OptionRules};
use f4x_def::settings::GameSettings;
use f4x_def::testdir::{mods_dir, shipped_dir, with_required};
use f4x_master::{Game, SaveFile};
use f4x_newgame::setup::{new_game, NewGame};

const HUMAN: PlayerId = PlayerId(0);

fn mods() -> Vec<Arc<Content>> {
    let dirs = std::fs::read_dir(mods_dir()).expect("the mods");
    let dirs = dirs.filter_map(|d| Some(d.ok()?.path()).filter(|p| p.is_dir()));
    dirs.map(|dir| {
        let list =
            ModList::load(&with_required(&dir), GAME_VERSION).unwrap_or_else(|e| panic!("{e}"));
        let mut layers = list.layers(Part::Content);
        layers.push(shipped_dir());
        let layers: Vec<_> = layers.iter().map(|p| p.as_path()).collect();
        Arc::new(f4x_def::load::load_content_layers(&layers).unwrap_or_else(|e| panic!("{e}")))
    })
    .collect()
}

fn game(content: &Arc<Content>, chosen: ChosenOptions) -> Game {
    let mut spec = NewGame::with_wizards(3);
    let plain = GameSettings::for_difficulty(&content.settings, 0);
    spec.settings = content.settings.with_score_options(plain, chosen);
    spec.settings.basic.opponents = 2;
    let (world, rng) = new_game(content, &spec).expect("a game");
    Game::new(world, rng)
}

/// A game with each option whose rules say something, in every mod that has one.
fn with_each(wanted: impl Fn(&OptionRules) -> bool, check: impl Fn(Game, &Arc<Content>, u8)) {
    let mut played = 0;
    for content in mods() {
        for option in &content.settings.score_options {
            if wanted(&option.rules) {
                played += 1;
                let chosen = ChosenOptions::default().with(option.num);
                check(game(&content, chosen), &content, option.num);
            }
        }
    }
    assert!(played > 0, "no option has the rule");
}

fn attack_beside_the_human(game: &mut Game) {
    let attackers = game.units().player_units(HUMAN);
    let first = attackers[0];
    let at = game.units().unit_position(first).expect("a place");
    let kind = game.units().unit_kind_id(first).expect("a kind");
    let defender = game.world_mut().spawn_unit(MONSTERS, at, kind);
    game.apply(
        HUMAN,
        Command::BeginBattle {
            attackers: vec![first],
            defenders: vec![defender],
        },
    );
}

#[test]
fn a_battle_of_the_human_is_worked_out_at_once() {
    with_each(
        |r| r.battles_automatic,
        |mut with, content, num| {
            attack_beside_the_human(&mut with);
            assert!(with.battle().is_none(), "option {num}");
            let mut plain = game(content, ChosenOptions::default());
            attack_beside_the_human(&mut plain);
            assert!(plain.battle().is_some(), "without option {num}");
        },
    );
}

#[test]
fn the_end_of_diplomacy_is_kept_in_a_save() {
    with_each(
        |r| r.all_against_human,
        |game, content, num| {
            assert!(game.diplomacy_is_over(), "option {num}");
            let text = game.save_file(Vec::new()).to_text().expect("a save");
            let file = SaveFile::from_text(&text).expect("reads");
            let back = file.restore(content.clone(), ContentCheck::Strict);
            let back = back.unwrap_or_else(|e| panic!("option {num}: {e}")).game;
            assert!(back.diplomacy_is_over(), "option {num}");
        },
    );
}
