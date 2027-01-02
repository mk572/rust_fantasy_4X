use crate::action_button_art::Action;
use crate::font::Style;
use crate::gfx::{
    draw_glow, draw_rectangle, draw_texture_ex, get_time, screen_height, screen_width, Texture2D,
};
use crate::input::Input;
use crate::spell_art::Role;
use crate::text::Args;
use f4x_core::map::Position;
use f4x_def::rules::{Ability, SpellId};
use macroquad::prelude::*;

use crate::ui::{self, GOLD};
use crate::view::App;

pub use crate::resolution::{DESIGN_H as ORIGINAL_H, DESIGN_W as ORIGINAL_W};

pub mod spot {
    pub const MAP: (f32, f32, f32, f32) = (0.0, 20.0, 240.0, 180.0);
    pub const MINIMAP: (f32, f32, f32, f32) = (251.0, 21.0, 58.0, 30.0);
    pub const PANELS: (f32, f32) = (240.0, 76.0);
    pub const NEXT_TURN: (f32, f32) = (240.0, 173.0);
    pub const MENU_Y: f32 = 4.0;
    pub const MENU_X: &[f32] = &[7.0, 47.0, 89.0, 140.0, 184.0, 226.0, 270.0];
}

#[derive(Debug, Clone, Copy)]
pub struct Layout {
    pub scale: f32,
    pub origin: Vec2,
}

#[derive(Clone, Copy)]
pub(crate) enum Disabled {
    Fade(f32),
    Frame(usize),
}

pub fn window_size() -> (f32, f32) {
    (screen_width(), screen_height())
}

impl Layout {
    pub fn new() -> Self {
        let (w, h) = window_size();
        let scale = (w / ORIGINAL_W).min(h / ORIGINAL_H).max(0.5);
        Self {
            scale,
            origin: vec2(
                (w - ORIGINAL_W * scale) / 2.0,
                (h - ORIGINAL_H * scale) / 2.0,
            ),
        }
    }

    pub fn with_width(width: f32) -> Self {
        let (w, h) = window_size();
        let scale = (w / width).min(h / ORIGINAL_H).max(0.5);
        Self {
            scale,
            origin: vec2((w - width * scale) / 2.0, (h - ORIGINAL_H * scale) / 2.0),
        }
    }

    pub fn rect(&self, (x, y, w, h): (f32, f32, f32, f32)) -> Rect {
        Rect::new(
            self.origin.x + x * self.scale,
            self.origin.y + y * self.scale,
            w * self.scale,
            h * self.scale,
        )
    }

    /// A frame one pixel of the original's screen thick, inside the edge of `r` (a place on the real screen).
    pub(crate) fn outline(&self, r: Rect, color: Color) {
        // The library draws a frame half as thick as it is told.
        crate::gfx::draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0 * self.scale, color);
    }

    pub fn point(&self, x: f32, y: f32) -> Vec2 {
        vec2(
            self.origin.x + x * self.scale,
            self.origin.y + y * self.scale,
        )
    }
}

pub fn text_centered(text: &str, cx: f32, baseline: f32, size: f32, color: Color) {
    let w = crate::font::plain_size(text, size).0;
    let x = cx - w / 2.0;
    crate::font::plain_text(
        text,
        x + size * 0.06,
        baseline + size * 0.06,
        size,
        Color::new(0.0, 0.0, 0.0, 0.8),
    );
    crate::font::plain_text(text, x, baseline, size, color);
}

impl App {
    pub(crate) fn art_picture(
        &mut self,
        lbx: &str,
        entry: usize,
        frame: usize,
    ) -> Option<Texture2D> {
        self.art.picture(lbx, entry, frame).cloned()
    }

    pub(crate) fn draw_pic(
        &mut self,
        lay: &Layout,
        lbx: &str,
        entry: usize,
        frame: usize,
        x: f32,
        y: f32,
    ) -> Option<Rect> {
        self.draw_pic_tinted(lay, lbx, entry, frame, x, y, WHITE)
    }

