//! The new-game steps after the options (`Newgame_Screen_1` to `_7`, `NewGame.c`), each on the
//! original's picture from `newgame.lbx`: Select Wizard, Select Picture (custom), Wizard's Name,
//! the picks (`newgame_picks.rs`), the spells (`newgame_picks.rs`), Select Race and Select
//! Banner. A ready-made wizard goes Wizard, Name, Race, Banner; a custom one Wizard (Custom),
//! Picture, Name, Picks, Spells, Race, Banner. Esc goes one step back. Positions are the
//! original's. The rules behind the choices are the core's (`WizardBuild`). The race and banner
//! steps keep the choice clicked until OK confirms it.

use crate::font::{Ink, Style};
use crate::gfx::{clear_background, draw_rectangle, draw_rectangle_lines, get_time};
use crate::input::Input;
use crate::newgame_button_art::Board;
use crate::page::Page;
use crate::text::Args;
use crate::ui;
use f4x_def::rules::Realm;
use macroquad::prelude::*;

use crate::create_screen::{CreateState, Step};
use crate::frame::Layout;
use crate::view::{App, Screen};

/// Left-column buttons of the wizard lists: `x`, first `y`, step; the right column follows.
const LEFT: (f32, f32) = (168.0, 26.0);
const RIGHT: (f32, f32) = (244.0, 26.0);
const ROW_STEP: f32 = 22.0;
/// The wizards' own order on the lists is the rules' order (the original's).
/// A new-game screen's text in one palette colour (`COL_NEWG_Font` 187, `COL_NEWG_FontShadow` 31 and the
/// others of `NewGame.c`): `Set_Font_Colors_15` with the same colour in every entry.
pub(crate) fn ng_ink(font: usize, colour: u8) -> Style {
    Style::inked(font, Ink::Set(crate::font_ramp::flat(colour)))
}

/// The race step's rows: the height of one while both lists fit at it, the top of the Arcanian
/// list, and the lowest a row of the Myrran list may start.
const RACE_ROW: f32 = 10.0;
const RACE_TOP: f32 = 38.0;
const RACE_LAST_ROW: f32 = 190.0;
/// From the end of the Arcanian list to the Myrran heading, and from the heading to its list.
const RACE_GAP: f32 = 6.0;
const RACE_HEADING: f32 = 13.0;

/// The height of a race row, the top of the Myrran heading and of the Myrran list, for lists of
/// these lengths: the original's places while they fit, closer rows when a mod adds races.
fn race_places(arcanian: usize, myrran: usize) -> (f32, f32, f32) {
    let rows = (arcanian + myrran).max(1) as f32;
    let room = RACE_LAST_ROW - RACE_TOP - RACE_GAP - RACE_HEADING;
    let step = (room / rows).floor().min(RACE_ROW);
    let heading = RACE_TOP + step * arcanian as f32 + RACE_GAP;
    (step, heading, heading + RACE_HEADING)
}
/// The banner of each flag on the banner step, top to bottom: green, blue, red, purple, yellow,
/// then (the second column) pink, brown, turquoise, dark blue, orange (as numbers of
/// `BANNER_NAMES`).
const FLAG_BANNERS: &[u8] = &[1, 0, 3, 2, 4, 5, 6, 7, 8, 9];

/// The realms in the order of the shelf on the build screens: life, sorcery, nature, death, chaos.
const SHELF_ORDER: &[Realm] = &[
    Realm::Life,
    Realm::Sorcery,
    Realm::Nature,
    Realm::Death,
    Realm::Chaos,
];

/// The book picture (of `newgame.lbx` 24 to 38) of a realm: white, blue, green, black, red.
pub(crate) fn book_base(realm: Realm) -> usize {
    match realm {
        Realm::Life => 0,
        Realm::Sorcery => 3,
        Realm::Nature => 6,
        Realm::Death => 9,
        _ => 12,
    }
}

/// Fresh random heights of the books on the shelf and the rows (`Randomize_Book_Heights`).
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

/// The blackletter title of a creation step, gold with the black shadow.
pub(crate) fn ng_title() -> Style {
    Style::inked(5, Ink::Set(crate::font_ramp::MENU_WORD)).shadow()
}

impl App {
    /// The wizard's name under the portrait (`(77, 119)`), the portrait, and the title.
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

    /// The race indices of the Arcanian and Myrran lists, in the order of the rules.
    fn race_lists(&self) -> (Vec<usize>, Vec<usize>) {
        let races = self.game.content().rules.races.defs();
        (0..races.len()).partition(|&r| !races[r].myrror)
    }

