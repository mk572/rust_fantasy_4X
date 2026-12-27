//! Class 1 (`docs/f4x-client-test-design.md`): a click does what the screen says.

use super::support::{app, app_with_art, finite, frame, Opener, OPENERS};
use crate::frame::Layout;
use crate::gfx::Draw;
use crate::input::Input;
use crate::view::App;
use f4x_def::testdir::{deep, par_map};
use macroquad::prelude::MouseButton;

fn state(app: &App) -> String {
    format!(
        "{:?} {:?} {}",
        app.screen,
        app.modals.kinds().collect::<Vec<_>>(),
        app.game.round()
    )
}

fn grid(step: usize) -> Vec<(f32, f32)> {
    let lay = Layout::new();
    let mut points = Vec::new();
    let mut y = step / 2;
    while y < crate::resolution::DESIGN_H as usize {
        let mut x = step / 2;
        while x < crate::resolution::DESIGN_W as usize {
            let at = lay.point(x as f32, y as f32);
            points.push((at.x, at.y));
            x += step;
        }
        y += step;
    }
    points
}

pub(super) fn centres(draws: &[Draw]) -> Vec<(f32, f32)> {
    let (width, height) = crate::frame::window_size();
    let mut out: Vec<(f32, f32)> = Vec::new();
    for draw in draws {
        let (x, y, w, h) = match draw {
            Draw::Rect {
                rect,
                outline: false,
                ..
            } => *rect,
            Draw::Texture { at, size } => (at.0, at.1, size.0, size.1),
            _ => continue,
        };
        if w >= width * 0.9 && h >= height * 0.9 || w < 2.0 || h < 2.0 {
            continue;
        }
        let at = (x + w / 2.0, y + h / 2.0);
        if at.0 >= 0.0
            && at.1 >= 0.0
            && at.0 < width
            && at.1 < height
            && !out
                .iter()
                .any(|o| (o.0 - at.0).abs() < 6.0 && (o.1 - at.1).abs() < 6.0)
        {
            out.push(at);
        }
    }
    let most = most_points();
    if out.len() > most {
        let step = out.len() as f32 / most as f32;
        out = (0..most).map(|n| out[(n as f32 * step) as usize]).collect();
    }
    out
}

fn most_points() -> usize {
    if deep() {
        400
    } else {
        12
    }
}

struct Sweep {
    name: &'static str,
    clicks: usize,
    controls: usize,
}

fn sweep(opener: &Opener, step: usize, art: bool) -> Result<Sweep, String> {
    let make = || {
        if art {
            app_with_art("c1_control").ok_or("no art".to_string())
        } else {
            Ok(app())
        }
    };
    let mut app = make()?;
    (opener.open)(&mut app);
    frame(&mut app, &Input::default());
    let opened = state(&app);
    let mut found = Sweep {
        name: opener.name,
        clicks: 0,
        controls: 0,
    };
    let mut idle = frame(&mut app, &Input::default());
    let mut seconds = 0.0;
    let mut points = centres(&idle);
    points.extend(grid(step));
    for (x, y) in points {
        for button in [MouseButton::Left, MouseButton::Right] {
            seconds += 1.0;
            crate::gfx::headless::set_time(seconds);
            let before = state(&app);
            let draws = frame(&mut app, &Input::click(button, x, y));
            found.clicks += 1;
            if !finite(&draws) {
                return Err(format!(
                    "{}: a click at ({x}, {y}) drew a non-finite number",
                    opener.name
                ));
            }
            let after_idle = frame(&mut app, &Input::default());
            if state(&app) != before || after_idle != idle {
                found.controls += 1;
            }
            if state(&app) != opened {
                app = make()?;
                (opener.open)(&mut app);
                idle = frame(&mut app, &Input::default());
            } else {
                idle = after_idle;
            }
        }
    }
    Ok(found)
}

const KEYBOARD_ONLY: &[(&str, &str)] = &[(
    "new outpost",
    "the box that names a new outpost has only a text field; Enter keeps the name (as in the original's \
     `Change_City_Name_Popup`, outpost_screen.rs)",
)];

fn sweep_all(art: bool) {
    let step = if deep() { 8 } else { 40 };
    let openers: Vec<&Opener> = OPENERS.iter().collect();
    let results = par_map(&openers, |o| {
        std::panic::catch_unwind(|| sweep(o, step, art)).unwrap_or_else(|p| {
            let why = p
                .downcast_ref::<String>()
                .cloned()
                .or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string()))
                .unwrap_or_default();
            Err(format!("{}: panic: {why}", o.name))
        })
    });
    let mut errors = Vec::new();
    let mut dead = Vec::new();
    for result in results {
        match result {
            Ok(s) if s.controls == 0 && !KEYBOARD_ONLY.iter().any(|&(n, _)| n == s.name) => {
                dead.push(format!("{} ({} clicks)", s.name, s.clicks))
            }
            Ok(_) => {}
            Err(why) => errors.push(why),
        }
    }
    assert!(errors.is_empty(), "{errors:#?}");
    assert!(dead.is_empty(), "no click changes anything on: {dead:#?}");
}

#[test]
fn a_click_anywhere_on_any_screen_or_prompt_breaks_nothing() {
    let step = if deep() { 6 } else { 80 };
    let openers: Vec<&Opener> = OPENERS.iter().collect();
    let results = par_map(&openers, |o| {
        std::panic::catch_unwind(|| sweep(o, step, false))
            .unwrap_or_else(|_| Err(format!("{}: panic", o.name)))
    });
    let errors: Vec<String> = results.into_iter().filter_map(Result::err).collect();
    assert!(errors.is_empty(), "{errors:#?}");
}

#[test]
fn with_the_art_every_screen_and_prompt_has_a_control_a_click_finds() {
    if !deep() {
        eprintln!("SKIPPED c1_control with art: a deep run (F4X_DEEP=1) does it");
        return;
    }
    if app_with_art("c1_control").is_some() {
        sweep_all(true);
    }
}

/// Where the pictures of a frame are, without those that light a button up.
fn picture_places(app: &mut crate::view::App, input: &Input) -> Vec<(f32, f32)> {
    (super::support::frame(app, input).iter())
        .filter_map(|d| match d {
            Draw::Texture { at, .. } => Some(*at),
            _ => None,
        })
        .collect()
}

#[test]
fn a_button_lights_up_under_the_mouse_and_moves_only_while_it_is_pressed() {
    let Some(mut app) = super::support::app_with_art("a button lights up") else {
        return;
    };
    app.open_options();
    let mouse = crate::frame::Layout::new().point(280.0, 45.0).into();
    let over = Input {
        mouse,
        ..Input::default()
    };
    let held = Input {
        buttons_down: vec![MouseButton::Left],
        ..over.clone()
    };
    let away = picture_places(&mut app, &Input::default());
    let lit = picture_places(&mut app, &over);
    let pushed = picture_places(&mut app, &held);
    assert_eq!(lit.len(), away.len() + 1, "one picture more: the light");
    assert!(lit.iter().all(|at| away.contains(at)), "nothing moves");
    assert_eq!(pushed.len(), lit.len());
    assert!(pushed.iter().any(|at| !away.contains(at)), "it moves");
}
