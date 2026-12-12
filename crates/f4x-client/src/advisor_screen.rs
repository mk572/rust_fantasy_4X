//! The Historian (`Powergraph_Screen` in `AdvsrScr.c`), the Astrologer (`Status_Screen`) and the
//! Cartographer: full pictures from `reload.lbx` with the map or the wizards' figures drawn over
//! them; Esc or a click leaves. The Astrologer is a subscreen of the Historian (task 881): a link on
//! each goes to the other (in the History header, under the Astrologer's picture). It shows what the AI weighs a wizard by (the round's
//! tally, `docs/ai-diplomacy-b.md` "Strength"), not the original's three scores
//! (`docs/divergences.md`); its place in the advisor list, F5, is the Diplomat
//! (`diplomacy_list_screen.rs`).
//!
//! Tests: none, because it only draws and needs a window.

use crate::font::{rgb, Effect, Ink, Style};
use crate::font_ramp;
use crate::gfx::{clear_background, draw_line, draw_rectangle};
use crate::input::Input;
use crate::page::Page;
use crate::text::Args;
use crate::ui;
use f4x_core::wizard::astrology::HISTORY_TURNS;
use macroquad::prelude::*;

use crate::frame::Layout;
use crate::view::{App, Screen, HUMAN};

/// The shadow of the Advisor screens' text: `Set_Outline_Color(254)`, an entry of the screens' own palette.
const EDGE: Color = rgb(0x18, 0x18, 0x2C);
/// The banner colours of the wizards' names: `banner_colors[]` of `Powergraph_Screen_Draw`.
const BANNERS: &[u8] = &[172, 216, 124, 201, 211];
/// The banner colours of the city names on the Cartographer map: `banner_colors[]` there.
const CART_BANNERS: &[u8] = &[172, 216, 123, 201, 179, 50];
/// The outline of those names: `Set_Outline_Color(1)`.
const CART_EDGE: Color = rgb(0x08, 0x04, 0x04);

const MONTHS: &[&str] = &[
    "month.january",
    "month.february",
    "month.march",
    "month.april",
    "month.may",
    "month.june",
    "month.july",
    "month.august",
    "month.september",
    "month.october",
    "month.november",
    "month.december",
];

impl App {
    /// The wizards the player knows of, and the player: the ones the two screens list.
    pub(crate) fn known_wizards(&self) -> Vec<f4x_core::player::PlayerId> {
        let view = self.human_view();
        self.game
            .player_ids()
            .into_iter()
            .filter(|&id| self.game.is_wizard(id) && view.knows(id))
            .collect()
    }

    /// What the human knows (`docs/player-knowledge.md`): the screens of the others draw from it.
    pub(crate) fn human_view(&self) -> f4x_core::player::view::PlayerView<'_> {
        f4x_core::player::view::PlayerView::new(&self.game, HUMAN)
    }

    fn leave_on_click_or_escape(&mut self, input: &Input) {
        if input.key_pressed(KeyCode::Escape)
            || input.mouse_pressed(MouseButton::Left)
            || input.mouse_pressed(MouseButton::Right)
        {
            self.screen = Screen::Map;
        }
    }
}

impl App {
    /// For a screenshot (`--astrologer`): the Astrologer, every rival met and the round's tally
    /// taken.
    pub fn open_test_astrologer(&mut self) {
        let others: Vec<_> = self
            .game
            .player_ids()
            .into_iter()
            .filter(|&id| id != HUMAN && self.game.is_wizard(id))
            .collect();
        for id in others {
            self.game.world_mut().make_contact(HUMAN, id);
        }
        let round = self.game.round();
        self.game.world_mut().scenario_reckon_tally(round);
        self.open_page(Screen::Astrologer, AstrologerPage);
    }
}

/// Where the Cartographer's map starts, and the size of a square on it.
const CART_AT: (f32, f32) = (16.0, 27.0);
const CART_SQUARE: f32 = 4.0;

/// "History Of Wizards Power": a line for each wizard met, one point to the turn.
pub(crate) struct HistoryPage;

