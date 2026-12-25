//! The text-free blue and stone buttons: the army list's Items and Ok, the item and magic screens'
//! Alchemy and Ok.

use crate::gfx::{
    clear_background, draw_texture_ex, render_target, set_camera, set_default_camera, Texture2D,
};
use macroquad::prelude::*;
use std::cell::RefCell;

use crate::font::{rgb, Ink, Style};
use crate::font_ramp::PANEL_WORD;
use crate::frame::Layout;
use crate::input::Input;
use crate::menu_bar_art::{draw_button, label_font};
use crate::ui;
use crate::view::App;

#[derive(Clone, Copy, PartialEq, Eq, strum::EnumIter)]
pub(crate) enum Panel {
    Items,
    Ok,
    StoneAlchemy,
    StoneOk,
    BlueAlchemy,
    BlueOk,
}

impl Panel {
    fn picture(self) -> &'static [u8] {
        match self {
            Panel::Items | Panel::Ok => include_bytes!("../assets/button/panel_41.png"),
            Panel::StoneAlchemy | Panel::StoneOk => include_bytes!("../assets/button/stone_59.png"),
            Panel::BlueAlchemy => include_bytes!("../assets/button/blue_58.png"),
            Panel::BlueOk => include_bytes!("../assets/button/blue_26.png"),
        }
    }

    fn sheen(self) -> Option<&'static [u8]> {
        match self {
            Panel::Items | Panel::Ok => None,
            Panel::StoneAlchemy => Some(include_bytes!("../assets/button/sheen_stone_alchemy.png")),
            Panel::StoneOk => Some(include_bytes!("../assets/button/sheen_stone_ok.png")),
            Panel::BlueAlchemy => Some(include_bytes!("../assets/button/sheen_blue_alchemy.png")),
            Panel::BlueOk => Some(include_bytes!("../assets/button/sheen_blue_ok.png")),
        }
    }

    fn style(self) -> Style {
        Style::inked(4, Ink::Set(PANEL_WORD))
            .shadow()
            .edge(rgb(8, 4, 4))
            .center()
    }

    fn label_at(self, width: f32) -> (f32, f32) {
        match self {
            Panel::StoneOk => (width / 2.0, 4.0),
            Panel::BlueOk => (width / 2.0 + 1.0, 3.0),
            Panel::StoneAlchemy | Panel::BlueAlchemy => (width / 2.0, 2.0),
            _ => (width / 2.0, 3.0),
        }
    }
}

thread_local! {
    static TEXTURES: RefCell<[Option<Texture2D>; 6]> = const { RefCell::new([None, None, None, None, None, None]) };
}

fn texture(panel: Panel) -> Texture2D {
    TEXTURES.with(|cache| {
        cache.borrow_mut()[panel as usize]
            .get_or_insert_with(|| {
                let tex = Texture2D::from_file_with_format(panel.picture(), Some(ImageFormat::Png));
                tex.set_filter(FilterMode::Nearest);
                tex
            })
            .clone()
    })
}

thread_local! {
    static LABELS: RefCell<Vec<(Panel, String, Texture2D)>> = const { RefCell::new(Vec::new()) };
}

fn sheen_label(app: &mut App, panel: Panel, sheen: &[u8], label: &str, size: Vec2) -> Texture2D {
    sheen_text(
        app,
        sheen,
        label,
        size,
        panel.label_at(size.x),
        Emboss::of(emboss_light(panel)),
    )
}

#[expect(clippy::expect_used, reason = "the sheen pictures are built in")]
pub(crate) fn sheen_text(
    app: &mut App,
    sheen: &[u8],
    label: &str,
    size: Vec2,
    label_at: (f32, f32),
    emboss: Emboss,
) -> Texture2D {
    let (w, h) = (size.x as u32, size.y as u32);
    let target = render_target(w, h);
    target.texture.set_filter(FilterMode::Nearest);
    set_camera(vec2(2.0 / size.x, 2.0 / size.y), size / 2.0, &target);
    clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
    let (lx, ly) = label_at;
    app.draw_styled_in(
        &label_font(),
        (0.0, 0.0, 1.0),
        &Style::flat(4, WHITE).center(),
        label,
        (lx, ly),
    );
    set_default_camera();
    let mask = target.texture.get_texture_data();
    let colours = Image::from_file_with_format(sheen, Some(ImageFormat::Png))
        .expect("the sheen picture loads");
    let mut out = Image::gen_image_color(w as u16, h as u16, Color::new(0.0, 0.0, 0.0, 0.0));
    let ink = |x: i32, y: i32| {
        x >= 0
            && y >= 0
            && (x as u32) < w
            && (y as u32) < h
            && mask.get_pixel(x as u32, y as u32).a > 0.5
    };
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let pixel = if ink(x, y) {
                colours.get_pixel(x as u32, y as u32)
            } else if ink(x - 1, y - 1) || (emboss.deep && (ink(x - 1, y) || ink(x, y - 1))) {
                emboss.dark
            } else if ink(x + 1, y + 1) {
                emboss.light
            } else {
                continue;
            };
            out.set_pixel(x as u32, y as u32, pixel);
        }
    }
    let tex = Texture2D::from_image(&out);
    tex.set_filter(FilterMode::Nearest);
    tex
}

