//! The score options of a new game, in the place of the Custom screen where a mod has them
//! (`docs/game-settings.md` section 5.4).

use crate::custom_screen::{Mode, TAB_GAP, TAB_WIDTH};
use crate::font::{rgb, Ink, Style};
use crate::font_ramp;
use crate::frame::{Align, Layout};
use crate::gfx::{clear_background, draw_rectangle, draw_rectangle_lines};
use crate::input::Input;
use crate::page::Page;
use crate::scroll::{self, Window, BAR_WIDTH};
use crate::text::{Args, Texts};
use crate::ui;
use crate::view::{App, Screen};
use f4x_core::world::setting::score_option::{ChosenOptions, ScoreOption};
use f4x_core::world::setting::{SettingsDef, DEFAULT_GAME_FILE};
use f4x_def::content::Content;
use macroquad::prelude::*;

const GREY: Color = rgb(116, 102, 88);
const WARN: Color = rgb(255, 96, 84);
const FRAME: Color = Color::new(0.65, 0.5, 0.35, 1.0);
const HOVER: Color = Color::new(0.5, 0.38, 0.26, 1.0);

const MARGIN: f32 = 3.0;
const TOP: f32 = 10.0;
/// The lower edge of the box, where the buttons are.
const FOOT: f32 = 27.0;
const ROW: f32 = 9.0;
const HEIGHT: f32 = 184.0;
const CHECK: f32 = 6.0;
const EDGE: f32 = 9.0;

pub(crate) fn name_key(num: u8) -> String {
    format!("options.score.{num}")
}

pub(crate) fn help_key(num: u8) -> String {
    format!("options.score_help.{num}")
}

pub(crate) fn tab_key(num: u8) -> String {
    format!("options.score_tab.{num}")
}

/// How many rows of a list, or lines of a help text, are shown at once.
const SHOWN: usize = ((HEIGHT - TOP - FOOT) / ROW) as usize;

/// The box of a list whose bar stands right of its rows.
fn list_box((x, y, width): (f32, f32, f32)) -> scroll::ListBox {
    (x, y - 1.0, width + 1.0 + BAR_WIDTH, SHOWN as f32 * ROW)
}

/// A percent of the score as the factor the player reads: 125 is 1.25.
pub(crate) fn factor(texts: &Texts, percent: i32) -> String {
    let n = format!("{}.{:02}", percent / 100, percent % 100);
    texts.get("options.score_times", &Args::new().text("n", n))
}

pub(crate) struct ScoreOptionPage {
    chosen: ChosenOptions,
    mode: Mode,
    tab: usize,
    /// The option whose help is shown: the last one under the mouse, at first the first of the tab.
    told: Option<u8>,
    /// The option just refused, since it would ban the last race.
    refused: Option<u8>,
    first_row: usize,
    first_line: usize,
}

impl ScoreOptionPage {
    pub(crate) fn new(mode: Mode, chosen: ChosenOptions) -> Self {
        Self {
            chosen,
            mode,
            tab: 0,
            told: None,
            refused: None,
            first_row: 0,
            first_line: 0,
        }
    }

    pub(crate) fn turn(&mut self, def: &SettingsDef, back: bool) {
        let tabs = def.score_option_tabs.len().max(1);
        self.show((self.tab + if back { tabs - 1 } else { 1 }) % tabs);
    }

    fn show(&mut self, tab: usize) {
        self.tab = tab;
        self.told = None;
        self.refused = None;
        self.first_row = 0;
        self.first_line = 0;
    }

    fn tell(&mut self, num: u8) {
        if self.told != Some(num) {
            self.told = Some(num);
            self.refused = None;
            self.first_line = 0;
        }
    }

    pub(crate) fn click(&mut self, content: &Content, num: u8) {
        if self.mode == Mode::Running {
            return;
        }
        let next = content.settings.choose_option(self.chosen, num);
        let allowed = content.leaves_a_race(next);
        self.refused = (!allowed).then_some(num);
        if allowed {
            self.chosen = next;
        } else {
            self.first_line = 0;
        }
    }

    fn keep(&self, app: &mut App) {
        if self.mode == Mode::NewGame {
            app.options.score = self.chosen;
            return;
        }
        let mut record = app.default_game.clone();
        record.settings.score_options = self.chosen;
        if let Err(why) = record.save(&app.player_dir.join(DEFAULT_GAME_FILE)) {
            let args = Args::new().text("why", why);
            app.log.push(app.text_with("settings.save_failed", &args));
        }
        app.apply_default_game(record);
    }

    fn leave(&self, app: &mut App) {
        if self.mode == Mode::NewGame {
            app.open_options();
        } else {
            app.open_settings();
        }
    }