    pub(crate) fn draw_special_icon(
        &mut self,
        lay: &Layout,
        (ability, spell): (Option<Ability>, Option<SpellId>),
        icon: Option<&str>,
        x: f32,
        y: f32,
    ) -> bool {
        let own = ability.and_then(|a| {
            let num = self.game.content().rules.abilities.get(a).num;
            self.art.ability_picture(num).cloned()
        });
        if let Some(tex) = own {
            let at = lay.point(x, y);
            draw_texture_ex(
                &tex,
                at.x,
                at.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(crate::resolution::logical_size(&tex) * lay.scale),
                    ..Default::default()
                },
            );
            return true;
        }
        let lasting = spell.and_then(|s| {
            let num = self.game.content().rules.spells.get(s).num;
            self.art.spell_picture(num, &Role::Icon)
        });
        if let Some((file, entry)) = lasting {
            self.draw_pic(lay, &file, entry, 0, x, y);
            return true;
        }
        icon.is_some_and(|key| self.draw_line_picture(lay, key, x, y))
    }

    pub(crate) fn draw_line_picture(&mut self, lay: &Layout, key: &str, x: f32, y: f32) -> bool {
        let Some((file, entry)) = self.art.line_picture(key) else {
            return false;
        };
        self.draw_pic(lay, &file, entry, 0, x, y);
        true
    }

    pub(crate) fn draw_file(&mut self, lay: &Layout, file: &str, at: usize, x: f32, y: f32) {
        if let Some(tex) = self.art.file_picture(file, at).cloned() {
            let to = lay.point(x, y);
            draw_texture_ex(
                &tex,
                to.x,
                to.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(crate::resolution::logical_size(&tex) * lay.scale),
                    ..Default::default()
                },
            );
        }
    }

    pub(crate) fn draw_portrait(&mut self, lay: &Layout, row: usize, x: f32, y: f32) {
        if let Some(file) = self.art.portrait_file(row).map(str::to_string) {
            self.draw_file(lay, &file, 0, x, y);
        }
    }

    pub(crate) fn draw_gem(
        &mut self,
        lay: &Layout,
        portrait: u8,
        banner: u8,
        x: f32,
        y: f32,
    ) -> Option<Rect> {
        let tex = self.art.gem(portrait, banner)?.clone();
        let size = crate::resolution::logical_size(&tex) * lay.scale;
        let at = lay.point(x, y);
        draw_texture_ex(
            &tex,
            at.x,
            at.y,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                ..Default::default()
            },
        );
        Some(Rect::new(at.x, at.y, size.x, size.y))
    }

    pub(crate) fn draw_shared_pic(
        &mut self,
        lay: &Layout,
        role: &Role,
        frame: usize,
        x: f32,
        y: f32,
    ) -> Option<Rect> {
        let (lbx, entry) = self.art.shared_picture(role)?;
        self.draw_pic(lay, &lbx, entry, frame, x, y)
    }

    pub(crate) fn pic_button_on(
        &mut self,
        lay: &Layout,
        pic: (&str, usize),
        at: (f32, f32),
        input: &Input,
    ) -> bool {
        self.pic_button(lay, pic, at, (true, Disabled::Frame(0)), input)
    }

    pub(crate) fn pic_button(
        &mut self,
        lay: &Layout,
        (lbx, entry): (&str, usize),
        (x, y): (f32, f32),
        (enabled, disabled): (bool, Disabled),
        input: &Input,
    ) -> bool {
        let Some(tex) = self.art_picture(lbx, entry, 0) else {
            return false;
        };
        let state = ui::hit(
            lay.rect((
                x,
                y,
                crate::resolution::logical_w(&tex),
                crate::resolution::logical_h(&tex),
            )),
            enabled,
            input,
        );
        let (mut frame, mut tint) = (usize::from(state.held()), WHITE);
        match (enabled, disabled) {
            (false, Disabled::Frame(f)) => frame = f,
            (false, Disabled::Fade(alpha)) => tint = Color::new(1.0, 1.0, 1.0, alpha),
            _ => {}
        }
        // A picture without a pressed look of its own is moved instead.
        let mut push = 0.0;
        if self.art_picture(lbx, entry, frame).is_none() {
            frame = 0;
            push = state.push();
        }
        self.draw_pic_tinted(lay, lbx, entry, frame, x + push, y + push, tint);
        self.light_pic(lay, (lbx, entry, frame), (x + push, y + push), state);
        state.clicked()
    }

    /// Lights up a picture just drawn there if the mouse is on it.
    pub(crate) fn light_pic(
        &mut self,
        lay: &Layout,
        (lbx, entry, frame): (&str, usize, usize),
        (x, y): (f32, f32),
        state: ui::Hit,
    ) {
        if !state.hovered() {
            return;
        }
        if let Some(tex) = self.art_picture(lbx, entry, frame) {
            let at = lay.point(x, y);
            let params = DrawTextureParams {
                dest_size: Some(crate::resolution::logical_size(&tex) * lay.scale),
                ..Default::default()
            };
            draw_glow(&tex, at.x, at.y, params);
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_pic_tinted(
        &mut self,
        lay: &Layout,
        lbx: &str,
        entry: usize,
        frame: usize,
        x: f32,
        y: f32,
        tint: Color,
    ) -> Option<Rect> {
        let tex = self.art_picture(lbx, entry, frame)?;
        let size = crate::resolution::logical_size(&tex) * lay.scale;
        let at = lay.point(x, y);
        draw_texture_ex(
            &tex,
            at.x,
            at.y,
            tint,
            DrawTextureParams {
                dest_size: Some(size),
                ..Default::default()
            },
        );
        let cycle = crate::cycle::for_file(lbx);
        if let Some((mask, cycle)) =
            cycle.and_then(|c| Some((self.art.cycle_mask(lbx, entry, frame)?, c)))
        {
            let mut colour = cycle.colour(get_time());
            colour.a = tint.a;
            draw_texture_ex(
                mask,
                at.x,
                at.y,
                colour,
                DrawTextureParams {
                    dest_size: Some(size),
                    ..Default::default()
                },
            );
        }
        Some(Rect::new(at.x, at.y, size.x, size.y))
    }

    pub(crate) fn draw_frame(&mut self, input: &Input) -> FrameClick {
        let lay = Layout::new();
        let mut click = FrameClick::default();
        let s = lay.scale;

        if self.draw_pic(&lay, "main", 0, 0, 0.0, 0.0).is_none() {
            let dark = Color::new(0.1, 0.09, 0.08, 1.0);
            draw_rectangle(0.0, 0.0, screen_width(), screen_height(), dark);
            let r = lay.rect(spot::MAP);
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.03, 0.03, 0.05, 1.0));
        }

        for (i, &x) in spot::MENU_X.iter().enumerate() {
            let up = crate::menu_bar_art::texture(i);
            let size = vec2(up.width(), up.height()) * s;
            let at = lay.point(x, spot::MENU_Y);
            let state = ui::hit(Rect::new(at.x, at.y, size.x, size.y), true, input);
            crate::menu_bar_art::draw_button(&up, at, size, s, state, WHITE);
            let label = self.text(crate::menu_bar_art::KEYS[i]);
            self.draw_styled_in(
                &crate::menu_bar_art::label_font(),
                (lay.origin.x, lay.origin.y, s),
                &crate::menu_bar_art::label_style(),
                &label,
                (
                    x + up.width() / 2.0 + 0.5 + state.push(),
                    spot::MENU_Y + 1.0 + state.push(),
                ),
            );
            if state.clicked() {
                click.menu = Some(i);
            }
        }

        let gold = self
            .game
            .player(self.me)
            .map_or(f4x_def::half_int::HalfInt::ZERO, |p| p.treasury().gold);
        let mana = self
            .game
            .player(self.me)
            .map_or(f4x_def::half_int::HalfInt::ZERO, |p| p.treasury().mana);
        let view = (lay.origin.x, lay.origin.y, s);
        let style = if gold.floor() > 9999 || mana.floor() > 9999 {
            0
        } else {
            1
        };
        for (value, right, unit) in [
            (
                self.texts.half_amount(gold),
                265.0,
                self.names
                    .resource_short(f4x_def::rules::Resource::Gold)
                    .to_string(),
            ),
            (
                self.texts.half_amount(mana),
                303.0,
                self.names
                    .resource_short(f4x_def::rules::Resource::Mana)
                    .to_string(),
            ),
        ] {
            self.draw_styled(view, &Style::sh_set(style, 0).right(), &value, right, 68.0);
            self.draw_styled(view, &Style::sh_set(0, 0), &unit, right + 3.0, 68.0);
        }

        self.draw_world_event(&lay);
        if self.selection.is_empty() {
            self.draw_summary(&lay, &mut click, input);
        } else {
            self.draw_unit_window(&lay, &mut click, input);
        }

        self.draw_minimap(&lay, input);
        click
    }

    fn income_text(&mut self, view: (f32, f32, f32), number: String, label: &str, y: f32) {
        let colour = number
            .starts_with('-')
            .then(|| crate::cycle::MAIN.colour(get_time()));
        let black = Color::new(0.0, 0.0, 0.0, 1.0);
        let (ox, oy, s) = view;
        for (text, x, align) in [
            (number.as_str(), 273.0, Align::Right),
            (label, 278.0, Align::Left),
        ] {
            let width = self.art.text_width(0, text);
            let left = if align == Align::Right { x - width } else { x };
            for (dx, dy) in [(-1.0, 0.0), (1.0, 0.0), (0.0, -1.0), (0.0, 1.0), (1.0, 1.0)] {
                let at = (ox + (left + dx) * s, oy + (y + dy) * s);
                self.art.draw_flat_text(0, text, at, s, black);
            }
            let at = (ox + left * s, oy + y * s);
            match colour {
                Some(pulse) => {
                    self.art.draw_flat_text(0, text, at, s, pulse);
                }
                None => {
                    self.art.draw_bitmap_text(0, 4, text, at, s);
                }
            }
        }
    }

    fn draw_summary(&mut self, lay: &Layout, click: &mut FrameClick, input: &Input) {
        let s = lay.scale;
        let view = (lay.origin.x, lay.origin.y, s);
        let t = self.cache.budget(&self.game, self.me);
        let income = self.cache.income(&self.game, self.me);
        let net_mana = income.split.mana - income.mana_upkeep;
        let (px, py) = spot::PANELS;
        self.draw_pic(lay, "main", 34, 0, px, py);
        for (k, (value, label)) in [
            (t.net_gold().to_string(), self.text("ui.gold")),
            (
                self.texts.half_amount(t.food_surplus - t.food_upkeep),
                self.text("ui.food"),
            ),
            (net_mana.to_string(), self.text("ui.mana")),
        ]
        .into_iter()
        .enumerate()
        {
            self.income_text(view, value, &label, 101.0 + 32.0 * k as f32);
        }

        for (action, at) in [
            (Action::Done, (246.0, 176.0)),
            (Action::Order, (280.0, 176.0)),
            (Action::Wait, (246.0, 186.0)),
            (Action::Build, (280.0, 186.0)),
        ] {
            self.draw_action_button(lay, action, at, true, input);
        }

        if let Some(stopper) = self.game.time_stopper() {
            let args = self.wizard_arg(Args::new(), "wizard", stopper);
            let note = self.text_with("ui.time_stop_note", &args);
            let (nx, ny) = spot::NEXT_TURN;
            let r = lay.rect((nx, ny - 14.0, 80.0, 12.0));
            text_centered(&note, r.x + r.w / 2.0, r.y + r.h * 0.7, 3.2 * s, GOLD);
        }
        if !self.all_units_moved() {
            return;
        }
        let (nx, ny) = spot::NEXT_TURN;
        if self.draw_pic(lay, "main", 35, 0, nx, ny).is_some() {
            let (bx, by) = (nx + 6.0, ny + 5.0);
            let tex = crate::action_button_art::next_turn_texture();
            let size = vec2(tex.width(), tex.height());
            let p = lay.point(bx, by);
            let state = ui::hit(Rect::new(p.x, p.y, size.x * s, size.y * s), true, input);
            let push = 2.0 * state.push();
            let at = lay.point(bx + push, by + push);
            let params = DrawTextureParams {
                dest_size: Some(size * s),
                ..Default::default()
            };
            draw_texture_ex(&tex, at.x, at.y, WHITE, params.clone());
            if state.hovered() {
                draw_glow(&tex, at.x, at.y, params);
            }
            let label = self.text("ui.next_turn");
            for style in crate::action_button_art::next_turn_styles() {
                self.draw_styled_in(
                    &crate::menu_bar_art::label_font(),
                    view,
                    &style,
                    &label,
                    (bx + push + size.x / 2.0 + 1.0, by + push + 4.0),
                );
            }
            click.next_turn = state.clicked();
        } else {
            let r = lay.rect((nx + 4.0, ny + 4.0, 72.0, 19.0));
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.45, 0.3, 0.12, 1.0));
            text_centered(
                &self.text("ui.next_turn"),
                r.x + r.w / 2.0,
                r.y + r.h * 0.7,
                5.0 * s,
                GOLD,
            );
            click.next_turn = ui::hit(r, true, input).clicked();
        }
    }

    fn draw_minimap(&mut self, lay: &Layout, input: &Input) {
        const COLS: i32 = 58;
        const ROWS: i32 = 30;
        let r = lay.rect(spot::MINIMAP);
        draw_rectangle(r.x, r.y, r.w, r.h, BLACK);
        let Some(map) = self.game.map() else {
            return;
        };
        let (w, h) = (map.width() as i32, map.height() as i32);
        let (cols, rows) = self.visible_tiles();
        let (mid_x, mid_y) = (
            (self.cam.x + cols / 2.0).round() as i32,
            (self.cam.y + rows / 2.0).round() as i32,
        );
        let (start_x, start_y) = (mid_x - COLS / 2, mid_y - ROWS / 2);
        let grid = map.plane(self.plane);
        let content = self.game.content();
        let plane_offset = if self.plane == f4x_core::map::Plane::Myrror {
            crate::art::terrain_type::MYRROR_OFFSET
        } else {
            0
        };
        let s = lay.scale;
        let pixel = |i: i32, j: i32, colour: Color| {
            let (x0, y0) = ((i as f32 * s).floor(), (j as f32 * s).floor());
            let (x1, y1) = (((i + 1) as f32 * s).floor(), ((j + 1) as f32 * s).floor());
            draw_rectangle(
                r.x + x0,
                r.y + y0,
                (x1 - x0).max(1.0),
                (y1 - y0).max(1.0),
                colour,
            );
        };
        for j in 0..ROWS {
            let y = start_y + j;
            if !(0..h).contains(&y) {
                continue;
            }
            for i in 0..COLS {
                let x = (start_x + i).rem_euclid(w);
                let at = Position {
                    plane: self.plane,
                    x: x as u32,
                    y: y as u32,
                };
                if !self.game.is_explored(self.me, at) {
                    continue;
                }
                let art = &self.art;
                let ground = if self.game.economy().volcano_at(at).is_some() {
                    Some(crate::terrain_pick::VOLCANO)
                } else {
                    crate::terrain_pick::ground_type(
                        grid,
                        content,
                        x,
                        y,
                        self.plane.index(),
                        &|table, mask| art.autotile_type(table, mask),
                    )
                };
                if let Some(ground) = ground {
                    pixel(i, j, art.minimap().terrain(ground + plane_offset));
                }
            }
        }
        for (_, city, at) in self.game.economy().cities() {
            let (i, j) = ((at.x as i32 - start_x).rem_euclid(w), at.y as i32 - start_y);
            if at.plane == self.plane
                && self.game.is_explored(self.me, at)
                && (0..COLS).contains(&i)
                && (0..ROWS).contains(&j)
            {
                let banner = self
                    .banner_index(city.owner.0)
                    .min(f4x_core::player::NEUTRAL_BANNER);
                pixel(i, j, self.art.minimap().city(banner));
            }
        }
        if let Some(at) = self
            .selection_position()
            .filter(|a| a.plane == self.plane || self.in_tower_of_plane(*a, self.plane))
        {
            let (i, j) = ((at.x as i32 - start_x).rem_euclid(w), at.y as i32 - start_y);
            if (get_time() * 2.0) as i64 % 2 == 0
                && (0..COLS).contains(&i)
                && (0..ROWS).contains(&j)
            {
                pixel(i, j, self.art.minimap().mark());
            }
        }
        let (box_w, box_h) = (cols.round() as i32, rows.round() as i32);
        let (left, top) = (COLS / 2 - box_w / 2, ROWS / 2 - box_h / 2);
        let colour = self.art.minimap().window_box();
        for (cx, cy, dx, dy) in [
            (left - 1, top - 1, 1, 1),
            (left + box_w, top - 1, -1, 1),
            (left - 1, top + box_h, 1, -1),
            (left + box_w, top + box_h, -1, -1),
        ] {
            for k in 0..3 {
                pixel(cx + dx * k, cy, colour);
                pixel(cx, cy + dy * k, colour);
            }
        }
        let mouse: Vec2 = input.mouse_position().into();
        if ui::hit(r, true, input).held() {
            let (i, j) = (
                ((mouse.x - r.x) / s).floor() as i32,
                ((mouse.y - r.y) / s).floor() as i32,
            );
            self.cam = vec2(
                (start_x + i) as f32 - cols / 2.0,
                (start_y + j) as f32 - rows / 2.0,
            );
        }
    }
}

