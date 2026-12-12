//! Class 2 (`docs/f4x-client-test-design.md`): every screen and prompt the client opens draws a
//! frame and can be left.

use super::support::{app, finite, frame, OPENERS};
use crate::input::Input;
use crate::view::Screen;
use macroquad::prelude::KeyCode;

#[test]
fn every_screen_and_prompt_opens_and_draws_a_finite_frame() {
    for opener in OPENERS {
        let mut app = app();
        (opener.open)(&mut app);
        for n in 0..3 {
            let draws = frame(&mut app, &Input::default());
            assert!(
                finite(&draws),
                "{}: frame {n} has a draw that is not finite",
                opener.name
            );
        }
    }
}

/// The prompts that no plain key answers, each with why. A prompt that is not here and cannot be left
/// is a hole (class 2). Review this list when it changes (open question 5 of the design).
const MUST_CHOOSE: &[(&str, &str)] = &[(
    "research",
    "the wizard must pick what to research; a click on a spell closes it",
)];

#[test]
fn every_screen_and_prompt_can_be_left_by_some_key() {
    // The keys a player has for "away", then "yes".
    let keys = [
        KeyCode::Escape,
        KeyCode::Enter,
        KeyCode::Space,
        KeyCode::N,
        KeyCode::Y,
    ];
    let mut stuck = Vec::new();
    for opener in OPENERS {
        let mut app = app();
        (opener.open)(&mut app);
        frame(&mut app, &Input::default());
        let start = (app.screen, app.modals.is_empty());
        let mut left = false;
        'tries: for _ in 0..4 {
            for key in keys {
                frame(&mut app, &Input::key(key));
                frame(&mut app, &Input::default());
                // A key may only ask (the crafting screen asks whether to give up): Yes answers.
                if key != KeyCode::Y && (app.screen, app.modals.is_empty()) == start {
                    frame(&mut app, &Input::key(KeyCode::Y));
                    frame(&mut app, &Input::default());
                }
                if (app.screen, app.modals.is_empty()) != start
                    || (matches!(app.screen, Screen::Map) && app.modals.is_empty())
                {
                    left = true;
                    break 'tries;
                }
            }
        }
        if !left && !MUST_CHOOSE.iter().any(|&(name, _)| name == opener.name) {
            stuck.push(opener.name);
        }
    }
    assert!(stuck.is_empty(), "no key leaves: {stuck:?}");
}

/// Found by the crafting screen's opener: Escape asked "give up making it?" and, in the same frame, answered it
/// No (the same key), so the question never stayed and the keyboard could not leave a screen with no power on the item.
#[test]
fn escape_on_an_empty_crafting_screen_asks_and_yes_leaves() {
    for craft in [
        f4x_core::item::crafting::Craft::EnchantItem,
        f4x_core::item::crafting::Craft::CreateArtifact,
    ] {
        let mut app = app();
        app.open_craft(craft);
        frame(&mut app, &Input::key(KeyCode::Escape));
        let asked = frame(&mut app, &Input::default());
        assert!(
            asked
                .iter()
                .any(|d| matches!(d, crate::gfx::Draw::Text { text, .. } if *text == app.text("craft.give_up"))),
            "{craft:?}: the question is not up the frame after Escape"
        );
        frame(&mut app, &Input::key(KeyCode::Y));
        assert!(
            matches!(app.screen, Screen::Map),
            "{craft:?}: Yes did not leave"
        );
    }
}

/// The default game has one rival; a screen that opens with a panic when the world has more wizards (a list of
/// four, a diplomacy list that scrolls) shows only here.
#[test]
fn every_screen_and_prompt_draws_in_a_game_with_the_most_rivals_and_the_fewest() {
    let max = super::support::app().game.content().settings.max_opponents;
    for rivals in [1, max] {
        let mut app = super::support::app_with_rivals(rivals);
        for o in OPENERS {
            (o.open)(&mut app);
            for round in 0..3 {
                let draws = frame(&mut app, &Input::default());
                assert!(
                    super::support::finite(&draws),
                    "{}: frame {round} with {rivals} rivals",
                    o.name
                );
            }
            app.screen = Screen::Map;
            app.modals = Default::default();
        }
    }
}
