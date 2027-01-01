//! A window of rows over a longer list, for the screens that choose among the other wizards
//! (`wizard_pick.rs`, `global_pick.rs`), the wizards of a new game and the screens of settings.

use crate::frame::Layout;
use crate::gfx::draw_rectangle;
use crate::input::Input;
use crate::ui;
use macroquad::prelude::{Color, KeyCode};

/// A list on the screen, with its bar inside it at the right.
pub(crate) type ListBox = (f32, f32, f32, f32);

pub(crate) const BAR_WIDTH: f32 = 4.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Window {
    pub(crate) first: usize,
    pub(crate) shown: usize,
    pub(crate) total: usize,
}

impl Window {
    pub(crate) fn new(first: usize, shown: usize, total: usize) -> Self {
        let mut window = Self {
            first,
            shown,
            total,
        };
        window.first = first.min(window.last_first());
        window
    }

    fn last_first(&self) -> usize {
        self.total.saturating_sub(self.shown)
    }

    pub(crate) fn can_up(&self) -> bool {
        self.first > 0
    }

    pub(crate) fn can_down(&self) -> bool {
        self.first < self.last_first()
    }

    pub(crate) fn moved(self, rows: i32) -> Self {
        let first = (self.first as i64 + i64::from(rows)).clamp(0, self.last_first() as i64);
        Self {
            first: first as usize,
            ..self
        }
    }

    /// The window moved so that the row is in it.
    pub(crate) fn showing(self, row: usize) -> Self {
        let below = (row + 1).saturating_sub(self.first + self.shown);
        let above = self.first.saturating_sub(row);
        self.moved(below as i32 - above as i32)
    }

    pub(crate) fn rows(&self) -> std::ops::Range<usize> {
        self.first..(self.first + self.shown).min(self.total)
    }

    pub(crate) fn scrolls(&self) -> bool {
        self.total > self.shown
    }
}

pub(crate) fn step(wheel_y: f32, up_key: bool, down_key: bool) -> i32 {
    let by_wheel = if wheel_y > 0.0 {
        -1
    } else if wheel_y < 0.0 {
        1
    } else {
        0
    };
    by_wheel - i32::from(up_key) + i32::from(down_key)
}

/// Where the handle of the bar is, and how long.
fn handle(list: ListBox, window: &Window) -> (f32, f32) {
    let total = window.total.max(1) as f32;
    let length = (list.3 * window.shown as f32 / total).min(list.3);
    (list.1 + list.3 * window.first as f32 / total, length)
}

/// The first row when the bar is held at this height.
fn row_at_handle(list: ListBox, window: &Window, y: f32) -> usize {
    let part = ((y - list.1) / list.3).clamp(0.0, 1.0);
    (part * window.total as f32 - window.shown as f32 / 2.0)
        .round()
        .max(0.0) as usize
}

/// The window where the mouse holds its bar, if it does.
pub(crate) fn dragged(lay: &Layout, list: ListBox, window: Window, input: &Input) -> Window {
    let bar = (list.0 + list.2 - BAR_WIDTH, list.1, BAR_WIDTH, list.3);
    if !window.scrolls() || !ui::hit(lay.rect(bar), true, input).held() {
        return window;
    }
    let y = (input.mouse_position().1 - lay.origin.y) / lay.scale;
    Window::new(row_at_handle(list, &window, y), window.shown, window.total)
}

/// The window after the wheel over its list and the mouse on its bar.
pub(crate) fn by_mouse(lay: &Layout, list: ListBox, window: Window, input: &Input) -> Window {
    let over = ui::hit(lay.rect(list), true, input).hovered();
    let rows = if over {
        step(input.mouse_wheel().1, false, false)
    } else {
        0
    };
    dragged(lay, list, window.moved(rows), input)
}

/// The window after Page Up and Page Down, which move it by what it shows.
pub(crate) fn by_page(window: Window, input: &Input) -> Window {
    let pages = i32::from(input.key_pressed(KeyCode::PageDown))
        - i32::from(input.key_pressed(KeyCode::PageUp));
    window.moved(pages * window.shown as i32)
}

pub(crate) fn draw_bar(lay: &Layout, list: ListBox, window: &Window) {
    let left = list.0 + list.2 - BAR_WIDTH;
    let track = lay.rect((left, list.1, BAR_WIDTH, list.3));
    let dark = Color::new(0.0, 0.0, 0.0, 0.5);
    draw_rectangle(track.x, track.y, track.w, track.h, dark);
    let (top, length) = handle(list, window);
    let r = lay.rect((left, top, BAR_WIDTH, length));
    draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.75, 0.6, 0.35, 1.0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_reaches_both_ends_of_its_list() {
        let list = (10.0, 20.0, 50.0, 90.0);
        let w = Window::new(0, 9, 29);
        assert_eq!(row_at_handle(list, &w, list.1), 0);
        let end = Window::new(row_at_handle(list, &w, list.1 + list.3), w.shown, w.total);
        assert!(!end.can_down());
        let (top, length) = handle(list, &end);
        assert!((top + length - list.1 - list.3).abs() < 0.01);
    }

    #[test]
    fn a_list_that_fits_does_not_scroll() {
        let w = Window::new(3, 4, 3);
        assert_eq!(
            (w.first, w.scrolls(), w.can_up(), w.can_down()),
            (0, false, false, false)
        );
        assert_eq!(w.moved(1), w);
        assert_eq!(w.rows(), 0..3);
    }

    #[test]
    fn a_longer_list_moves_a_row_at_a_time_and_stops_at_both_ends() {
        let mut w = Window::new(0, 2, 5);
        assert!(w.scrolls() && !w.can_up() && w.can_down());
        w = w.moved(1);
        assert_eq!((w.first, w.rows()), (1, 1..3));
        w = w.moved(10);
        assert_eq!((w.first, w.can_down(), w.can_up()), (3, false, true));
        assert_eq!(w.rows(), 3..5);
        assert_eq!(w.moved(-10).first, 0);
    }

    #[test]
    fn the_page_keys_move_by_what_is_shown_and_reach_every_row() {
        let w = Window::new(0, 4, 10);
        let down = by_page(w, &Input::key(KeyCode::PageDown));
        assert_eq!(down.rows(), 4..8);
        let end = by_page(down, &Input::key(KeyCode::PageDown));
        assert_eq!(end.rows(), 6..10);
        assert_eq!(by_page(down, &Input::key(KeyCode::PageUp)), w);
    }

    #[test]
    fn the_window_follows_the_row() {
        let w = Window::new(0, 9, 29);
        assert_eq!(w.showing(3), w);
        let down = w.showing(11);
        assert_eq!(down.first, 3);
        assert_eq!(down.showing(1).first, 1);
    }

    #[test]
    fn a_first_row_past_the_end_is_pulled_back_when_the_list_shrinks() {
        assert_eq!(Window::new(9, 2, 4).first, 2);
    }

    #[test]
    fn the_wheel_and_the_keys_agree_on_the_direction() {
        assert_eq!(step(1.0, false, false), -1);
        assert_eq!(step(-1.0, false, false), 1);
        assert_eq!(step(0.0, true, false), -1);
        assert_eq!(step(0.0, false, true), 1);
        assert_eq!(step(0.0, true, true), 0);
    }
}
