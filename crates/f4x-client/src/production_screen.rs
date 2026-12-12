//! The production screen (`Production_Screen`, ProdScr.c): a full screen with what the city may
//! add to its build queue in a column on the left (buildings and units, each kind switched on and
//! off at the top), the current item and the queue on the right, and between them the
//! original's panel for the item the mouse is on (`Thing_View_Draw` called as `uvt_Prod`): a
//! building's picture, maintenance, what it allows and its description; a unit's sheet with its
//! cost. A click on the left adds the item, a click on the right takes it off, dragging on the
//! right changes the order (`queue_draft.rs` says what each does and when it asks). The edits are
//! a draft: OK gives the city the list, Cancel and Esc leave it as it was. The panel's positions
//! are the original's.

use crate::font::{rgb, Ink, Style};
use crate::font_ramp;
use crate::gfx::clear_background;
use crate::input::Input;
use crate::queue_draft::{self, Change, Question};
use crate::scroll::Window;
use crate::sell_prompt::{YES_NO, YES_OR_NO_ONLY};
use crate::text::Args;
use crate::ui;
use f4x_core::city::production::ProductionItem;
use f4x_core::world::Command;
use macroquad::prelude::*;

use crate::city_screen::CityPage;
use crate::frame::{Disabled, Layout};
use crate::view::{App, Screen, HUMAN};

/// A button of a column: the top of the original's tab picture, and the step to the next, which
/// leaves a pixel between them.
const TAB: (f32, f32) = (74.0, 11.0);
const PITCH: f32 = TAB.1 + 1.0;
/// The shadow of a production list item: `Set_Outline_Color(PAL_TURQUOISE_LIGHT)`, 244 of the unit view's palette.
const EDGE_ITEM: Color = rgb(0x61, 0x9A, 0x9A);
/// The shadow of the picked item: `PAL_TURQUOISE_DARK`, 248.
const EDGE_PICKED: Color = rgb(0x24, 0x61, 0x61);

/// The panel's left edge, and the queue's column.
const PANEL_X: f32 = 74.0;
const QUEUE_X: f32 = 240.0;
/// The left column: the two filter buttons, the list and its arrows.
const FILTER_Y: f32 = 2.0;
const FILTER_W: f32 = 36.0;
const LIST_Y: f32 = 15.0;
const LIST_ROWS: usize = 14;
const LIST_ARROWS: (f32, f32) = (24.0, 187.0);
/// The right column: the current item, the queue, its arrows and the Auto button.
const CURRENT_Y: f32 = 10.0;
const QUEUE_Y: f32 = 32.0;
const QUEUE_ROWS: usize = 11;
const QUEUE_ARROWS: (f32, f32) = (264.0, 169.0);
/// The red buttons along the bottom: Cancel, OK and Auto.
const BUTTON_Y: f32 = 181.0;
const AUTO: (f32, f32, f32) = (241.0, BUTTON_Y, 74.0);
/// The pixels the mouse moves with the button held before it is a drag and no click.
const DRAG_START: f32 = 3.0;

/// An entry of the right column held with the mouse.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Drag {
    /// Its place in the list.
    from: usize,
    /// Where the button went down.
    at: Vec2,
    /// The mouse has left that spot.
    moved: bool,
}

/// What the production screen remembers while it is open.
#[derive(Debug, Clone, Default)]
pub(crate) struct ProductionUi {
    /// The build list as edited, the current item first; read from the city when the screen is
    /// first drawn.
    pub draft: Option<Vec<ProductionItem>>,
    /// The item the panel shows: the one the mouse was on last.
    pub shown: Option<ProductionItem>,
    /// The first row shown of the left list and of the queue.
    pub scroll: [usize; 2],
    /// The kinds left out of the left list: buildings (with Trade Goods and Housing), units.
    pub hidden: [bool; 2],
    pub drag: Option<Drag>,
    /// A change that waits for the player's word.
    pub question: Option<Question>,
    /// A warning box waits for a click.
    pub warning: Option<String>,
    /// Opened this frame: the click that opened it must not answer it.
    pub fresh: bool,
    /// The abilities page of the unit sheet shown beside the list.
    pub panel: crate::unit_screen::SheetPanel,
}

impl ProductionUi {
    /// A box is open, which Esc answers before it leaves the screen.
    pub(crate) fn asking(&self) -> bool {
        self.question.is_some() || self.warning.is_some()
    }

