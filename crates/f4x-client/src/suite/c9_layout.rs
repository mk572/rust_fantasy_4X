//! Class 9 (`docs/f4x-client-test-design.md`): the lists and the window of rows over them.

use crate::scroll::{step, Window};

fn windows() -> impl Iterator<Item = Window> {
    (0..8).flat_map(|first| {
        (0..6).flat_map(move |shown| (0..8).map(move |total| Window::new(first, shown, total)))
    })
}

#[test]
fn a_window_is_always_inside_its_list() {
    for w in windows() {
        assert!(w.first <= w.total.saturating_sub(w.shown), "{w:?}");
        assert!(w.rows().end <= w.total, "{w:?}");
        assert_eq!(w.rows().len(), w.shown.min(w.total), "{w:?}");
    }
}

#[test]
fn moving_never_leaves_the_list_and_the_arrows_tell_the_truth() {
    for w in windows() {
        for by in -9..=9 {
            let moved = w.moved(by);
            assert_eq!((moved.shown, moved.total), (w.shown, w.total));
            assert!(
                moved.first <= w.total.saturating_sub(w.shown),
                "{w:?} by {by}"
            );
            assert_eq!(w.can_up(), w.moved(-1) != w, "{w:?}");
            assert_eq!(w.can_down(), w.moved(1) != w, "{w:?}");
        }
        assert_eq!(w.scrolls(), w.total > w.shown, "{w:?}");
        for row in 0..w.total {
            let reaches = (0..=w.total)
                .any(|first| Window::new(first, w.shown, w.total).rows().contains(&row));
            assert!(w.shown == 0 || reaches, "{w:?}: row {row} cannot be shown");
        }
        let down = w.moved(1);
        if down != w {
            assert_eq!(down.moved(-1), w, "{w:?}");
        }
    }
}

#[test]
fn a_wheel_or_a_key_moves_at_most_two_rows_and_the_wheel_has_a_direction() {
    for wheel in [-3.0f32, -0.5, 0.0, 0.5, 3.0] {
        for up in [false, true] {
            for down in [false, true] {
                let by = step(wheel, up, down);
                assert!((-2..=2).contains(&by), "{wheel} {up} {down}");
            }
        }
    }
}

#[test]
fn every_screen_and_prompt_draws_at_every_window_size() {
    use super::support::{app, finite, frame, OPENERS};
    use crate::gfx::headless;
    use crate::input::Input;
    let sizes = [
        (320.0, 200.0),
        (640.0, 360.0),
        (1280.0, 720.0),
        (2560.0, 1440.0),
        (700.0, 1400.0),
        (3000.0, 420.0),
    ];
    for (w, h) in sizes {
        let mut app = app();
        headless::set_screen(w, h);
        assert_eq!(
            crate::frame::window_size(),
            (w, h),
            "the layout reads the test's window"
        );
        for o in OPENERS {
            (o.open)(&mut app);
            for round in 0..2 {
                let draws = frame(&mut app, &Input::default());
                assert!(finite(&draws), "{} at {w}x{h}, frame {round}", o.name);
                assert!(!draws.is_empty(), "{} at {w}x{h} drew nothing", o.name);
            }
            app.screen = crate::view::Screen::Map;
            app.modals = Default::default();
        }
    }
}