#[derive(Clone, Copy)]
pub(crate) struct Emboss {
    light: Color,
    dark: Color,
    deep: bool,
}

impl Emboss {
    fn of(light: Color) -> Self {
        Emboss {
            light,
            dark: EMBOSS_DARK,
            deep: false,
        }
    }

    pub(crate) fn deep() -> Self {
        Emboss {
            light: Color::from_rgba(0x8e, 0x86, 0x82, 255),
            dark: Color::from_rgba(0x08, 0x04, 0x04, 255),
            deep: true,
        }
    }
}

const EMBOSS_DARK: Color = Color::new(0.08, 0.06, 0.1, 0.8);
const EMBOSS_LIGHT: Color = Color::new(0.85, 0.85, 0.95, 0.35);
const EMBOSS_LIGHT_BLUE: Color = Color::new(0.6, 0.62, 0.78, 0.35);

fn emboss_light(panel: Panel) -> Color {
    match panel {
        Panel::BlueAlchemy | Panel::BlueOk => EMBOSS_LIGHT_BLUE,
        _ => EMBOSS_LIGHT,
    }
}

thread_local! {
    static VAULT: RefCell<Option<(String, Texture2D)>> = const { RefCell::new(None) };
}

const VAULT_BOX: (f32, f32, f32, f32) = (49.0, 154.0, 90.0, 16.0);
const VAULT_LABEL_AT: (f32, f32) = (45.0, 3.0);

impl App {
    pub(crate) fn draw_vault_title(&mut self, lay: &Layout, picture: (f32, f32)) {
        let label = self.text("item.vault");
        let (bx, by, bw, bh) = VAULT_BOX;
        let size = vec2(bw, bh);
        let cached = VAULT.with(|c| {
            c.borrow()
                .as_ref()
                .filter(|(l, _)| *l == label)
                .map(|(_, t)| t.clone())
        });
        let tex = cached.unwrap_or_else(|| {
            let t = sheen_text(
                self,
                include_bytes!("../assets/item/sheen_vault.png"),
                &label,
                size,
                VAULT_LABEL_AT,
                Emboss::deep(),
            );
            VAULT.with(|c| *c.borrow_mut() = Some((label.clone(), t.clone())));
            t
        });
        let p = lay.point(picture.0 + bx, picture.1 + by);
        draw_texture_ex(
            &tex,
            p.x,
            p.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size * lay.scale),
                ..Default::default()
            },
        );
    }

    pub(crate) fn panel_button(
        &mut self,
        lay: &Layout,
        panel: Panel,
        key: &str,
        at: (f32, f32),
        input: &Input,
    ) -> bool {
        let tex = texture(panel);
        let s = lay.scale;
        let size = vec2(tex.width(), tex.height());
        let state = ui::hit(lay.rect((at.0, at.1, size.x, size.y)), true, input);
        let pressed = state.held();
        draw_button(&tex, lay.point(at.0, at.1), size * s, s, pressed, WHITE);
        let shift = if pressed { 1.0 } else { 0.0 };
        let label = self.text(key);
        if let Some(sheen) = panel.sheen() {
            let cached = LABELS.with(|c| {
                c.borrow()
                    .iter()
                    .find(|(p, l, _)| *p == panel && *l == label)
                    .map(|(_, _, t)| t.clone())
            });
            let tex = cached.unwrap_or_else(|| {
                let t = sheen_label(self, panel, sheen, &label, size);
                LABELS.with(|c| c.borrow_mut().push((panel, label.clone(), t.clone())));
                t
            });
            let p = lay.point(at.0 + shift, at.1 + shift);
            draw_texture_ex(
                &tex,
                p.x,
                p.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(size * s),
                    ..Default::default()
                },
            );
        } else {
            let (lx, ly) = panel.label_at(size.x);
            self.draw_styled_in(
                &label_font(),
                (lay.origin.x, lay.origin.y, s),
                &panel.style(),
                &label,
                (at.0 + lx + shift, at.1 + ly + shift),
            );
        }
        state.clicked()
    }
}

#[cfg(test)]
mod tests {
    use super::Panel;
    use strum::IntoEnumIterator;

    #[test]
    fn the_panels_and_their_sheens_have_the_sizes_of_the_originals() {
        let widths = [41, 41, 59, 59, 58, 26];
        for (panel, width) in Panel::iter().zip(widths) {
            let bytes = panel.picture();
            let w = u32::from_be_bytes(bytes[16..20].try_into().unwrap());
            let h = u32::from_be_bytes(bytes[20..24].try_into().unwrap());
            assert_eq!((w, h), (width, 15));
            if let Some(sheen) = panel.sheen() {
                let sw = u32::from_be_bytes(sheen[16..20].try_into().unwrap());
                let sh = u32::from_be_bytes(sheen[20..24].try_into().unwrap());
                assert_eq!((sw, sh), (width, 15), "the sheen of a {width} wide button");
            }
        }
    }
}
