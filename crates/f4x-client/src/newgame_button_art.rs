//! The new game screens' wooden OK and Cancel without their lettering: the screen's blank wooden
//! plate (`assets/button/wood_64.png` for the wide ones, `wood_30.png`, cut from it, for the small
//! OK of the creation steps; `scripts/button_text_free.py`).

use crate::gfx::{draw_texture_ex, Texture2D};
use macroquad::prelude::*;
use std::cell::RefCell;

use crate::font::{rgb, Style};
use crate::frame::Layout;
use crate::input::Input;
use crate::menu_bar_art::{draw_button, label_font};
use crate::ui;
use crate::view::App;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Board {
    Wide,
    Small,
}

impl Board {
    fn picture(self) -> &'static [u8] {
        match self {
            Board::Wide => include_bytes!("../assets/button/wood_64.png"),
            Board::Small => include_bytes!("../assets/button/wood_30.png"),
        }
    }

    fn offset(self) -> (f32, f32) {
        match self {
            Board::Wide => (1.0, 1.0),
            Board::Small => (0.0, 1.0),
        }
    }

    fn label_at(self, width: f32) -> (f32, f32) {
        match self {
            Board::Wide => (width / 2.0 + 1.0, 2.0),
            Board::Small => (width / 2.0, 2.0),
        }
    }
}

thread_local! {
    static TEXTURES: RefCell<[Option<Texture2D>; 2]> = const { RefCell::new([None, None]) };
}

fn texture(board: Board) -> Texture2D {
    TEXTURES.with(|cache| {
        cache.borrow_mut()[board as usize]
            .get_or_insert_with(|| {
                let tex = Texture2D::from_file_with_format(board.picture(), Some(ImageFormat::Png));
                tex.set_filter(FilterMode::Nearest);
                tex
            })
            .clone()
    })
}

