//! The one way the client draws text in the original's bitmap fonts: a [`Style`] (font, ink,
//! effect, alignment) and [`App::draw_styled`], which draws it, and one word wrapper,
//! [`App::bm_wrap`].

use f4x_lang::symbol::stat;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::gfx::BmFont;
use macroquad::prelude::*;
use macroquad_bitmap_font_engine as bm;

use crate::frame::Align;
use crate::view::App;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Ink {
    Nearest(Color),
    Set(usize),
    Flat(Color),
}

pub(crate) const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
}

pub(crate) const SURVEY_EDGE: Color = rgb(0x5D, 0x5D, 0x79);

pub(crate) const EDGE_BLACK: Color = rgb(0, 0, 0);

pub(crate) use bm::Effect;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Style {
    pub(crate) font: usize,
    pub(crate) ink: Ink,
    pub(crate) effect: Effect,
    pub(crate) edge: Color,
    pub(crate) highlight: Option<Color>,
    pub(crate) highlight_edge: Option<Color>,
    pub(crate) align: Align,
}

impl Style {
    fn new(font: usize, ink: Ink) -> Style {
        Style {
            font,
            ink,
            effect: Effect::Plain,
            edge: EDGE_BLACK,
            highlight: None,
            highlight_edge: None,
            align: Align::Left,
        }
    }

    pub(crate) fn nearest(font: usize, color: Color) -> Style {
        Style::new(font, Ink::Nearest(color))
    }

    pub(crate) fn sh_nearest(font: usize, color: Color) -> Style {
        Style::nearest(font, color).shadow()
    }

    pub(crate) fn sh_set(font: usize, set: usize) -> Style {
        Style::set(font, set).shadow()
    }

    pub(crate) fn shadowed(font: usize) -> Style {
        Style::sh_nearest(font, WHITE)
    }

    pub(crate) fn set(font: usize, set: usize) -> Style {
        Style::new(font, Ink::Set(set))
    }

    pub(crate) fn list_text(font: usize) -> Style {
        Style::inked(font, Ink::Set(crate::font_ramp::LIST_TEXT))
            .shadow()
            .edge(rgb(0x10, 0x0C, 0x20))
    }

    pub(crate) fn city_list_text(font: usize) -> Style {
        Style::inked(font, Ink::Set(crate::font_ramp::CITY_LIST_TEXT))
            .shadow()
            .edge(rgb(0x10, 0x0C, 0x20))
    }

    pub(crate) fn unit_view(font: usize) -> Style {
        let ramp = match font {
            4 => crate::font_ramp::UV_TITLE,
            _ => crate::font_ramp::UV_STATS,
        };
        Style::inked(font, Ink::Set(ramp))
            .effect(Effect::Outline)
            .edge(rgb(0x14, 0x45, 0x45))
    }

    pub(crate) fn unit_list() -> Style {
        Style::inked(2, Ink::Set(crate::font_ramp::UV_LIST))
            .effect(Effect::Outline)
            .edge(rgb(0x14, 0x45, 0x45))
    }

    pub(crate) fn city_figures() -> Style {
        Style::inked(1, Ink::Set(crate::font_ramp::CITY_FIG))
            .shadow()
            .edge(rgb(0x51, 0x3C, 0x30))
    }

    pub(crate) fn survey_ramp() -> Style {
        Style::inked(1, Ink::Set(crate::font_ramp::SURVEY))
            .shadow()
            .edge(SURVEY_EDGE)
    }

    pub(crate) fn survey_white(font: usize) -> Style {
        Style::sh_set(font, 0).edge(SURVEY_EDGE)
    }

    pub(crate) fn gold_shadowed(font: usize) -> Style {
        Style::inked(font, Ink::Set(crate::font_ramp::GOLD_TEXT)).shadow()
    }

    pub(crate) fn inked(font: usize, ink: Ink) -> Style {
        Style::new(font, ink)
    }

