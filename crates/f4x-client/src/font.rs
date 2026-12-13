//! The one way the client draws text in the original's bitmap fonts: a [`Style`] (font,
//! ink, effect, alignment) and [`App::draw_styled`], which draws it, and one word wrapper,
//! [`App::bm_wrap`]. A screen builds a style (`Style::nearest(font, colour).center()`) and
//! hands it to `draw_styled`.

use f4x_lang::symbol::stat;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::gfx::BmFont;
use macroquad::prelude::*;
use macroquad_bitmap_font_engine as bm;

use crate::frame::Align;
use crate::view::App;

/// Where the colour of the letters comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Ink {
    /// The font's colour set that is closest to this colour.
    Nearest(Color),
    /// One of the font's sixteen colour sets by number, as the original's `Set_Font_Style`.
    Set(usize),
    /// One flat colour: the lightest colour set, tinted.
    Flat(Color),
}

pub(crate) const fn rgb(r: u8, g: u8, b: u8) -> Color {
    Color::new(r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0)
}

/// The shadow of the surveyor and the road planner: `Set_Outline_Color(148)`.
pub(crate) const SURVEY_EDGE: Color = rgb(0x5D, 0x5D, 0x79);

/// The colour of the shadow and the outline unless a screen sets another
/// (`Set_Outline_Color(0)`, palette entry 0).
pub(crate) const EDGE_BLACK: Color = rgb(0, 0, 0);

/// What is drawn around the letters: the original's `Set_Font_Style_Shadow_Down`, `_Shadow_Up`,
/// `_Shadow_Heavy`, `_Outline` and `_Outline_Heavy` (`Print_Display` in `Fonts.c`). The engine
/// draws the copies, in the style's edge colour (`Set_Outline_Color`).
pub(crate) use bm::Effect;