    fn draw_list(
        &mut self,
        app: &mut App,
        lay: &Layout,
        (x, y, width): (f32, f32, f32),
        options: &[&ScoreOption],
        input: &Input,
    ) -> Option<u8> {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let light = Ink::Set(font_ramp::DIALOG_TEXT);
        let mut window = Window::new(self.first_row, SHOWN, options.len());
        let list = list_box((x, y, width));
        window = scroll::by_page(scroll::by_mouse(lay, list, window, input), input);
        self.first_row = window.first;
        if window.scrolls() {
            scroll::draw_bar(lay, list, &window);
        }
        let mut clicked = None;
        for (i, option) in options[window.rows()].iter().enumerate() {
            let y = y + i as f32 * ROW;
            let r = lay.rect((x, y - 1.0, width, ROW));
            let state = ui::hit(r, true, input);
            if state.hovered() {
                self.tell(option.num);
                if option.is_built() && self.mode != Mode::Running {
                    draw_rectangle(r.x, r.y, r.w, r.h, HOVER);
                }
            }
            let name = app.text(&name_key(option.num));
            let built = option.is_built();
            let ink = if built { light } else { Ink::Flat(GREY) };
            let b = lay.rect((x + 2.0, y, CHECK, CHECK));
            let frame = if built { FRAME } else { GREY };
            draw_rectangle_lines(b.x, b.y, b.w, b.h, 1.0, frame);
            if self.chosen.has(option.num) {
                let m = lay.rect((x + 3.5, y + 1.5, CHECK - 3.0, CHECK - 3.0));
                draw_rectangle(m.x, m.y, m.w, m.h, ui::GOLD);
            }
            app.stone_text(view, 1, ink, &name, x + 11.0, y, Align::Left);
            let score = factor(app.texts(), i32::from(option.score_percent));
            app.stone_text(view, 1, ink, &score, x + width - 2.0, y, Align::Right);
            if state.clicked() {
                clicked = Some(option.num);
            }
        }
        clicked
    }

    fn draw_help(
        &mut self,
        app: &mut App,
        lay: &Layout,
        (x, y, width): (f32, f32, f32),
        def: &SettingsDef,
        input: &Input,
    ) {
        let Some(option) = self.told.and_then(|n| def.score_option(n)) else {
            return;
        };
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
        let light = Ink::Set(font_ramp::DIALOG_TEXT);
        let mut lines = vec![(gold, app.text(&name_key(option.num)).to_string())];
        let mut add = |ink, text: &str| {
            lines.extend(app.bm_wrap(1, text, width).into_iter().map(|l| (ink, l)));
        };
        if self.refused == Some(option.num) {
            add(Ink::Flat(WARN), &app.text("options.score_last_race"));
        }
        add(light, &app.text(&help_key(option.num)));
        let names: Vec<String> = def
            .excluded_by(option.num)
            .into_iter()
            .map(|n| app.text(&name_key(n)).to_string())
            .collect();
        if !names.is_empty() {
            let args = Args::new().text("others", names.join(", "));
            add(light, &app.text_with("options.score_excludes", &args));
        }
        if !option.is_built() {
            add(Ink::Flat(GREY), &app.text("options.score_unbuilt"));
        }
        let list = list_box((x, y, width));
        let window = Window::new(self.first_line, SHOWN, lines.len());
        let window = scroll::by_mouse(lay, list, window, input);
        self.first_line = window.first;
        if window.scrolls() {
            scroll::draw_bar(lay, list, &window);
        }
        for (i, (ink, line)) in lines[window.rows()].iter().enumerate() {
            let y = y + i as f32 * ROW;
            app.stone_text(view, 1, *ink, line, x, y, Align::Left);
        }
    }
}

impl App {
    pub(crate) fn open_score_options(&mut self, mode: Mode, tab: usize) {
        let (chosen, screen) = match mode {
            Mode::NewGame => (self.options.score, Screen::Options),
            Mode::Defaults => (
                self.default_game.settings.score_options,
                Screen::GameSettings,
            ),
            Mode::Running => (self.game.settings().score_options, Screen::GameSettings),
        };
        let mut open = ScoreOptionPage::new(mode, chosen);
        open.tab = tab;
        self.open_page(screen, open);
    }
}

