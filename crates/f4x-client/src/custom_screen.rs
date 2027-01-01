//! The Custom screen (task 576): every gameplay setting of `GameSettings`, a tab for each group,
//! changed one by one.

use std::path::PathBuf;

use crate::font::{rgb, Ink, Style};
use crate::font_ramp;
use crate::frame::Align;
use crate::frame::Layout;
use crate::gfx::{clear_background, draw_rectangle, draw_rectangle_lines};
use crate::input::Input;
use crate::page::Page;
use crate::scroll::{self, Window, BAR_WIDTH};
use crate::setting_set_box::{Answer, SetBox};
use crate::text::{Args, Texts};
use crate::ui;
use crate::view::{App, Screen};
use f4x_core::world::setting::row::{changed, rebased, rows, Kind, Row, Tab};
use f4x_core::world::setting::set::{SettingSet, SETS_DIR};
use f4x_core::world::setting::{GameSettings, SettingsDef};
use f4x_def::half_int::HalfInt;
use macroquad::prelude::*;

fn tab_key(tab: Tab) -> &'static str {
    match tab {
        Tab::Version => "custom.tab_version",
        Tab::Difficulty => "custom.tab_difficulty",
        Tab::Wizard => "custom.tab_wizard",
        Tab::Race => "custom.tab_race",
        Tab::Map => "custom.tab_map",
        Tab::Lair => "custom.tab_lair",
        Tab::Economy => "custom.tab_economy",
        Tab::Magic => "custom.tab_magic",
        Tab::Battle => "custom.tab_battle",
        Tab::Unit => "custom.tab_unit",
        Tab::Diplomacy => "custom.tab_diplomacy",
    }
}

pub(crate) fn tab_named(name: &str) -> Option<Tab> {
    Tab::ALL
        .into_iter()
        .find(|t| format!("{t:?}").eq_ignore_ascii_case(name))
}

pub(crate) fn stepped(kind: Kind, v: i32, back: bool) -> i32 {
    let (min, max, step) = match kind {
        Kind::Num { min, max, step, .. } => (min, max, step),
        Kind::Flag => (0, 1, 1),
        Kind::Half { min, max } => (min, max, 1),
        Kind::Choice(words) => (0, words.keys.len() as i32 - 1, 1),
    };
    let next = if back { v - step } else { v + step };
    if next > max {
        min
    } else if next < min {
        max
    } else {
        next
    }
}

pub(crate) fn value_text(texts: &Texts, kind: Kind, v: i32) -> String {
    let word = |key: &str| texts.get(key, &Args::new());
    match kind {
        Kind::Num { suffix, .. } => format!("{v}{suffix}"),
        Kind::Flag => word(if v != 0 { "custom.on" } else { "custom.off" }),
        Kind::Half { .. } => HalfInt::from_raw(v).to_string(),
        Kind::Choice(words) => word(
            usize::try_from(v)
                .ok()
                .and_then(|i| words.keys.get(i))
                .copied()
                .unwrap_or("custom.off"),
        ),
    }
}

fn shipped_set_key(id: &str) -> String {
    if id.is_empty() {
        "custom.set_none".to_string()
    } else {
        format!("custom.set_{id}")
    }
}

pub(crate) fn set_name(texts: &Texts, set: &SettingSet) -> String {
    if !set.name.is_empty() {
        return set.name.clone();
    }
    let key = shipped_set_key(&set.id);
    if texts.has(&key) {
        texts.get(&key, &Args::new())
    } else {
        key
    }
}

#[derive(Clone, Copy)]
pub(crate) enum Line {
    Difficulty,
    Heading(&'static str),
    Row(Row),
}

fn heading_before(id: &str) -> Option<&'static str> {
    match id {
        "gold_you" => Some("custom.h_wizards"),
        "ai_way" => Some("custom.h_ai_wizards"),
        "human_production_cut" => Some("custom.h_your_cities"),
        "ai_growth" | "ai_city_food" => Some("custom.h_ai_cities"),
        "city_bonus" => Some("custom.h_world"),
        _ => None,
    }
}

const SECOND_COLUMN: &[&str] = &[
    "ai_growth",
    "towers",
    "monsters",
    "ai_way",
    "human_production_cut",
];

pub(crate) fn columns(tab: Tab, shown: impl Fn(&Row) -> bool) -> Vec<Vec<Line>> {
    let mut out = vec![Vec::new()];
    if tab == Tab::Difficulty {
        out[0].push(Line::Difficulty);
    }
    for row in rows().into_iter().filter(|r| r.tab == tab && shown(r)) {
        if SECOND_COLUMN.contains(&row.id) {
            out.push(Vec::new());
        }
        let column = out.len() - 1;
        if let Some(heading) = heading_before(row.id) {
            out[column].push(Line::Heading(heading));
        }
        out[column].push(Line::Row(row));
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    NewGame,
    Defaults,
    Running,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    None,
    Green,
    Red,
}

const GREEN: Color = rgb(110, 230, 110);
const RED: Color = rgb(255, 96, 84);
const GREY: Color = rgb(150, 140, 125);

pub(crate) struct CustomPage {
    pub(crate) work: GameSettings,
    pub(crate) active: SettingSet,
    loaded: Option<SettingSet>,
    pub(crate) selected: usize,
    pub(crate) tab: Tab,
    green: Vec<&'static str>,
    open: bool,
    pub(crate) boxed: Option<SetBox>,
    mode: Mode,
    pub(crate) dir: PathBuf,
    pub(crate) seed: String,
    seed_focus: bool,
    first_line: usize,
    first_set: usize,
}

const SEED_DIGITS: usize = 18;

fn differing(a: &GameSettings, b: &GameSettings) -> Vec<&'static str> {
    rows()
        .into_iter()
        .filter(|r| (r.get)(a) != (r.get)(b))
        .map(|r| r.id)
        .collect()
}

impl CustomPage {
    pub(crate) fn new(
        mode: Mode,
        work: GameSettings,
        active: SettingSet,
        def: &SettingsDef,
    ) -> Self {
        let mut page = Self {
            work,
            active,
            loaded: None,
            selected: 0,
            tab: Tab::Version,
            green: Vec::new(),
            open: false,
            boxed: None,
            mode,
            dir: PathBuf::from(SETS_DIR),
            seed: String::new(),
            seed_focus: false,
            first_line: 0,
            first_set: 0,
        };
        page.select(def, &page.active.clone());
        page
    }

