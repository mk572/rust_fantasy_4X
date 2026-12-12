//! The City list, the original's `CityList_Screen` (`CityList.c`): the wizard's
//! cities in a table of name, race, population, gold, production, what is being built and the
//! turns it needs, nine rows at a time on the picture from `reload.lbx`, with a small map and
//! the enchantments of the city under the mouse. A left-click opens the city (an outpost has its own screen), a right-click its production menu. U and D (or the arrows, or the wheel)
//! scroll five rows, Esc or OK leaves. Positions are the original's.

use crate::font::Style;
use crate::font_ramp;
use crate::gfx::{clear_background, draw_rectangle};
use crate::input::Input;
use crate::page::Page;
use crate::panel_button_art::Panel;
use crate::text::Args;
use crate::ui;
use macroquad::prelude::*;

use crate::frame::Layout;
use crate::view::{App, Screen, HUMAN};

/// Rows on the screen and the rows one scroll moves (`NUM_CITY_LIST`, `NUM_CITY_LIST_SCROLL`).
const ROWS: usize = 9;
const SCROLL: usize = 5;
/// The small map (`CITYLIST_REDUCED_MAP_*`).
const MAP: (f32, f32, f32, f32) = (42.0, 162.0, 49.0, 33.0);
/// Where the columns start: name, race, pop, gold, prd, producing, time.
const HEADS: &[(&str, f32)] = &[
    ("cities.name", 32.0),
    ("cities.race", 88.0),
    ("cities.pop", 136.0),
    ("cities.gold", 154.0),
    ("cities.prd", 176.0),
    ("cities.producing", 197.0),
    ("cities.time", 272.0),
];
/// The right edges of the number columns (pop, gold, prd, time).
const RIGHTS: &[f32] = &[148.0, 168.0, 188.0, 287.0];

/// What the list remembers while it is open.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct CityListUi {
    /// The first city shown.
    pub first: usize,
    /// The row under the mouse, kept when the mouse is elsewhere.
    pub scanned: usize,
}

/// One row of the table.
struct Row {
    city: hecs::Entity,
    name: String,
    race: String,
    pop: u32,
    gold: f4x_def::half_int::HalfInt,
    production: f4x_def::half_int::HalfInt,
    building: String,
    turns: Option<u32>,
    outpost: bool,
}

/// The first row after a scroll of `delta` steps up (negative) or down (positive).
pub(crate) fn scrolled(first: usize, delta: i32, count: usize) -> usize {
    let last = count.saturating_sub(ROWS);
    if delta < 0 {
        first.saturating_sub(SCROLL)
    } else if delta > 0 {
        if first + ROWS < count {
            // Moves five rows, or one when five would pass the end.
            if first + ROWS + SCROLL < count {
                first + SCROLL
            } else {
                first + 1
            }
        } else {
            first
        }
    } else {
        first
    }
    .min(last)
}

impl App {
    pub(crate) fn open_city_list(&mut self) {
        self.open_page(Screen::CityList, CityListUi::default());
    }

    fn city_rows(&self) -> Vec<Row> {
        let eco = self.game.economy();
        let rules = &self.game.content().rules;
        eco.cities()
            .into_iter()
            .filter(|(_, c, _)| c.owner == HUMAN)
            .map(|(city, _, _)| {
                let e = eco.city_economy(city).unwrap_or_default();
                let prod = eco.city_production(city);
                let turns = prod.item.and_then(|item| {
                    let cost = eco.item_cost(city, item);
                    (cost > 0 && e.production > f4x_def::half_int::HalfInt::ZERO).then(|| {
                        let left = (f4x_def::half_int::HalfInt::from_int(cost as i32)
                            - prod.progress)
                            .max(f4x_def::half_int::HalfInt::ZERO);
                        (left.raw() as u32)
                            .div_ceil(e.production.raw() as u32)
                            .max(1)
                    })
                });
                Row {
                    city,
                    name: self.city_name(city),
                    race: self
                        .game
                        .city_race(city)
                        .map(|r| self.names.race(rules.races.get(r).num).to_string())
                        .unwrap_or_default(),
                    pop: self.game.city_population(city).figures,
                    gold: e.gold - e.gold_upkeep,
                    production: e.production,
                    building: prod.item.map(|i| self.item_name(i)).unwrap_or_default(),
                    turns,
                    outpost: e.figures == 0,
                }
            })
            .collect()
    }

