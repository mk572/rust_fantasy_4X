//! The new-game steps after the options (`Newgame_Screen_1` to `_7`, `NewGame.c`), each on the
//! original's picture from `newgame.lbx`: Select Wizard, Select Picture (custom), Wizard's Name,
//! the picks (`newgame_picks.rs`), the spells (`newgame_picks.rs`), Select Race and Select Banner.

use crate::font::{Ink, Style};
use crate::gfx::{clear_background, draw_rectangle, draw_rectangle_lines, get_time};
use crate::input::Input;
use crate::newgame_button_art::Board;
use crate::page::Page;
use crate::text::Args;
use crate::ui;
use f4x_core::rules::RaceId;
use f4x_def::rules::Realm;
use macroquad::prelude::*;

use crate::create_screen::{CreateState, Step};
use crate::frame::Layout;
use crate::view::{App, Screen};

const LEFT: (f32, f32) = (168.0, 26.0);
const RIGHT: (f32, f32) = (244.0, 26.0);
const ROW_STEP: f32 = 22.0;
// The button pictures of the list: `newgame` 9 on, this many for the left column and one more for the right.
const PLATES: usize = 7;
pub(crate) fn ng_ink(font: usize, colour: u8) -> Style {
    Style::inked(font, Ink::Set(crate::font_ramp::flat(colour)))
}

const RACE_ROW: f32 = 10.0;
const RACE_TOP: f32 = 38.0;
const RACE_LAST_ROW: f32 = 190.0;
const RACE_GAP: f32 = 6.0;
const RACE_HEADING: f32 = 13.0;

fn race_places(arcanian: usize, myrran: usize) -> (f32, f32, f32) {
    let rows = (arcanian + myrran).max(1) as f32;
    let room = RACE_LAST_ROW - RACE_TOP - RACE_GAP - RACE_HEADING;
    let step = (room / rows).floor().min(RACE_ROW);
    let heading = RACE_TOP + step * arcanian as f32 + RACE_GAP;
    (step, heading, heading + RACE_HEADING)
}
const FLAG_BANNERS: &[u8] = &[1, 0, 3, 2, 4, 5, 6, 7, 8, 9];

const SHELF_ORDER: &[Realm] = &[
    Realm::Life,
    Realm::Sorcery,
    Realm::Nature,
    Realm::Death,
    Realm::Chaos,
];

pub(crate) fn book_base(realm: Realm) -> usize {
    match realm {
        Realm::Life => 0,
        Realm::Sorcery => 3,
        Realm::Nature => 6,
        Realm::Death => 9,
        _ => 12,
    }
}

pub(crate) fn random_books() -> [u8; 11] {
    let mut v = [0u8; 11];
    for b in &mut v {
        *b = macroquad::rand::gen_range(0, 3);
    }
    v
}

impl CreateState {
    pub fn empty() -> Self {
        Self {
            preset: None,
            build: Default::default(),
            step: Step::Wizard,
            custom: false,
            hover: 0,
            shelf: random_books(),
            rows: random_books(),
            warn: None,
            ignore_drag: false,
            race_pick: None,
        }
    }
}

pub(crate) fn ng_title() -> Style {
    Style::inked(5, Ink::Set(crate::font_ramp::MENU_WORD)).shadow()
}