    pub(crate) fn sets(&self, def: &SettingsDef) -> Vec<SettingSet> {
        let mut out = def.setting_sets.clone();
        for own in std::iter::once(&self.active).chain(self.loaded.as_ref()) {
            if !out.contains(own) {
                out.push(own.clone());
            }
        }
        out
    }

    fn select(&mut self, def: &SettingsDef, set: &SettingSet) {
        let sets = self.sets(def);
        self.selected = sets.iter().position(|s| s == set).unwrap_or(0);
        let window = Window::new(self.first_set, SETS_SHOWN, sets.len());
        self.first_set = window.showing(self.selected).first;
    }

    pub(crate) fn offer(&mut self, set: SettingSet, def: &SettingsDef) {
        self.loaded = Some(set.clone());
        self.select(def, &set);
    }

    fn reference(&self, def: &SettingsDef) -> GameSettings {
        self.active.settings(def, self.work.basic.difficulty)
    }

    pub(crate) fn own_changes(&self, def: &SettingsDef) -> Vec<&'static str> {
        if self.mode == Mode::Running {
            return Vec::new();
        }
        changed(&self.work, &self.reference(def))
    }

    fn take(&mut self, new: GameSettings) {
        self.green = differing(&self.work, &new);
        self.work = new;
    }

    pub(crate) fn apply(&mut self, set: SettingSet, override_own: bool, def: &SettingsDef) {
        let level = self.work.basic.difficulty;
        let new = set.settings(def, level);
        let new = if override_own {
            new
        } else {
            rebased(&self.work, &self.reference(def), new)
        };
        self.take(new);
        self.active = set;
        self.select(def, &self.active.clone());
    }

    pub(crate) fn set_difficulty(&mut self, level: u8, def: &SettingsDef) {
        let new = rebased(
            &self.work,
            &self.reference(def),
            self.active.settings(def, level),
        );
        self.take(new);
    }

    pub(crate) fn change(&mut self, row: &Row, kind: Kind, back: bool) {
        let v = stepped(kind, (row.get)(&self.work), back);
        (row.set)(&mut self.work, v);
        self.green.retain(|&id| id != row.id);
    }

    pub(crate) fn save_set(&mut self, name: &str, def: &SettingsDef) -> Result<(), String> {
        let set = SettingSet::from_settings(name, &self.work, def);
        set.save(&self.dir)?;
        self.loaded = None;
        self.active = set;
        self.green.clear();
        self.select(def, &self.active.clone());
        Ok(())
    }

    pub(crate) fn chosen_seed(&self) -> Option<u64> {
        self.seed.parse().ok()
    }

    pub(crate) fn show_seed(&mut self, seed: Option<u64>) {
        self.seed = seed.map(|s| s.to_string()).unwrap_or_default();
    }

    pub(crate) fn type_seed(&mut self, input: &Input) {
        let pasted = input.pasted().unwrap_or_default().chars();
        for c in input.typed().chain(pasted) {
            if c.is_ascii_digit() && self.seed.len() < SEED_DIGITS {
                self.seed.push(c);
            }
        }
        if input.key_pressed(KeyCode::Backspace) {
            self.seed.pop();
        }
    }

    fn mark(&self, id: &str, own: &[&'static str]) -> Mark {
        if self.green.contains(&id) {
            Mark::Green
        } else if own.contains(&id) {
            Mark::Red
        } else {
            Mark::None
        }
    }
}

impl App {
    pub fn open_custom(&mut self) {
        if self
            .game
            .content()
            .as_loaded()
            .settings
            .offers_score_options()
        {
            return self.open_score_options(Mode::NewGame, 0);
        }
        let def = &self.game.content().as_loaded().settings;
        let work = self
            .options
            .custom
            .unwrap_or_else(|| self.options.settings(def));
        let mut page = CustomPage::new(Mode::NewGame, work, self.options.set.clone(), def);
        page.show_seed(self.chosen_seed());
        self.open_page(Screen::Options, page);
    }

    pub fn open_default_game(&mut self) {
        if self
            .game
            .content()
            .as_loaded()
            .settings
            .offers_score_options()
        {
            return self.open_score_options(Mode::Defaults, 0);
        }
        let def = &self.game.content().as_loaded().settings;
        let set = self.default_game.current_set(def);
        let page = CustomPage::new(Mode::Defaults, self.default_game.settings, set, def);
        self.open_page(Screen::GameSettings, page);
    }

    pub(crate) fn open_running_settings(&mut self) {
        if self
            .game
            .content()
            .as_loaded()
            .settings
            .offers_score_options()
        {
            return self.open_score_options(Mode::Running, 0);
        }
        let def = &self.game.content().as_loaded().settings;
        let work = *self.game.settings();
        let page = CustomPage::new(Mode::Running, work, def.base_set().clone(), def);
        self.open_page(Screen::GameSettings, page);
    }

    pub(crate) fn open_test_custom(&mut self, running: bool, what: &str) {
        let def = self.game.content().as_loaded().settings.clone();
        if def.offers_score_options() {
            let mode = if running {
                Mode::Running
            } else {
                Mode::NewGame
            };
            return self.open_score_options(mode, what.parse().unwrap_or(1).max(1) - 1);
        }
        let mut page = if running {
            CustomPage::new(
                Mode::Running,
                *self.game.settings(),
                def.base_set().clone(),
                &def,
            )
        } else {
            let work = self.options.settings(&def);
            let mut page = CustomPage::new(Mode::NewGame, work, self.options.set.clone(), &def);
            page.show_seed(self.chosen_seed());
            page
        };
        match what {
            "load" => page.boxed = Some(SetBox::load(&page.dir)),
            "save" => page.boxed = Some(SetBox::save()),
            name => page.tab = tab_named(name).unwrap_or(Tab::Version),
        }
        let screen = if running {
            Screen::GameSettings
        } else {
            Screen::Options
        };
        self.open_page(screen, page);
    }
}