    /// The OK button (the army list's text-free one, as `reload.lbx` 22 is the same picture); true
    /// when clicked.
    fn city_list_ok(&mut self, lay: &Layout, input: &Input) -> bool {
        self.panel_button(lay, Panel::Ok, "ui.button_ok_mixed", (239.0, 182.0), input)
    }

    /// Go to a city: its screen (an outpost's for an outpost), with the production menu open
    /// for a right-click.
    fn city_list_open(&mut self, row: &Row, production: bool) {
        let at = self.city_position(row.city);
        self.center_on(at);
        if row.outpost {
            self.open_outpost(row.city, false);
        } else {
            self.choosing = production;
            self.open_city_screen(row.city);
        }
    }
}

impl Page for CityListUi {
    fn frame(&mut self, app: &mut App, input: &Input) {
        let rows = app.city_rows();
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
        if app.draw_pic(&lay, "reload", 21, 0, 0.0, 0.0).is_none() {
            let r = lay.rect(crate::resolution::SCREEN);
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.2, 0.2, 0.3, 1.0));
        }
        let count = rows.len();
        let mut ui = *self;
        ui.first = ui.first.min(count.saturating_sub(ROWS));

        // The title, the column heads and the reserves.
        let owner = app
            .game
            .wizard(HUMAN)
            .map_or_else(String::new, |w| w.name());
        let title = app.text_with("cities.title", &Args::new().text("owner", owner));
        app.draw_title_stack(
            view,
            4,
            [
                font_ramp::LIST_TITLE_FAR,
                font_ramp::LIST_TITLE_MID,
                font_ramp::LIST_TITLE_NEAR,
                font_ramp::LIST_TITLE,
            ],
            &title,
            (160.0, 3.0),
        );
        for &(head, x) in HEADS {
            let head = app.text(head);
            app.draw_styled(view, &Style::city_list_text(1), &head, x, 17.0);
        }
        let (reserve_gold, reserve_mana) = app.game.player(HUMAN).map_or(
            (
                f4x_def::half_int::HalfInt::ZERO,
                f4x_def::half_int::HalfInt::ZERO,
            ),
            |p| (p.treasury().gold, p.treasury().mana),
        );
        app.draw_styled(
            view,
            &Style::city_list_text(1).center(),
            &app.text_with(
                "cities.reserve_gold",
                &Args::new().text("n", app.texts.half_amount(reserve_gold)),
            ),
            242.0,
            172.0,
        );
        app.draw_styled(
            view,
            &Style::city_list_text(1).center(),
            &app.text_with(
                "cities.reserve_mana",
                &Args::new().text("n", app.texts.half_amount(reserve_mana)),
            ),
            276.0,
            172.0,
        );

        // Scrolling: the arrows, U and D, the wheel.
        let can_up = ui.first > 0;
        let can_down = ui.first + ROWS < count;
        let mut scroll = 0i32;
        if count > ROWS {
            for x in [11.0, 299.0] {
                if app.army_button(&lay, 1, x, 26.0, can_up, input) {
                    scroll -= 1;
                }
                if app.army_button(&lay, 2, x, 139.0, can_down, input) {
                    scroll += 1;
                }
            }
        }
        if input.key_pressed(KeyCode::U) {
            scroll -= 1;
        }
        if input.key_pressed(KeyCode::D) {
            scroll += 1;
        }
        scroll -= input.mouse_wheel().1.signum() as i32;
        ui.first = scrolled(ui.first, scroll.signum(), count);

        // The rows.
        let shown = count.saturating_sub(ui.first).min(ROWS);
        ui.scanned = ui.scanned.min(shown.saturating_sub(1));
        let (mut left, mut right) = (None, None);
        for (i, row) in rows.iter().skip(ui.first).take(ROWS).enumerate() {
            let y = 26.0 + 14.0 * i as f32;
            let cell = lay.rect((30.0, y, 260.0, 9.0));
            let state = ui::hit(cell, true, input);
            if state.hovered() {
                ui.scanned = i;
                if state.clicked() {
                    left = Some(ui.first + i);
                }
                if input.mouse_pressed(MouseButton::Right) {
                    right = Some(ui.first + i);
                }
            }
            if ui.scanned == i {
                let h = lay.rect((30.0, y + 1.0, 259.0, 9.0));
                draw_rectangle(h.x, h.y, h.w, h.h, Color::new(1.0, 1.0, 1.0, 0.25));
            }
            let ty = y + 1.0;
            app.draw_styled(view, &Style::city_list_text(1), &row.name, 31.0, ty);
            app.draw_styled(view, &Style::city_list_text(1), &row.race, 87.0, ty);
            app.draw_styled(
                view,
                &Style::city_list_text(1).right(),
                &row.pop.to_string(),
                RIGHTS[0],
                ty,
            );
            app.draw_styled(
                view,
                &Style::city_list_text(1).right(),
                &app.texts.half_amount(row.gold),
                RIGHTS[1],
                ty,
            );
            app.draw_styled(
                view,
                &Style::city_list_text(1).right(),
                &app.texts.half_amount(row.production),
                RIGHTS[2],
                ty,
            );
            app.draw_styled(view, &Style::city_list_text(1), &row.building, 196.0, ty);
            let time = row.turns.map_or_else(|| "-".to_string(), |t| t.to_string());
            app.draw_styled(
                view,
                &Style::city_list_text(1).right(),
                &time,
                RIGHTS[3],
                ty,
            );
        }

        // The city under the mouse: its name, its enchantments and where it is.
        if let Some(row) = rows.get(ui.first + ui.scanned) {
            app.draw_styled(
                view,
                &Style::city_list_text(1),
                &row.name.to_uppercase(),
                99.0,
                158.0,
            );
            let list: Vec<_> = app.game.spells().city_enchantments(row.city);
            let rules_names: Vec<(String, u8)> = list
                .iter()
                .take(8)
                .map(|&(s, caster)| {
                    (
                        app.names
                            .spell(app.game.content().rules.spells.get(s).num)
                            .to_string(),
                        caster.0,
                    )
                })
                .collect();
            let style = if rules_names.len() > 4 { 0 } else { 1 };
            for (k, (name, caster)) in rules_names.iter().enumerate() {
                let (x, y) = if k > 3 {
                    (163.0, 168.0 + 7.0 * (k - 4) as f32)
                } else {
                    (100.0, 168.0 + 7.0 * k as f32)
                };
                let ink = app.city_ench_ink(*caster);
                app.draw_styled(view, &Style::inked(style, ink), name, x, y);
            }
            let at = app.city_position(row.city);
            app.draw_reduced_map(&lay, at, MAP);
        }

        let leave = app.city_list_ok(&lay, input)
            || input.key_pressed(KeyCode::Escape)
            || input.key_pressed(KeyCode::O);
        *self = ui;
        if leave {
            app.screen = Screen::Map;
        } else if let Some(i) = left {
            app.city_list_open(&rows[i], false);
        } else if let Some(i) = right {
            app.city_list_open(&rows[i], true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrolling_moves_five_rows_or_one_near_the_end() {
        assert_eq!(scrolled(0, 1, 20), 5);
        assert_eq!(scrolled(5, 1, 20), 10);
        // Ten rows would pass the end of 16: one at a time.
        assert_eq!(scrolled(5, 1, 16), 6);
        assert_eq!(scrolled(7, 1, 16), 7);
        assert_eq!(scrolled(7, -1, 16), 2);
        assert_eq!(scrolled(3, -1, 16), 0);
        assert_eq!(scrolled(0, 1, 5), 0);
    }
}
