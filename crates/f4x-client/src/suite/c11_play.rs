//! Class 11 (`docs/f4x-client-test-design.md`): a played game does not panic and does not get
//! stuck. A seeded monkey sends random keys and clicks through the real frame, with the clock
//! running, the way a player in a hurry would.

use super::support::{app, finite, frame};
use crate::gfx::headless;
use crate::input::Input;
use f4x_def::testdir::{deep, par_map};
use macroquad::prelude::{KeyCode, MouseButton};
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg64;
use std::cell::Cell;
use std::collections::BTreeSet;
use std::panic::{catch_unwind, AssertUnwindSafe};

/// The keys the monkey presses: the ones the game uses, and a few it does not.
const KEYS: &[KeyCode] = &[
    KeyCode::Enter,
    KeyCode::Escape,
    KeyCode::Space,
    KeyCode::Y,
    KeyCode::N,
    KeyCode::A,
    KeyCode::M,
    KeyCode::S,
    KeyCode::I,
    KeyCode::G,
    KeyCode::D,
    KeyCode::W,
    KeyCode::B,
    KeyCode::R,
    KeyCode::Tab,
    KeyCode::Left,
    KeyCode::Right,
    KeyCode::Up,
    KeyCode::Down,
    KeyCode::PageUp,
    KeyCode::PageDown,
    KeyCode::F1,
    KeyCode::F2,
    KeyCode::F3,
    KeyCode::F4,
    KeyCode::F5,
    KeyCode::F6,
    KeyCode::F7,
    KeyCode::F8,
    KeyCode::F9,
    KeyCode::Key1,
    KeyCode::Key5,
    KeyCode::Backspace,
    KeyCode::Delete,
    KeyCode::Q,
    KeyCode::Z,
];

/// One frame's input: nothing, a key, or a click, at a random place of the window.
fn random_input(rng: &mut Pcg64, (width, height): (f32, f32)) -> Input {
    let at = (rng.random_range(0.0..width), rng.random_range(0.0..height));
    let mut input = match rng.random_range(0..10) {
        0..=3 => Input::key(KEYS[rng.random_range(0..KEYS.len())]),
        4..=7 => Input::click(
            if rng.random_range(0..4) == 0 {
                MouseButton::Right
            } else {
                MouseButton::Left
            },
            at.0,
            at.1,
        ),
        8 => Input {
            wheel: (0.0, if rng.random_bool(0.5) { 1.0 } else { -1.0 }),
            ..Input::default()
        },
        _ => Input::default(),
    };
    input.mouse = at;
    input
}

/// How far a monkey got: the harness is only worth something if it reaches more than the first screen.
#[derive(Default)]
struct Reached {
    rounds: u32,
    screens: BTreeSet<String>,
    kinds: BTreeSet<&'static str>,
}

/// Play `frames` frames of a new game with the monkey of `seed`; what went wrong, if anything.
fn monkey(seed: u64, frames: u32, policy: bool) -> Result<Reached, String> {
    let at = Cell::new(0u32);
    let run = catch_unwind(AssertUnwindSafe(|| {
        let mut rng = Pcg64::seed_from_u64(seed);
        // A choice that no key leaves has a picture button: with no art there is nothing to click.
        let with_art = if policy {
            crate::view::App::for_test_with_art()
        } else {
            None
        };
        let have_art = with_art.is_some();
        // Every other seed plays a game with the most rivals the settings allow.
        let mut app = with_art.unwrap_or_else(|| {
            if seed % 2 == 1 {
                let most = app().game.content().settings.max_opponents;
                super::support::app_with_rivals(most)
            } else {
                app()
            }
        });
        let mut reached = Reached::default();
        let mut last = ((String::new(), Vec::new(), 0u32), ());
        let mut same = 0u32;
        let mut shown: Vec<crate::gfx::Draw> = Vec::new();
        for n in 0..frames {
            at.set(n);
            headless::set_time(f64::from(n) / 60.0);
            let input = if policy {
                policy_input(&mut rng, &app, n, same, &shown)
            } else {
                random_input(&mut rng, (1280.0, 720.0))
            };
            let draws = frame(&mut app, &input);
            shown = draws.clone();
            if !finite(&draws) {
                return Err(format!("frame {n}: a draw is not finite"));
            }
            reached.screens.insert(
                format!("{:?}", app.screen)
                    .split('(')
                    .next()
                    .unwrap_or("")
                    .to_string(),
            );
            // No stale handle: what is selected is alive and the human's.
            for &unit in &app.selection {
                let owner = app.game.units().unit_owner(unit);
                if owner != Some(crate::view::HUMAN)
                    || app.game.units().unit_position(unit).is_none()
                {
                    return Err(format!(
                        "frame {n}: the selection holds {unit:?}, owner {owner:?}"
                    ));
                }
            }
            reached.kinds.extend(app.modals.kinds());
            reached.rounds = app.game.round();
            // A policy player that answers whatever is up must not stay on the same thing for ever.
            if policy {
                let now = (
                    format!("{:?}", app.screen),
                    app.modals.kinds().collect::<Vec<_>>(),
                    app.game.round(),
                );
                if now == last.0 {
                    same += 1;
                } else {
                    (last.0, same) = (now, 0);
                }
                if have_art && same > 600 {
                    return Err(format!(
                        "frame {n}: stuck for {same} frames on {:?}",
                        last.0
                    ));
                }
            }
            if app.game.game_over().is_some() {
                break;
            }
        }
        Ok(reached)
    }));
    match run {
        Ok(result) => result.map_err(|why| format!("seed {seed}: {why}")),
        Err(panic) => {
            let why = panic
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            Err(format!("seed {seed}: panic in frame {}: {why}", at.get()))
        }
    }
}

