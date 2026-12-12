//! Class 1 (`docs/f4x-client-test-design.md`): a click does what the screen says. The controls of a
//! screen are found by what they do, not listed by hand: a grid of clicks over the design area,
//! with each button, and a look at what changed. A point where a click changes the app is a
//! control.

use super::support::{app, app_with_art, finite, frame, Opener, OPENERS};
use crate::frame::Layout;
use crate::gfx::Draw;
use crate::input::Input;
use crate::view::App;
use f4x_def::testdir::{deep, par_map};
use macroquad::prelude::MouseButton;

/// What a player could tell apart: the screen, the prompts, the round.
fn state(app: &App) -> String {
    format!(
        "{:?} {:?} {}",
        app.screen,
        app.modals.kinds().collect::<Vec<_>>(),
        app.game.round()
    )
}

/// The click points over the design area, `step` design pixels apart, in window pixels.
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

/// The centres of what a frame drew: a button is drawn, so its centre is where to click. Those that
/// fill the window (the background) and the ones too small to be touched are left out, and two that
/// are less than six pixels apart are one. At most `most_points()`, spread over the list.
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

/// How many drawn centres a screen is clicked on in the normal run (a map draws hundreds of tiles).
fn most_points() -> usize {
    if deep() {
        400
    } else {
        12
    }
}

/// What sweeping one opener found.
struct Sweep {
    name: &'static str,
    clicks: usize,
    /// The points where a click changed what the player sees.
    controls: usize,
}

/// Click every point of the grid, with each button, on the screen `opener` opens (opened again
/// whenever a click left it).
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
            // The clock runs, so a scene that waits for its time moves on.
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
            // What the screen shows at rest after the click, against before it: a slider moved, a
            // name box took focus, a page turned, all change the picture and not the state.
            let after_idle = frame(&mut app, &Input::default());
            if state(&app) != before || after_idle != idle {
                found.controls += 1;
            }
            // Back to the screen under test when the click left it.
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

/// The screens a mouse cannot do anything on, each with why. A mouse-only player is stuck on none
/// of these in the original either; a screen that is not here and has no control is a hole.
const KEYBOARD_ONLY: &[(&str, &str)] = &[(
    "new outpost",
    "the box that names a new outpost has only a text field; Enter keeps the name (as in the original's \
     `Change_City_Name_Popup`, outpost_screen.rs)",
)];

/// Sweep every opener (on every thread there is) and say what was wrong.
fn sweep_all(art: bool) {
    // With the art, loading the pictures is the cost: a coarser grid in the normal run.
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
    // Without art a picture button has no rectangle, so a screen may have no control to find here
    // (`MOUSE_NEEDS_ART`); everything else must.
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
    // Loading the pictures of every screen takes about ten seconds: the deep run does it.
    if !deep() {
        eprintln!("SKIPPED c1_control with art: a deep run (F4X_DEEP=1) does it");
        return;
    }
    if app_with_art("c1_control").is_some() {
        sweep_all(true);
    }
}
