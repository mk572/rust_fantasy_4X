//! Class 4, the Outlanders of a new game (`WizardSettings::outlanders`, `docs/game-settings.md`): who
//! is made over and what is left of them. The content is Warlord's, which has an Outlander.

use f4x_core::player::PlayerId;
use f4x_core::wizard::magic::Retort;
use f4x_core::world::World;
use f4x_def::content::Content;
use f4x_newgame::setup::{new_game, NewGame};

use crate::support::with_mod;

const WIZARDS: u8 = 4;
const SEEDS: std::ops::Range<u64> = 1..7;

fn game(content: &Content, seed: u64, human: u8, ai: u8) -> World {
    let mut spec = NewGame::with_wizards(WIZARDS);
    spec.seed = seed;
    spec.settings.basic.opponents = WIZARDS - 1;
    // The human is a ready-made wizard with books and a retort.
    spec.preset = content
        .rules
        .wizards
        .defs()
        .iter()
        .find(|w| !w.retorts.is_empty() && !w.books.is_empty())
        .map(|w| w.num);
    assert!(spec.preset.is_some());
    spec.settings.wizards.outlanders.human = human;
    spec.settings.wizards.outlanders.ai = ai;
    new_game(content, &spec)
        .unwrap_or_else(|e| panic!("seed {seed}: {e}"))
        .0
}

fn outlanders(w: &World, outlander: Retort) -> Vec<PlayerId> {
    (0..WIZARDS)
        .map(PlayerId)
        .filter(|&p| {
            w.wizard(p)
                .is_some_and(|m| m.retorts().contains(&outlander))
        })
        .collect()
}

#[test]
fn without_the_setting_nobody_is_an_outlander() {
    let content = with_mod("warlord");
    let outlander = content.rules.config.wizard.outlander.expect("an Outlander");
    for seed in SEEDS {
        assert!(outlanders(&game(&content, seed, 0, 0), outlander).is_empty());
    }
}

#[test]
fn the_human_wizard_is_made_an_outlander_and_keeps_its_retorts() {
    let content = with_mod("warlord");
    let outlander = content.rules.config.wizard.outlander.expect("an Outlander");
    for seed in SEEDS {
        let made = game(&content, seed, 1, 0);
        let plain = game(&content, seed, 0, 0);
        assert_eq!(
            outlanders(&made, outlander),
            vec![PlayerId(0)],
            "seed {seed}"
        );
        let (wizard, before) = (
            made.wizard(PlayerId(0)).unwrap(),
            plain.wizard(PlayerId(0)).unwrap(),
        );
        assert!(before.total_books() > 0, "seed {seed}: it had books");
        assert!(!before.retorts().is_empty(), "seed {seed}: and retorts");
        assert_eq!(wizard.total_books(), 0, "seed {seed}");
        let mut kept = wizard.retorts();
        kept.remove(&outlander);
        assert_eq!(kept, before.retorts(), "seed {seed}");
    }
}

#[test]
fn the_computer_wizards_made_outlanders_are_as_many_as_the_setting_says() {
    let content = with_mod("warlord");
    let outlander = content.rules.config.wizard.outlander.expect("an Outlander");
    for seed in SEEDS {
        for ai in 1..WIZARDS {
            let w = game(&content, seed, 0, ai);
            let made = outlanders(&w, outlander);
            assert_eq!(made.len(), usize::from(ai), "seed {seed}, {ai}");
            assert!(
                !made.contains(&PlayerId(0)),
                "seed {seed}: the human is not one"
            );
            for p in made {
                assert_eq!(w.wizard(p).unwrap().total_books(), 0, "seed {seed}");
            }
        }
    }
}

#[test]
fn a_computer_wizard_made_an_outlander_holds_none_of_the_retorts_the_retort_forbids() {
    let content = with_mod("warlord");
    let outlander = content.rules.config.wizard.outlander.expect("an Outlander");
    let forbidden: Vec<Retort> = content
        .rules
        .retorts
        .get(outlander)
        .excludes
        .iter()
        .map(|&n| Retort::new(n))
        .collect();
    assert!(!forbidden.is_empty());
    for seed in SEEDS {
        // Every computer wizard: those that held one of them are made over without it.
        let w = game(&content, seed, 0, WIZARDS - 1);
        for p in outlanders(&w, outlander) {
            let held = w.wizard(p).unwrap().retorts();
            assert!(forbidden.iter().all(|r| !held.contains(r)), "seed {seed}");
        }
    }
}

#[test]
fn the_same_seed_makes_the_same_outlanders() {
    let content = with_mod("warlord");
    let outlander = content.rules.config.wizard.outlander.expect("an Outlander");
    for seed in SEEDS {
        assert_eq!(
            outlanders(&game(&content, seed, 1, 2), outlander),
            outlanders(&game(&content, seed, 1, 2), outlander),
            "seed {seed}"
        );
    }
}