impl Page for HistoryPage {
    fn frame(&mut self, app: &mut App, input: &Input) {
        clear_background(BLACK);
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        if app.draw_pic(&lay, "reload", 0, 0, 0.0, 0.0).is_none() {
            let r = lay.rect(crate::resolution::SCREEN);
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.08, 0.07, 0.06, 1.0));
        }
        app.draw_styled(
            view,
            &Style::inked(4, Ink::Set(font_ramp::GOLD_TEXT))
                .shadow()
                .edge(EDGE)
                .center(),
            &app.text("advisor.history_title"),
            160.0,
            10.0,
        );
        let turn = app.game.round() as usize;
        let date = app.text_with(
            "advisor.date",
            &Args::new()
                .term("month", app.names.word(MONTHS[turn % 12]))
                .count("year", 1400 + turn / 12),
        );
        app.draw_styled(
            view,
            &Style::inked(2, Ink::Set(font_ramp::GOLD_TEXT))
                .shadow()
                .edge(EDGE)
                .right(),
            &date,
            309.0,
            11.0,
        );

        // The time line, with a tick every year and the year written every fifth.
        let thick = lay.scale;
        let line = |a: (f32, f32), b: (f32, f32), c: Color| {
            let (p, q) = (lay.point(a.0, a.1), lay.point(b.0, b.1));
            draw_line(p.x, p.y, q.x, q.y, thick, c);
        };
        let grey = Color::new(0.6, 0.6, 0.65, 1.0);
        line((16.0, 183.0), (303.0, 183.0), grey);
        let kept = app
            .known_wizards()
            .iter()
            .map(|&id| app.human_view().power_history(id).unwrap_or_default().len())
            .max()
            .unwrap_or(0)
            .min(HISTORY_TURNS);
        let first_turn = turn.saturating_sub(kept);
        for i in 0..kept {
            let t = first_turn + i;
            if t % 12 == 0 {
                let x = 16.0 + i as f32;
                line((x, 182.0), (x, 184.0), grey);
                let year = 1400 + t / 12;
                if year % 5 == 0 {
                    app.draw_styled(
                        view,
                        &Style::sh_set(1, 0).edge(EDGE),
                        &year.to_string(),
                        x + 6.0,
                        186.0,
                    );
                }
            }
        }

        // Each wizard's power, a point a turn, from the left edge.
        let wizards = app.known_wizards();
        for (row, &id) in wizards.iter().enumerate() {
            let known = app.human_view();
            let (Some(sheet), Some(history)) = (known.mirror(id), known.power_history(id)) else {
                continue;
            };
            let (banner, name) = (sheet.banner(), sheet.name());
            let colour = app.art.banner_color(banner);
            let height = |v: u8| (181.0 - f32::from(v)).max(22.0);
            let mut last: Option<(f32, f32)> = None;
            for (i, &v) in history.iter().enumerate() {
                let at = (16.0 + i as f32, height(v));
                if let Some(prev) = last {
                    line(prev, at, colour);
                }
                last = Some(at);
            }
            app.draw_styled(
                view,
                &Style::inked(3, app.banner_set_ink(banner, BANNERS))
                    .shadow()
                    .edge(EDGE),
                &name,
                10.0,
                23.0 + row as f32 * 9.0,
            );
        }
        if link(app, &lay, input, "advisor.astrologer_link", HISTORY_LINK) {
            app.open_page(Screen::Astrologer, AstrologerPage);
            return;
        }
        app.leave_on_click_or_escape(input);
    }
}

/// Where the link to the Astrologer is written on the Historian: in the header, left of the title.
const HISTORY_LINK: (f32, f32) = (12.0, 12.0);
/// Where the link back to the Historian is written on the Astrologer: under its picture.
const ASTROLOGER_LINK: (f32, f32) = (22.0, 193.0);

