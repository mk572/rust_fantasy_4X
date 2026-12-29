//! The list of wizards of the new-game steps Select Wizard and Select Picture: a row each with the
//! portrait, the name, the realms and the retorts, as many as the content and its mods have. The
//! left page tells about the one picked.

use crate::create_screen::{CreateState, Step};
use crate::frame::Layout;
use crate::gfx::{draw_rectangle, draw_rectangle_lines, draw_texture_ex};
use crate::input::Input;
use crate::newgame_button_art::Board;
use crate::newgame_flow::{ng_ink, ng_title, SHELF_ORDER};
use crate::scroll::{self, Window};
use crate::ui;
use crate::view::App;
use f4x_core::wizard::entity::portrait_of;
use f4x_core::wizard::magic::Retort;
use f4x_def::rules::Realm;
use macroquad::prelude::*;

/// The list, and in it the bar at its right.
const LIST: (f32, f32, f32, f32) = (165.0, 17.0, 151.0, 162.0);
const BAR_WIDTH: f32 = 4.0;
const ROW: f32 = 18.0;
const ROWS: usize = 9;
const FACE: (f32, f32) = (17.0, 16.0);
const NAME_X: f32 = 20.0;
const REALMS_X: f32 = 71.0;
const REALM_STEP: f32 = 7.0;
/// The realms stand in rows of this many.
const REALMS_ACROSS: usize = 3;
const RETORTS_X: f32 = 93.0;
const LINE: f32 = 7.0;
const LINES: usize = 2;
const BUTTONS_Y: f32 = 182.0;
pub(crate) const BACK_X: f32 = 165.0;
const CUSTOM_X: f32 = 209.0;
const OK_X: f32 = 286.0;

struct Row {
    num: u16,
    name: String,
    realms: Vec<Realm>,
    retorts: Vec<Retort>,
}

fn row_top(shown: usize) -> f32 {
    LIST.1 + ROW * shown as f32
}

/// The window moved so that the row is in it.
fn showing(window: Window, row: usize) -> Window {
    let below = (row + 1).saturating_sub(window.first + window.shown);
    let above = window.first.saturating_sub(row);
    window.moved(below as i32 - above as i32)
}

/// Where the handle of the bar is, and how long.
fn handle(window: &Window) -> (f32, f32) {
    let total = window.total.max(1) as f32;
    let length = (LIST.3 * window.shown as f32 / total).min(LIST.3);
    (LIST.1 + LIST.3 * window.first as f32 / total, length)
}

/// The first row when the bar is held at this height.
fn row_at_handle(window: &Window, y: f32) -> usize {
    let part = ((y - LIST.1) / LIST.3).clamp(0.0, 1.0);
    (part * window.total as f32 - window.shown as f32 / 2.0)
        .round()
        .max(0.0) as usize
}

impl App {
    fn wizard_rows(&self) -> Vec<Row> {
        let defs = self.game.content().rules.wizards.defs();
        let row = |num: u16| {
            let build = self.game.preset_build(num);
            Row {
                num,
                name: self.names.wizard(num).to_string(),
                realms: SHELF_ORDER
                    .iter()
                    .copied()
                    .filter(|&r| build.as_ref().is_some_and(|b| b.books_in(r) > 0))
                    .collect(),
                retorts: build.map_or_else(Vec::new, |b| b.retorts.iter().copied().collect()),
            }
        };
        defs.iter().map(|w| row(w.num)).collect()
    }

    /// The retorts in the lines a row has for them; what does not fit is told on the left page.
    fn retort_cell(&self, retorts: &[Retort]) -> Vec<String> {
        let names: Vec<String> = retorts.iter().map(|&r| self.retort_name(r)).collect();
        let width = LIST.2 - BAR_WIDTH - RETORTS_X - 2.0;
        let mut lines = self.bm_wrap(0, &names.join(", "), width);
        if lines.len() > LINES {
            lines.truncate(LINES);
            if let Some(last) = lines.last_mut() {
                last.push_str("...");
            }
        }
        lines
    }