pub(crate) fn mini_terrain_color(class: f4x_core::map::terrain::TerrainClass) -> Color {
    use f4x_core::map::terrain::TerrainClass as T;
    match class {
        T::Ocean => Color::new(0.1, 0.2, 0.6, 1.0),
        T::Mountains => Color::new(0.6, 0.6, 0.6, 1.0),
        T::Desert => Color::new(0.8, 0.7, 0.4, 1.0),
        T::Tundra => Color::new(0.85, 0.9, 0.95, 1.0),
        _ => Color::new(0.2, 0.5, 0.2, 1.0),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Debug, Default, Clone, Copy)]
pub struct FrameClick {
    pub menu: Option<usize>,
    pub next_turn: bool,
    pub slot: Option<hecs::Entity>,
    pub slot_info: Option<hecs::Entity>,
    pub pick_only: bool,
    pub button: Option<crate::unit_window::StackButton>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_core::map::terrain::TerrainClass as T;

    #[test]
    fn the_layout_centres_the_original_screen_and_scales_its_pixels() {
        let lay = Layout::new();
        let (w, h) = window_size();
        let scale = (w / ORIGINAL_W).min(h / ORIGINAL_H);
        assert_eq!(lay.scale, scale);
        let whole = lay.rect((0.0, 0.0, ORIGINAL_W, ORIGINAL_H));
        assert!((whole.x - (w - whole.w) / 2.0).abs() < 1e-3);
        assert!((whole.y - (h - whole.h) / 2.0).abs() < 1e-3);
        assert!((whole.w - ORIGINAL_W * scale).abs() < 1e-3);
        assert_eq!(
            lay.point(10.0, 20.0),
            vec2(lay.origin.x + 10.0 * scale, lay.origin.y + 20.0 * scale)
        );
    }

    #[test]
    fn water_stone_sand_and_snow_have_their_own_colours_and_all_land_is_green() {
        let colours: Vec<Color> = [T::Ocean, T::Mountains, T::Desert, T::Tundra, T::Grassland]
            .into_iter()
            .map(mini_terrain_color)
            .collect();
        for (i, a) in colours.iter().enumerate() {
            assert!(colours[i + 1..].iter().all(|b| a != b));
        }
        assert_eq!(
            mini_terrain_color(T::Forest),
            mini_terrain_color(T::Grassland)
        );
        assert_eq!(
            mini_terrain_color(T::Swamp),
            mini_terrain_color(T::Grassland)
        );
    }
}