/// How one line of text looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Style {
    pub(crate) font: usize,
    pub(crate) ink: Ink,
    pub(crate) effect: Effect,
    /// The colour of the shadow or outline copies (`Set_Outline_Color`).
    pub(crate) edge: Color,
    /// The light-source reflection on the top and left edges of the letters, if any.
    pub(crate) highlight: Option<Color>,
    /// The rest of the top and left edges (`None`: as `highlight`).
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

    /// The font's colour set closest to `color`; left-aligned and plain.
    pub(crate) fn nearest(font: usize, color: Color) -> Style {
        Style::new(font, Ink::Nearest(color))
    }

    /// [`Style::nearest`] with the original's `Set_Font_Style_Shadow_Down`: a black copy a pixel
    /// down and to the right.
    pub(crate) fn sh_nearest(font: usize, color: Color) -> Style {
        Style::nearest(font, color).shadow()
    }

    /// [`Style::set`] with the shadow.
    pub(crate) fn sh_set(font: usize, set: usize) -> Style {
        Style::set(font, set).shadow()
    }

    /// White with the shadow.
    pub(crate) fn shadowed(font: usize) -> Style {
        Style::sh_nearest(font, WHITE)
    }

    /// One of the font's colour sets by number.
    pub(crate) fn set(font: usize, set: usize) -> Style {
        Style::new(font, Ink::Set(set))
    }

    /// The text of the army and city lists: the ramp of `Set_Font_Colors_15(1, 236 129 129 ...)`
    /// with `Shadow_Down` and `Set_Outline_Color(231)`, an entry of the lists' own palette.
    pub(crate) fn list_text(font: usize) -> Style {
        Style::inked(font, Ink::Set(crate::font_ramp::LIST_TEXT))
            .shadow()
            .edge(rgb(0x10, 0x0C, 0x20))
    }

    /// The text of the city list: like [`Style::list_text`], with the ramp that city list's code leaves.
    pub(crate) fn city_list_text(font: usize) -> Style {
        Style::inked(font, Ink::Set(crate::font_ramp::CITY_LIST_TEXT))
            .shadow()
            .edge(rgb(0x10, 0x0C, 0x20))
    }

    /// The text of the unit view (the unit window, the production panel, the hire window): the
    /// original's `Set_Font_Style_Outline` with a ramp by font and `Set_Outline_Color(251)`, an entry
    /// of the unit view's own palette.
    pub(crate) fn unit_view(font: usize) -> Style {
        let ramp = match font {
            4 => crate::font_ramp::UV_TITLE,
            _ => crate::font_ramp::UV_STATS,
        };
        Style::inked(font, Ink::Set(ramp))
            .effect(Effect::Outline)
            .edge(rgb(0x14, 0x45, 0x45))
    }

    /// The unit sheet's abilities list (`USW_DrawListPage`): style 2 in the `UV_LIST` ramp, outlined.
    pub(crate) fn unit_list() -> Style {
        Style::inked(2, Ink::Set(crate::font_ramp::UV_LIST))
            .effect(Effect::Outline)
            .edge(rgb(0x14, 0x45, 0x45))
    }

    /// The race and population line, the turns to build: style 1 in the ramp of
    /// `Set_Font_Colors_15(0, 190 179)` with `Shadow_Down` and `Set_Outline_Color(19)`.
    pub(crate) fn city_figures() -> Style {
        Style::inked(1, Ink::Set(crate::font_ramp::CITY_FIG))
            .shadow()
            .edge(rgb(0x51, 0x3C, 0x30))
    }

    /// The surveyor's and road planner's text in its ramp (`Set_Font_Colors_15(1, 8 161 161)`,
    /// `Shadow_Down`, `Set_Outline_Color(148)`, a grey-blue of the base palette).
    pub(crate) fn survey_ramp() -> Style {
        Style::inked(1, Ink::Set(crate::font_ramp::SURVEY))
            .shadow()
            .edge(SURVEY_EDGE)
    }

    /// The surveyor's white text (`Shadow_Down(1, 0)`) with the same edge.
    pub(crate) fn survey_white(font: usize) -> Style {
        Style::sh_set(font, 0).edge(SURVEY_EDGE)
    }

    /// The gold text of the wizard screen: `Shadow_Down` in the ramp `colors[i] = 177 + i`.
    pub(crate) fn gold_shadowed(font: usize) -> Style {
        Style::inked(font, Ink::Set(crate::font_ramp::GOLD_TEXT)).shadow()
    }

    /// A style with the ink given (a colour set number as a ramp of `font_ramp.rs`).
    pub(crate) fn inked(font: usize, ink: Ink) -> Style {
        Style::new(font, ink)
    }

    /// One flat colour.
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

    /// The colour of the shadow or outline, from the original's `Set_Outline_Color`.
    pub(crate) fn edge(self, edge: Color) -> Style {
        Style { edge, ..self }
    }

    /// The top-left corner pixels of the letters painted in `corner` over the ink, and the rest
    /// of their top and left edges in `edge`.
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

/// The engine's alignment for the frame's.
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

/// A font style as a BMFont of the embedded files, made on first use and shared by every screen.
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

/// The symbol font (`f4x_extract::symbol_font`), made on first use.
pub(crate) fn symbol_font() -> Rc<BmFont> {
    SYMBOLS.with(Rc::clone)
}

const PLAIN_STYLE: usize = 5;

/// The scale of the plain font that comes closest to a text `size` in window pixels.
fn plain_scale(font: &BmFont, size: f32) -> f32 {
    (size / font.line_height).round().max(1.0)
}

/// Draw `text` in the plain font, as `macroquad::draw_text` did: `(x, baseline)` in window
/// pixels, `size` the height of a line, `color` the ink.
pub(crate) fn plain_text(text: impl AsRef<str>, x: f32, baseline: f32, size: f32, color: Color) {
    plain_text_in(PLAIN_STYLE, text, x, baseline, size, color);
}

/// [`plain_text`] in font style `style` (5 is the headline face; the console reads better in 4).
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