impl App {
    pub(crate) fn ng_frame(&mut self, lay: &Layout, title: &str, portrait: Option<usize>) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        self.draw_styled(view, &ng_title().center(), title, 242.0, 1.0);
        if let Some(p) = portrait {
            let entry = self.art.wizard(u8::try_from(p).unwrap_or(u8::MAX)).portrait;
            self.draw_pic(lay, &entry, 0, 0, 24.0, 10.0);
        }
    }

    pub(crate) fn ng_name(&mut self, lay: &Layout, name: &str) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        self.draw_styled(view, &ng_ink(4, 31).center(), name, 78.0, 120.0);
        self.draw_styled(view, &ng_ink(4, 31).center(), name, 77.0, 120.0);
        self.draw_styled(view, &ng_ink(4, 187).center(), name, 77.0, 119.0);
    }

    fn race_lists(&self) -> (Vec<RaceId>, Vec<RaceId>) {
        let races = &self.game.content().rules.races;
        (races.iter().map(|(id, _)| id)).partition(|&r| !races.get(r).myrror)
    }

    fn race_summary_box(&mut self, lay: &Layout, view: (f32, f32, f32), race: Option<RaceId>) {
        let (x, top, w, h) = (236.0, 34.0, 80.0, 143.0);
        let r = lay.rect((x, top, w, h));
        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.1, 0.07, 0.05, 0.75));
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 1.0, Color::new(0.35, 0.25, 0.15, 1.0));
        let Some(race) = race else {
            let hint = self.text("create.race_hint");
            for (i, line) in self.bm_wrap(0, &hint, w - 8.0).iter().enumerate() {
                self.draw_styled(
                    view,
                    &ng_ink(0, 50),
                    line,
                    x + 4.0,
                    top + 5.0 + 7.0 * i as f32,
                );
            }
            return;
        };
        let name = self.names.race(race.num()).to_string();
        self.draw_styled(view, &ng_ink(1, 178), &name, x + 4.0, top + 4.0);
        let key = race_summary_key(race.num());
        let text = if self.texts.has(&key) {
            self.text(&key)
        } else {
            String::new()
        };
        for (i, line) in self.bm_wrap(0, &text, w - 8.0).iter().enumerate() {
            self.draw_styled(
                view,
                &ng_ink(0, 187),
                line,
                x + 4.0,
                top + 15.0 + 7.0 * i as f32,
            );
        }
    }
}
impl App {
    pub fn open_creation(&mut self) {
        self.open_creation_with(CreateState::empty());
    }

    pub fn open_creation_at(&mut self, step: &str) {
        let mut state = CreateState::empty();
        state.test_create_step(self, step);
        self.open_creation_with(state);
    }

    fn open_creation_with(&mut self, mut state: CreateState) {
        if state.build.name.is_empty() {
            state.build.name = state.default_name(self);
        }
        self.open_page(Screen::Create, state);
    }
}

impl Page for CreateState {
    fn frame(&mut self, app: &mut App, input: &Input) {
        self.frame_of_step(app, input);
    }
}

impl CreateState {
    /// The books' order here is deliberate; do not "fix" it.
    pub(crate) fn ng_shelf(
        &mut self,
        app: &mut App,
        lay: &Layout,
        order: &[Realm],
        books: &dyn Fn(Realm) -> u8,
    ) {
        let mut x = 36.0;
        for &realm in order {
            for k in 0..books(realm) {
                let var = self.shelf[usize::from(k).min(10)];
                app.draw_pic(
                    lay,
                    "newgame",
                    24 + book_base(realm) + usize::from(var),
                    0,
                    x,
                    135.0,
                );
                x += 8.0;
            }
        }
    }

    pub(crate) fn ng_abilities_text(&self, app: &App) -> String {
        let names: Vec<String> = self
            .build
            .retorts
            .iter()
            .map(|&r| app.retort_name(r))
            .collect();
        if names.is_empty() {
            return String::new();
        }
        format!("{}{}", app.texts().join(&names), app.text("ui.full_stop"))
    }