impl App {
    pub(crate) fn draw_board(
        &mut self,
        lay: &Layout,
        board: Board,
        key: &str,
        at: (f32, f32),
        state: ui::Hit,
        fade: f32,
    ) {
        self.draw_board_inked(lay, board, key, at, state, fade, rgb(60, 42, 34));
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_board_inked(
        &mut self,
        lay: &Layout,
        board: Board,
        key: &str,
        at: (f32, f32),
        state: ui::Hit,
        fade: f32,
        ink: Color,
    ) {
        let tex = texture(board);
        let s = lay.scale;
        let size = vec2(tex.width(), tex.height());
        let (ox, oy) = board.offset();
        draw_button(
            &tex,
            lay.point(at.0 - ox, at.1 - oy),
            size * s,
            s,
            state,
            Color::new(1.0, 1.0, 1.0, fade),
        );
        let shift = state.push();
        let style = Style::flat(4, Color::new(ink.r, ink.g, ink.b, fade))
            .shadow()
            .edge(Color::from_rgba(142, 113, 89, (128.0 * fade) as u8))
            .center();
        let (lx, ly) = board.label_at(size.x - ox);
        let label = self.text(key);
        self.draw_styled_in(
            &label_font(),
            (lay.origin.x, lay.origin.y, s),
            &style,
            &label,
            (at.0 + lx + shift, at.1 + ly + shift),
        );
    }

    pub(crate) fn draw_small_ok(
        &mut self,
        lay: &Layout,
        input: &Input,
        at: (f32, f32),
        enabled: bool,
    ) {
        let state = ui::hit(
            lay.rect((at.0 - 1.0, at.1 - 1.0, 32.0, 16.0)),
            enabled,
            input,
        );
        let fade = if enabled { 1.0 } else { 0.5 };
        self.draw_board(lay, Board::Small, "ui.ok", at, state, fade);
    }

    pub(crate) fn board_button_gold(
        &mut self,
        lay: &Layout,
        key: &str,
        at: (f32, f32),
        input: &Input,
    ) -> bool {
        let state = ui::hit(lay.rect((at.0, at.1, 63.0, 14.0)), true, input);
        let gold = rgb(255, 196, 64);
        self.draw_board_inked(lay, Board::Wide, key, at, state, 1.0, gold);
        state.clicked()
    }

    pub(crate) fn board_button(
        &mut self,
        lay: &Layout,
        key: &str,
        at: (f32, f32),
        input: &Input,
    ) -> bool {
        let size = vec2(63.0, 14.0);
        let state = ui::hit(lay.rect((at.0, at.1, size.x, size.y)), true, input);
        self.draw_board(lay, Board::Wide, key, at, state, 1.0);
        state.clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::Board;

    #[test]
    fn the_wooden_buttons_have_the_sizes_of_the_originals() {
        for (board, width) in [(Board::Wide, 64), (Board::Small, 30)] {
            let bytes = board.picture();
            let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
            let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
            assert_eq!((w, h), (width, 15));
        }
    }
}

thread_local! {
    static FRAME: RefCell<Option<Texture2D>> = const { RefCell::new(None) };
    static PLAQUE: RefCell<Option<Texture2D>> = const { RefCell::new(None) };
}

/// Where the inside of the name plate of the new game picture is, and its lines of lettering.
const PLAQUE_AT: (f32, f32) = (24.0, 10.0);
const PLAQUE_MIDDLE: (f32, f32) = (79.0, 62.0);
const PLAQUE_WRAP: f32 = 80.0;
const PLAQUE_LINE: f32 = 28.0;

const TITLE: (f32, f32) = (242.5, 1.0);
const LABEL_X: f32 = 166.0;
const FIRST_ROW: f32 = 39.0;
/// The rows of the picture, and how far apart they are; more rows share the same place.
const PICTURE_ROWS: usize = 4;
const PICTURE_STEP: f32 = 27.0;
const CLOSER_STEP: f32 = 23.0;
/// The last row begins no lower than this, above the Cancel and OK buttons.
const LAST_ROW: f32 = 154.0;
/// Below the row boxes of the picture are only those of its two buttons.
const PICTURE_FOOT: f32 = 160.0;
/// The first box of the options picture.
const BOX: Rect = Rect {
    x: 83.0,
    y: 36.0,
    w: 71.0,
    h: 21.0,
};

/// Where row `i` of so many begins on the options screen: all of them are equally far apart.
pub(crate) fn option_row(i: usize, count: usize) -> f32 {
    let step = if count > PICTURE_ROWS {
        CLOSER_STEP
    } else {
        PICTURE_STEP
    };
    let gaps = count.saturating_sub(1).max(1) as f32;
    FIRST_ROW + step.min((LAST_ROW - FIRST_ROW) / gaps).floor() * i as f32
}

impl App {
    /// The name of the game on the plate of the new game picture: the painted name is covered with blank
    /// leather and the name is written by the font engine, so that it can be translated.
    pub(crate) fn draw_name_plaque(&mut self, lay: &Layout, name: &str) {
        let tex = PLAQUE.with(|f| {
            f.borrow_mut()
                .get_or_insert_with(|| {
                    let tex = Texture2D::from_file_with_format(
                        include_bytes!("../assets/button/options_plaque.png"),
                        Some(ImageFormat::Png),
                    );
                    tex.set_filter(FilterMode::Nearest);
                    tex
                })
                .clone()
        });
        let s = lay.scale;
        let at = lay.point(PLAQUE_AT.0, PLAQUE_AT.1);
        draw_texture_ex(
            &tex,
            at.x,
            at.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(vec2(tex.width() * s, tex.height() * s)),
                ..Default::default()
            },
        );
        let view = (lay.origin.x, lay.origin.y, s);
        let style = Style::inked(5, crate::font::Ink::Set(crate::font_ramp::MENU_WORD))
            .shadow()
            .edge(Color::from_rgba(100, 62, 30, 128))
            .center();
        let lines = self.bm_wrap(5, name, PLAQUE_WRAP);
        let top = PLAQUE_MIDDLE.1 - PLAQUE_LINE * lines.len() as f32 / 2.0;
        for (i, line) in lines.iter().enumerate() {
            let y = top + PLAQUE_LINE * i as f32;
            self.draw_styled(view, &style, line, PLAQUE_MIDDLE.0, y);
        }
    }

    pub(crate) fn draw_options_frame(&mut self, lay: &Layout, labels: &[&str], title: &str) {
        let tex = FRAME.with(|f| {
            f.borrow_mut()
                .get_or_insert_with(|| {
                    let tex = Texture2D::from_file_with_format(
                        include_bytes!("../assets/button/options_frame.png"),
                        Some(ImageFormat::Png),
                    );
                    tex.set_filter(FilterMode::Nearest);
                    tex
                })
                .clone()
        });
        let s = lay.scale;
        // The picture without its row boxes, and one box for each row.
        let (w, h) = (tex.width(), tex.height());
        let foot = Rect::new(0.0, PICTURE_FOOT, w, h - PICTURE_FOOT);
        let mut parts = vec![(Rect::new(0.0, 0.0, w, BOX.y), 0.0), (foot, PICTURE_FOOT)];
        for i in 0..labels.len() {
            let from = Rect {
                y: BOX.y + PICTURE_STEP * (i % PICTURE_ROWS) as f32,
                ..BOX
            };
            let y = option_row(i, labels.len()) + BOX.y - FIRST_ROW;
            parts.push((from, y));
        }
        for (source, y) in parts {
            let at = lay.point(165.0 + source.x, y);
            draw_texture_ex(
                &tex,
                at.x,
                at.y,
                WHITE,
                DrawTextureParams {
                    source: Some(source),
                    dest_size: Some(vec2(source.w * s, source.h * s)),
                    ..Default::default()
                },
            );
        }
        let view = (lay.origin.x, lay.origin.y, s);
        let style = Style::inked(5, crate::font::Ink::Set(crate::font_ramp::MENU_WORD))
            .shadow()
            .edge(Color::from_rgba(100, 62, 30, 128));
        self.draw_styled(view, &style.center(), title, TITLE.0, TITLE.1);
        for (i, label) in labels.iter().enumerate() {
            let y = option_row(i, labels.len());
            self.draw_styled(view, &style, label, LABEL_X, y);
        }
    }
}