/// Width and height of `text` in the plain font, in window pixels.
pub(crate) fn plain_size(text: &str, size: f32) -> (f32, f32) {
    plain_size_in(PLAIN_STYLE, text, size)
}

/// [`plain_size`] in font style `style`.
pub(crate) fn plain_size_in(style: usize, text: &str, size: f32) -> (f32, f32) {
    let font = shared_font(style);
    let scale = plain_scale(&font, size);
    (font.measure_text(text, scale).width, font.base * scale)
}

impl App {
    /// The ink of text in a wizard's banner colour: the colour set of the palette colour `table`
    /// names for that banner (each screen has its own list: `banner_colors[]` in the original), or
    /// the banner's colour itself for a banner the list lacks.
    pub(crate) fn banner_ink(&self, owner: u8, table: &[u8]) -> Ink {
        self.banner_set_ink(self.banner_index(owner), table)
    }

    /// [`App::banner_ink`] for a banner number.
    pub(crate) fn banner_set_ink(&self, banner: u8, table: &[u8]) -> Ink {
        match table.get(usize::from(banner)) {
            Some(&index) => Ink::Set(crate::font_ramp::flat(index)),
            None => Ink::Flat(self.art.banner_color(banner)),
        }
    }

    /// The ink of a city enchantment's name: the colour of its caster's banner
    /// (`Print_City_Enchantment_List`), grey-brown for no wizard.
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

    /// A title the original draws as a stack of copies in four colour sets, centred on `x`: the
    /// farthest ramp two pixels to the lower right (three copies), the middle one pixel right and
    /// below, the nearest one pixel to the lower right, and the top ramp on the spot
    /// (`ArmyList_Screen_Draw`, `CityList_Screen_Draw`). `ramps` is far, middle, near, top.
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

    /// Draw one line in `style` at `(x, y)` in the original's pixels under a view of
    /// `(origin x, origin y, scale)`. Returns the width in the original's pixels.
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

    /// [`App::draw_styled`] with `font` instead of the style's own BMFont (the same atlas with
    /// other metrics, such as the kerned face of the menu bar's labels).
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

    /// A row of symbols (`f4x_lang::symbol`) in their own colours, or tinted with `tint` (a symbol
    /// that cannot be paid for is greyed), with the top of the line at `(x, y)` in the original's
    /// pixels. Returns the width.
    pub(crate) fn draw_symbols(
        &mut self,
        (ox, oy, s): (f32, f32, f32),
        text: &str,
        (x, y): (f32, f32),
        tint: Option<Color>,
    ) -> f32 {
        self.symbols_line((ox, oy, s), text, (x, y), tint, Effect::Plain)
    }

    /// Symbols with the font's shadow under them.
    pub(crate) fn draw_shadowed_symbols(
        &mut self,
        view: (f32, f32, f32),
        text: &str,
        at: (f32, f32),
    ) {
        self.symbols_line(view, text, at, None, Effect::Shadow);
    }

    /// One figure of a unit: its symbol on the blue tile, or the gold one for a bonus; the
    /// movement symbols have none. `tint` greys both.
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

    /// Words wrapped to `width` pixels in one of the original's bitmap fonts.
    pub(crate) fn bm_wrap(&self, font: usize, text: &str, width: f32) -> Vec<String> {
        bm::wrap_lines(text, width, |line| self.art.text_width(font, line))
    }
}

/// One line drawn by the font engine (`macroquad_bitmap_font_engine`) from `font`, in the ink
/// asked for. Returns the width in the original's pixels.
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
        // A font of one colour set (a free font) cannot pick one: it is tinted instead.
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

/// A line that holds symbols: the letters as [`draw_line_in`] draws them, the symbols in the symbol
/// font in their own colours and with no shadow or outline, standing on the letters' base line.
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

    /// German's letters past ASCII are one character each for the text engine: an umlaut is as wide
    /// as its base letter (give or take its own side bearing), `ß` has a width, and text wraps on
    /// spaces without cutting a letter in two.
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
            // A long word with umlauts stays in one piece, and a line break falls on the space.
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