    pub(crate) fn flat(font: usize, color: Color) -> Style {
        Style::new(font, Ink::Flat(color))
    }

    pub(crate) fn outlined(font: usize) -> Style {
        Style::nearest(font, WHITE).effect(Effect::Outline)
    }

    pub(crate) fn shadow(self) -> Style {
        self.effect(Effect::Shadow)
    }

    pub(crate) fn effect(self, effect: Effect) -> Style {
        Style { effect, ..self }
    }

    pub(crate) fn edge(self, edge: Color) -> Style {
        Style { edge, ..self }
    }

    pub(crate) fn highlight(mut self, corner: Color, edge: Color) -> Style {
        self.highlight = Some(corner);
        self.highlight_edge = Some(edge);
        self
    }

    pub(crate) fn center(self) -> Style {
        self.align(Align::Center)
    }

    pub(crate) fn right(self) -> Style {
        self.align(Align::Right)
    }

    pub(crate) fn align(self, align: Align) -> Style {
        Style { align, ..self }
    }
}

fn engine_align(align: Align) -> bm::Align {
    match align {
        Align::Left => bm::Align::Left,
        Align::Center => bm::Align::Center,
        Align::Right => bm::Align::Right,
    }
}

thread_local! {
    static FONTS: RefCell<HashMap<usize, Rc<BmFont>>> = RefCell::new(HashMap::new());
}

pub(crate) fn shared_font(style: usize) -> Rc<BmFont> {
    FONTS.with(|fonts| {
        fonts
            .borrow_mut()
            .entry(style)
            .or_insert_with(|| Rc::new(crate::art::load_font(style)))
            .clone()
    })
}

thread_local! {
    static SYMBOLS: Rc<BmFont> = Rc::new(crate::art::load_symbol_font());
}

pub(crate) fn symbol_font() -> Rc<BmFont> {
    SYMBOLS.with(Rc::clone)
}

const PLAIN_STYLE: usize = 5;

fn plain_scale(font: &BmFont, size: f32) -> f32 {
    (size / font.line_height).round().max(1.0)
}

pub(crate) fn plain_text(text: impl AsRef<str>, x: f32, baseline: f32, size: f32, color: Color) {
    plain_text_in(PLAIN_STYLE, text, x, baseline, size, color);
}

pub(crate) fn plain_text_in(
    style: usize,
    text: impl AsRef<str>,
    x: f32,
    baseline: f32,
    size: f32,
    color: Color,
) {
    let font = shared_font(style);
    let params = bm::TextParams {
        scale: plain_scale(&font, size),
        ink: bm::Ink::Tint(color),
        ..Default::default()
    };
    font.draw_text_ex(text.as_ref(), x, baseline, &params);
}

pub(crate) fn plain_size(text: &str, size: f32) -> (f32, f32) {
    plain_size_in(PLAIN_STYLE, text, size)
}

pub(crate) fn plain_size_in(style: usize, text: &str, size: f32) -> (f32, f32) {
    let font = shared_font(style);
    let scale = plain_scale(&font, size);
    (font.measure_text(text, scale).width, font.base * scale)
}

impl App {
    pub(crate) fn banner_ink(&self, owner: u8, table: &[u8]) -> Ink {
        self.banner_set_ink(self.banner_index(owner), table)
    }

    pub(crate) fn banner_set_ink(&self, banner: u8, table: &[u8]) -> Ink {
        match table.get(usize::from(banner)) {
            Some(&index) => Ink::Set(crate::font_ramp::flat(index)),
            None => Ink::Flat(self.art.banner_color(banner)),
        }
    }

    pub(crate) fn city_ench_ink(&self, owner: u8) -> Ink {
        if self
            .game
            .wizard(f4x_core::player::PlayerId(owner))
            .is_none()
        {
            return Ink::Set(crate::font_ramp::flat(6));
        }
        self.banner_ink(owner, &[221, 218, 125, 201, 211, 50])
    }