pub(crate) const TAB_WIDTH: f32 = 70.0;
pub(crate) const TAB_GAP: f32 = 2.0;
const MARGIN: f32 = 3.0;
const TAB_HEIGHT: f32 = 17.0;
/// The width of the original's page; the screen is two of them wide.
const PAGE: f32 = 186.0;
pub(crate) const COLUMN: usize = 15;
const ROW: f32 = 9.0;
const TOP: f32 = 17.0;
const BOX_HEIGHT: f32 = TOP + COLUMN as f32 * ROW + 4.0 + 12.0 + 14.0;
const HEADLINE_Y: f32 = 1.0;
const ENTRY: f32 = 11.0;
/// The setting sets stand between their heading and the count of the player's changes.
const SETS_TOP: f32 = TOP + ROW + 2.0;
const SETS_SHOWN: usize = ((TOP + 9.0 * ROW - SETS_TOP) / ENTRY) as usize;
/// The bar of the lines stands inside the edge of the box.
const BOX_EDGE: f32 = 7.0;

/// The lines of a tab's longest column that are shown.
fn line_window(first: usize, columns: &[Vec<Line>]) -> Window {
    let longest = columns.iter().map(Vec::len).max().unwrap_or(0);
    Window::new(first, COLUMN, longest)
}

/// How wide each column is: lines that scroll leave room for their bar.
fn column_width(width: f32, columns: &[Vec<Line>]) -> f32 {
    let bar = if line_window(0, columns).scrolls() {
        BAR_WIDTH
    } else {
        0.0
    };
    (width - bar) / columns.len().max(1) as f32
}

#[derive(Clone, Copy)]
struct Place {
    lay: Layout,
    x: f32,
    y: f32,
    width: f32,
}

impl Place {
    fn view(&self) -> (f32, f32, f32) {
        (self.lay.origin.x, self.lay.origin.y, self.lay.scale)
    }
}

impl App {
    fn list_entry(
        &mut self,
        at: &Place,
        (x, y, w): (f32, f32, f32),
        text: &str,
        chosen: bool,
        input: &Input,
    ) -> bool {
        let r = at.lay.rect((x, y, w, ENTRY));
        let state = ui::hit(r, true, input);
        let fill = if chosen || state.hovered() {
            Color::new(0.5, 0.38, 0.26, 1.0)
        } else {
            Color::new(0.16, 0.11, 0.09, 1.0)
        };
        draw_rectangle(r.x, r.y, r.w, r.h, fill);
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, Color::new(0.65, 0.5, 0.35, 1.0));
        let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
        self.stone_text(at.view(), 1, gold, text, x + 4.0, y + 2.0, Align::Left);
        state.clicked()
    }

    fn custom_tabs(
        &mut self,
        at: &Place,
        current: Tab,
        own: &[&'static str],
        input: &Input,
    ) -> Option<Tab> {
        let all = rows();
        let tabs: Vec<(String, usize)> = (Tab::ALL.iter())
            .map(|&tab| {
                let changed = all.iter().filter(|r| r.tab == tab && own.contains(&r.id));
                (self.text(tab_key(tab)).to_string(), changed.count())
            })
            .collect();
        let current = Tab::ALL.iter().position(|&t| t == current);
        self.tab_column(&at.lay, at.y, &tabs, current, input)
            .map(|i| Tab::ALL[i])
    }

    /// The tabs at the left edge of a screen of settings, each with how many of its settings are chosen.
    pub(crate) fn tab_column(
        &mut self,
        lay: &Layout,
        top: f32,
        tabs: &[(String, usize)],
        current: Option<usize>,
        input: &Input,
    ) -> Option<usize> {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let mut clicked = None;
        for (i, (name, count)) in tabs.iter().enumerate() {
            let y = top + 2.0 + i as f32 * (TAB_HEIGHT + 1.0);
            let on = current == Some(i);
            let w = TAB_WIDTH + if on { TAB_GAP + 3.0 } else { 0.0 };
            let r = lay.rect((MARGIN, y, w, TAB_HEIGHT));
            let state = ui::hit(r, true, input);
            let fill = if on {
                Color::new(0.5, 0.38, 0.26, 1.0)
            } else if state.hovered() {
                Color::new(0.33, 0.24, 0.17, 1.0)
            } else {
                Color::new(0.16, 0.11, 0.09, 1.0)
            };
            draw_rectangle(r.x, r.y, r.w, r.h, fill);
            draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, Color::new(0.65, 0.5, 0.35, 1.0));
            let ink = Ink::Set(if on {
                font_ramp::NOTIFY_TEXT
            } else {
                font_ramp::DIALOG_TEXT
            });
            let lines = self.bm_wrap(1, name, TAB_WIDTH - 16.0);
            let first = y + (TAB_HEIGHT - 8.0 * lines.len() as f32) / 2.0;
            for (n, line) in lines.iter().enumerate() {
                let ly = first + 8.0 * n as f32;
                self.stone_text(view, 1, ink, line, MARGIN + 4.0, ly, Align::Left);
            }
            if *count > 0 {
                let x = MARGIN + TAB_WIDTH - 3.0;
                let count = count.to_string();
                self.stone_text(view, 1, Ink::Flat(RED), &count, x, y + 5.0, Align::Right);
            }
            if state.clicked() {
                clicked = Some(i);
            }
        }
        clicked
    }

    #[allow(clippy::too_many_arguments)]
    fn custom_row(
        &mut self,
        at: &Place,
        row: &Row,
        (x, y, w): (f32, f32, f32),
        work: &GameSettings,
        mark: Mark,
        live: bool,
        input: &Input,
    ) -> Option<bool> {
        let rules = &self.game.content().as_loaded().rules;
        let open = (row.open)(work) && !row.closed_in(rules);
        let r = at.lay.rect((x + 6.0, y - 1.0, w - 12.0, ROW));
        let hover = live && open && ui::hit(r, true, input).hovered();
        if hover {
            draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.5, 0.38, 0.26, 1.0));
        }
        let label = self.text(row.label);
        let shown = row.shown_in(work, rules);
        let value = match row.names_by.map(|names| names(rules)) {
            Some(keys) => keys
                .get(usize::try_from(shown).unwrap_or(0))
                .map_or_else(String::new, |key| self.text(key).to_string()),
            None => value_text(self.texts(), row.kind, shown),
        };
        let (label_ink, value_ink) = match mark {
            _ if !open => (Ink::Flat(GREY), Ink::Flat(GREY)),
            Mark::Green => (Ink::Flat(GREEN), Ink::Flat(GREEN)),
            Mark::Red => (Ink::Flat(RED), Ink::Flat(RED)),
            Mark::None => (
                Ink::Set(font_ramp::DIALOG_TEXT),
                Ink::Set(font_ramp::NOTIFY_TEXT),
            ),
        };
        self.stone_text(at.view(), 1, label_ink, &label, x + 9.0, y, Align::Left);
        self.stone_text(
            at.view(),
            1,
            value_ink,
            &value,
            x + w - 9.0,
            y,
            Align::Right,
        );
        let left = input.mouse_pressed(MouseButton::Left);
        let right = input.mouse_pressed(MouseButton::Right);
        (hover && (left || right)).then_some(right)
    }
}