    fn draw_small_face(&mut self, lay: &Layout, num: u16, at: (f32, f32)) {
        let entry = self.art.wizard(portrait_of(num)).portrait;
        if let Some(tex) = self.art.picture(&entry, 0, 0).cloned() {
            let r = lay.rect((at.0, at.1, FACE.0, FACE.1));
            let params = DrawTextureParams {
                dest_size: Some(vec2(r.w, r.h)),
                ..Default::default()
            };
            draw_texture_ex(&tex, r.x, r.y, WHITE, params);
        }
    }

    fn draw_wizard_row(&mut self, lay: &Layout, row: &Row, top: f32, ink: u8, picture: bool) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        self.draw_small_face(lay, row.num, (LIST.0 + 1.0, top + 1.0));
        let name = (LIST.0 + NAME_X, top + 5.0);
        self.draw_styled(view, &ng_ink(1, 2), &row.name, name.0 + 1.0, name.1 + 1.0);
        self.draw_styled(view, &ng_ink(1, ink), &row.name, name.0, name.1);
        if picture {
            return;
        }
        let deep = row.realms.len().div_ceil(REALMS_ACROSS);
        for (i, realm) in row.realms.iter().enumerate() {
            let (across, down) = (i % REALMS_ACROSS, i / REALMS_ACROSS);
            let at = (
                LIST.0 + REALMS_X + REALM_STEP * across as f32,
                top + 5.0 - 3.5 * (deep - 1) as f32 + REALM_STEP * down as f32,
            );
            self.draw_symbols(view, &realm.symbol().to_string(), at, None);
        }
        let lines = self.retort_cell(&row.retorts);
        let first = top + 6.0 - LINE / 2.0 * lines.len().saturating_sub(1) as f32;
        for (i, line) in lines.iter().enumerate() {
            let (x, y) = (LIST.0 + RETORTS_X, first + LINE * i as f32);
            self.draw_styled(view, &ng_ink(0, ink), line, x, y);
        }
    }

    fn draw_list_bar(&mut self, lay: &Layout, window: &Window) {
        let left = LIST.0 + LIST.2 - BAR_WIDTH;
        let track = lay.rect((left, LIST.1, BAR_WIDTH, LIST.3));
        draw_rectangle(
            track.x,
            track.y,
            track.w,
            track.h,
            Color::new(0.0, 0.0, 0.0, 0.5),
        );
        let (top, length) = handle(window);
        let r = lay.rect((left, top, BAR_WIDTH, length));
        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.75, 0.6, 0.35, 1.0));
    }
}

impl CreateState {
    /// Select Wizard, or Select Picture for a wizard of the player's own.
    pub(crate) fn step_wizard(
        &mut self,
        app: &mut App,
        lay: &Layout,
        picture: bool,
        input: &Input,
    ) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let rows = app.wizard_rows();
        let live = self.ng_input();
        let title = app.text(if picture {
            "create.select_picture"
        } else {
            "create.select_wizard"
        });
        app.draw_styled(view, &ng_title().center(), &title, 242.0, 1.0);

        let mut picked = rows
            .iter()
            .position(|r| Some(r.num) == self.wizard)
            .unwrap_or(0);
        let mut window = Window::new(self.first_row, ROWS, rows.len());
        if live {
            let by = i32::from(input.key_pressed(KeyCode::Down))
                - i32::from(input.key_pressed(KeyCode::Up));
            if by != 0 {
                let last = rows.len().saturating_sub(1) as i32;
                picked = (picked as i32 + by).clamp(0, last) as usize;
                window = showing(window, picked);
            }
            window = window.moved(scroll::step(input.mouse_wheel().1, false, false));
            let bar = (LIST.0 + LIST.2 - BAR_WIDTH, LIST.1, BAR_WIDTH, LIST.3);
            if window.scrolls() && ui::hit(lay.rect(bar), true, input).held() {
                let y = (input.mouse_position().1 - lay.origin.y) / lay.scale;
                window = Window::new(row_at_handle(&window, y), ROWS, rows.len());
            }
        }

