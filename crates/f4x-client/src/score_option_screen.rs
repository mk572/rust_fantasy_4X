//! The score options of a new game, in the place of the Custom screen where a mod has them
//! (`docs/game-settings.md` section 5.4).

use crate::custom_screen::Mode;
use crate::font::{rgb, Ink, Style};
use crate::font_ramp;
use crate::frame::{Align, Layout};
use crate::gfx::{clear_background, draw_rectangle, draw_rectangle_lines};
use crate::input::Input;
use crate::page::Page;
use crate::text::{Args, Texts};
use crate::ui;
use crate::view::{App, Screen};
use f4x_core::world::setting::score_option::{ChosenOptions, ScoreOption};
use f4x_core::world::setting::{SettingsDef, DEFAULT_GAME_FILE};
use macroquad::prelude::*;

const GREY: Color = rgb(116, 102, 88);
const FRAME: Color = Color::new(0.65, 0.5, 0.35, 1.0);
const HOVER: Color = Color::new(0.5, 0.38, 0.26, 1.0);

const MARGIN: f32 = 3.0;
const TOP: f32 = 19.0;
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

/// A percent of the score as the factor the player reads: 125 is 1.25.
fn factor(texts: &Texts, percent: i32) -> String {
    let n = format!("{}.{:02}", percent / 100, percent % 100);
    texts.get("options.score_times", &Args::new().text("n", n))
}

pub(crate) struct ScoreOptionPage {
    chosen: ChosenOptions,
    mode: Mode,
    page: usize,
    /// The option whose help is shown: the last one under the mouse, at first the first of the page.
    told: Option<u8>,
}

impl ScoreOptionPage {
    pub(crate) fn new(mode: Mode, chosen: ChosenOptions) -> Self {
        Self {
            chosen,
            mode,
            page: 0,
            told: None,
        }
    }

    pub(crate) fn turn(&mut self, def: &SettingsDef, back: bool) {
        let pages = def.score_option_pages().len().max(1);
        self.page = (self.page + if back { pages - 1 } else { 1 }) % pages;
        self.told = None;
    }