    pub(crate) fn ng_abilities(&mut self, app: &mut App, lay: &Layout) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let text = self.ng_abilities_text(app);
        let start = if self.build.retorts.len() > 5 {
            178.0
        } else {
            180.0
        };
        let lines = app.bm_wrap(0, &text, 138.0);
        for (i, line) in lines.iter().enumerate() {
            let y = start + i as f32 * 7.0;
            app.draw_styled(view, &ng_ink(0, 187), line, 13.0, y + 1.0);
            app.draw_styled(view, &ng_ink(0, 178), line, 12.0, y);
        }
    }

    pub(crate) fn ng_build_shelf(&mut self, app: &mut App, lay: &Layout) {
        let build = self.build.clone();
        self.ng_shelf(app, lay, SHELF_ORDER, &|r| build.books_in(r));
        self.ng_abilities(app, lay);
    }

    pub(crate) fn ng_warn_box(
        &mut self,
        app: &mut App,
        lay: &Layout,
        closable: bool,
        input: &Input,
    ) -> bool {
        let Some(message) = self.warn.clone() else {
            return false;
        };
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let lines = app.bm_wrap(1, &message, 160.0);
        let (x, y) = (67.0, 40.0);
        app.draw_pic(lay, "newgame", 44, 0, x, y);
        app.draw_pic(lay, "newgame", 45, 0, x, y + 112.0);
        let top = y + 56.0 - lines.len() as f32 * 4.0;
        for (i, line) in lines.iter().enumerate() {
            app.draw_styled(
                view,
                &ng_ink(1, 187).center(),
                line,
                x + 93.0,
                top + i as f32 * 8.0,
            );
        }
        if closable
            && (input.mouse_pressed(MouseButton::Left)
                || input.key_pressed(KeyCode::Enter)
                || input.key_pressed(KeyCode::Escape))
        {
            self.warn = None;
            self.ignore_drag = true;
        }
        true
    }

    pub(crate) fn create_back(&mut self, app: &mut App) {
        let before_spells = if self.custom { Step::Picks } else { Step::Name };
        let last_spells = |state: &CreateState, app: &App, below: usize| {
            (0..below)
                .rev()
                .find(|&i| {
                    !state
                        .spell_sections(app, crate::newgame_picks::REALM_ORDER[i])
                        .is_empty()
                })
                .map_or(before_spells, Step::Spells)
        };
        match self.step {
            Step::Wizard => app.open_options(),
            Step::Portrait => self.step = Step::Wizard,
            Step::Name => {
                self.step = if self.custom {
                    Step::Portrait
                } else {
                    Step::Wizard
                }
            }
            Step::Picks => self.step = Step::Name,
            Step::Spells(i) => self.step = last_spells(self, app, i),
            Step::Race => {
                self.step = last_spells(self, app, crate::newgame_picks::REALM_ORDER.len())
            }
            Step::Banner => self.step = Step::Race,
        }
    }

    fn ng_back_button(&mut self, app: &mut App, lay: &Layout, input: &Input) {
        let left = if matches!(self.step, Step::Race | Step::Banner) {
            248.0
        } else {
            165.0
        };
        let r = lay.rect((left, 182.0, 30.0, 14.0));
        let state = ui::hit(r, self.ng_input(), input);
        app.draw_board(
            lay,
            Board::Small,
            "ui.back",
            (left, 182.0),
            state.held(),
            1.0,
        );
        if state.clicked() {
            self.create_back(app);
        }
    }

    fn frame_of_step(&mut self, app: &mut App, input: &Input) {
        clear_background(BLACK);
        let lay = Layout::new();
        let r = lay.rect(crate::resolution::SCREEN);
        draw_rectangle(r.x, r.y, r.w, r.h, Color::new(0.2, 0.15, 0.1, 1.0));
        app.draw_pic(&lay, "newgame", 0, 0, 0.0, 0.0);
        let had_warning = self.warn.is_some();
        if !input.mouse_down(MouseButton::Left) {
            self.ignore_drag = false;
        }
        let step = self.step;
        match step {
            Step::Wizard => self.step_wizard(app, &lay, false, input),
            Step::Portrait => self.step_wizard(app, &lay, true, input),
            Step::Name => self.step_name(app, &lay, input),
            Step::Picks => self.step_picks(app, &lay, input),
            Step::Spells(i) => self.step_spells(app, &lay, i, input),
            Step::Race => self.step_race(app, &lay, input),
            Step::Banner => self.step_banner(app, &lay, input),
        }
        if self.step == step {
            self.ng_back_button(app, &lay, input);
        }
        self.ng_warn_box(app, &lay, had_warning, input);
    }

    pub(crate) fn ng_input(&self) -> bool {
        self.warn.is_none()
    }

    fn step_wizard(&mut self, app: &mut App, lay: &Layout, picture: bool, input: &Input) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let defs: Vec<(u16, String)> = app
            .game
            .content()
            .rules
            .wizards
            .defs()
            .iter()
            .map(|w| (w.num, app.names.wizard(w.num).to_string()))
            .collect();
        let intro = app.options.difficulty == 0;
        // The wizards and, after them, the custom button, in two columns; the right one takes the odd one.
        let total = defs.len() + usize::from(!(picture || intro));
        let right_count = total.div_ceil(2);
        let left_count = total - right_count;
        // Under the left column is Back: a longer list than the plates were drawn for moves closer together.
        let step = ROW_STEP * (PLATES - 1) as f32 / (left_count.max(PLATES) - 1) as f32;
        app.draw_pic(lay, "newgame", 39, 0, 165.0, 17.0);
        let title = app.text(if picture {
            "create.select_picture"
        } else {
            "create.select_wizard"
        });
        app.draw_styled(view, &ng_title().center(), &title, 242.0, 1.0);
        let clicked = input.mouse_pressed(MouseButton::Left) && self.ng_input();
        let mut chosen = None;
        let mut over = None;
        for i in 0..total {
            let (col, row) = if i < left_count {
                (LEFT, i)
            } else {
                (RIGHT, i - left_count)
            };
            let y = col.1 + step * row as f32;
            let hot = ui::hit(lay.rect((col.0, y, 70.0, 17.0)), self.ng_input(), input).hovered();
            if hot {
                over = Some(i);
                if clicked {
                    chosen = Some(i);
                }
            }
        }
        if let Some(i) = over {
            self.hover = i;
        }
        for i in 0..total {
            let (x0, row, plate) = if i < left_count {
                (169.0, i, i.min(PLATES - 1))
            } else {
                (245.0, i - left_count, PLATES + (i - left_count).min(PLATES))
            };
            let hot = over == Some(i);
            let shift = if hot { 1.0 } else { 0.0 };
            let y = 27.0 + step * row as f32;
            app.draw_pic(lay, "newgame", 9 + plate, 0, x0 + shift, y + shift);
            let name = defs
                .get(i)
                .map_or_else(|| app.text("create.custom"), |d| d.1.clone());
            let (cx, cy) = (x0 + 33.0 + shift, y + 3.0 + shift);
            app.draw_styled(view, &ng_ink(3, 31).center(), &name, cx + 1.0, cy + 1.0);
            app.draw_styled(view, &ng_ink(3, 187).center(), &name, cx, cy);
        }
        let shown = self.hover;
        if shown < defs.len() {
            let entry = app
                .art
                .wizard(f4x_core::wizard::entity::portrait_of(defs[shown].0))
                .portrait;
            app.draw_pic(lay, &entry, 0, 0, 24.0, 10.0);
            app.ng_name(lay, &defs[shown].1);
            if !picture {
                if let Some(build) = app.game.preset_build(defs[shown].0) {
                    let shelf: Vec<Realm> = SHELF_ORDER
                        .iter()
                        .copied()
                        .filter(|&r| build.books_in(r) > 0)
                        .collect();
                    self.ng_shelf(app, lay, &shelf, &|r| build.books_in(r));
                    let names: Vec<String> =
                        build.retorts.iter().map(|&r| app.retort_name(r)).collect();
                    if let Some(first) = names.first() {
                        let text = format!("{first}{}", app.text("ui.full_stop"));
                        app.draw_styled(view, &ng_ink(0, 187), &text, 13.0, 181.0);
                        app.draw_styled(view, &ng_ink(0, 178), &text, 12.0, 180.0);
                    }
                }
            }
        }
        if let Some(i) = chosen {
            if i < defs.len() {
                if picture {
                    self.build.portrait = Some(f4x_core::wizard::entity::portrait_of(defs[i].0));
                    self.build.name = defs[i].1.clone();
                    self.step = Step::Name;
                } else {
                    self.pick_preset(app, Some(defs[i].0));
                    self.custom = false;
                    self.step = Step::Name;
                }
            } else {
                self.pick_preset(app, None);
                self.custom = true;
                self.step = Step::Portrait;
                self.hover = 0;
            }
        }
        if input.key_pressed(KeyCode::Escape) && self.ng_input() {
            self.create_back(app);
        }
    }

    fn step_name(&mut self, app: &mut App, lay: &Layout, input: &Input) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        app.draw_pic(lay, "newgame", 40, 0, 181.0, 17.0);
        let title = app.text("create.wizard_name");
        app.draw_styled(view, &ng_title().center(), &title, 242.0, 1.0);
        if let Some(p) = self.build.portrait {
            let entry = app.art.wizard(p).portrait;
            app.draw_pic(lay, &entry, 0, 0, 24.0, 10.0);
        }
        let name = self.build.name.clone();
        app.ng_name(lay, &name);
        if !self.custom {
            self.ng_build_shelf(app, lay);
        }
        let mut typed = name;
        if self.ng_input() {
            for c in input.typed() {
                if !c.is_control() && typed.chars().count() < 10 {
                    typed.push(c);
                }
            }
            if input.key_pressed(KeyCode::Backspace) {
                typed.pop();
            }
        }
        self.build.name = typed.clone();
        if self.custom {
            if self.ng_input() && input.key_pressed(KeyCode::Tab) {
                use f4x_def::text::Gender::*;
                self.build.gender = match self.build.gender {
                    Masculine => Feminine,
                    Feminine => Neuter,
                    Neuter => Masculine,
                };
            }
            let hint = app.text_with(
                "create.gender_hint",
                &Args::new().named("wizard", &typed, self.build.gender),
            );
            app.draw_styled(view, &ng_ink(0, 187), &hint, 196.0, 52.0);
        }
        let cursor = if ((get_time() * 2.0) as u32).is_multiple_of(2) {
            "_"
        } else {
            " "
        };
        app.draw_styled(
            view,
            &ng_ink(3, 187),
            &format!("{typed}{cursor}"),
            196.0,
            38.0,
        );
        app.draw_small_ok(lay, input, (252.0, 182.0), true);
        if !self.ng_input() {
            return;
        }
        let ok_clicked = ui::hit(lay.rect((251.0, 181.0, 32.0, 16.0)), true, input).clicked();
        if ok_clicked || input.key_pressed(KeyCode::Enter) || input.key_pressed(KeyCode::KpEnter) {
            if self.build.name.trim().is_empty() {
                let fallback = self.default_name(app);
                self.build.name = fallback;
            }
            if self.custom {
                let build = &mut self.build;
                build.books.clear();
                build.retorts.clear();
                build.spells.clear();
                self.step = Step::Picks;
            } else {
                self.next_spells(app, 0);
            }
        } else if input.key_pressed(KeyCode::Escape) {
            self.create_back(app);
        }
    }

    fn step_race(&mut self, app: &mut App, lay: &Layout, input: &Input) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        app.draw_pic(lay, "newgame", 54, 0, 164.0, 18.0);
        app.draw_pic(lay, "newgame", 55, 0, 166.0, 34.0);
        let portrait = self.build.portrait.map(usize::from);
        let title = app.text("create.select_race");
        app.ng_frame(lay, &title, portrait);
        let name = self.build.name.clone();
        app.ng_name(lay, &name);
        self.ng_build_shelf(app, lay);
        let myrran = self
            .build
            .retorts
            .contains(&f4x_core::wizard::magic::Retort::new(9 /* myrran */));
        let (arcanian, myrran_list) = app.race_lists();
        let (step, myrran_heading, myrran_top) = race_places(arcanian.len(), myrran_list.len());
        let myrror: std::collections::BTreeSet<u16> =
            (app.game.content().rules.races.defs().iter())
                .filter(|r| r.myrror)
                .map(|r| r.num)
                .collect();
        let on_myrror = |r: RaceId| myrror.contains(&r.num());
        self.race_pick = self.race_pick.filter(|&r| on_myrror(r) == myrran);
        let live = self.ng_input();
        let clicked = input.mouse_pressed(MouseButton::Left) && live;
        let (arcanian_title, myrran_title) =
            (app.text("create.arcanian"), app.text("create.myrran"));
        app.draw_styled(
            view,
            &ng_ink(3, 180)
                .shadow()
                .edge(Color::new(0.0, 0.0, 0.0, 1.0))
                .center(),
            &arcanian_title,
            199.0,
            25.0,
        );
        app.draw_styled(
            view,
            &ng_ink(3, 180)
                .shadow()
                .edge(Color::new(0.0, 0.0, 0.0, 1.0))
                .center(),
            &myrran_title,
            199.0,
            myrran_heading,
        );
        let mut chosen = None;
        let mut refused = None;
        let mut hovered = None;
        for (list, top) in [(&arcanian, RACE_TOP), (&myrran_list, myrran_top)] {
            for (i, &race) in list.iter().enumerate() {
                let allowed = on_myrror(race) == myrran;
                let y = top + step * i as f32;
                let hot = ui::hit(lay.rect((168.0, y, 64.0, step.min(8.0))), live, input).hovered();
                if hot {
                    hovered = Some(race);
                }
                let picked = self.race_pick == Some(race);
                let ink = if !allowed {
                    22
                } else if hot || picked {
                    176
                } else {
                    50
                };
                let font = if step < RACE_ROW { 0 } else { 2 };
                let name = app.names.race(race.num()).to_string();
                app.draw_styled(view, &ng_ink(font, 2), &name, 179.0, y + 1.0);
                app.draw_styled(view, &ng_ink(font, ink), &name, 178.0, y);
                if picked {
                    app.draw_pic(lay, "newgame", 52, 0, 169.0, y);
                }
                if hot && clicked {
                    if allowed {
                        chosen = Some(race);
                    } else {
                        refused = Some(if on_myrror(race) {
                            "create.need_myrran"
                        } else {
                            "create.need_arcanian"
                        });
                    }
                }
            }
        }
        app.race_summary_box(lay, view, hovered.or(self.race_pick));
        if let Some(key) = refused {
            self.warn = Some(app.text(key));
        }
        if let Some(race) = chosen {
            self.race_pick = Some(race);
        }
        let ok = self.race_pick.is_some();
        app.draw_small_ok(lay, input, (286.0, 182.0), ok);
        if ui::hit(lay.rect((285.0, 181.0, 32.0, 16.0)), live, input).clicked() {
            match self.race_pick {
                Some(race) => {
                    app.race = race;
                    self.step = Step::Banner;
                }
                None => self.warn = Some(app.text("create.pick_race")),
            }
        } else if input.key_pressed(KeyCode::Escape) && live {
            self.create_back(app);
        }
    }

    fn step_banner(&mut self, app: &mut App, lay: &Layout, input: &Input) {
        let portrait = self.build.portrait.map(usize::from);
        let title = app.text("create.select_banner");
        app.ng_frame(lay, &title, portrait);
        let name = self.build.name.clone();
        app.ng_name(lay, &name);
        self.ng_build_shelf(app, lay);
        let live = self.ng_input();
        for (entry, &banner) in FLAG_BANNERS.iter().enumerate() {
            let (column, row) = (entry / 5, entry % 5);
            let (x, y) = (170.0 + 74.0 * column as f32, 26.0 + 34.0 * row as f32);
            let area = lay.rect((x - 2.0, y - 3.0, 73.0, 22.0));
            let state = ui::hit(area, live, input);
            if app.draw_pic(lay, "banner_flags", entry, 0, x, y).is_none() {
                draw_rectangle(
                    area.x,
                    area.y,
                    area.w,
                    area.h,
                    Color::new(0.4, 0.3, 0.2, 1.0),
                );
            }
            if state.clicked() {
                self.build.banner = Some(banner);
            }
            let frame = if self.build.banner == Some(banner) {
                Some((2.0 * lay.scale, Color::new(1.0, 0.95, 0.6, 1.0)))
            } else if state.hovered() {
                Some((lay.scale, Color::new(1.0, 0.95, 0.6, 0.6)))
            } else {
                None
            };
            if let Some((thickness, colour)) = frame {
                draw_rectangle_lines(area.x, area.y, area.w, area.h, thickness, colour);
            }
        }
        app.draw_small_ok(lay, input, (286.0, 182.0), self.build.banner.is_some());
        if ui::hit(lay.rect((285.0, 181.0, 32.0, 16.0)), live, input).clicked() {
            self.confirm_banner(app);
        } else if input.key_pressed(KeyCode::Escape) && live {
            self.create_back(app);
        }
    }

    pub fn test_create_step(&mut self, app: &mut App, name: &str) {
        let (custom, name) = match name.strip_prefix("custom-") {
            Some(rest) => (true, rest),
            None => (false, name),
        };
        if custom {
            self.pick_preset(app, None);
            self.custom = true;
            self.build.name = "Zed".into();
            self.build.portrait = Some(3);
            self.build.books.insert(Realm::Sorcery, 4);
            self.build.books.insert(Realm::Chaos, 3);
            self.build.books.insert(Realm::Nature, 1);
            self.build
                .retorts
                .insert(f4x_core::wizard::magic::Retort::new(0 /* alchemy */));
            if name == "longpicks" {
                self.build.retorts.clear();
                for n in [4, 3, 2, 11, 12, 5] {
                    self.build
                        .retorts
                        .insert(f4x_core::wizard::magic::Retort::new(n));
                }
            }
        } else {
            let first = app.game.content().rules.wizards.defs()[0].num;
            self.pick_preset(app, Some(first));
            self.custom = false;
        }
        self.hover = 4;
        self.step = match name {
            "portrait" => Step::Portrait,
            "name" => Step::Name,
            "picks" | "longpicks" => Step::Picks,
            "spells" => {
                self.next_spells(app, 0);
                self.step
            }
            "race" => {
                self.race_pick = Some(app.race);
                Step::Race
            }
            "banner" => Step::Banner,
            _ => Step::Wizard,
        };
    }
}