impl Page for ScoreOptionPage {
    fn frame(&mut self, app: &mut App, input: &Input) {
        clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
        let bw = app
            .art_picture("resource", 0, 0)
            .map_or(186.0, |t| crate::resolution::logical_w(&t));
        let width = 2.0 * bw;
        let lay = Layout::with_width(width + 2.0 * MARGIN);
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let top = crate::resolution::DESIGN_H - HEIGHT - 1.0;
        let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
        let content = app.game.content().clone();
        let content = content.as_loaded();
        let def = &content.settings;
        let tabs = &def.score_option_tabs;
        self.tab = self.tab.min(tabs.len().saturating_sub(1));
        let names: Vec<(String, usize)> = (tabs.iter())
            .map(|t| {
                let chosen = t.options.iter().filter(|&&n| self.chosen.has(n));
                (app.text(&tab_key(t.num)).to_string(), chosen.count())
            })
            .collect();
        let turned = app.tab_column(&lay, top, &names, Some(self.tab), input);

        let left = MARGIN + TAB_WIDTH + TAB_GAP;
        let width = width - TAB_WIDTH - TAB_GAP;
        let middle = left + width / 2.0;
        app.draw_wide_stone_box(&lay, left, top, width, HEIGHT);
        let title = app.text("options.score_title");
        let style = Style::sh_nearest(5, ui::GOLD).center();
        app.draw_styled(view, &style, &title, middle, 1.0);

        let list = (left + EDGE, top + TOP, width / 2.0 - EDGE + 4.0);
        let options = (tabs.get(self.tab)).map_or_else(Vec::new, |t| def.options_of_tab(t));
        self.told = self.told.or(options.first().map(|o| o.num));
        if let Some(num) = self.draw_list(app, &lay, list, &options, input) {
            self.click(content, num);
        }
        let help = (middle + 10.0, top + TOP, width / 2.0 - EDGE - 12.0);
        self.draw_help(app, &lay, help, def, input);

        let game = app.options.settings(def);
        let level = if self.mode == Mode::Running {
            *app.game.settings()
        } else {
            def.with_score_options(game, self.chosen)
        };
        let args = Args::new().text("times", factor(app.texts(), def.score_percent(&level)));
        let total = app.text_with("options.score_total", &args);
        let buttons = top + HEIGHT - 24.0;
        app.stone_text(view, 1, gold, &total, middle, buttons + 3.0, Align::Center);

        let label = app.text("ui.back");
        let back = app.red_button_sized(&lay, &label, left + 20.0, buttons, 60.0, input);
        let mut ok = false;
        if self.mode != Mode::Running {
            let label = app.text("ui.ok");
            let x = left + width - 80.0;
            ok = app.red_button_sized(&lay, &label, x, buttons, 60.0, input);
        }
        if let Some(tab) = turned {
            self.show(tab);
        } else if input.key_pressed(KeyCode::Up) || input.key_pressed(KeyCode::Left) {
            self.turn(def, true);
        } else if input.key_pressed(KeyCode::Down) || input.key_pressed(KeyCode::Right) {
            self.turn(def, false);
        }
        if ok || (self.mode != Mode::Running && input.key_pressed(KeyCode::Enter)) {
            self.keep(app);
            self.leave(app);
        } else if back || input.key_pressed(KeyCode::Escape) {
            self.leave(app);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Input;
    use f4x_core::world::setting::DefaultGame;

    /// The settings of every mod that has score options, with its texts.
    fn with_options() -> Vec<(String, f4x_def::content::Content, Texts)> {
        use crate::test_app::{LANG_CONTENT, MODS};
        let mut out = Vec::new();
        for entry in std::fs::read_dir(MODS).expect("the mods") {
            let dir = entry.expect("an entry").path();
            let layers = f4x_def::testdir::content_layers_of(&dir);
            let layers: Vec<_> = layers.iter().map(|l| l.as_path()).collect();
            let Ok(loaded) = f4x_def::load::load_content_layers(&layers) else {
                continue;
            };
            if loaded.settings.offers_score_options() {
                let required = f4x_def::testdir::with_required(&dir);
                let mut dirs: Vec<_> = required.iter().rev().map(|d| d.as_path()).collect();
                dirs.push(std::path::Path::new(LANG_CONTENT));
                let texts = crate::text::load_texts(&dirs, "en").expect("the texts load");
                out.push((dir.display().to_string(), loaded, texts));
            }
        }
        assert!(!out.is_empty(), "no mod has score options");
        out
    }

    #[test]
    fn every_score_option_has_a_name_and_a_help_text() {
        for (dir, content, texts) in with_options() {
            for option in &content.settings.score_options {
                for key in [name_key(option.num), help_key(option.num)] {
                    assert!(texts.has(&key), "{dir}: no text for {key}");
                }
            }
            for tab in &content.settings.score_option_tabs {
                let key = tab_key(tab.num);
                assert!(texts.has(&key), "{dir}: no text for {key}");
            }
        }
    }

    #[test]
    fn every_option_of_a_tab_can_be_scrolled_to_and_clicked() {
        let mut scrolled = false;
        for (dir, content, _) in with_options() {
            let def = content.settings.clone();
            let mut app = App::for_test_with(content);
            let lay = Layout::new();
            let (at, width) = ((20.0, 20.0), 120.0);
            for (n, tab) in def.score_option_tabs.iter().enumerate() {
                let mut page = ScoreOptionPage::new(Mode::NewGame, ChosenOptions::default());
                page.show(n);
                let options = def.options_of_tab(tab);
                let middle = |row: usize| {
                    let y = at.1 + ROW * (row as f32 + 0.3);
                    let r = lay.rect((at.0 + 30.0, y, 0.0, 0.0));
                    (r.x, r.y)
                };
                let mut seen = Vec::new();
                loop {
                    let shown = options.len().min(SHOWN);
                    for row in 0..shown {
                        let (x, y) = middle(row);
                        let click = Input::click(MouseButton::Left, x, y);
                        let place = (at.0, at.1, width);
                        seen.extend(page.draw_list(&mut app, &lay, place, &options, &click));
                    }
                    let first = page.first_row;
                    let (x, y) = middle(0);
                    let wheel = Input::wheel(-1.0, x, y);
                    let place = (at.0, at.1, width);
                    page.draw_list(&mut app, &lay, place, &options, &wheel);
                    if page.first_row == first {
                        break;
                    }
                    scrolled = true;
                }
                for option in &options {
                    assert!(seen.contains(&option.num), "{dir}: {}", option.num);
                }
                page.show(n);
                assert_eq!(page.first_row, 0, "another tab starts at its top");
            }
        }
        assert!(scrolled, "some tab is longer than the screen");
    }

    #[test]
    fn the_custom_button_opens_the_options_of_the_mod_and_the_choice_reaches_the_new_game() {
        for (dir, content, _) in with_options() {
            let def = content.settings.clone();
            let mut app = App::for_test_with(content);
            app.apply_default_game(DefaultGame::factory(&def));
            app.open_custom();
            assert!(matches!(app.screen, Screen::Options), "{dir}");
            let mut page = ScoreOptionPage::new(Mode::NewGame, app.options.score);
            let built: Vec<u8> = (def.score_options.iter())
                .filter(|o| o.is_built())
                .map(|o| o.num)
                .collect();
            assert!(!built.is_empty(), "{dir}: no option is built");
            for &num in &built {
                page.chosen = ChosenOptions::default();
                page.click(app.game.content().as_loaded(), num);
                page.keep(&mut app);
                let made = app.options.settings(&def);
                assert_eq!(made.score_options.nums().collect::<Vec<_>>(), [num]);
                assert!(app.options.custom.is_none(), "{dir}");
            }
            for option in def.score_options.iter().filter(|o| !o.is_built()) {
                let before = page.chosen;
                page.click(app.game.content().as_loaded(), option.num);
                assert_eq!(page.chosen, before, "{dir}: {} is not built", option.num);
            }
        }
    }

    #[test]
    fn the_last_race_cannot_be_banned_until_another_is_allowed_again() {
        let mut banning = 0;
        for (dir, content, _) in with_options() {
            let bans: Vec<u8> = (content.settings.score_options.iter())
                .filter(|o| !o.rules.ai_races_banned.is_empty())
                .map(|o| o.num)
                .collect();
            let every = (bans.iter()).fold(ChosenOptions::default(), |c, &n| c.with(n));
            if content.leaves_a_race(every) {
                continue;
            }
            banning += 1;
            let mut page = ScoreOptionPage::new(Mode::NewGame, ChosenOptions::default());
            for &num in &bans {
                page.click(&content, num);
                assert!(content.leaves_a_race(page.chosen), "{dir}: {num}");
            }
            let last = page.refused.expect("the last ban is refused");
            assert!(!page.chosen.has(last));
            assert_eq!(page.chosen.nums().count(), bans.len() - 1, "{dir}");
            page.click(&content, bans[0]);
            assert!(!page.chosen.has(bans[0]), "a ban can be lifted");
            page.click(&content, last);
            assert!(page.chosen.has(last) && page.refused.is_none(), "{dir}");
        }
        assert!(banning > 0, "no mod can ban every race");
    }

    #[test]
    fn a_running_game_shows_its_options_and_changes_none() {
        for (dir, content, _) in with_options() {
            let mut page = ScoreOptionPage::new(Mode::Running, ChosenOptions::default());
            for option in &content.settings.score_options {
                page.click(&content, option.num);
            }
            assert!(page.chosen.is_empty(), "{dir}");
        }
    }

    #[test]
    fn the_tabs_go_round_and_every_one_of_them_draws() {
        for (dir, content, _) in with_options() {
            let def = content.settings.clone();
            let mut app = App::for_test_with(content);
            let mut page = ScoreOptionPage::new(Mode::NewGame, ChosenOptions::default());
            let count = def.score_option_tabs.len();
            for _ in 0..count {
                page.frame(&mut app, &Input::default());
                page.turn(&def, false);
            }
            assert_eq!(page.tab, 0, "{dir}");
            page.turn(&def, true);
            assert_eq!(page.tab, count - 1, "{dir}");
        }
    }
}
