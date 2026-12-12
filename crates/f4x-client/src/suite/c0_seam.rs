//! The seam itself (`gfx.rs`): a frame runs with no window, draws what the game shows, and does
//! not depend on anything but the game, the input, the clock and the window it is given.

use super::support::{app, finite, frame, OPENERS};
use crate::gfx::{headless, Draw};
use crate::input::Input;

#[test]
fn a_frame_runs_with_no_window_and_draws() {
    let mut app = app();
    let draws = frame(&mut app, &Input::default());
    assert!(!draws.is_empty(), "the map frame drew nothing");
    assert!(draws
        .iter()
        .any(|d| matches!(d, Draw::Texture { .. } | Draw::Rect { .. })));
    assert!(finite(&draws));
}

#[test]
fn two_games_from_one_start_draw_the_same_frame_at_the_same_time() {
    let draws = || {
        let mut app = app();
        headless::set_time(5.0);
        frame(&mut app, &Input::default())
    };
    assert_eq!(draws(), draws());
}

#[test]
fn the_clock_the_test_sets_is_the_clock_the_frame_reads() {
    // Some screen animates by the clock: at another time it draws another picture.
    let mut by_clock = Vec::new();
    for opener in OPENERS {
        let at = |seconds: f64| {
            let mut app = app();
            (opener.open)(&mut app);
            headless::set_time(seconds);
            frame(&mut app, &Input::default())
        };
        let first = at(0.0);
        if at(1.3) != first {
            by_clock.push(opener.name);
        }
    }
    assert!(!by_clock.is_empty(), "no screen draws by the clock");
}

#[test]
fn a_window_of_any_size_draws_finite_rectangles() {
    for (w, h) in [
        (320.0, 200.0),
        (640.0, 400.0),
        (1280.0, 720.0),
        (1920.0, 1080.0),
        (3840.0, 2160.0),
        (200.0, 900.0),
    ] {
        let mut app = app();
        headless::set_screen(w, h);
        let draws = frame(&mut app, &Input::default());
        assert!(!draws.is_empty(), "{w}x{h}");
        assert!(finite(&draws), "{w}x{h}: a draw is not finite");
    }
}