    pub(crate) fn click(&mut self, def: &SettingsDef, num: u8) {
        if self.mode != Mode::Running {
            self.chosen = def.choose_option(self.chosen, num);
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
        options: &[ScoreOption],
        input: &Input,
    ) -> Option<u8> {
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
        let light = Ink::Set(font_ramp::DIALOG_TEXT);
        let mut clicked = None;
        for (i, option) in options.iter().enumerate() {
            let y = y + i as f32 * ROW;
            let r = lay.rect((x, y - 1.0, width, ROW));
            let state = ui::hit(r, true, input);
            if state.hovered() {
                self.told = Some(option.num);
                if option.is_built() && self.mode != Mode::Running {
                    draw_rectangle(r.x, r.y, r.w, r.h, HOVER);
                }
            }
            let name = app.text(&name_key(option.num));
            if option.heading {
                app.stone_text(view, 1, gold, &name, x + 2.0, y, Align::Left);
                continue;
            }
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
            let score = factor(app.texts(), option.score_percent.map_or(100, i32::from));
            app.stone_text(view, 1, ink, &score, x + width - 2.0, y, Align::Right);
            if state.clicked() {
                clicked = Some(option.num);
            }
        }
        clicked
    }

    fn draw_help(
        &self,
        app: &mut App,
        lay: &Layout,
        (x, y, width): (f32, f32, f32),
        def: &SettingsDef,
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
        if !option.heading && !option.is_built() {
            add(Ink::Flat(GREY), &app.text("options.score_unbuilt"));
        }
        for (i, (ink, line)) in lines.iter().enumerate() {
            let y = y + i as f32 * ROW;
            app.stone_text(view, 1, *ink, line, x, y, Align::Left);
        }
    }
}

impl App {
    pub(crate) fn open_score_options(&mut self, mode: Mode, page: usize) {
        let (chosen, screen) = match mode {
            Mode::NewGame => (self.options.score, Screen::Options),
            Mode::Defaults => (
                self.default_game.settings.score_options,
                Screen::GameSettings,
            ),
            Mode::Running => (self.game.settings().score_options, Screen::GameSettings),
        };
        let mut open = ScoreOptionPage::new(mode, chosen);
        open.page = page;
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
        let light = Ink::Set(font_ramp::DIALOG_TEXT);
        let gold = Ink::Set(font_ramp::NOTIFY_TEXT);
        let middle = MARGIN + width / 2.0;
        let def = &app.game.content().as_loaded().settings.clone();
        let pages = def.score_option_pages();
        self.page = self.page.min(pages.len().saturating_sub(1));

        app.draw_wide_stone_box(&lay, MARGIN, top, width, HEIGHT);
        let title = app.text("options.score_title");
        let style = Style::sh_nearest(5, ui::GOLD).center();
        app.draw_styled(view, &style, &title, middle, 1.0);
        let args = Args::new()
            .count("n", self.page + 1)
            .count("all", pages.len());
        let of = app.text_with("options.score_page", &args);
        app.stone_text(view, 1, light, &of, middle, top + 7.0, Align::Center);

        let list = (MARGIN + EDGE, top + TOP, width / 2.0 - EDGE - 6.0);
        let options = pages.get(self.page).copied().unwrap_or_default();
        self.told = self.told.or(options.first().map(|o| o.num));
        if let Some(num) = self.draw_list(app, &lay, list, options, input) {
            self.click(def, num);
        }
        let help = (middle + 6.0, top + TOP, width / 2.0 - EDGE - 12.0);
        self.draw_help(app, &lay, help, def);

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
        let back = app.red_button_sized(&lay, &label, MARGIN + 20.0, buttons, 60.0, input);
        let mut ok = false;
        if self.mode != Mode::Running {
            let label = app.text("ui.ok");
            let x = MARGIN + width - 80.0;
            ok = app.red_button_sized(&lay, &label, x, buttons, 60.0, input);
        }
        let mut turned = None;
        if pages.len() > 1 {
            for (key, x, before) in [
                ("options.score_before", middle - 98.0, true),
                ("options.score_next", middle + 58.0, false),
            ] {
                let label = app.text(key);
                if app.red_button_sized(&lay, &label, x, buttons, 40.0, input) {
                    turned = Some(before);
                }
            }
        }
        if input.key_pressed(KeyCode::Left) {
            turned = Some(true);
        } else if input.key_pressed(KeyCode::Right) {
            turned = Some(false);
        }
        if let Some(before) = turned {
            self.turn(def, before);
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
        use crate::test_app::{CONTENT, LANG_CONTENT, MODS};
        let mut out = Vec::new();
        for entry in std::fs::read_dir(MODS).expect("the mods") {
            let dir = entry.expect("an entry").path();
            let content = dir.join("content");
            let layers = [content.as_path(), std::path::Path::new(CONTENT)];
            let Ok(loaded) = f4x_def::load::load_content_layers(&layers) else {
                continue;
            };
            if loaded.settings.offers_score_options() {
                let dirs = [dir.as_path(), std::path::Path::new(LANG_CONTENT)];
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
        }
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
                page.click(&def, num);
                page.keep(&mut app);
                let made = app.options.settings(&def);
                assert_eq!(made.score_options.nums().collect::<Vec<_>>(), [num]);
                assert!(app.options.custom.is_none(), "{dir}");
            }
            for option in def.score_options.iter().filter(|o| !o.is_built()) {
                let before = page.chosen;
                page.click(&def, option.num);
                assert_eq!(page.chosen, before, "{dir}: {} is not built", option.num);
            }
        }
    }

    #[test]
    fn a_running_game_shows_its_options_and_changes_none() {
        for (dir, content, _) in with_options() {
            let def = content.settings.clone();
            let mut page = ScoreOptionPage::new(Mode::Running, ChosenOptions::default());
            for option in &def.score_options {
                page.click(&def, option.num);
            }
            assert!(page.chosen.is_empty(), "{dir}");
        }
    }

    #[test]
    fn the_pages_go_round_and_every_one_of_them_draws() {
        for (dir, content, _) in with_options() {
            let def = content.settings.clone();
            let mut app = App::for_test_with(content);
            let mut page = ScoreOptionPage::new(Mode::NewGame, ChosenOptions::default());
            let count = def.score_option_pages().len();
            for _ in 0..count {
                page.frame(&mut app, &Input::default());
                page.turn(&def, false);
            }
            assert_eq!(page.page, 0, "{dir}");
            page.turn(&def, true);
            assert_eq!(page.page, count - 1, "{dir}");
        }
    }
}
