//! The seven buttons of the main screen's menu bar (Game, Spells, Armies, Cities, Magic, Info,
//! Plane) without their labels.

use crate::gfx::{draw_rectangle, draw_texture_ex, BmFont, Texture2D};
use macroquad::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

use crate::font::{rgb, Style};

const PICTURES: &[&[u8]] = &[
    include_bytes!("../assets/button/game.png"),
    include_bytes!("../assets/button/spells.png"),
    include_bytes!("../assets/button/armies.png"),
    include_bytes!("../assets/button/cities.png"),
    include_bytes!("../assets/button/magic.png"),
    include_bytes!("../assets/button/info.png"),
    include_bytes!("../assets/button/plane.png"),
];

pub(crate) const KEYS: &[&str] = &[
    "ui.menu_game",
    "ui.menu_spells",
    "ui.menu_armies",
    "ui.menu_cities",
    "ui.menu_magic",
    "ui.menu_info",
    "ui.menu_plane",
];

thread_local! {
    static TEXTURES: RefCell<Vec<Option<Texture2D>>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn texture(index: usize) -> Texture2D {
    TEXTURES.with(|cache| {
        let mut cache = cache.borrow_mut();
        if cache.is_empty() {
            cache.resize(PICTURES.len(), None);
        }
        cache[index]
            .get_or_insert_with(|| {
                let tex = Texture2D::from_file_with_format(PICTURES[index], Some(ImageFormat::Png));
                tex.set_filter(FilterMode::Nearest);
                tex
            })
            .clone()
    })
}

pub(crate) fn draw_button(
    tex: &Texture2D,
    p: Vec2,
    size: Vec2,
    scale: f32,
    pressed: bool,
    tint: Color,
) {
    if !pressed {
        draw_texture_ex(
            tex,
            p.x,
            p.y,
            tint,
            DrawTextureParams {
                dest_size: Some(size),
                ..Default::default()
            },
        );
        return;
    }
    draw_rectangle(
        p.x,
        p.y,
        size.x,
        size.y,
        Color::new(8.0 / 255.0, 4.0 / 255.0, 4.0 / 255.0, tint.a),
    );
    let (w, h) = (tex.width(), tex.height());
    draw_texture_ex(
        tex,
        p.x + scale,
        p.y + scale,
        tint,
        DrawTextureParams {
            dest_size: Some(size - vec2(scale, scale)),
            source: Some(Rect::new(0.0, 0.0, w - 1.0, h - 1.0)),
            ..Default::default()
        },
    );
}

pub(crate) fn label_font() -> Rc<BmFont> {
    thread_local! {
        static FACE: RefCell<Option<Rc<BmFont>>> = const { RefCell::new(None) };
    }
    FACE.with(|face| {
        face.borrow_mut()
            .get_or_insert_with(|| {
                let fnt = format!(
                    "{}\n{}",
                    include_str!("../assets/fonts/style4.fnt"),
                    include_str!("../assets/button/kerning.fnt")
                );
                Rc::new(
                    BmFont::from_bytes(&fnt, include_bytes!("../assets/fonts/style4.png"))
                        .expect("the menu bar's font loads"),
                )
            })
            .clone()
    })
}

pub(crate) fn label_style() -> Style {
    Style::set(4, 1).shadow().edge(rgb(255, 174, 12)).center()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_kerning_file_counts_its_pairs_and_names_letters_the_font_has() {
        let file = include_str!("../assets/button/kerning.fnt");
        let font = include_str!("../assets/fonts/style4.fnt");
        let pairs: Vec<Vec<u32>> = file
            .lines()
            .filter(|l| l.starts_with("kerning "))
            .map(|l| {
                l.split_whitespace()
                    .skip(1)
                    .map(|kv| kv.split('=').nth(1).unwrap().parse::<i32>().unwrap() as u32)
                    .collect()
            })
            .collect();
        let count: usize = file
            .lines()
            .next()
            .and_then(|l| l.strip_prefix("kernings count="))
            .and_then(|n| n.parse().ok())
            .expect("the first line gives the count");
        assert_eq!(count, pairs.len());
        for p in &pairs {
            for id in &p[..2] {
                assert!(font.contains(&format!("char id={id} ")), "no glyph {id}");
            }
        }
    }
}