    pub(crate) fn draw_title_stack(
        &mut self,
        view: (f32, f32, f32),
        font: usize,
        ramps: [usize; 4],
        text: &str,
        (x, y): (f32, f32),
    ) {
        let copies: [(usize, &[(f32, f32)]); 3] = [
            (ramps[0], &[(2.0, 2.0), (1.0, 2.0), (2.0, 1.0)]),
            (ramps[1], &[(1.0, 0.0), (0.0, 1.0)]),
            (ramps[2], &[(1.0, 1.0)]),
        ];
        for (ramp, offsets) in copies {
            let style = Style::inked(font, Ink::Set(ramp)).center();
            for &(dx, dy) in offsets {
                self.draw_styled(view, &style, text, x + dx, y + dy);
            }
        }
        let top = Style::inked(font, Ink::Set(ramps[3])).center();
        self.draw_styled(view, &top, text, x, y);
    }

    pub(crate) fn draw_styled(
        &mut self,
        view: (f32, f32, f32),
        style: &Style,
        text: &str,
        x: f32,
        y: f32,
    ) -> f32 {
        let font = crate::font::shared_font(style.font);
        draw_line_in(&font, view, style, style.ink, text, (x, y))
    }

    pub(crate) fn draw_styled_in(
        &mut self,
        font: &BmFont,
        view: (f32, f32, f32),
        style: &Style,
        text: &str,
        (x, y): (f32, f32),
    ) -> f32 {
        draw_line_in(font, view, style, style.ink, text, (x, y))
    }

    pub(crate) fn draw_symbols(
        &mut self,
        (ox, oy, s): (f32, f32, f32),
        text: &str,
        (x, y): (f32, f32),
        tint: Option<Color>,
    ) -> f32 {
        self.symbols_line((ox, oy, s), text, (x, y), tint, Effect::Plain)
    }

    pub(crate) fn draw_shadowed_symbols(
        &mut self,
        view: (f32, f32, f32),
        text: &str,
        at: (f32, f32),
    ) {
        self.symbols_line(view, text, at, None, Effect::Shadow);
    }

    pub(crate) fn draw_stat_figure(
        &mut self,
        view: (f32, f32, f32),
        (symbol, gold): (char, bool),
        at: (f32, f32),
        tint: Option<Color>,
    ) {
        if ![stat::WALK, stat::FLY, stat::SWIM].contains(&symbol) {
            let tile = if gold { stat::BONUS_TILE } else { stat::TILE };
            self.draw_symbols(view, tile.encode_utf8(&mut [0; 4]), at, tint);
        }
        self.draw_symbols(view, symbol.encode_utf8(&mut [0; 4]), at, tint);
    }

    fn symbols_line(
        &mut self,
        (ox, oy, s): (f32, f32, f32),
        text: &str,
        (x, y): (f32, f32),
        tint: Option<Color>,
        effect: Effect,
    ) -> f32 {
        let font = symbol_font();
        let params = bm::TextParams {
            scale: s,
            ink: tint.map_or(bm::Ink::Set(0), bm::Ink::Tint),
            effect,
            edge: Color::new(0.0, 0.0, 0.0, 1.0),
            ..Default::default()
        };
        font.draw_text_ex(text, ox + x * s, oy + (y + font.base) * s, &params);
        font.measure_text(text, 1.0).width
    }

    pub(crate) fn bm_wrap(&self, font: usize, text: &str, width: f32) -> Vec<String> {
        bm::wrap_lines(text, width, |line| self.art.text_width(font, line))
    }
}

