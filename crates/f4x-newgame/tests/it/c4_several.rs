//! Class 4: a new game of several humans.

use std::collections::BTreeSet;

use f4x_core::player::PlayerId;
use f4x_core::wizard::WizardBuild;
use f4x_core::world::World;
use f4x_newgame::error::NewGameError;
use f4x_newgame::setup::{new_game, HumanChoice, NewGame};

use crate::c4_start::start_problems;
use crate::support::{content, standard, WorldCase};

const WIZARDS: u8 = 4;

/// The first ready-made wizards of the content, in their order.
fn presets(count: usize) -> Vec<(u16, WizardBuild)> {
    let defs = content().rules.wizards.defs();
    defs.iter()
        .take(count)
        .map(|d| {
            let build = f4x_core::wizard::preset_build_of(defs, d.num, true);
            let mut build = build.expect("a ready-made wizard");
            build.name = format!("human {}", d.num);
            (d.num, build)
        })
        .collect()
}

fn spec(seed: u64, humans: usize) -> NewGame {
    let mut chosen = presets(humans).into_iter();
    let (num, build) = chosen.next().expect("a first human");
    NewGame {
        seed,
        preset: Some(num),
        build: Some(build),
        more_humans: chosen
            .map(|(num, build)| HumanChoice {
                build,
                preset: Some(num),
                race: None,
            })
            .collect(),
        ..NewGame::with_wizards(WIZARDS)
    }
}

fn made(spec: &NewGame) -> World {
    new_game(content(), spec).expect("a new game").0
}

#[test]
fn each_human_plays_the_wizard_they_chose_and_computers_play_the_rest() {
    for seed in 1..4 {
        for humans in 1..=usize::from(WIZARDS) {
            for randomise in [false, true] {
                let mut spec = spec(seed, humans);
                spec.settings.ai.wizards.randomise = randomise;
                let w = made(&spec);
                let of = format!("seed {seed}, {humans} humans, randomise {randomise}");
                let people: Vec<PlayerId> = (0..WIZARDS).take(humans).map(PlayerId).collect();
                assert_eq!(w.humans(), people, "{of}");
                assert_eq!(w.wizards().len(), usize::from(WIZARDS), "{of}");
                for (&p, (_, build)) in people.iter().zip(presets(humans)) {
                    let wizard = w.wizard(p).expect("a wizard");
                    assert_eq!(wizard.name(), build.name, "{of}");
                    assert_eq!(wizard.books(), build.books, "{of}");
                }
                let banners: BTreeSet<u8> = (w.wizards().into_iter())
                    .filter_map(|p| w.wizard(p).map(|w| w.banner()))
                    .collect();
                assert_eq!(banners.len(), usize::from(WIZARDS), "{of}: each its own");
                let case = WorldCase {
                    seed,
                    wizards: WIZARDS,
                    all_ai: false,
                    ..standard()
                };
                let mut problems = start_problems(&w, case);
                if humans == usize::from(WIZARDS) {
                    // Without a computer wizard nobody evens out the planes the humans chose.
                    problems.retain(|p| !p.starts_with("myrran-share"));
                }
                assert_eq!(problems, Vec::<String>::new(), "{of}");
            }
        }
    }
}

#[test]
fn a_human_gets_the_race_they_asked_for() {
    let races = content().rules.races.defs();
    let myrran = content().rules.config.targets.myrran_retort;
    let mut spec = spec(1, 3);
    for human in &mut spec.more_humans {
        let myrror = human.build.retorts.contains(&myrran);
        let last = races.iter().rev().find(|r| r.myrror == myrror);
        human.race = last.map(|r| r.num);
    }
    let w = made(&spec);
    for (k, human) in spec.more_humans.iter().enumerate() {
        let wizard = w.wizard(PlayerId(k as u8 + 1)).expect("a wizard");
        assert_eq!(wizard.capital_race().map(|r| r.num()), human.race);
    }
}

#[test]
fn more_humans_than_wizards_are_refused() {
    let mut spec = spec(1, 3);
    spec.settings.basic.opponents = 1;
    let refused = new_game(content(), &spec).err();
    assert_eq!(
        refused,
        Some(NewGameError::TooManyHumans { asked: 3, most: 2 })
    );
    spec.settings.basic.opponents = 2;
    spec.all_ai = true;
    spec.preset = None;
    spec.build = None;
    let refused = new_game(content(), &spec).err();
    assert_eq!(refused, Some(NewGameError::ChoicesWithoutHuman));
}