    /// Show `item` in the panel.
    fn show(&mut self, item: ProductionItem) {
        if self.shown != Some(item) {
            self.shown = Some(item);
            self.panel.first = 0;
        }
    }
}

/// The place in a list of `length` entries that a drop at `at` means; none outside the right
/// column.
fn drop_place(at: Vec2, first: usize, length: usize) -> Option<usize> {
    let end = QUEUE_Y + PITCH * QUEUE_ROWS as f32;
    if at.x < QUEUE_X || at.y >= end || length == 0 {
        return None;
    }
    let place = if at.y < CURRENT_Y + PITCH {
        0
    } else {
        // The heading between the two counts as the top of the queue.
        let row = ((at.y - QUEUE_Y) / PITCH).floor().max(0.0) as usize;
        1 + first + row
    };
    Some(place.min(length - 1))
}

/// The mouse in the original's pixels.
fn design_mouse(lay: &Layout, input: &Input) -> Vec2 {
    (Vec2::from(input.mouse_position()) - lay.origin) / lay.scale
}

impl App {
    /// The first city's screen with the production menu open and a few items queued (the
    /// `--choose` screenshot). With `unit` the panel shows the first unit.
    pub(crate) fn open_test_production(&mut self, unit: bool) {
        let Screen::City(city) = self.screen else {
            return;
        };
        let mut page = CityPage::new(city);
        self.open_production(&mut page);
        let mut draft = Vec::new();
        for _ in 0..4 {
            // The first thing the list offers that is not queued yet.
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
        }
        page.prod.draft = Some(draft);
        self.open_page(Screen::City(city), page);
    }

    /// Open the production screen over `page`'s city.
    pub(crate) fn open_production(&mut self, page: &mut CityPage) {
        page.prod = ProductionUi {
            fresh: true,
            ..Default::default()
        };
        self.choosing = true;
    }

    /// What the left column offers to add to `draft`: Trade Goods and Housing, the buildings,
    /// then the units.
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
        // While a box is open, the screen under it takes no input.
        let waiting = fresh || page.prod.asking();
        let quiet = Input::default();
        let live = if waiting { &quiet } else { input };