/// The link to the other of the two screens, brighter under the mouse; true on the frame it is
/// clicked.
fn link(app: &mut App, lay: &Layout, input: &Input, key: &str, (x, y): (f32, f32)) -> bool {
    let view = (lay.origin.x, lay.origin.y, lay.scale);
    let text = app.text(key);
    let gold = Style::inked(1, Ink::Set(font_ramp::GOLD_TEXT))
        .shadow()
        .edge(EDGE);
    let width = app.draw_styled(view, &gold, &text, x, y);
    let hit = ui::hit(lay.rect((x - 2.0, y - 1.0, width + 4.0, 8.0)), true, input);
    if hit.hovered() {
        let bright = Style::nearest(1, WHITE).shadow().edge(EDGE);
        app.draw_styled(view, &bright, &text, x, y);
    }
    hit.clicked()
}

/// Where the Astrologer's picture is drawn.
const STATUS_AT: (f32, f32) = (20.0, 11.0);
/// The longest bar, in pixels.
const BAR: f32 = 170.0;

/// "Current Status Of Wizards" (task 881): for each wizard met, its military (the army, and the
/// cities' share in a lighter shade), its army alone, and its turns to the Spell of Mastery (the
/// nearest has the longest bar), each with its figure.
pub(crate) struct AstrologerPage;

impl Page for AstrologerPage {
    fn frame(&mut self, app: &mut App, input: &Input) {
        clear_background(BLACK);
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let (sx, sy) = STATUS_AT;
        if app.draw_pic(&lay, "reload", 1, 0, sx, sy).is_none() {
            let r = lay.rect((sx, sy, 277.0, 181.0));
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.08, 0.07, 0.06, 1.0));
        }
        app.draw_styled(
            view,
            &Style::inked(4, Ink::Set(font_ramp::GOLD_TEXT))
                .shadow()
                .edge(EDGE)
                .center(),
            &app.text("advisor.status_title"),
            sx + 138.0,
            sy + 10.0,
        );
        let headings = [
            app.text("advisor.military"),
            app.text("advisor.army"),
            app.text("advisor.mastery"),
        ];
        for (i, text) in headings.iter().enumerate() {
            app.draw_styled(
                view,
                &Style::sh_set(2, 3).edge(EDGE).center(),
                text,
                sx + 138.0,
                sy + 23.0 + 49.0 * i as f32,
            );
        }

        let wizards = app.known_wizards();
        let rows: Vec<_> = wizards
            .iter()
            .filter_map(|&id| {
                let view = app.human_view();
                let sheet = view.mirror(id)?;
                Some((sheet.name(), sheet.banner(), view.strength_of(id)?))
            })
            .collect();
        let most = |f: &dyn Fn(&f4x_core::world::tally::Strength) -> f32| {
            rows.iter()
                .map(|r| f(&r.2))
                .fold(0.0_f32, f32::max)
                .max(1.0)
        };
        let (top_military, top_army) = (most(&|s| s.military()), most(&|s| s.army()));
        let nearest = rows.iter().filter_map(|r| r.2.mastery_turns).min();
        let figure = Style::inked(0, Ink::Set(font_ramp::GOLD_TEXT))
            .shadow()
            .edge(EDGE);
        for (row, (name, banner, strength)) in rows.iter().enumerate() {
            let colour = app.art.banner_color(*banner);
            let mastery = match (strength.mastery_turns, nearest) {
                (Some(t), Some(best)) => (
                    best.max(1) as f32 / t.max(1) as f32,
                    app.text_with("advisor.turns", &Args::new().count("n", t as i32)),
                ),
                _ => (0.0, app.text("advisor.never")),
            };
            let sections = [
                (
                    strength.military() / top_military,
                    strength.army() / top_military,
                    format!("{:.0}", strength.military()),
                ),
                (
                    strength.army() / top_army,
                    strength.army() / top_army,
                    format!("{:.0}", strength.army()),
                ),
                (mastery.0, mastery.0, mastery.1),
            ];
            for (section, (whole, solid, text)) in sections.into_iter().enumerate() {
                let y = sy + 35.0 + 49.0 * section as f32 + row as f32 * 7.0;
                app.draw_styled(view, &figure, name, sx + 14.0, y);
                let (bx, length) = (sx + 64.0, (whole * BAR).round());
                let bar = |from: f32, width: f32, c: Color| {
                    let r = lay.rect((bx + from, y + 1.0, width, 2.0));
                    draw_rectangle(r.x, r.y, r.w, r.h, c);
                };
                let solid = (solid * BAR).round().min(length);
                bar(0.0, solid + 1.0, colour);
                bar(solid + 1.0, length - solid, Color { a: 0.45, ..colour });
                let shade = lay.rect((bx, y + 3.0, length + 1.0, 1.0));
                draw_rectangle(
                    shade.x,
                    shade.y,
                    shade.w,
                    shade.h,
                    Color::new(0.0, 0.0, 0.0, 0.5),
                );
                app.draw_styled(view, &figure, &text, bx + length + 4.0, y);
            }
        }
        if link(app, &lay, input, "advisor.history_link", ASTROLOGER_LINK) {
            app.open_page(Screen::History, HistoryPage);
            return;
        }
        app.leave_on_click_or_escape(input);
    }
}

