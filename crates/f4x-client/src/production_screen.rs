//! The production screen (`Production_Screen`, ProdScr.c): a full screen with what the city may add
//! to its build queue in a column on the left (buildings and units, each kind switched on and off
//! at the top), the current item and the queue on the right, and between them the original's panel
//! for the item the mouse is on (`Thing_View_Draw` called as `uvt_Prod`): a building's picture,
//! maintenance, what it allows and its description; a unit's sheet with its cost.

use crate::font::{rgb, Ink, Style};
use crate::font_ramp;
use crate::gfx::clear_background;
use crate::input::Input;
use crate::queue_draft::{self, Change, Question};
use crate::scroll::Window;
use crate::sell_prompt::{YES_NO, YES_OR_NO_ONLY};
use crate::text::Args;
use crate::ui;
use f4x_core::city::economy::Supposed;
use f4x_core::city::production::ProductionItem;
use f4x_core::world::Command;
use f4x_def::half_int::HalfInt;
use f4x_def::rules::{BuildingId, RaceId, UnitDef, UnitId, UnitKind};
use macroquad::prelude::*;

use crate::city_screen::CityPage;
use crate::frame::{Disabled, Layout};
use crate::view::{App, Screen, HUMAN};

const TAB: (f32, f32) = (74.0, 11.0);
const PITCH: f32 = TAB.1 + 1.0;
const EDGE_ITEM: Color = rgb(0x61, 0x9A, 0x9A);
const EDGE_PICKED: Color = rgb(0x24, 0x61, 0x61);