#[test]
fn a_monkey_at_the_keys_and_the_mouse_breaks_nothing() {
    let (seeds, frames): (u64, u32) = if deep() { (64, 6000) } else { (6, 1500) };
    let seeds: Vec<u64> = (0..seeds).collect();
    let results = par_map(&seeds, |&seed| monkey(seed, frames, false));
    let mut all = Reached::default();
    let mut failures = Vec::new();
    for result in results {
        match result {
            Ok(r) => {
                all.rounds = all.rounds.max(r.rounds);
                all.screens.extend(r.screens);
                all.kinds.extend(r.kinds);
            }
            Err(why) => failures.push(why),
        }
    }
    eprintln!(
        "reached: round {}, screens {:?}, prompts {:?}",
        all.rounds, all.screens, all.kinds
    );
    assert!(all.rounds >= 2, "no monkey got past the first round");
    assert!(
        all.screens.len() >= 4,
        "the monkeys saw only {:?}",
        all.screens
    );
    assert!(
        failures.is_empty(),
        "repeat with `monkey(seed, {frames})`:\n{}",
        failures.join("\n")
    );
}

/// A player who answers whatever is up: a prompt gets one of the keys that answer prompts, a screen gets
/// Escape (and Yes when it asks), and the map gets an end of turn now and then, else a random input.
fn policy_input(
    rng: &mut Pcg64,
    app: &crate::view::App,
    n: u32,
    same: u32,
    shown: &[crate::gfx::Draw],
) -> Input {
    use crate::view::Screen;
    let answers = [
        KeyCode::Enter,
        KeyCode::Escape,
        KeyCode::Y,
        KeyCode::Space,
        KeyCode::N,
    ];
    let up = !app.modals.is_empty() || !matches!(app.screen, Screen::Map);
    // Something no key leaves (a choice that must be made): click what is drawn, the way a player would.
    if up && same > 30 {
        let mut controls = super::c1_control::centres(shown);
        // A row of a list is words with no rectangle of their own: click on the words.
        controls.extend(shown.iter().filter_map(|d| match d {
            crate::gfx::Draw::Text { at, .. } => Some((at.0 + 6.0, at.1 - 4.0)),
            _ => None,
        }));
        if !controls.is_empty() {
            let (x, y) = controls[rng.random_range(0..controls.len())];
            let mut click = Input::click(MouseButton::Left, x, y);
            click.mouse = (x, y);
            return click;
        }
    }
    if up {
        // Alternate the leave key and a yes, so that a question asked by Escape is answered.
        let key = if n.is_multiple_of(2) {
            KeyCode::Escape
        } else {
            answers[rng.random_range(0..answers.len())]
        };
        return Input::key(key);
    }
    if rng.random_range(0..8) == 0 {
        return Input::key(KeyCode::Enter);
    }
    random_input(rng, (1280.0, 720.0))
}

#[test]
fn a_player_who_answers_everything_plays_on_and_is_never_stuck() {
    let (seeds, frames): (u64, u32) = if deep() { (32, 6000) } else { (4, 2500) };
    let seeds: Vec<u64> = (0..seeds).collect();
    let results = par_map(&seeds, |&seed| monkey(seed, frames, true));
    let (mut best, mut failures) = (0, Vec::new());
    for result in results {
        match result {
            Ok(r) => best = best.max(r.rounds),
            Err(why) => failures.push(why),
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
    assert!(best >= 6, "the best player reached round {best}");
}
