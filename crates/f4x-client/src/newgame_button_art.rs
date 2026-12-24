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
        pressed: bool,
        fade: f32,
    ) {
        self.draw_board_inked(lay, board, key, at, pressed, fade, rgb(60, 42, 34));
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_board_inked(
        &mut self,
        lay: &Layout,
        board: Board,
        key: &str,
        at: (f32, f32),
        pressed: bool,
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
            pressed,
            Color::new(1.0, 1.0, 1.0, fade),
        );
        let shift = if pressed { 1.0 } else { 0.0 };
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
        let held = ui::hit(lay.rect((at.0 - 1.0, at.1 - 1.0, 32.0, 16.0)), true, input).held();
        let fade = if enabled { 1.0 } else { 0.5 };
        self.draw_board(lay, Board::Small, "ui.ok", at, held, fade);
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
        self.draw_board_inked(lay, Board::Wide, key, at, state.held(), 1.0, gold);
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
        self.draw_board(lay, Board::Wide, key, at, state.held(), 1.0);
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
}

const TITLE: (f32, f32) = (242.5, 1.0);
const LABEL_X: f32 = 166.0;
const LABEL_Y: &[f32] = &[39.0, 66.0, 93.0, 120.0];

impl App {
    pub(crate) fn draw_options_frame(&mut self, lay: &Layout, labels: [&str; 4], title: &str) {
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
        let at = lay.point(165.0, 0.0);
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
            .edge(Color::from_rgba(100, 62, 30, 128));
        self.draw_styled(view, &style.center(), title, TITLE.0, TITLE.1);
        for (label, y) in labels.into_iter().zip(LABEL_Y.iter().copied()) {
            self.draw_styled(view, &style, label, LABEL_X, y);
        }
    }
}