const PANEL_X: f32 = 74.0;
const QUEUE_X: f32 = 240.0;
const FILTER_Y: f32 = 2.0;
const FILTER_W: f32 = 36.0;
const LIST_Y: f32 = 15.0;
const LIST_ROWS: usize = 14;
const LIST_ARROWS: (f32, f32) = (24.0, 187.0);
const CURRENT_Y: f32 = 10.0;
const QUEUE_Y: f32 = 32.0;
/// The lines of 9 pixels between the last divider and the buttons.
const DESCRIPTION_ROWS: usize = 7;
const QUEUE_ROWS: usize = 11;
const QUEUE_ARROWS: (f32, f32) = (264.0, 169.0);
const BUTTON_Y: f32 = 181.0;
const AUTO: (f32, f32, f32) = (241.0, BUTTON_Y, 74.0);
const DRAG_START: f32 = 3.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Drag {
    from: usize,
    at: Vec2,
    moved: bool,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ProductionUi {
    pub draft: Option<Vec<ProductionItem>>,
    pub shown: Option<ProductionItem>,
    pub scroll: [usize; 2],
    pub hidden: [bool; 2],
    pub drag: Option<Drag>,
    pub question: Option<Question>,
    pub warning: Option<String>,
    pub fresh: bool,
    pub panel: crate::unit_screen::SheetPanel,
}

impl ProductionUi {
    pub(crate) fn asking(&self) -> bool {
        self.question.is_some() || self.warning.is_some()
    }

    fn show(&mut self, item: ProductionItem) {
        if self.shown != Some(item) {
            self.shown = Some(item);
            self.panel.first = 0;
        }
    }
}

/// The two arrows side by side under a list.
fn below((x, y): (f32, f32)) -> [(f32, f32); 2] {
    [(x, y), (x + 20.0, y)]
}

fn drop_place(at: Vec2, first: usize, length: usize) -> Option<usize> {
    let end = QUEUE_Y + PITCH * QUEUE_ROWS as f32;
    if at.x < QUEUE_X || at.y >= end || length == 0 {
        return None;
    }
    let place = if at.y < CURRENT_Y + PITCH {
        0
    } else {
        let row = ((at.y - QUEUE_Y) / PITCH).floor().max(0.0) as usize;
        1 + first + row
    };
    Some(place.min(length - 1))
}

fn design_mouse(lay: &Layout, input: &Input) -> Vec2 {
    (Vec2::from(input.mouse_position()) - lay.origin) / lay.scale
}

impl App {
    /// `named` is the building the panel shows, whether the city can build it or not.
    pub(crate) fn open_test_production(&mut self, unit: bool, named: Option<&str>) {
        let Screen::City(city) = self.screen else {
            return;
        };
        let mut page = CityPage::new(city);
        self.open_production(&mut page);
        let mut draft = Vec::new();
        for _ in 0..4 {
            if let Some(item) = self
                .offered_items(city, &draft)
                .into_iter()
                .find(|i| !i.is_endless() && !draft.contains(i))
            {
                draft = queue_draft::added(&draft, item);
            }
        }
        draft = queue_draft::added(&draft, ProductionItem::Housing);
        if unit {
            page.prod.shown = self
                .offered_items(city, &draft)
                .into_iter()
                .find(|i| matches!(i, ProductionItem::Unit(_)));
        } else {
            page.prod.shown = self
                .offered_items(city, &draft)
                .into_iter()
                .filter(|i| matches!(i, ProductionItem::Building(_)))
                .max_by_key(|&i| self.gains_text(city, i).len());
        }
        let buildings = &self.game.content().rules.buildings;
        if let Some((b, _)) = buildings.iter().find(|(_, d)| Some(d.id.as_str()) == named) {
            page.prod.shown = Some(ProductionItem::Building(b));
        }
        page.prod.draft = Some(draft);
        self.open_page(Screen::City(city), page);
    }

    pub(crate) fn open_production(&mut self, page: &mut CityPage) {
        page.prod = ProductionUi {
            fresh: true,
            ..Default::default()
        };
        self.choosing = true;
    }

    fn offered_items(&self, city: hecs::Entity, draft: &[ProductionItem]) -> Vec<ProductionItem> {
        let rules = &self.game.content().rules;
        let economy = self.game.economy();
        let specials = [ProductionItem::TradeGoods, ProductionItem::Housing];
        let buildings = rules
            .buildings
            .iter()
            .map(|(id, _)| ProductionItem::Building(id));
        let units = rules.units.iter().map(|(id, _)| ProductionItem::Unit(id));
        specials
            .into_iter()
            .chain(buildings)
            .chain(units)
            .filter(|&item| queue_draft::offered(&economy, city, draft, item))
            .collect()
    }

    pub(crate) fn draw_production_screen(&mut self, page: &mut CityPage, input: &Input) {
        let city = page.city;
        let lay = Layout::new();
        clear_background(Color::new(0.03, 0.09, 0.09, 1.0));
        let fresh = std::mem::take(&mut page.prod.fresh);
        let mut draft = page.prod.draft.take().unwrap_or_else(|| {
            let economy = self.game.economy();
            economy.valid_queue(city, &economy.build_list(city))
        });
        let waiting = fresh || page.prod.asking();
        let quiet = Input::default();
        let live = if waiting { &quiet } else { input };

        let offered = self.offered_items(city, &draft);
        if page.prod.shown.is_none() {
            page.prod.shown = draft.first().or(offered.first()).copied();
        }
        if let Some(item) = page.prod.shown {
            self.draw_production_panel(city, item, &mut page.prod.panel, &lay, live);
        }

        self.draw_offer_column(&mut page.prod, &mut draft, &offered, &lay, live);
        let change = self.draw_queue_column(city, &mut page.prod, &draft, &lay, live);
        match change {
            Change::Apply(list) => draft = list,
            Change::Ask(question) => page.prod.question = Some(question),
            Change::Refuse(why) => page.prod.warning = Some(self.text(why.key())),
            Change::Nothing => {}
        }

        let auto = self.draw_autobuild_button(page, AUTO, live);
        let (cancel, ok) = (self.text("ui.cancel"), self.text("ui.ok"));
        let cancel = self.red_button(&lay, &cancel, 99.0, BUTTON_Y, live);
        let ok = self.red_button(&lay, &ok, 172.0, BUTTON_Y, live);

        if let Some(text) = page.prod.warning.clone() {
            if waiting && self.warning_box(&lay, &text, input) {
                page.prod.warning = None;
            }
        } else if let Some(question) = page.prod.question.clone() {
            if waiting {
                let text = self.question_text(&question);
                let buttons = match question {
                    Question::Remove { .. } => &YES_NO,
                    Question::Current { .. } => &YES_OR_NO_ONLY,
                };
                if let Some(yes) = self.question_box(&lay, &text, buttons, input) {
                    page.prod.question = None;
                    if let Some(list) = question.answer(yes) {
                        draft = list;
                    }
                }
            }
        } else if !fresh {
            if live.key_pressed(KeyCode::Escape) || cancel {
                self.choosing = false;
            } else if ok || live.key_pressed(KeyCode::Enter) || auto {
                self.give_queue(city, draft.clone());
                self.choosing = false;
            }
        }
        page.prod.draft = Some(draft);
    }

    fn give_queue(&mut self, city: hecs::Entity, items: Vec<ProductionItem>) {
        if items != self.game.economy().build_list(city) {
            let events = self
                .game
                .apply(HUMAN, Command::SetBuildQueue { city, items });
            self.note(events);
        }
    }

    fn draw_offer_column(
        &mut self,
        ui_state: &mut ProductionUi,
        draft: &mut Vec<ProductionItem>,
        offered: &[ProductionItem],
        lay: &Layout,
        input: &Input,
    ) {
        for (kind, key) in ["production.filter_buildings", "production.filter_units"]
            .into_iter()
            .enumerate()
        {
            let at = (1.0 + (FILTER_W + 1.0) * kind as f32, FILTER_Y);
            let label = self.text(key);
            let on = !ui_state.hidden[kind];
            self.red_button_face_sized(lay, &label, at, on, FILTER_W, input);
            let rect = lay.rect((at.0, at.1, FILTER_W, TAB.1 + 1.0));
            if ui::hit(rect, true, input).clicked() && (!on || !ui_state.hidden[1 - kind]) {
                ui_state.hidden[kind] = on;
                ui_state.scroll[0] = 0;
            }
        }
        let list: Vec<_> = offered
            .iter()
            .copied()
            .filter(|i| !ui_state.hidden[usize::from(matches!(i, ProductionItem::Unit(_)))])
            .collect();
        let mouse = design_mouse(lay, input);
        let window = self.scroll_column(
            lay,
            Window::new(ui_state.scroll[0], LIST_ROWS, list.len()),
            below(LIST_ARROWS),
            mouse.x < TAB.0,
            input,
        );
        ui_state.scroll[0] = window.first;
        for (row, index) in window.rows().enumerate() {
            let item = list[index];
            let y = LIST_Y + PITCH * row as f32;
            let rect = lay.rect((0.0, y, TAB.0, TAB.1));
            let hit = ui::hit(rect, true, input);
            if hit.hovered() {
                ui_state.show(item);
            }
            let name = self.item_short_name(item);
            let lit = ui_state.shown == Some(item);
            self.draw_tab(lay, 31, (0.0, y), &name, lit);
            if hit.clicked() {
                *draft = queue_draft::added(draft, item);
                ui_state.scroll[1] = draft.len();
            }
        }
    }

    fn draw_queue_column(
        &mut self,
        city: hecs::Entity,
        ui_state: &mut ProductionUi,
        draft: &[ProductionItem],
        lay: &Layout,
        input: &Input,
    ) -> Change {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        for (key, y) in [
            ("production.current", CURRENT_Y - 8.0),
            ("production.queue", QUEUE_Y - 8.0),
        ] {
            let word = self.text(key);
            self.draw_styled(
                view,
                &Style::unit_view(1).center(),
                &word,
                QUEUE_X + TAB.0 / 2.0,
                y,
            );
        }
        let mouse = design_mouse(lay, input);
        let window = self.scroll_column(
            lay,
            Window::new(
                ui_state.scroll[1],
                QUEUE_ROWS,
                draft.len().saturating_sub(1),
            ),
            below(QUEUE_ARROWS),
            mouse.x >= QUEUE_X,
            input,
        );
        ui_state.scroll[1] = window.first;

        let held = ui_state.drag.filter(|d| d.moved).map(|d| d.from);
        if draft.is_empty() {
            let nothing = self.text("city.nothing");
            self.draw_tab(lay, 32, (QUEUE_X, CURRENT_Y), &nothing, false);
        }
        let shown = std::iter::once((0, CURRENT_Y)).chain(
            window
                .rows()
                .enumerate()
                .map(|(row, i)| (i + 1, QUEUE_Y + PITCH * row as f32)),
        );
        for (place, y) in shown {
            let Some(&item) = draft.get(place) else {
                continue;
            };
            let hit = ui::hit(lay.rect((QUEUE_X, y, TAB.0, TAB.1)), true, input);
            if hit.hovered() && held.is_none() {
                ui_state.show(item);
            }
            if hit.clicked() {
                ui_state.drag = Some(Drag {
                    from: place,
                    at: mouse,
                    moved: false,
                });
            }
            if held != Some(place) {
                let name = self.item_short_name(item);
                let lit = place == 0 || (hit.hovered() && held.is_none());
                self.draw_tab(lay, 32, (QUEUE_X, y), &name, lit);
            }
        }

        let Some(mut drag) = ui_state.drag else {
            return Change::Nothing;
        };
        drag.moved |= mouse.distance(drag.at) > DRAG_START;
        if input.mouse_down(MouseButton::Left) {
            ui_state.drag = Some(drag);
            if let Some(&item) = draft.get(drag.from).filter(|_| drag.moved) {
                let at = (mouse.x - TAB.0 / 2.0, mouse.y - TAB.1 / 2.0);
                let name = self.item_short_name(item);
                self.draw_tab(lay, 32, (at.0.floor(), at.1.floor()), &name, true);
            }
            return Change::Nothing;
        }
        ui_state.drag = None;
        let economy = self.game.economy();
        if !drag.moved {
            return queue_draft::removed(&economy, city, draft, drag.from);
        }
        match drop_place(mouse, window.first, draft.len()) {
            Some(to) => queue_draft::dragged(&economy, city, draft, drag.from, to),
            None => Change::Nothing,
        }
    }

    fn scroll_column(
        &mut self,
        lay: &Layout,
        window: Window,
        arrows: [(f32, f32); 2],
        over: bool,
        input: &Input,
    ) -> Window {
        let mut rows = if over {
            crate::scroll::step(input.mouse_wheel().1, false, false)
        } else {
            0
        };
        if window.scrolls() {
            for (entry, at, enabled, step) in [
                (3, arrows[0], window.can_up(), -1),
                (4, arrows[1], window.can_down(), 1),
            ] {
                let look = (enabled, Disabled::Fade(0.45));
                if self.pic_button(lay, ("unitview", entry), at, look, input) {
                    rows += step;
                }
            }
        }
        window.moved(rows)
    }

    fn draw_tab(&mut self, lay: &Layout, entry: usize, (x, y): (f32, f32), name: &str, lit: bool) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        self.draw_pic_rows(lay, "unitview", entry, x, y, y, y + TAB.1);
        let (ramp, edge) = if lit {
            (font_ramp::PROD_PICKED, EDGE_PICKED)
        } else {
            (font_ramp::PROD_NORMAL, EDGE_ITEM)
        };
        self.draw_styled(
            view,
            &Style::inked(2, Ink::Set(ramp)).shadow().edge(edge),
            name,
            x + 2.0,
            y + 1.0,
        );
    }

    fn question_text(&self, question: &Question) -> String {
        let ask = |key: &str, item: ProductionItem| {
            self.text_with(key, &Args::new().term("item", self.item_term(item)))
        };
        match question {
            Question::Remove {
                item,
                also,
                current,
                ..
            } => {
                let key = if *current {
                    "production.ask_stop"
                } else {
                    "production.ask_remove"
                };
                let mut text = ask(key, *item);
                if !also.is_empty() {
                    let names: Vec<_> = also.iter().map(|&i| self.item_name(i)).collect();
                    let args = Args::new().text("items", names.join(", "));
                    text.push(' ');
                    text.push_str(&self.text_with("production.ask_also", &args));
                }
                text
            }
            Question::Current { item, .. } => ask("production.ask_change", *item),
        }
    }

    fn draw_production_panel(
        &mut self,
        city: hecs::Entity,
        item: ProductionItem,
        sheet_panel: &mut crate::unit_screen::SheetPanel,
        lay: &Layout,
        input: &Input,
    ) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let (px, py) = (PANEL_X, 0.0);
        let cost = self.game.economy().item_cost(city, item);
        match item {
            ProductionItem::Unit(id) => {
                let def = self.game.content().rules.units.get(id).clone();
                let mut sheet = self.offer_sheet(&def, None, HUMAN.0);
                sheet.name = sheet.term.short().to_string();
                self.draw_production_sheet(lay, &sheet, (px, py), sheet_panel, input);
                let mut price = cost.to_string();
                if cost != def.cost {
                    price = format!("{cost}({})", def.cost);
                }
                let word = self.text("production.cost");
                self.draw_styled(view, &Style::unit_view(1), &word, px + 55.0, py + 34.0);
                self.draw_styled(view, &Style::unit_view(1), &price, px + 77.0, py + 34.0);
            }
            _ => self.draw_building_panel(city, item, cost, &mut sheet_panel.first, lay, input),
        }
    }

    fn draw_building_panel(
        &mut self,
        city: hecs::Entity,
        item: ProductionItem,
        cost: u32,
        first: &mut usize,
        lay: &Layout,
        input: &Input,
    ) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let (px, py) = (PANEL_X, 0.0);
        self.draw_pic(lay, "unitview", 0, 0, px, py);
        let rules = &self.game.content().rules;
        let cityscape = |entry| Some(("cityscap".to_string(), entry));
        let picture = match item {
            ProductionItem::Building(id) => self.building_picture(id.num()),
            ProductionItem::TradeGoods => cityscape(41),
            _ => cityscape(
                42 + self
                    .game
                    .city_race(city)
                    .map_or(0, |r| rules.races.get(r).house_type as usize)
                    .min(2),
            ),
        };
        if let Some((source, entry)) = picture {
            // Many pictures stand in a corner of their file: what is drawn goes to the middle.
            if let Some(part) = self
                .art
                .pixels(&source, entry, 0)
                .map(crate::art::drawn_part)
            {
                let x = px + 5.0 + ((45.0 - part.w) / 2.0).ceil() - part.x;
                let y = py + 4.0 + ((36.0 - part.h) / 2.0).floor() - part.y;
                self.draw_pic(lay, &source, entry, 0, x, y);
            }
        }
        let name = self.item_name(item);
        let name_x = px + 4.0 + 51.0;
        if self.art.text_width(4, &name) > 100.0 {
            for (i, line) in self.bm_wrap(4, &name, 100.0).iter().enumerate() {
                self.draw_styled(
                    view,
                    &Style::unit_view(4),
                    line,
                    name_x,
                    py + 7.0 + 8.0 * i as f32,
                );
            }
        } else {
            self.draw_styled(view, &Style::unit_view(4), &name, name_x, py + 11.0);
        }
        let rules = &self.game.content().rules;
        let (upkeep, id) = match item {
            ProductionItem::Building(b) => (rules.buildings.get(b).upkeep_gold, Some(b)),
            _ => (0, None),
        };
        if id.is_some() {
            let word = self.text("production.cost");
            self.draw_styled(view, &Style::unit_view(1), &word, px + 55.0, py + 34.0);
            self.draw_styled(
                view,
                &Style::unit_view(1),
                &cost.to_string(),
                px + 77.0,
                py + 34.0,
            );
        }
        let word = self.text("production.maintenance");
        self.draw_styled(view, &Style::unit_view(4), &word, px + 12.0, py + 47.0);
        if upkeep == 0 {
            self.draw_styled(
                view,
                &Style::unit_view(2).right(),
                "0",
                px + 96.0,
                py + 48.0,
            );
        } else {
            for i in 0..upkeep {
                self.draw_pic(
                    lay,
                    "backgrnd",
                    42,
                    0,
                    px + 93.0 + 9.0 * i as f32,
                    py + 49.0,
                );
            }
        }
        let pitch = self.art.text_height(2);
        let word = self.text("production.provides");
        self.draw_styled(view, &Style::unit_view(4), &word, px + 12.0, py + 58.0);
        let gains = self.bm_wrap(2, &self.gains_text(city, item), 97.0);
        for (i, line) in gains.iter().enumerate() {
            let y = py + 59.0 + pitch * i as f32;
            self.draw_styled(view, &Style::unit_view(2), line, px + 67.0, y);
        }
        let allows_y = py + 58.0 + (pitch * gains.len() as f32).max(11.0);
        let allows = self.production_allows(city, id);
        let word = self.text("production.allows");
        self.draw_styled(view, &Style::unit_view(4), &word, px + 12.0, allows_y);
        if !allows.is_empty() {
            let and = self.text("production.and");
            let mut text = allows[..allows.len() - 1].join(", ");
            if allows.len() > 1 {
                text.push_str(&format!(" {and} "));
            }
            text.push_str(&allows[allows.len() - 1]);
            text.push('.');
            for (i, line) in self.bm_wrap(2, &text, 97.0).iter().enumerate() {
                self.draw_styled(
                    view,
                    &Style::unit_view(2),
                    line,
                    px + 67.0,
                    allows_y + 1.0 + pitch * i as f32,
                );
            }
        }
        let description = match item {
            ProductionItem::Building(b) => self
                .help
                .topic_of(self.game.content().rules.buildings.get(b).help)
                .map(|t| {
                    let units = self.units_line(self.game.city_race(city), b);
                    self.building_text(b, &t.text, false) + &units
                }),
            ProductionItem::TradeGoods => Some(self.text("city.converts_to_gold")),
            _ => Some(self.text("city.increases_growth")),
        };
        if let Some(text) = description {
            self.draw_description(&text, first, lay, input);
        }
    }

    /// The help text under the last divider, with arrows at its right edge where it is longer than
    /// its place.
    fn draw_description(&mut self, text: &str, first: &mut usize, lay: &Layout, input: &Input) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let (x, y) = (PANEL_X + 13.0, 107.0);
        let wrapped = |width| -> Vec<String> {
            text.lines()
                .flat_map(|l| self.bm_wrap(4, l, width))
                .collect()
        };
        let mut lines = wrapped(147.0);
        if lines.len() > DESCRIPTION_ROWS {
            lines = wrapped(141.0);
        }
        let mouse = design_mouse(lay, input);
        let over = (PANEL_X..QUEUE_X).contains(&mouse.x);
        let bottom = y + 9.0 * (DESCRIPTION_ROWS - 1) as f32;
        let arrows = [(x + 145.0, y), (x + 145.0, bottom)];
        let window = Window::new(*first, DESCRIPTION_ROWS, lines.len());
        let window = self.scroll_column(lay, window, arrows, over, input);
        *first = window.first;
        for (row, line) in lines[window.rows()].iter().enumerate() {
            self.draw_styled(view, &Style::unit_view(4), line, x, y + 9.0 * row as f32);
        }
    }

    /// A line with the units the race can train once the building stands, empty if there are none.
    pub(crate) fn units_line(&self, race: Option<RaceId>, building: BuildingId) -> String {
        let units = self.units_opened(race, building);
        if units.is_empty() {
            return String::new();
        }
        let args = Args::new().text("units", units.join(&self.text("list.sep")));
        format!("\n{}", self.text_with("production.units", &args))
    }

    pub(crate) fn building_text(&self, building: BuildingId, help: &str, for_all: bool) -> String {
        let rules = &self.game.content().rules;
        crate::building_help::text(rules, &self.names, &self.texts, building, help, for_all)
    }

    /// What the city would make more or less of each turn with the item.
    pub(crate) fn gains_text(&self, city: hecs::Entity, item: ProductionItem) -> String {
        let supposing = |s| {
            self.game
                .city_economy_supposing(city, s)
                .unwrap_or_default()
        };
        let (now, then) = match item {
            ProductionItem::Building(b) => (
                supposing(Supposed::Producing(city, None)),
                supposing(Supposed::Building(city, b)),
            ),
            _ => (
                supposing(Supposed::Producing(city, None)),
                supposing(Supposed::Producing(city, Some(item))),
            ),
        };
        let whole = |a: i32, b: i32| HalfInt::from_int(b - a);
        let gains = [
            ("production.gain_food", then.food - now.food),
            (
                "production.gain_production",
                then.production - now.production,
            ),
            ("production.gain_gold", then.gold - now.gold),
            ("production.gain_mana", then.mana - now.mana),
            (
                "production.gain_research",
                whole(now.research, then.research),
            ),
            (
                "production.gain_growth",
                whole(now.growth_tens, then.growth_tens) * 10,
            ),
            (
                "production.gain_size",
                whole(now.max_size as i32, then.max_size as i32),
            ),
            (
                "production.gain_rebels",
                whole(now.rebels as i32, then.rebels as i32),
            ),
        ];
        let gains: Vec<String> = gains
            .into_iter()
            .filter(|(_, n)| *n != HalfInt::ZERO)
            .map(|(key, n)| {
                let sign = if n > HalfInt::ZERO { "+" } else { "" };
                self.text_with(key, &Args::new().text("n", format!("{sign}{n}")))
            })
            .collect();
        if gains.is_empty() {
            return self.text("production.gain_nothing");
        }
        gains.join(", ")
    }

    /// The units of the race that need the building.
    fn units_opened(&self, race: Option<RaceId>, building: BuildingId) -> Vec<String> {
        let rules = &self.game.content().rules;
        let of_race = |u: &UnitId, def: &UnitDef| match def.kind {
            UnitKind::Normal => race.is_some_and(|r| rules.races.get(r).units.contains(u)),
            UnitKind::Construct | UnitKind::Ship => {
                def.race.is_none() || race.is_some_and(|r| rules.races.get(r).units.contains(u))
            }
            UnitKind::Hero | UnitKind::Summoned | UnitKind::Undead => false,
        };
        rules
            .units
            .iter()
            .filter(|(u, def)| def.requires.contains(&building) && of_race(u, def))
            .map(|(_, def)| self.names.unit_term(def.num).short().to_string())
            .collect()
    }

    fn production_allows(
        &self,
        city: hecs::Entity,
        building: Option<f4x_def::rules::BuildingId>,
    ) -> Vec<String> {
        let Some(building) = building else {
            return Vec::new();
        };
        let rules = &self.game.content().rules;
        let race = self.game.city_race(city);
        let built = self.game.city_buildings(city);
        rules
            .buildings
            .iter()
            .filter(|(id, def)| {
                def.requires.contains(&building)
                    && !built.contains(id)
                    && race.is_some_and(|r| def.buildable_by(r))
            })
            .map(|(_, def)| self.names.building(def.num).to_string())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::TestResult;

    #[test]
    fn a_building_lists_what_it_opens_until_that_is_built() -> TestResult {
        let mut app = App::for_test();
        let city = app
            .game
            .economy()
            .cities()
            .first()
            .map(|c| c.0)
            .ok_or("the new game has no city")?;
        let rules = &app.game.content().rules;
        let barracks = f4x_def::rules::BuildingId::new(0 /* barracks */);
        let armory = f4x_def::rules::BuildingId::new(1 /* armory */);
        let armory_name = app
            .names
            .building(rules.buildings.get(armory).num)
            .to_string();
        assert!(app.production_allows(city, None).is_empty());
        assert!(app
            .production_allows(city, Some(barracks))
            .contains(&armory_name));
        app.game.scenario_set_building(city, armory, true);
        assert!(!app
            .production_allows(city, Some(barracks))
            .contains(&armory_name));
        Ok(())
    }

    #[test]
    fn the_panel_says_what_the_city_would_make_more_of() -> TestResult {
        let mut app = App::for_test();
        let city = app.game.economy().cities().first().map(|c| c.0);
        let city = city.ok_or("the new game has no city")?;
        let ids: Vec<_> = app
            .game
            .content()
            .rules
            .buildings
            .iter()
            .map(|(b, _)| b)
            .collect();
        let mut told = 0;
        for b in ids {
            if app.game.city_buildings(city).contains(&b) {
                continue;
            }
            let said = app.gains_text(city, ProductionItem::Building(b));
            let idle = Supposed::Producing(city, None);
            let before = app
                .game
                .city_economy_supposing(city, idle)
                .ok_or("no economy")?;
            app.game.scenario_set_building(city, b, true);
            let after = app
                .game
                .city_economy_supposing(city, idle)
                .ok_or("no economy")?;
            app.game.scenario_set_building(city, b, false);
            let gold = after.gold - before.gold;
            if gold > HalfInt::ZERO {
                let n = format!("+{gold}");
                let part = app.text_with("production.gain_gold", &Args::new().text("n", n));
                assert!(said.contains(&part), "{said}");
                told += 1;
            }
        }
        assert!(told > 0, "no building brings gold");
        let housing = app.gains_text(city, ProductionItem::Housing);
        assert_ne!(housing, app.text("production.gain_nothing"));
        Ok(())
    }

    #[test]
    fn every_button_of_the_queue_is_a_place_to_drop_on() {
        let length = QUEUE_ROWS + 5;
        let middle = |y: f32| vec2(QUEUE_X + TAB.0 / 2.0, y + TAB.1 / 2.0);
        assert_eq!(drop_place(middle(CURRENT_Y), 3, length), Some(0));
        for row in 0..QUEUE_ROWS {
            let y = QUEUE_Y + PITCH * row as f32;
            for first in [0, 3] {
                assert_eq!(
                    drop_place(middle(y), first, length),
                    Some(1 + first + row),
                    "row {row} from {first}"
                );
            }
        }
        assert_eq!(drop_place(middle(QUEUE_Y + 3.0 * PITCH), 0, 2), Some(1));
        assert_eq!(drop_place(vec2(PANEL_X, QUEUE_Y), 0, length), None);
        assert_eq!(drop_place(middle(AUTO.1), 0, length), None);
        assert_eq!(drop_place(middle(CURRENT_Y), 0, 0), None);
    }

    #[test]
    fn ok_gives_the_city_the_edited_list() -> TestResult {
        let mut app = App::for_test();
        let city = app
            .game
            .economy()
            .cities_of(HUMAN)
            .first()
            .map(|c| c.0)
            .ok_or("the wizard has no city")?;
        let unit = app
            .offered_items(city, &[])
            .into_iter()
            .find(|i| matches!(i, ProductionItem::Unit(_)))
            .ok_or("no unit")?;
        let list = vec![unit, unit, ProductionItem::Housing];
        app.give_queue(city, list.clone());
        assert_eq!(app.game.economy().build_list(city), list);
        Ok(())
    }

    #[test]
    fn a_short_name_stands_in_where_space_is_tight() {
        let app = App::for_test();
        let unit = |id| ProductionItem::Unit(id);
        let spearmen = unit(f4x_def::rules::UnitId::new(
            39, /* barbarian_spearmen */
        ));
        let trireme = unit(f4x_def::rules::UnitId::new(35 /* trireme */));
        assert!(app
            .item_name(spearmen)
            .ends_with(&app.item_short_name(spearmen)));
        assert_ne!(app.item_short_name(spearmen), app.item_name(spearmen));
        assert_eq!(app.item_short_name(trireme), app.item_name(trireme));
    }

    #[test]
    fn a_question_names_what_goes_with_the_item() -> TestResult {
        let app = App::for_test();
        let barracks =
            ProductionItem::Building(f4x_def::rules::BuildingId::new(0 /* barracks */));
        let armory = ProductionItem::Building(f4x_def::rules::BuildingId::new(1 /* armory */));
        let text = app.question_text(&Question::Remove {
            item: barracks,
            also: vec![armory],
            current: true,
            yes: Vec::new(),
        });
        for item in [barracks, armory] {
            let name = app.item_name(item);
            assert!(text.contains(&name), "{name}: {text}");
        }
        Ok(())
    }
}