impl CustomPage {
    fn draw_lines(&mut self, app: &mut App, at: &Place, own: &[&'static str], input: &Input) {
        let all = columns(self.tab, |r| r.is_in(&app.game.content().as_loaded().rules));
        let width = column_width(at.width, &all);
        let list = (
            at.x,
            at.y + TOP - 1.0,
            at.width - BOX_EDGE,
            COLUMN as f32 * ROW,
        );
        let mut window = line_window(self.first_line, &all);
        // The open list of difficulties hangs from its line.
        if !self.open {
            window = scroll::by_page(scroll::by_mouse(&at.lay, list, window, input), input);
        }
        self.first_line = window.first;
        if window.scrolls() {
            scroll::draw_bar(&at.lay, list, &window);
        }
        let live = self.mode != Mode::Running && !self.open;
        let def = app.game.content().as_loaded().settings.clone();
        let mut dropdown = None;
        let mut clicked = None;
        for (c, column) in all.iter().enumerate() {
            let x = at.x + c as f32 * width;
            let shown = column.iter().skip(window.first).take(window.shown);
            for (n, line) in shown.enumerate() {
                let y = at.y + TOP + n as f32 * ROW;
                match line {
                    Line::Difficulty => dropdown = Some((x + 9.0, y - 3.0, width - 18.0)),
                    Line::Heading(key) => {
                        let text = app.text(key);
                        let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
                        app.stone_text(at.view(), 1, gold, &text, x + 9.0, y, Align::Left);
                    }
                    Line::Row(row) => {
                        let mark = self.mark(row.id, own);
                        let place = (x, y, width);
                        if let Some(back) =
                            app.custom_row(at, row, place, &self.work, mark, live, input)
                        {
                            clicked = Some((*row, back));
                        }
                    }
                }
            }
        }
        if let Some((row, back)) = clicked {
            let kind = row.kind_in(&app.game.content().as_loaded().rules);
            self.change(&row, kind, back);
        }
        if let Some(place) = dropdown {
            self.dropdown(app, at, place, &def, input);
        }
    }

    fn dropdown(
        &mut self,
        app: &mut App,
        at: &Place,
        (x, y, w): (f32, f32, f32),
        def: &SettingsDef,
        input: &Input,
    ) {
        let mut head = format!(
            "{} {}",
            app.text("options.difficulty"),
            app.text(&crate::options_screen::level_key(
                def,
                self.work.basic.difficulty
            ))
        );
        if self.mode == Mode::Running && !self.work.is_level(def) {
            head.push_str(&app.text("options.custom"));
        }
        if self.mode == Mode::Running {
            let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
            app.stone_text(at.view(), 1, gold, &head, x, y + 1.0, Align::Left);
            return;
        }
        if app.list_entry(at, (x, y, w), &head, false, input) {
            self.open = !self.open;
            return;
        }
        let light = Ink::Set(font_ramp::DIALOG_TEXT);
        app.stone_text(at.view(), 1, light, "v", x + w - 8.0, y + 2.0, Align::Left);
        if !self.open {
            return;
        }
        let mut picked = None;
        for i in 0..def.levels.len() {
            let text = app.text(&crate::options_screen::level_key(def, i as u8));
            let iy = y + ENTRY * (i as f32 + 1.0);
            if app.list_entry(at, (x, iy, w), &text, false, input) {
                picked = Some(i as u8);
            }
        }
        if let Some(level) = picked {
            self.set_difficulty(level, def);
        }
        if input.mouse_pressed(MouseButton::Left) {
            self.open = false;
        }
    }

    fn draw_version(&mut self, app: &mut App, at: &Place, own: &[&'static str], input: &Input) {
        let def = app.game.content().as_loaded().settings.clone();
        let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
        let light = Ink::Set(font_ramp::DIALOG_TEXT);
        let half = at.width / 2.0;
        let view = at.view();
        if self.mode == Mode::Running {
            let seed = app.text_with(
                "options.line_seed",
                &Args::new().text("seed", app.game.seed().to_string()),
            );
            app.stone_text(view, 1, light, &seed, at.x + 9.0, at.y + TOP, Align::Left);
        } else {
            let heading = app.text("custom.sets");
            app.stone_text(view, 1, gold, &heading, at.x + 9.0, at.y + TOP, Align::Left);
            let sets = self.sets(&def);
            let list = (
                at.x + 9.0,
                at.y + SETS_TOP,
                half - 12.0,
                SETS_SHOWN as f32 * ENTRY,
            );
            let mut window = Window::new(self.first_set, SETS_SHOWN, sets.len());
            window = scroll::by_page(scroll::by_mouse(&at.lay, list, window, input), input);
            self.first_set = window.first;
            let bar = if window.scrolls() {
                scroll::draw_bar(&at.lay, list, &window);
                BAR_WIDTH
            } else {
                0.0
            };
            for (n, i) in window.rows().enumerate() {
                let set = &sets[i];
                let y = list.1 + n as f32 * ENTRY;
                let mut name = set_name(app.texts(), set);
                if *set == self.active {
                    name = app.text_with("custom.applied", &Args::new().text("set", name));
                }
                let place = (list.0, y, list.2 - bar);
                if app.list_entry(at, place, &name, i == self.selected, input) {
                    self.selected = i;
                }
            }
            let selected = sets.get(self.selected).cloned();
            let (bx, bw) = (at.x + half + 18.0, half - 36.0);
            for (i, key) in [
                "custom.apply",
                "custom.override",
                "custom.load",
                "custom.save",
            ]
            .into_iter()
            .enumerate()
            {
                let label = app.text(key);
                let y = at.y + TOP + ROW + 2.0 + i as f32 * 16.0;
                if !app.red_button_sized(&at.lay, &label, bx, y, bw, input) {
                    continue;
                }
                match (i, &selected) {
                    (0 | 1, Some(set)) => self.apply(set.clone(), i == 1, &def),
                    (2, _) => self.boxed = Some(SetBox::load(&self.dir)),
                    (3, _) => self.boxed = Some(SetBox::save()),
                    _ => {}
                }
            }
            let count = app.text_with("custom.own_changes", &Args::new().count("n", own.len()));
            let ink = if own.is_empty() {
                light
            } else {
                Ink::Flat(RED)
            };
            let y = at.y + TOP + 9.0 * ROW;
            app.stone_text(view, 1, ink, &count, at.x + 9.0, y, Align::Left);
            self.draw_seed(app, at, input);
        }
        let live = self.mode != Mode::Running;
        let mut clicked = None;
        for (n, row) in rows().iter().filter(|r| r.tab == Tab::Version).enumerate() {
            let y = at.y + TOP + (COLUMN - 2 + n) as f32 * ROW;
            let mark = self.mark(row.id, own);
            let place = (at.x, y, at.width);
            if let Some(back) = app.custom_row(at, row, place, &self.work, mark, live, input) {
                clicked = Some((*row, back));
            }
        }
        if let Some((row, back)) = clicked {
            let kind = row.kind_in(&app.game.content().as_loaded().rules);
            self.change(&row, kind, back);
        }
    }

    fn draw_seed(&mut self, app: &mut App, at: &Place, input: &Input) {
        let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
        let light = Ink::Set(font_ramp::DIALOG_TEXT);
        let view = at.view();
        let half = at.width / 2.0;
        let y = at.y + TOP + 10.5 * ROW;
        let label = app.text("custom.seed");
        app.stone_text(view, 1, gold, &label, at.x + 9.0, y, Align::Left);
        let (fx, fw) = (at.x + 70.0, half - 73.0);
        let shown = match (self.seed.is_empty(), self.seed_focus) {
            (_, true) => format!("{}_", self.seed),
            (true, false) => app.text("custom.seed_random"),
            (false, false) => self.seed.clone(),
        };
        let clicked = app.list_entry(at, (fx, y - 2.0, fw), &shown, self.seed_focus, input);
        if clicked {
            self.seed_focus = true;
        } else if input.mouse_pressed(MouseButton::Left) {
            self.seed_focus = false;
        }
        let fresh = app.text("custom.seed_fresh");
        let (bx, bw) = (at.x + half + 18.0, half - 36.0);
        if app.red_button_sized(&at.lay, &fresh, bx, y - 3.0, bw, input) {
            self.seed.clear();
            self.seed_focus = false;
        }
        if self.seed_focus {
            self.type_seed(input);
        }
        let hint = app.text("custom.seed_hint");
        let y = at.y + TOP + 12.0 * ROW;
        app.stone_text(view, 1, light, &hint, at.x + 9.0, y, Align::Left);
    }

    fn tab_keys(&mut self, input: &Input) {
        let n = Tab::ALL.len();
        let at = Tab::ALL.iter().position(|&t| t == self.tab).unwrap_or(0);
        if input.key_pressed(KeyCode::Up) || input.key_pressed(KeyCode::Left) {
            self.show(Tab::ALL[(at + n - 1) % n]);
        }
        if input.key_pressed(KeyCode::Down) || input.key_pressed(KeyCode::Right) {
            self.show(Tab::ALL[(at + 1) % n]);
        }
    }

    fn show(&mut self, tab: Tab) {
        self.tab = tab;
        self.open = false;
        self.first_line = 0;
    }

    fn keep(&self, app: &mut App) {
        if self.mode == Mode::Defaults {
            let rec = f4x_def::settings::DefaultGame {
                set: self.active.clone(),
                settings: self.work,
            };
            if let Err(why) = rec.save(&app.player_dir.join(f4x_def::settings::DEFAULT_GAME_FILE)) {
                let args = Args::new().text("why", why);
                app.log.push(app.text_with("settings.save_failed", &args));
            }
            app.apply_default_game(rec);
        } else {
            let def = app.game.content().as_loaded().settings.clone();
            app.options
                .keep_custom(self.work, self.active.clone(), &def);
            app.choose_seed(self.chosen_seed());
        }
    }

    fn leave(&self, app: &mut App) {
        if self.mode == Mode::NewGame {
            app.open_options();
        } else {
            app.open_settings();
        }
    }
}

impl Page for CustomPage {
    fn frame(&mut self, app: &mut App, input: &Input) {
        clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
        let bw = app
            .art_picture("resource", 0, 0)
            .map_or(PAGE, |t| crate::resolution::logical_w(&t));
        let width = 2.0 * bw;
        let at = Place {
            lay: Layout::with_width(MARGIN + TAB_WIDTH + TAB_GAP + width + MARGIN),
            x: MARGIN + TAB_WIDTH + TAB_GAP,
            y: crate::resolution::DESIGN_H - BOX_HEIGHT - 1.0,
            width,
        };
        let def = app.game.content().as_loaded().settings.clone();
        let under = if self.boxed.is_some() {
            Input::default()
        } else {
            input.clone()
        };
        let boxed = self.boxed.is_some();
        app.draw_wide_stone_box(&at.lay, at.x, at.y, at.width, BOX_HEIGHT);
        let light = Ink::Set(font_ramp::DIALOG_TEXT);
        let key = match self.mode {
            Mode::NewGame => "custom.title",
            Mode::Defaults => "custom.defaults_title",
            Mode::Running => "custom.running_title",
        };
        let tab = app.text(tab_key(self.tab));
        let title = app.text_with(key, &Args::new().text("tab", tab));
        let middle = at.x + at.width / 2.0;
        app.draw_styled(
            at.view(),
            &Style::sh_nearest(5, ui::GOLD).center(),
            &title,
            middle,
            HEADLINE_Y,
        );
        let level = {
            let def = &app.game.content().as_loaded().settings;
            crate::options_screen::level_key(def, self.work.basic.difficulty)
        };
        let level = app.text(&level);
        let summary = if self.mode == Mode::Running {
            app.text_with("custom.running", &Args::new().text("level", level))
        } else {
            let set = set_name(app.texts(), &self.active);
            app.text_with(
                "custom.summary",
                &Args::new().text("set", set).text("level", level),
            )
        };
        app.stone_text(
            at.view(),
            1,
            light,
            &summary,
            middle,
            at.y + 6.0,
            Align::Center,
        );
        let own = self.own_changes(&def);
        if let Some(tab) = app.custom_tabs(&at, self.tab, &own, &under) {
            self.show(tab);
        }
        let was_open = self.open;
        if self.tab == Tab::Version {
            self.draw_version(app, &at, &own, &under);
        } else {
            self.draw_lines(app, &at, &own, &under);
        }
        let button_y = at.y + BOX_HEIGHT - 24.0;
        let mut ok = false;
        let back;
        if self.mode == Mode::Running {
            let label = app.text("ui.back");
            back = app.red_button_sized(&at.lay, &label, middle - 30.0, button_y, 60.0, &under);
        } else {
            let hint = app.text("custom.hint");
            app.stone_text(
                at.view(),
                1,
                light,
                &hint,
                middle,
                button_y + 3.0,
                Align::Center,
            );
            let (ok_label, back_label) = (app.text("ui.ok"), app.text("ui.back"));
            back = app.red_button_sized(&at.lay, &back_label, at.x + 20.0, button_y, 60.0, &under);
            ok = app.red_button_sized(
                &at.lay,
                &ok_label,
                at.x + at.width - 80.0,
                button_y,
                60.0,
                &under,
            );
        }
        if boxed {
            if let Some(mut open) = self.boxed.take() {
                match open.frame(app, &at.lay, &self.dir, input) {
                    Answer::Open => self.boxed = Some(open),
                    Answer::Closed => {}
                    Answer::Loaded(set) => self.offer(set, &def),
                    Answer::Save(name) => {
                        if let Err(why) = self.save_set(&name, &def) {
                            open.failed(why);
                            self.boxed = Some(open);
                        }
                    }
                }
            }
            return;
        }
        if self.boxed.is_some() {
            return;
        }
        self.tab_keys(input);
        let escape = input.key_pressed(KeyCode::Escape);
        if escape && was_open {
            self.open = false;
        } else if escape && self.seed_focus {
            self.seed_focus = false;
        } else if ok || (self.mode != Mode::Running && input.key_pressed(KeyCode::Enter)) {
            self.keep(app);
            self.leave(app);
        } else if back || escape {
            self.leave(app);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::TestDir;

    fn def() -> &'static SettingsDef {
        crate::test_app::shipped::version_settings()
    }

    fn page() -> CustomPage {
        let work = def().base_set().settings(def(), 2);
        CustomPage::new(Mode::NewGame, work, def().base_set().clone(), def())
    }

    fn row(id: &str) -> Row {
        rows()
            .into_iter()
            .find(|r| r.id == id)
            .unwrap_or_else(|| panic!("no row {id}"))
    }

    fn other_set() -> SettingSet {
        def()
            .setting_sets
            .iter()
            .skip(1)
            .find(|s| !s.changes.is_empty())
            .expect("a second set that changes something")
            .clone()
    }

    fn row_changed_by(set: &SettingSet) -> Row {
        let found = rows()
            .into_iter()
            .find(|r| set.changes.contains_key(r.id) && matches!(r.kind, Kind::Num { .. }));
        found.expect("a number row the set changes")
    }

    fn mark_of(page: &CustomPage, id: &str) -> Mark {
        page.mark(id, &page.own_changes(def()))
    }

    #[test]
    fn the_seed_field_takes_digits_only_and_no_more_than_fit() {
        let frame = |chars: &str, pasted: Option<&str>| Input {
            chars: chars.chars().collect(),
            pasted: pasted.map(str::to_string),
            ..Input::default()
        };
        let mut p = page();
        assert_eq!(p.chosen_seed(), None, "empty: a fresh seed");
        p.type_seed(&frame("1a2", Some("seed 34\n")));
        assert_eq!(p.chosen_seed(), Some(1234));
        p.type_seed(&Input::key(KeyCode::Backspace));
        assert_eq!(p.chosen_seed(), Some(123));
        p.type_seed(&frame(&"9".repeat(40), None));
        assert_eq!(p.seed.len(), SEED_DIGITS);
        assert!(
            p.chosen_seed().is_some(),
            "every number the field takes is a seed"
        );
        p.show_seed(None);
        assert_eq!(p.chosen_seed(), None);
    }

    #[test]
    fn a_chosen_seed_starts_the_next_game_once_and_gives_the_same_map() -> Result<(), String> {
        let mut app = App::for_test();
        let mut maps = Vec::new();
        for _ in 0..2 {
            app.choose_seed(Some(4242));
            assert_eq!(app.chosen_seed(), Some(4242));
            app.new_map(app.seed)?;
            assert_eq!(app.game.seed(), 4242);
            maps.push(f4x_core::check::digest(app.game.world()));
            assert_eq!(app.chosen_seed(), None, "the game after gets a fresh seed");
        }
        assert_eq!(
            maps[0], maps[1],
            "the same seed and settings make the same game"
        );
        app.seed_fixed = true;
        app.choose_seed(None);
        assert_eq!(app.chosen_seed(), None);
        Ok(())
    }

    #[test]
    fn a_step_wraps_round_and_goes_back() {
        let kind = Kind::Num {
            min: 5,
            max: 20,
            step: 5,
            suffix: "",
        };
        assert_eq!(stepped(kind, 20, false), 5);
        assert_eq!(stepped(kind, 5, true), 20);
        assert_eq!(stepped(kind, 10, false), 15);
        assert_eq!(stepped(Kind::Flag, 1, false), 0);
        assert_eq!(stepped(row("melee_vs_fliers").kind, 2, false), 0);
    }

    #[test]
    fn stepping_through_a_rows_range_stays_valid() {
        for row in rows() {
            let mut s = GameSettings::default();
            let mut v = (row.get)(&s);
            for _ in 0..200 {
                v = stepped(row.kind, v, false);
                (row.set)(&mut s, v);
                assert_eq!(
                    s.validate(),
                    Vec::<f4x_def::issue::ContentIssue>::new(),
                    "{} at {v} is out of range",
                    row.id
                );
            }
        }
    }

    #[test]
    fn no_label_runs_into_its_value_in_any_language() -> Result<(), Box<dyn std::error::Error>> {
        let app = crate::App::for_test();
        let rules = &app.game.content().as_loaded().rules;
        let lang = std::path::Path::new(crate::test_app::LANG_CONTENT);
        let mut long = Vec::new();
        for language in ["en", "de"] {
            let texts = crate::text::load_texts(&[lang], language)?;
            for tab in Tab::ALL.into_iter().filter(|&t| t != Tab::Version) {
                let columns = columns(tab, |_| true);
                let room = column_width(2.0 * PAGE, &columns) - 18.0;
                for line in columns.into_iter().flatten() {
                    if let Line::Heading(key) = line {
                        let heading = texts.get(key, &Args::new());
                        if app.art.text_width(1, &heading) > room {
                            long.push(format!("{language} {tab:?}: {heading}"));
                        }
                    }
                    let Line::Row(row) = line else { continue };
                    let values: Vec<String> = match (row.names_by, row.kind_in(rules)) {
                        (Some(names), _) => (names(rules).into_iter())
                            .map(|k| texts.get(&k, &Args::new()))
                            .collect(),
                        (None, kind) => match kind {
                            Kind::Flag => vec![0, 1],
                            Kind::Num { min, max, .. } | Kind::Half { min, max } => vec![min, max],
                            Kind::Choice(words) => (0..).take(words.keys.len()).collect(),
                        }
                        .into_iter()
                        .map(|v| value_text(&texts, kind, v))
                        .collect(),
                    };
                    let label = texts.get(row.label, &Args::new());
                    let width = |s: &str| app.art.text_width(1, s);
                    for value in values {
                        let over = width(&label) + width(" ") + width(&value) - room;
                        if over > 0.0 {
                            long.push(format!("{language} {tab:?} {over}: {label} | {value}"));
                        }
                    }
                }
            }
        }
        assert!(long.is_empty(), "{}", long.join("\n"));
        Ok(())
    }

    #[test]
    fn every_setting_is_on_exactly_one_tab() {
        let mut seen = Vec::new();
        for tab in Tab::ALL {
            let columns = columns(tab, |_| true);
            assert!((1..=2).contains(&columns.len()), "{tab:?}");
            for column in columns {
                for line in column {
                    if let Line::Row(r) = line {
                        assert_eq!(r.tab, tab);
                        seen.push(r.id);
                    }
                }
            }
        }
        let mut all: Vec<_> = rows().iter().map(|r| r.id).collect();
        seen.sort_unstable();
        all.sort_unstable();
        assert_eq!(seen, all);
        assert!(rows().iter().filter(|r| r.tab == Tab::Version).count() <= 2);
    }

    #[test]
    fn a_long_tab_scrolls_to_its_last_line_and_makes_room_for_the_bar() {
        let fits = vec![vec![Line::Difficulty; COLUMN]; 2];
        assert!(!line_window(0, &fits).scrolls());
        assert_eq!(column_width(PAGE, &fits), PAGE / 2.0);
        let long = vec![vec![Line::Difficulty], vec![Line::Difficulty; COLUMN + 3]];
        let end = line_window(usize::MAX, &long);
        assert_eq!(end.rows().end, COLUMN + 3);
        assert!(column_width(PAGE, &long) < PAGE / 2.0);
    }

    #[test]
    fn the_applied_set_is_in_view_however_many_there_are() {
        let mut many = def().clone();
        for n in 0..SETS_SHOWN + 3 {
            let mut set = def().base_set().clone();
            set.name = format!("Set {n}");
            many.setting_sets.push(set);
        }
        let last = many.setting_sets.last().expect("a set").clone();
        let mut p = page();
        p.select(&many, &last);
        let window = Window::new(p.first_set, SETS_SHOWN, many.setting_sets.len());
        assert!(window.scrolls() && window.rows().contains(&p.selected));
        p.select(&many, def().base_set());
        assert_eq!(p.first_set, 0);
    }

    #[test]
    fn a_row_only_some_versions_have_is_left_out_of_the_others() {
        let has = f4x_def::testdir::modded("warlord");
        let lacks = f4x_def::testdir::shipped_base();
        let on_screen = |rules: &f4x_def::rules::Rules| -> Vec<&'static str> {
            Tab::ALL
                .iter()
                .flat_map(|&tab| columns(tab, |r| r.is_in(rules)))
                .flatten()
                .filter_map(|line| match line {
                    Line::Row(r) => Some(r.id),
                    _ => None,
                })
                .collect()
        };
        for content in [&has, lacks] {
            let rules = &content.rules;
            let shown = on_screen(rules);
            for id in ["outlander_human", "outlanders_ai"] {
                assert_eq!(
                    shown.contains(&id),
                    rules.config.wizard.outlander.is_some(),
                    "{id}"
                );
            }
        }
        assert_ne!(on_screen(&has.rules), on_screen(&lacks.rules));
    }

    #[test]
    fn every_tab_row_choice_and_shipped_set_has_words() {
        let texts = crate::test_app::shipped::version_texts();
        let mut keys: Vec<String> = Tab::ALL.iter().map(|t| tab_key(*t).to_string()).collect();
        keys.push(shipped_set_key(""));
        for row in rows() {
            keys.push(row.label.to_string());
            keys.extend(heading_before(row.id).map(str::to_string));
            if let Kind::Choice(words) = row.kind {
                keys.extend(words.keys.iter().map(|k| k.to_string()));
            }
        }
        keys.extend(def().setting_sets.iter().map(|s| shipped_set_key(&s.id)));
        for key in keys {
            assert!(texts.has(&key), "no text for {key}");
        }
    }

    #[test]
    fn a_tab_can_be_named_and_the_keys_go_round_them() {
        assert_eq!(tab_named("battle"), Some(Tab::Battle));
        assert_eq!(tab_named("nothing"), None);
        let mut p = page();
        p.tab_keys(&Input::key(KeyCode::Up));
        assert_eq!(p.tab, Tab::Diplomacy);
        p.tab_keys(&Input::key(KeyCode::Down));
        p.tab_keys(&Input::key(KeyCode::Right));
        assert_eq!(p.tab, Tab::Difficulty);
        p.tab_keys(&Input::key(KeyCode::Left));
        assert_eq!(p.tab, Tab::Version);
    }

    #[test]
    fn a_changed_row_is_red_and_the_set_stays_applied() {
        let mut p = page();
        assert!(p.own_changes(def()).is_empty());
        p.change(&row("max_tile"), row("max_tile").kind, false);
        assert_eq!(&p.active, def().base_set());
        assert_eq!(p.own_changes(def()), ["max_tile"]);
        assert_eq!(mark_of(&p, "max_tile"), Mark::Red);
        assert_eq!(mark_of(&p, "score"), Mark::None);
    }

    #[test]
    fn apply_keeps_the_players_changes_and_override_drops_them() {
        let set = other_set();
        let mine = row_changed_by(&set);
        assert!(
            !set.changes.contains_key("gold_you"),
            "a row no set changes"
        );
        for override_own in [false, true] {
            let mut p = page();
            let gold = p.work.wizards.starting_gold.human;
            p.work.wizards.starting_gold.human = gold + 100;
            p.change(&mine, mine.kind, false);
            let own = p.work;
            p.apply(set.clone(), override_own, def());
            assert_eq!(p.active, set);
            assert_eq!(p.sets(def())[p.selected], p.active);
            if override_own {
                assert_eq!(p.work, set.settings(def(), p.work.basic.difficulty));
                assert!(p.own_changes(def()).is_empty());
            } else {
                assert_eq!(p.work.wizards.starting_gold.human, gold + 100);
                assert_eq!(
                    mine.shown(&p.work),
                    mine.shown(&own),
                    "the row the player moved stays theirs"
                );
                let own_changes = p.own_changes(def());
                assert!(own_changes.contains(&"gold_you") && own_changes.contains(&mine.id));
            }
        }
        let mut p = page();
        p.apply(set.clone(), false, def());
        assert_eq!(p.work, set.settings(def(), p.work.basic.difficulty));
        assert_eq!(mark_of(&p, mine.id), Mark::Green);
    }

    #[test]
    fn going_back_to_the_first_set_takes_the_other_sets_rules_back() {
        let mut p = page();
        p.apply(other_set(), false, def());
        p.apply(def().base_set().clone(), false, def());
        assert_eq!(p.work, page().work);
    }

    #[test]
    fn a_new_difficulty_keeps_the_set_and_the_players_changes() {
        let set = other_set();
        let mut p = page();
        p.apply(set.clone(), false, def());
        p.work.wizards.starting_mana.human += 100;
        let mana = p.work.wizards.starting_mana.human;
        let level = def().last_level();
        p.set_difficulty(level, def());
        assert_eq!(p.work.basic.difficulty, level);
        let mut expected = set.settings(def(), level);
        expected.wizards.starting_mana.human = mana;
        assert_eq!(p.work, expected);
        assert_eq!(p.own_changes(def()), ["mana_you"]);
        assert_eq!(mark_of(&p, "ai_production"), Mark::Green);
    }

    #[test]
    fn a_green_row_stays_green_until_the_player_changes_it() {
        let mut p = page();
        p.set_difficulty(def().last_level(), def());
        assert_eq!(mark_of(&p, "gold_you"), Mark::Green);
        p.change(&row("gold_you"), row("gold_you").kind, false);
        assert_eq!(mark_of(&p, "gold_you"), Mark::Red);
        p.change(&row("gold_you"), row("gold_you").kind, true);
        assert_eq!(mark_of(&p, "gold_you"), Mark::None);
    }

    #[test]
    fn saved_settings_become_the_applied_set_and_load_again() -> Result<(), String> {
        let dir = TestDir::new("custom-page-save");
        let mut p = page();
        p.dir = dir.join("sets");
        p.change(&row("max_tile"), row("max_tile").kind, false);
        p.change(&row("map_width"), row("map_width").kind, false);
        let made = p.work;
        p.save_set("My Rules", def())?;
        assert_eq!(p.active.name, "My Rules");
        assert!(p.own_changes(def()).is_empty(), "they are the set's now");
        assert_eq!(p.sets(def()).len(), def().setting_sets.len() + 1);
        let set = SettingSet::load(&SettingSet::path(&p.dir, "My Rules"))?;
        let mut other = page();
        other.offer(set.clone(), def());
        assert_eq!(other.sets(def())[other.selected], set);
        assert_eq!(other.work, page().work, "loading applies nothing");
        other.apply(set, false, def());
        assert!(changed(&made, &other.work).is_empty());
        Ok(())
    }

    #[test]
    fn a_running_game_marks_nothing() {
        let mut s = def().base_set().settings(def(), 2);
        s.rules.max_tile = 15;
        let p = CustomPage::new(Mode::Running, s, def().base_set().clone(), def());
        assert!(p.own_changes(def()).is_empty());
    }

    #[test]
    fn without_lairs_their_rows_are_closed_and_read_as_nothing() {
        let mut s = GameSettings::default();
        let closed = |s: &GameSettings| -> Vec<&'static str> {
            rows()
                .into_iter()
                .filter(|r| !(r.open)(s))
                .map(|r| r.id)
                .collect()
        };
        assert!(closed(&s).is_empty());
        s.world.lairs_enabled = false;
        assert_eq!(
            closed(&s),
            [
                "strong_sites",
                "weak_sites",
                "strong_guards",
                "weak_guards",
                "monsters",
                "monster_start",
                "monsters_gone_wild"
            ]
        );
        assert!(s.world.monsters_enabled, "the setting is kept");
        assert_eq!(row("monsters").shown(&s), 0);
        assert_eq!(row("strong_sites").shown(&s), 0);
        assert_ne!(row("monster_start").shown(&s), 0);
    }
}