/// The Cartographer (F2): the whole of one plane, four pixels to the square, with the
/// nodes, lairs and towers seen, the units and the cities. N flips the plane, a click on
/// the map takes the main map there, C, Esc or the Close corner leave.
pub(crate) struct CartographerPage {
    /// The plane shown; N flips it.
    pub plane: f4x_core::map::Plane,
}

impl Page for CartographerPage {
    fn frame(&mut self, app: &mut App, input: &Input) {
        use f4x_core::map::Plane;
        use f4x_def::feature::FeatureKind;

        clear_background(BLACK);
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        if app.draw_pic(&lay, "reload", 2, 0, 0.0, 0.0).is_none() {
            let r = lay.rect(crate::resolution::SCREEN);
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.4, 0.3, 0.15, 1.0));
        }
        let plane = self.plane;
        let (ox, oy) = CART_AT;
        let Some(map) = app.game.map() else {
            app.screen = Screen::Map;
            return;
        };
        let (w, h) = (map.width(), map.height());
        let grid = map.plane(plane);
        let content = app.game.content();
        let px = |x: u32, y: u32| (ox + x as f32 * CART_SQUARE, oy + y as f32 * CART_SQUARE);
        let square = |x: f32, y: f32, size: f32, c: Color| {
            let r = lay.rect((x, y, size, size));
            draw_rectangle(r.x, r.y, r.w, r.h, c);
        };
        let site = Color::new(0.8, 0.8, 0.8, 1.0);
        for y in 0..h {
            for x in 0..w {
                let at = f4x_core::map::Position { plane, x, y };
                if !app.game.is_explored(HUMAN, at) {
                    continue;
                }
                let Some(class) = grid
                    .get(x as i32, y as i32)
                    .and_then(|t| content.terrains.get(t))
                    .map(|d| d.class)
                else {
                    continue;
                };
                let (sx, sy) = px(x, y);
                square(sx, sy, CART_SQUARE, crate::frame::mini_terrain_color(class));
                let kind = app.game.economy().feature_kind_at(at);
                let marked = match kind {
                    Some(FeatureKind::Node | FeatureKind::Tower) => true,
                    Some(FeatureKind::Encounter) => app.game.economy().lair_at(at).is_some(),
                    _ => false,
                };
                if marked {
                    square(sx + 2.0, sy + 1.0, 1.0, site);
                }
            }
        }
        // Units: the player's, and those of others where they can be seen.
        let seen = app.cache.visibility(&app.game, HUMAN, plane);
        for u in app.game.units().all_units() {
            let (Some(at), Some(owner)) = (
                app.game.units().unit_position(u),
                app.game.units().unit_owner(u),
            ) else {
                continue;
            };
            let visible = seen
                .get((at.y * w + at.x) as usize)
                .copied()
                .unwrap_or(false);
            if at.plane != plane
                || !(owner == HUMAN || (visible && !app.game.is_neutral_player(owner)))
            {
                continue;
            }
            let banner = app
                .game
                .wizard(owner)
                .map_or(f4x_core::player::NEUTRAL_BANNER, |w| w.banner());
            let (sx, sy) = px(at.x, at.y);
            square(sx + 2.0, sy + 1.0, 1.0, app.art.banner_color(banner));
        }
        // Cities: a banner-coloured block with a black shadow (the neutral players' banner is grey).
        let mut hovered = None;
        let mouse: Vec2 = input.mouse_position().into();
        for (_, city, at) in app.game.economy().cities() {
            if at.plane != plane || !app.game.is_explored(HUMAN, at) {
                continue;
            }
            let (sx, sy) = px(at.x, at.y);
            let banner = app
                .game
                .wizard(city.owner)
                .map_or(f4x_core::player::NEUTRAL_BANNER, |w| w.banner());
            let colour = app.art.banner_color(banner);
            square(sx + 1.0, sy + 1.0, 3.0, BLACK);
            square(sx, sy, 3.0, colour);
            if ui::hit(lay.rect((sx, sy, CART_SQUARE, CART_SQUARE)), true, input).hovered() {
                hovered = Some((sx, sy, city.name.clone(), banner));
            }
        }
        if let Some((sx, sy, name, owner_banner)) = hovered {
            app.draw_styled(
                view,
                &Style::inked(0, app.banner_set_ink(owner_banner, CART_BANNERS))
                    .effect(Effect::Outline)
                    .edge(CART_EDGE)
                    .center(),
                &name,
                sx + 2.0,
                sy - 6.0,
            );
        }

        let title = app.text(if plane == Plane::Arcanus {
            "advisor.arcanus_plane"
        } else {
            "advisor.myrror_plane"
        });
        app.draw_styled(
            view,
            &Style::sh_nearest(5, Color::new(0.2, 0.1, 0.05, 1.0)).center(),
            &title,
            160.0,
            12.0,
        );
        // The legend: a flag and name for each wizard met, then the independents.
        let mut row = 0.0;
        for id in app.known_wizards() {
            let Some((banner, name)) = app.game.wizard(id).map(|w| (w.banner(), w.name())) else {
                continue;
            };
            if banner < 5 {
                app.draw_pic(
                    &lay,
                    "reload",
                    3 + usize::from(banner),
                    0,
                    260.0,
                    80.0 + row * 9.0,
                );
            } else {
                let r = lay.rect((261.0, 81.0 + row * 9.0, 7.0, 6.0));
                draw_rectangle(r.x, r.y, r.w, r.h, app.art.banner_color(banner));
            }
            app.draw_styled(view, &Style::set(1, 1), &name, 269.0, 82.0 + row * 9.0);
            row += 1.0;
        }
        app.draw_pic(&lay, "reload", 8, 0, 260.0, 80.0 + row * 9.0);
        app.draw_styled(
            view,
            &Style::set(1, 1),
            &app.text("advisor.neutral"),
            269.0,
            82.0 + row * 9.0,
        );

        // Keys and clicks.
        let pressed = input.mouse_pressed(MouseButton::Left);
        let in_map = ui::hit(
            lay.rect((ox, oy, w as f32 * CART_SQUARE, h as f32 * CART_SQUARE)),
            true,
            input,
        )
        .hovered();
        if input.key_pressed(KeyCode::N)
            || ui::hit(lay.rect((285.0, 180.0, 29.0, 19.0)), true, input).clicked()
        {
            self.plane = if plane == Plane::Arcanus {
                Plane::Myrror
            } else {
                Plane::Arcanus
            };
        }
        if input.key_pressed(KeyCode::C)
            || input.key_pressed(KeyCode::Escape)
            || input.mouse_pressed(MouseButton::Right)
            || ui::hit(lay.rect((265.0, 143.0, 34.0, 26.0)), true, input).clicked()
        {
            app.screen = Screen::Map;
        } else if pressed && in_map {
            let p = lay.point(ox, oy);
            let sq = CART_SQUARE * lay.scale;
            let (tx, ty) = (
                ((mouse.x - p.x) / sq).floor(),
                ((mouse.y - p.y) / sq).floor(),
            );
            let (cols, rows) = app.visible_tiles();
            app.plane = plane;
            app.cam = vec2(tx - cols / 2.0, ty - rows / 2.0);
            app.screen = Screen::Map;
        }
    }
}