    /// The box beside the race lists: the race's name and a short summary of what it is good at.
    fn race_summary_box(
        &mut self,
        lay: &Layout,
        view: (f32, f32, f32),
        race: Option<usize>,
        names: &[String],
        nums: &[u16],
    ) {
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
        self.draw_styled(view, &ng_ink(1, 178), &names[race], x + 4.0, top + 4.0);
        let key = race_summary_key(nums[race]);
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

    /// For the screenshot check: open the creation at a step (`CreateState::test_create_step`).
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
    /// The books on the shelf at `(36, 135)`, eight pixels each, realms in the given order.
    ///
    /// Do not "fix" it.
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

    /// `Draw_Special_Abilities_String`: the retorts at `(12, 180)`, 138 pixels wide.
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

    /// The shelf and abilities of a build that is being made.
    pub(crate) fn ng_build_shelf(&mut self, app: &mut App, lay: &Layout) {
        let build = self.build.clone();
        self.ng_shelf(app, lay, SHELF_ORDER, &|r| build.books_in(r));
        self.ng_abilities(app, lay);
    }

    /// `Warn0`: the warning box with the message; any click or Enter closes it, but not on the
    /// frame it came up (`closable` is false): the click that caused it would close it at once.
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

    /// The step before this one, which Escape and the Back button go to: the options step from
    /// the first. A step of spells or the race goes back to the last realm that has spells to
    /// choose (what was chosen stays), else to the books of a custom wizard or the name of a
    /// ready-made one.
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

    /// The Back button at the foot of every step of the creation: a small box between the portrait
    /// frame and the picks count.
    fn ng_back_button(&mut self, app: &mut App, lay: &Layout, input: &Input) {
        // The race and banner steps use the corner (the race list's frame reaches down to y 198
        // at x 166 to 231), so there the button stands by OK, right of that frame.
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
        // A warning box has the input until it is closed.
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
        // A step that was left this frame (OK clicked) must not hand its click to the next step's
        // Back button, which stands where OK did.
        if self.step == step {
            self.ng_back_button(app, &lay, input);
        }
        self.ng_warn_box(app, &lay, had_warning, input);
    }

    /// Whether the steps may take input (no warning box is open).
    pub(crate) fn ng_input(&self) -> bool {
        self.warn.is_none()
    }

    /// Screens 1 and 2: the two columns of wizard buttons. Hovering shows the wizard; a click
    /// takes a ready-made wizard, "Custom", or (as a picture) one of the fourteen portraits.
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
        let right_count = if picture || intro { 7 } else { 8 };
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
        for i in 0..7 + right_count {
            let (col, row) = if i < 7 { (LEFT, i) } else { (RIGHT, i - 7) };
            let y = col.1 + ROW_STEP * row as f32;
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
        for i in 0..7 + right_count {
            let (x0, row) = if i < 7 { (169.0, i) } else { (245.0, i - 7) };
            let hot = over == Some(i);
            let shift = if hot { 1.0 } else { 0.0 };
            let y = 27.0 + ROW_STEP * row as f32;
            app.draw_pic(lay, "newgame", 9 + i, 0, x0 + shift, y + shift);
            let name = defs
                .get(i)
                .map_or_else(|| app.text("create.custom"), |d| d.1.clone());
            // `Newgame_Screen_1_2_Draw`: the light copy a pixel right and below the dark name.
            let (cx, cy) = (x0 + 33.0 + shift, y + 3.0 + shift);
            app.draw_styled(view, &ng_ink(3, 31).center(), &name, cx + 1.0, cy + 1.0);
            app.draw_styled(view, &ng_ink(3, 187).center(), &name, cx, cy);
        }
        // The wizard under the mouse.
        let shown = self.hover;
        if shown < defs.len() {
            let entry = app
                .art
                .wizard(u8::try_from(shown).unwrap_or(u8::MAX))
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
                    self.build.portrait = Some(i as u8);
                    self.build.name = defs[i].1.clone();
                    self.step = Step::Name;
                } else {
                    self.pick_preset(app, Some(i));
                    self.custom = false;
                    self.step = Step::Name;
                }
            } else {
                // "Custom": a free build, to be made on the picks and spells steps.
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

    /// Screen 3: the name box (`newgame` 40) with the typed name.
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
            // Tab turns the wizard's gender: he, she, they.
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
        // OK, where it stands on the other steps; Enter does the same.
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
                // A custom wizard starts from nothing on the picks step.
                let build = &mut self.build;
                build.books.clear();
                build.retorts.clear();
                build.spells.clear();
                self.step = Step::Picks;
            } else {
                // A ready-made wizard also chooses their starting spells, from the defaults.
                self.next_spells(app, 0);
            }
        } else if input.key_pressed(KeyCode::Escape) {
            self.create_back(app);
        }
    }

    /// Screen 6: the races of the plane the wizard starts on: the Myrran ones for a wizard with
    /// the Myrran retort, else the Arcanian ones.
    fn step_race(&mut self, app: &mut App, lay: &Layout, input: &Input) {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        app.draw_pic(lay, "newgame", 54, 0, 164.0, 18.0);
        // The lists stand at the left of the right-hand half, an explanation box beside them.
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
            .contains(&f4x_core::wizard::magic::Retort::new(9) /* myrran */);
        let (arcanian, myrran_list) = app.race_lists();
        let (step, myrran_heading, myrran_top) = race_places(arcanian.len(), myrran_list.len());
        let (names, nums): (Vec<String>, Vec<u16>) = app
            .game
            .content()
            .rules
            .races
            .defs()
            .iter()
            .map(|r| (app.names.race(r.num).to_string(), r.num))
            .unzip();
        let on_myrror: Vec<bool> = app
            .game
            .content()
            .rules
            .races
            .defs()
            .iter()
            .map(|r| r.myrror)
            .collect();
        // A pick made before the Myrran retort was taken or given up no longer holds.
        self.race_pick = self.race_pick.filter(|&r| on_myrror[r] == myrran);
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
                let allowed = on_myrror[race] == myrran;
                let y = top + step * i as f32;
                let hot = ui::hit(lay.rect((168.0, y, 64.0, step.min(8.0))), live, input).hovered();
                if hot {
                    hovered = Some(race);
                }
                let picked = self.race_pick == Some(race);
                // `COL_NEWG_RacesShdw2` 2 under, then `COL_NEWG_NA` 22, `COL_NEWG_Highlight2` 176 or
                // `COL_Available_2` 50.
                let ink = if !allowed {
                    22
                } else if hot || picked {
                    176
                } else {
                    50
                };
                // Rows closer than the large letters are tall take the small ones.
                let font = if step < RACE_ROW { 0 } else { 2 };
                app.draw_styled(view, &ng_ink(font, 2), &names[race], 179.0, y + 1.0);
                app.draw_styled(view, &ng_ink(font, ink), &names[race], 178.0, y);
                if picked {
                    app.draw_pic(lay, "newgame", 52, 0, 169.0, y);
                }
                if hot && clicked {
                    if allowed {
                        chosen = Some(race);
                    } else {
                        refused = Some(if on_myrror[race] {
                            "create.need_myrran"
                        } else {
                            "create.need_arcanian"
                        });
                    }
                }
            }
        }
        // What the race is like, for the one the pointer is over (or else the one picked).
        app.race_summary_box(lay, view, hovered.or(self.race_pick), &names, &nums);
        if let Some(key) = refused {
            self.warn = Some(app.text(key));
        }
        if let Some(race) = chosen {
            self.race_pick = Some(race);
        }
        // OK goes on, once a race is picked.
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

    /// Screen 7: the flags. A click picks one, OK starts the game with it.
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
            // The areas end above the Back and OK buttons.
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

    /// For the screenshot check: go to a step with a ready-made wizard (Merlin), or with
    /// `custom-` before the name a custom one with some books and retorts.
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
                .insert(f4x_core::wizard::magic::Retort::new(0) /* alchemy */);
            // `custom-longpicks`: six retorts with the longest names, for the abilities line.
            if name == "longpicks" {
                self.build.retorts.clear();
                for n in [4, 3, 2, 11, 12, 5] {
                    self.build
                        .retorts
                        .insert(f4x_core::wizard::magic::Retort::new(n));
                }
            }
        } else {
            self.pick_preset(app, Some(0));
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
                self.race_pick = Some(0);
                Step::Race
            }
            "banner" => Step::Banner,
            _ => Step::Wizard,
        };
    }
}

/// The text key of a race's summary on the race step: by the race's number, so that a mod's race
/// brings its own with its text.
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
        // A mod's text folder is `text/` under its own, which is what the loader takes.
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