fn draw_line_in(
    font: &BmFont,
    (ox, oy, s): (f32, f32, f32),
    style: &Style,
    ink: Ink,
    text: &str,
    (x, y): (f32, f32),
) -> f32 {
    let runs = crate::art::symbol_runs(text);
    if runs.iter().any(|&(symbol, _)| symbol) {
        return draw_runs(font, (ox, oy, s), style, ink, &runs, (x, y));
    }
    let w = font.measure_text(text, 1.0).width;
    let engine_ink = match ink {
        Ink::Nearest(color) if font.colour_sets() == 1 => bm::Ink::Tint(color),
        Ink::Nearest(color) => bm::Ink::Nearest(color),
        Ink::Set(set) => bm::Ink::Set(set),
        Ink::Flat(color) => bm::Ink::Tint(color),
    };
    let params = bm::TextParams {
        scale: s,
        ink: engine_ink,
        effect: style.effect,
        edge: style.edge,
        highlight: style.highlight,
        highlight_edge: style.highlight_edge,
        ..Default::default()
    };
    let left = ox + engine_align(style.align).anchor(x, w) * s;
    font.draw_text_ex(text, left, oy + (y + font.base) * s, &params);
    w
}

fn draw_runs(
    font: &BmFont,
    (ox, oy, s): (f32, f32, f32),
    style: &Style,
    ink: Ink,
    runs: &[(bool, &str)],
    (x, y): (f32, f32),
) -> f32 {
    let symbols = symbol_font();
    let width_of = |symbol: bool, run: &str| {
        if symbol {
            symbols.measure_text(run, 1.0).width
        } else {
            font.measure_text(run, 1.0).width
        }
    };
    let w: f32 = runs
        .iter()
        .map(|&(symbol, run)| width_of(symbol, run))
        .sum();
    let mut at = engine_align(style.align).anchor(x, w);
    let letters = style.align(Align::Left);
    for &(symbol, run) in runs {
        if symbol {
            let params = bm::TextParams {
                scale: s,
                ink: bm::Ink::Set(0),
                ..Default::default()
            };
            symbols.draw_text_ex(run, ox + at * s, oy + (y + font.base) * s, &params);
        } else {
            draw_line_in(font, (ox, oy, s), &letters, ink, run, (at, y));
        }
        at += width_of(symbol, run);
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_style_has_a_black_edge_until_told_otherwise() {
        assert_eq!(Style::set(1, 2).edge, EDGE_BLACK);
        assert_eq!(Style::set(1, 2).edge(rgb(16, 12, 32)).edge, rgb(16, 12, 32));
    }

    #[test]
    fn a_style_is_left_aligned_and_plain_until_told_otherwise() {
        let style = Style::set(2, 1);
        assert_eq!((style.effect, style.align), (Effect::Plain, Align::Left));
        let style = style.shadow().right();
        assert_eq!((style.effect, style.align), (Effect::Shadow, Align::Right));
        assert_eq!(style.center().align, Align::Center);
        assert_eq!(Style::outlined(3).effect, Effect::Outline);
        assert_eq!(Style::flat(1, WHITE).ink, Ink::Flat(WHITE));
    }

    #[test]
    fn letters_past_ascii_measure_and_wrap_as_one_character() {
        let app = crate::view::App::for_test();
        for style in 0..=5 {
            let width = |t: &str| app.art.text_width(style, t);
            for (accented, base) in [
                ("ä", "a"),
                ("ö", "o"),
                ("ü", "u"),
                ("Ä", "A"),
                ("Ö", "O"),
                ("Ü", "U"),
            ] {
                let (a, b) = (width(accented), width(base));
                assert!(a > 0.0, "style {style}: {accented} has no width");
                assert!(
                    (a - b).abs() <= 2.0,
                    "style {style}: {accented} is {a} wide, {base} {b}"
                );
            }
            assert!(width("ß") > 0.0, "style {style}: ß has no width");
            let two = width("ä") + width("ö");
            assert!(
                (width("äö") - two).abs() <= 2.0,
                "style {style}: two umlauts do not measure as the sum of each"
            );
            let text = "Größe der zwergischen Schwertkämpfer";
            let lines = app.bm_wrap(style, text, width("zwergischen Schwert"));
            assert!(lines.len() > 1, "style {style}: {lines:?}");
            assert_eq!(
                lines.join(" "),
                text,
                "style {style}: a wrap lost or cut a letter"
            );
        }
    }
}