        App::dark_box(lay, LIST);
        let width = LIST.2 - if window.scrolls() { BAR_WIDTH } else { 0.0 };
        for (shown, n) in window.rows().enumerate() {
            let top = row_top(shown);
            let area = lay.rect((LIST.0, top, width, ROW));
            let state = ui::hit(area, live, input);
            if state.clicked() {
                picked = n;
            }
            if picked == n {
                draw_rectangle(
                    area.x,
                    area.y,
                    area.w,
                    area.h,
                    Color::new(1.0, 0.85, 0.5, 0.2),
                );
                let edge = Color::new(1.0, 0.95, 0.6, 0.9);
                draw_rectangle_lines(area.x, area.y, area.w, area.h, lay.scale, edge);
            }
            let ink = if picked == n || state.hovered() {
                176
            } else {
                50
            };
            app.draw_wizard_row(lay, &rows[n], top, ink, picture);
        }
        if window.scrolls() {
            app.draw_list_bar(lay, &window);
        }
        self.first_row = window.first;
        self.wizard = rows.get(picked).map(|r| r.num);
        if let Some(row) = rows.get(picked) {
            self.tell_of_wizard(app, lay, row, picture);
        }
        self.wizard_buttons(app, lay, rows.get(picked), picture, input);
    }

    fn tell_of_wizard(&mut self, app: &mut App, lay: &Layout, row: &Row, picture: bool) {
        let entry = app.art.wizard(portrait_of(row.num)).portrait;
        app.draw_pic(lay, &entry, 0, 0, 24.0, 10.0);
        app.ng_name(lay, &row.name);
        if picture {
            return;
        }
        if let Some(build) = app.game.preset_build(row.num) {
            self.ng_shelf(app, lay, &row.realms, &|r| build.books_in(r));
            app.draw_retort_help(lay, &row.retorts);
        }
    }

    /// Custom and OK; Back is the one every step has.
    fn wizard_buttons(
        &mut self,
        app: &mut App,
        lay: &Layout,
        row: Option<&Row>,
        picture: bool,
        input: &Input,
    ) {
        let live = self.ng_input();
        // The easiest game is for the ready-made wizards only, as in the original.
        if !picture && app.options.difficulty > 0 {
            let area = lay.rect((CUSTOM_X, BUTTONS_Y, 63.0, 14.0));
            let state = ui::hit(area, live, input);
            let at = (CUSTOM_X, BUTTONS_Y);
            app.draw_board(lay, Board::Wide, "create.custom", at, state, 1.0);
            if state.clicked() {
                self.pick_custom(app);
                return;
            }
        }
        app.draw_small_ok(lay, input, (OK_X, BUTTONS_Y), live && row.is_some());
        let area = lay.rect((OK_X - 1.0, BUTTONS_Y - 1.0, 32.0, 16.0));
        let ok = ui::hit(area, live, input).clicked()
            || live && (input.key_pressed(KeyCode::Enter) || input.key_pressed(KeyCode::KpEnter));
        if let Some(row) = row.filter(|_| ok) {
            self.take_wizard(app, row.num, picture);
        } else if input.key_pressed(KeyCode::Escape) && live {
            self.create_back(app);
        }
    }

    fn pick_custom(&mut self, app: &mut App) {
        self.pick_preset(app, None);
        self.custom = true;
        self.step = Step::Portrait;
    }

    fn take_wizard(&mut self, app: &mut App, num: u16, picture: bool) {
        if picture {
            self.build.portrait = Some(portrait_of(num));
            self.build.name = app.names.wizard(num).to_string();
        } else {
            self.pick_preset(app, Some(num));
            self.custom = false;
        }
        self.step = Step::Name;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn click(at: (f32, f32)) -> Input {
        let r = Layout::new().rect((at.0, at.1, 0.0, 0.0));
        Input::click(MouseButton::Left, r.x, r.y)
    }

    #[test]
    fn the_list_and_its_buttons_do_not_touch_and_a_row_holds_its_realms() {
        assert!(row_top(ROWS) <= LIST.1 + LIST.3);
        const { assert!(LIST.1 + LIST.3 < BUTTONS_Y) };
        const { assert!(BACK_X + 30.0 < CUSTOM_X && CUSTOM_X + 64.0 < OK_X) };
        let deep = SHELF_ORDER.len().div_ceil(REALMS_ACROSS) as f32;
        assert!(deep * REALM_STEP <= ROW);
        assert!(REALMS_X + REALM_STEP * REALMS_ACROSS as f32 <= RETORTS_X);
    }

    #[test]
    fn the_names_and_the_retorts_of_every_version_fit_their_columns() {
        for (version, app) in crate::newgame_flow::tests::every_version() {
            for row in app.wizard_rows() {
                let name = app.bm_wrap(1, &row.name, REALMS_X - NAME_X - 1.0);
                assert_eq!(name.len(), 1, "{version}: {}", row.name);
                let cell = app.retort_cell(&row.retorts);
                let cut = cell.last().is_some_and(|l| l.ends_with("..."));
                assert!(!cut, "{version}: {} {cell:?}", row.name);
            }
        }
    }

    #[test]
    fn the_window_follows_the_row_and_the_bar_reaches_both_ends() {
        let w = Window::new(0, ROWS, ROWS + 20);
        assert_eq!(showing(w, 3), w);
        let down = showing(w, ROWS + 2);
        assert_eq!(down.first, 3);
        assert_eq!(showing(down, 1).first, 1);
        assert_eq!(row_at_handle(&w, LIST.1), 0);
        let end = Window::new(row_at_handle(&w, LIST.1 + LIST.3), ROWS, w.total);
        assert!(!end.can_down());
        let (top, length) = handle(&end);
        assert!((top + length - LIST.1 - LIST.3).abs() < 0.01);
    }

    #[test]
    fn a_click_picks_a_row_and_ok_takes_that_wizard() {
        let mut app = App::for_test();
        let mut state = CreateState::empty();
        let lay = Layout::new();
        let second = app.game.content().rules.wizards.defs()[1].num;
        let row = click((LIST.0 + 30.0, row_top(1) + ROW / 2.0));
        state.step_wizard(&mut app, &lay, false, &row);
        assert_eq!((state.wizard, state.step), (Some(second), Step::Wizard));
        let ok = click((OK_X + 10.0, BUTTONS_Y + 5.0));
        state.step_wizard(&mut app, &lay, false, &ok);
        assert_eq!((state.preset, state.step), (Some(second), Step::Name));
        assert!(!state.custom);
    }

    #[test]
    fn the_down_key_scrolls_to_the_last_wizard_and_no_further() {
        let mut app = App::for_test();
        let mut state = CreateState::empty();
        let lay = Layout::new();
        let nums: Vec<u16> = (app.game.content().rules.wizards.defs().iter())
            .map(|w| w.num)
            .collect();
        for _ in 0..nums.len() + 2 {
            state.step_wizard(&mut app, &lay, false, &Input::key(KeyCode::Down));
        }
        assert_eq!(state.wizard, nums.last().copied());
        assert_eq!(state.first_row, nums.len().saturating_sub(ROWS));
    }

    #[test]
    fn custom_leads_to_the_pictures_and_the_easiest_game_has_none() {
        let mut app = App::for_test();
        let lay = Layout::new();
        let custom = click((CUSTOM_X + 20.0, BUTTONS_Y + 5.0));
        app.options.difficulty = 0;
        let mut state = CreateState::empty();
        state.step_wizard(&mut app, &lay, false, &custom);
        assert_eq!(state.step, Step::Wizard);
        app.options.difficulty = 1;
        state.step_wizard(&mut app, &lay, false, &custom);
        assert_eq!((state.custom, state.step), (true, Step::Portrait));
        let ok = click((OK_X + 10.0, BUTTONS_Y + 5.0));
        let num = state.wizard.expect("a picture is picked");
        state.step_wizard(&mut app, &lay, true, &ok);
        assert_eq!(state.build.portrait, Some(portrait_of(num)));
        assert_eq!((state.preset, state.step), (None, Step::Name));
    }
}