fn race_summary_key(num: u16) -> String {
    format!("create.race.{num}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_realm_has_its_own_colour_of_book() {
        assert_eq!(book_base(Realm::Life), 0);
        assert_eq!(book_base(Realm::Sorcery), 3);
        assert_eq!(book_base(Realm::Nature), 6);
        assert_eq!(book_base(Realm::Death), 9);
        assert_eq!(book_base(Realm::Chaos), 12);
    }

    #[test]
    fn every_race_has_a_summary_for_the_race_step() {
        let texts = crate::test_app::shipped::texts();
        for race in crate::test_app::shipped::content().rules.races.defs() {
            let key = race_summary_key(race.num);
            assert!(texts.has(&key), "no summary for {}", race.id);
        }
    }

    #[test]
    fn a_mods_races_have_their_summaries_in_its_text() {
        use f4x_def::modding::{ModList, Part, GAME_VERSION};
        let dirs = [f4x_def::testdir::mods_dir().join("warlord")];
        let mods = ModList::load(&dirs, GAME_VERSION).expect("the mod");
        let shipped = f4x_def::testdir::shipped_dir();
        let mut content: Vec<_> = mods.layers(Part::Content);
        content.push(shipped);
        let content: Vec<_> = content.iter().map(std::path::PathBuf::as_path).collect();
        let content = f4x_def::load::load_content_layers(&content).expect("the content");
        let mut lang: Vec<_> = (mods.layers(Part::Text).iter())
            .filter_map(|d| d.parent().map(std::path::Path::to_path_buf))
            .collect();
        lang.push(crate::test_app::LANG_CONTENT.into());
        let lang: Vec<_> = lang.iter().map(std::path::PathBuf::as_path).collect();
        for language in ["en", "de"] {
            let texts = crate::text::load_texts(&lang, language).expect("the texts");
            for race in content.rules.races.defs() {
                assert!(
                    texts.has(&race_summary_key(race.num)),
                    "no {language} summary for {}",
                    race.id
                );
            }
        }
    }

    #[test]
    fn the_flags_cover_the_ten_banners_once() {
        let mut seen = FLAG_BANNERS.to_vec();
        seen.sort_unstable();
        assert_eq!(seen, (0..10).collect::<Vec<u8>>());
    }

    #[test]
    fn the_race_rows_fit_however_many_races_there_are() {
        for (arcanian, myrran) in [(9, 5), (10, 8), (8, 10)] {
            let (step, heading, top) = race_places(arcanian, myrran);
            assert!(RACE_TOP + step * arcanian as f32 <= heading);
            assert!(top + step * (myrran - 1) as f32 <= RACE_LAST_ROW);
        }
    }
}