        // The middle panel first: the tabs overlap its edges.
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
            // The frame that raised it does not close it.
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
                // The Auto button leaves for its dialog, with the list as it stands.
                self.give_queue(city, draft.clone());
                self.choosing = false;
            }
        }
        page.prod.draft = Some(draft);
    }

    /// Give the city the list, if it differs from what it has.
    fn give_queue(&mut self, city: hecs::Entity, items: Vec<ProductionItem>) {
        if items != self.game.economy().build_list(city) {
            let events = self
                .game
                .apply(HUMAN, Command::SetBuildQueue { city, items });
            self.note(events);
        }
    }

    /// The left column: the filter buttons, what can be added and the arrows.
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
            // One kind stays on.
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
            LIST_ARROWS,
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
                // The queue shows its end, where the item went.
                ui_state.scroll[1] = draft.len();
            }
        }
    }

    /// The right column: the current item, the queue and the arrows; what a click or a drag
    /// there comes to.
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
            QUEUE_ARROWS,
            mouse.x >= QUEUE_X,
            input,
        );
        ui_state.scroll[1] = window.first;

        let held = ui_state.drag.filter(|d| d.moved).map(|d| d.from);
        if draft.is_empty() {
            let nothing = self.text("city.nothing");
            self.draw_tab(lay, 32, (QUEUE_X, CURRENT_Y), &nothing, false);
        }
        // The places shown, with the height of each.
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
                // The current item is always lit, in the light ink of the picked item.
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
                // The held entry goes with the mouse.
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

    /// The arrows of a column and the wheel over it (`over`): the window after them. A list that
    /// fits has no arrows.
    fn scroll_column(
        &mut self,
        lay: &Layout,
        window: Window,
        (x, y): (f32, f32),
        over: bool,
        input: &Input,
    ) -> Window {
        let mut rows = if over {
            crate::scroll::step(input.mouse_wheel().1, false, false)
        } else {
            0
        };
        if window.scrolls() {
            for (entry, dx, enabled, step) in [
                (3, 0.0, window.can_up(), -1),
                (4, 20.0, window.can_down(), 1),
            ] {
                let look = (enabled, Disabled::Fade(0.45));
                if self.pic_button(lay, ("unitview", entry), (x + dx, y), look, input) {
                    rows += step;
                }
            }
        }
        window.moved(rows)
    }

    /// A button of a column: the tab picture `entry` cut to the button's height, and the name.
    fn draw_tab(&mut self, lay: &Layout, entry: usize, (x, y): (f32, f32), name: &str, lit: bool) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        self.draw_pic_rows(lay, "unitview", entry, x, y, y, y + TAB.1);
        // The ramp by state, and the edge: the picked item's is the darker teal.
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

    /// What the box of a question says.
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

    /// `Thing_View_Draw` for the production screen.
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
            _ => self.draw_building_panel(city, item, cost, lay),
        }
    }

    fn draw_building_panel(
        &mut self,
        city: hecs::Entity,
        item: ProductionItem,
        cost: u32,
        lay: &Layout,
    ) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let (px, py) = (PANEL_X, 0.0);
        self.draw_pic(lay, "unitview", 0, 0, px, py);
        // The picture, centred in 44 by 36 pixels.
        let rules = &self.game.content().rules;
        let entry = match item {
            ProductionItem::Building(id) => {
                if id.num() == 35
                /* city_walls */
                {
                    Some(114)
                } else {
                    crate::cityscape::sprite_of(id.num() as i16).map(|(entry, _)| entry)
                }
            }
            ProductionItem::TradeGoods => Some(41),
            _ => Some(
                42 + self
                    .game
                    .city_race(city)
                    .map_or(0, |r| rules.races.get(r).house_type as usize)
                    .min(2),
            ),
        };
        if let Some(size) = entry.and_then(|e| {
            self.art
                .picture("cityscap", e, 0)
                .map(crate::resolution::logical_size)
        }) {
            let x = px + 6.0 + ((44.0 - size.x) / 2.0).floor();
            let y = py + 4.0 + ((36.0 - size.y) / 2.0).floor();
            if let Some(entry) = entry {
                self.draw_pic(lay, "cityscap", entry, 0, x, y);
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
        let allows = self.production_allows(city, id);
        let word = self.text("production.allows");
        self.draw_styled(view, &Style::unit_view(4), &word, px + 12.0, py + 58.0);
        if !allows.is_empty() {
            let and = self.text("production.and");
            let mut text = allows[..allows.len() - 1].join(", ");
            if allows.len() > 1 {
                text.push_str(&format!(" {and} "));
            }
            text.push_str(&allows[allows.len() - 1]);
            text.push('.');
            // A line of the font each: closer and the tails run into the line below.
            let pitch = self.art.text_height(2);
            for (i, line) in self.bm_wrap(2, &text, 100.0).iter().enumerate() {
                self.draw_styled(
                    view,
                    &Style::unit_view(2),
                    line,
                    px + 64.0,
                    py + 59.0 + pitch * i as f32,
                );
            }
        }
        let description = match item {
            ProductionItem::Building(b) => self
                .help
                .topic_of(self.game.content().rules.buildings.get(b).help)
                .map(|t| t.text.clone()),
            ProductionItem::TradeGoods => Some(self.text("city.converts_to_gold")),
            _ => Some(self.text("city.increases_growth")),
        };
        if let Some(text) = description {
            for (i, line) in self.bm_wrap(4, &text, 147.0).iter().enumerate() {
                self.draw_styled(
                    view,
                    &Style::unit_view(4),
                    line,
                    px + 13.0,
                    py + 107.0 + 9.0 * i as f32,
                );
            }
        }
    }

    /// The buildings this one lets the city build (`Building_Allows_List`): the ones that need
    /// it, are not built yet and are open to the city's race.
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
        let barracks = f4x_def::rules::BuildingId::new(3) /* barracks */;
        let armory = f4x_def::rules::BuildingId::new(4) /* armory */;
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
        // Below the last entry means the end; the other columns mean nothing.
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
        let spearmen = unit(f4x_def::rules::UnitId::new(39)) /* barbarian_spearmen */;
        let trireme = unit(f4x_def::rules::UnitId::new(35)) /* trireme */;
        assert!(app
            .item_name(spearmen)
            .ends_with(&app.item_short_name(spearmen)));
        assert_ne!(app.item_short_name(spearmen), app.item_name(spearmen));
        // A name without a shorter one stays whole.
        assert_eq!(app.item_short_name(trireme), app.item_name(trireme));
    }

    #[test]
    fn a_question_names_what_goes_with_the_item() -> TestResult {
        let app = App::for_test();
        let barracks = ProductionItem::Building(f4x_def::rules::BuildingId::new(3)) /* barracks */;
        let armory = ProductionItem::Building(f4x_def::rules::BuildingId::new(4)) /* armory */;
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
