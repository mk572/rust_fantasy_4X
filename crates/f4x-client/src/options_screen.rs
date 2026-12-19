//! The new-game options step: difficulty, opponents, land size and node strength, shown
//! before the wizard is made (the original's `Newgame_Screen_0`).

use crate::gfx::{clear_background, draw_rectangle};
use crate::input::Input;
use crate::page::Page;
use crate::text::Args;
use f4x_core::world::setting::row::rebased;
use f4x_core::world::setting::set::SettingSet;
use f4x_core::world::setting::{BasicSettings, GameSettings, SettingsDef};
use macroquad::prelude::*;

use crate::frame::Layout;
use crate::newgame_flow::ng_ink;
use crate::ui::{self, PANEL};
use crate::view::{App, Screen};

/// The message keys of the difficulty names, easiest first.
/// The text key of a difficulty level's word on the options step, by the level's id.
pub(crate) fn difficulty_key(settings: &SettingsDef, level: u8) -> String {
    let id = settings.level(level).map_or("", |l| l.id.as_str());
    format!("options.difficulty_{id}")
}

/// The text key of a difficulty level's word on the Custom screen, by the level's id.
pub(crate) fn level_key(settings: &SettingsDef, level: u8) -> String {
    let id = settings.level(level).map_or("", |l| l.id.as_str());
    format!("options.level_{id}")
}
const OPPONENT_NAMES: &[&str] = &[
    "options.one",
    "options.two",
    "options.three",
    "options.four",
    "options.five",
    "options.six",
    "options.seven",
    "options.eight",
    "options.nine",
];

/// The choices made on the options step; they start as `rules_settings.ron` says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OptionsState {
    /// Index into `settings.levels`.
    pub difficulty: u8,
    /// Computer wizards, 1 to 4.
    pub opponents: u8,
    /// Index into `settings.land_sizes`.
    pub land: u8,
    /// Index into `rules.magic_levels`.
    pub magic: u8,
    /// Index into `settings.map_sizes`.
    pub map: u8,
    /// Make the land with the random-walk generator.
    pub original_generator: bool,
    /// The settings of the Custom screen, when the player kept some: they replace the level's
    /// figures for the new game.
    pub custom: Option<f4x_core::world::setting::GameSettings>,
    /// The setting set applied last (the Custom screen's Version tab).
    pub set: SettingSet,
}

impl OptionsState {
    /// The choices of `settings.new_game`; a land share that is none of the three sizes takes
    /// the nearest size.
    pub fn from_settings(settings: &SettingsDef) -> Self {
        let b = settings.new_game;
        let land = (0..settings.land_sizes.len())
            .min_by_key(|&i| settings.land_sizes[i].land_percent.abs_diff(b.land_percent))
            .unwrap_or(0);
        Self {
            difficulty: b.difficulty.min(settings.last_level()),
            opponents: b.opponents.clamp(1, settings.max_opponents),
            land: land as u8,
            magic: b.magic_strength,
            map: (0..settings.map_sizes.len())
                .min_by_key(|&i| {
                    let m = &settings.map_sizes[i];
                    m.width.abs_diff(b.map_width) + m.height.abs_diff(b.map_height)
                })
                .unwrap_or(0) as u8,
            original_generator: b.original_map_generator,
            custom: None,
            set: settings.base_set().clone(),
        }
    }

    /// The settings these choices make: the level's figures under the set with the basic choices on top, or
    /// the Custom screen's record when the player kept one.
    pub fn settings(&self, settings: &SettingsDef) -> GameSettings {
        if let Some(custom) = self.custom {
            return custom;
        }
        let mut s = self.set.settings(settings, self.difficulty);
        s.basic.opponents = self.opponents.clamp(1, settings.max_opponents);
        s.basic.land_percent = self.land_percent(settings);
        s.basic.magic_strength = self.magic;
        (s.basic.map_width, s.basic.map_height) = self.map_size(settings);
        let (towers, cities) = self.map_counts(settings);
        s.basic.towers = Some(towers);
        s.basic.neutral_cities = Some(cities);
        s.basic.original_map_generator = self.original_generator;
        s
    }

    /// Keep the Custom screen's record, and show its basic choices on the options step: the
    /// opponents, the magic power and the generator as they are, the land and the map the
    /// nearest size.
    pub fn keep_custom(&mut self, custom: GameSettings, set: SettingSet, settings: &SettingsDef) {
        self.set = set;
        self.difficulty = custom.basic.difficulty.min(settings.last_level());
        let b = custom.basic;
        let nearest = OptionsState::from_settings(&SettingsDef {
            new_game: b,
            ..settings.clone()
        });
        self.opponents = b.opponents.clamp(1, settings.max_opponents);
        self.magic = b.magic_strength;
        self.original_generator = b.original_map_generator;
        self.land = nearest.land;
        self.map = nearest.map;
        self.custom = Some(custom);
    }

    /// A click on one of the four buttons of the options step (from the top: difficulty,
    /// opponents, land size, magic power): on to the next choice, the last followed by the first.
    pub fn click(&mut self, button: usize, settings: &SettingsDef, magic_levels: usize) {
        let most = settings.max_opponents;
        match button {
            0 => self.difficulty = (self.difficulty + 1) % (settings.last_level() + 1),
            1 => self.opponents = self.opponents.clamp(1, most) % most + 1,
            2 => self.land = (self.land + 1) % settings.land_sizes.len() as u8,
            3 => self.magic = (self.magic + 1) % magic_levels.max(1) as u8,
            _ => return,
        }
        self.changed_here(button == 0, settings);
    }

    /// A change on the options step itself: the Custom record follows the basic choices, and a
    /// new difficulty fills in its figures under the set, with the player's own changes on top.
    pub fn changed_here(&mut self, difficulty_changed: bool, settings: &SettingsDef) {
        let Some(custom) = self.custom else {
            return;
        };
        if difficulty_changed {
            let old = self.set.settings(settings, custom.basic.difficulty);
            let new = self.set.settings(settings, self.difficulty);
            self.custom = Some(rebased(&custom, &old, new));
        } else {
            let mut fresh = self.clone();
            fresh.custom = None;
            let base = fresh.settings(settings);
            self.custom = Some(GameSettings {
                basic: BasicSettings {
                    diagonal_extra_cost: custom.basic.diagonal_extra_cost,
                    ..base.basic
                },
                ..custom
            });
        }
    }

    /// The squares across and down of the chosen map size.
    pub fn map_size(&self, settings: &SettingsDef) -> (u16, u16) {
        let sizes = &settings.map_sizes;
        let m = &sizes[usize::from(self.map).min(sizes.len() - 1)];
        (m.width, m.height)
    }

    /// The towers and the most neutral cities on each plane of the chosen map size.
    pub fn map_counts(&self, settings: &SettingsDef) -> (u8, u8) {
        let sizes = &settings.map_sizes;
        let m = &sizes[usize::from(self.map).min(sizes.len() - 1)];
        (m.towers, m.neutral_cities)
    }

    /// The land share of the chosen size.
    pub fn land_percent(&self, settings: &SettingsDef) -> u8 {
        let sizes = &settings.land_sizes;
        sizes[usize::from(self.land).min(sizes.len() - 1)].land_percent
    }
}

impl App {
    /// Make `rec` the default game settings: the next new game starts from them, and a
    /// difficulty chosen on the options step keeps what `rec` changed.
    pub(crate) fn apply_default_game(&mut self, rec: f4x_def::settings::DefaultGame) {
        let def = self.game.content().as_loaded().settings.clone();
        let mut o = OptionsState::from_settings(&def);
        if rec != f4x_def::settings::DefaultGame::factory(&def) {
            o.keep_custom(rec.settings, rec.current_set(&def), &def);
        }
        self.default_game = rec;
        self.options = o;
    }

    pub fn open_options(&mut self) {
        self.menu.sandbox = self.plays_the_sandbox();
        self.open_page(Screen::Options, OptionsPage);
    }
}

/// The options step on the original's picture (`Newgame_Screen_0`): four buttons on the
/// right whose text is the current choice, a click goes on to the next one; OK and Cancel
/// under them. Positions are the original's.
pub(crate) struct OptionsPage;

/// Where the Custom button is, in the dark square under the picture, above the gargoyles.
const CUSTOM_AT: (f32, f32) = (50.0, 139.0);

impl Page for OptionsPage {
    fn frame(&mut self, app: &mut App, input: &Input) {
        const ROWS: &[(f32, f32)] = &[(39.0, 43.0), (66.0, 70.0), (93.0, 96.0), (120.0, 123.0)];
        clear_background(BLACK);
        let lay = Layout::new();
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        if app.draw_pic(&lay, "newgame", 0, 0, 0.0, 0.0).is_none() {
            let r = lay.rect(crate::resolution::SCREEN);
            draw_rectangle(r.x, r.y, r.w, r.h, PANEL);
        }
        let o = app.options.clone();
        let settings = &app.game.content().as_loaded().settings;
        let (most, sizes) = (settings.max_opponents, settings.land_sizes.len() as u8);
        let land = app.text(&land_key(
            &settings.land_sizes[usize::from(o.land).min(sizes as usize - 1)].id,
        ));
        let magic = {
            let config = &app.game.content().as_loaded().rules.config;
            let keys = config.magic_keys();
            let level = usize::from(config.magic_level(o.magic));
            keys.get(level)
                .map_or_else(String::new, |key| app.text(key).to_string())
        };
        let labels = [
            app.text(&difficulty_key(settings, o.difficulty)),
            app.text(OPPONENT_NAMES[usize::from(o.opponents.clamp(1, most)) - 1]),
            land,
            magic,
        ];
        let names = [
            app.text("options.difficulty"),
            app.text("options.opponents"),
            app.text("options.land_size"),
            app.text("options.magic"),
        ];
        let title = app.text("options.title");
        app.draw_options_frame(&lay, names.each_ref().map(|n| &**n), &title);
        let clicked = input.mouse_pressed(MouseButton::Left);
        let mut changed = None;
        for (i, ((y, text_y), label)) in ROWS.iter().copied().zip(labels).enumerate() {
            let hover = ui::hit(lay.rect((250.0, y - 1.0, 66.0, 17.0)), true, input).hovered();
            let shift = if hover { 1.0 } else { 0.0 };
            app.draw_pic(&lay, "newgame", 4 + i, 0, 251.0 + shift, y + shift);
            app.draw_styled(
                view,
                &ng_ink(3, 31).center(),
                &label,
                283.0 + shift,
                text_y + 1.0 + shift,
            );
            app.draw_styled(
                view,
                &ng_ink(3, 187).center(),
                &label,
                282.0 + shift,
                text_y + shift,
            );
            if hover && clicked {
                changed = Some(i);
            }
        }
        // Too little land for each wizard: the game still starts, but the player is told.
        let crowded = {
            o.settings(&app.game.content().as_loaded().settings)
                .basic
                .crowding()
        };
        if let Some(each) = crowded {
            let text = app.text_with("options.crowded", &Args::new().count("n", each));
            for (i, line) in app.bm_wrap(1, &text, 150.0).iter().enumerate() {
                app.draw_styled(view, &ng_ink(1, 201), line, 167.0, 170.0 + 8.0 * i as f32);
            }
        }
        if let Some(button) = changed {
            let settings = app.game.content().as_loaded().settings.clone();
            let levels = app
                .game
                .content()
                .as_loaded()
                .rules
                .config
                .magic_level_count();
            app.options.click(button, &settings, levels);
        }
        if app.menu.sandbox {
            let note = app.text("options.sandbox");
            for (i, line) in app.bm_wrap(1, &note, 120.0).iter().enumerate() {
                app.draw_styled(view, &ng_ink(1, 201), line, 82.0, 166.0 + 8.0 * i as f32);
            }
        }
        if app.options.custom.is_some() {
            let text = app.text("custom.active");
            app.draw_styled(view, &ng_ink(3, 201).center(), &text, 82.0, 156.0);
        }
        let custom = app.board_button_gold(&lay, "custom.button", CUSTOM_AT, input);
        let ok = app.board_button(&lay, "ui.ok", (252.0, 179.0), input);
        let cancel = app.board_button(&lay, "ui.cancel", (171.0, 179.0), input);
        if custom {
            app.open_custom();
        } else if cancel || input.key_pressed(KeyCode::Escape) {
            app.open_main_menu();
        } else if ok || input.key_pressed(KeyCode::Enter) {
            app.open_creation();
        }
    }
}

/// The text key of a land size of `rules_settings.ron`, by its id (`options.land_<id>`); a language
/// with no words for it shows the key.
fn land_key(id: &str) -> String {
    format!("options.land_{id}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped_settings() -> &'static f4x_core::world::setting::SettingsDef {
        crate::test_app::shipped::settings()
    }

    #[test]
    fn defaults_are_a_normal_two_wizard_game() {
        let settings = shipped_settings();
        let o = OptionsState::from_settings(settings);
        assert_eq!(o.opponents, 1);
        assert_eq!(o.land_percent(settings), f4x_newgame::setup::LAND_LARGE);
        assert_eq!(o.difficulty, settings.new_game.difficulty);
    }

    #[test]
    fn clicking_the_difficulty_goes_through_every_level_and_round() {
        let settings = shipped_settings();
        let mut o = OptionsState::from_settings(settings);
        o.difficulty = 0;
        let levels = crate::test_app::shipped::content()
            .rules
            .config
            .magic_level_count();
        let seen: Vec<u8> = (0..settings.levels.len())
            .map(|_| {
                o.click(0, settings, levels);
                o.difficulty
            })
            .collect();
        let mut expected: Vec<u8> = (1..=settings.last_level()).collect();
        expected.push(0);
        assert_eq!(seen, expected);
    }

    #[test]
    fn clicking_the_magic_power_goes_through_every_level_of_the_content_and_round() {
        let settings = shipped_settings();
        let config = &crate::test_app::shipped::content().rules.config;
        let levels = config.magic_level_count();
        let mut o = OptionsState::from_settings(settings);
        o.magic = 0;
        let seen: Vec<u8> = (0..levels)
            .map(|_| {
                o.click(3, settings, levels);
                o.magic
            })
            .collect();
        let mut expected: Vec<u8> = (1..levels as u8).collect();
        expected.push(0);
        assert_eq!(seen, expected);
        // Every level has a word in the texts.
        let texts = crate::test_app::shipped::version_texts();
        for key in config.magic_keys() {
            assert!(texts.has(&key), "no text for {key}");
        }
    }

    #[test]
    fn every_version_has_words_for_its_land_sizes_magic_levels_and_difficulty_levels() {
        use crate::test_app::{CONTENT, LANG_CONTENT, MODS};
        let mut seen = 0;
        for entry in std::fs::read_dir(MODS).expect("the mods") {
            let dir = entry.expect("an entry").path();
            let manifest = std::fs::read_to_string(dir.join("mod.ron")).expect("a manifest");
            let manifest: f4x_def::modding::ModManifest =
                ron::from_str(&manifest).expect("a manifest reads");
            if manifest.version_of.is_none() {
                continue;
            }
            seen += 1;
            let content = dir.join("content");
            let loaded = f4x_def::load::load_content_layers(&[
                content.as_path(),
                std::path::Path::new(CONTENT),
            ])
            .expect("the version loads");
            let texts =
                crate::text::load_texts(&[dir.as_path(), std::path::Path::new(LANG_CONTENT)], "en")
                    .expect("the texts load");
            let mut keys = loaded.rules.config.magic_keys();
            for level in 0..=loaded.settings.last_level() {
                keys.push(difficulty_key(&loaded.settings, level));
                keys.push(level_key(&loaded.settings, level));
            }
            keys.extend(loaded.settings.land_sizes.iter().map(|s| land_key(&s.id)));
            for key in keys {
                assert!(texts.has(&key), "{}: no text for {key}", dir.display());
            }
        }
        assert!(seen > 0, "no version mod");
    }

    #[test]
    fn every_level_fills_in_its_figures_and_keeps_the_set() {
        let settings = shipped_settings();
        for level in 0..=settings.last_level() {
            let mut o = OptionsState::from_settings(settings);
            o.difficulty = level;
            o.changed_here(true, settings);
            assert!(o.custom.is_none());
            assert_eq!(&o.set, settings.base_set());
            let made = o.settings(settings);
            let own = &settings.levels[usize::from(level)];
            assert_eq!(made.ai.production_percent, own.ai.production_percent);
            assert_eq!(
                made.rules.galley_capacity,
                settings
                    .base_set()
                    .settings(settings, level)
                    .rules
                    .galley_capacity,
                "the first set's rules stay"
            );
        }
    }

    #[test]
    fn the_levels_figures_are_used_until_the_custom_screen_keeps_a_record() {
        let settings = shipped_settings();
        let mut o = OptionsState::from_settings(settings);
        o.difficulty = 5;
        assert_eq!(o.settings(settings).wizards.starting_gold.human, 25);
        let mut custom = o.settings(settings);
        custom.wizards.starting_gold.human = 300;
        custom.basic.opponents = 3;
        custom.basic.map_width = 75;
        custom.basic.map_height = 50;
        custom.basic.diagonal_extra_cost = true;
        o.keep_custom(custom, settings.base_set().clone(), settings);
        let made = o.settings(settings);
        assert_eq!(made, custom);
        // The options step shows what the record says.
        assert_eq!((o.opponents, o.map_size(settings)), (3, (75, 50)));
        assert_eq!(o.difficulty, 5);
        // A change of opponents on the options step reaches the record and keeps the rest.
        o.opponents = 5;
        o.changed_here(false, settings);
        let made = o.settings(settings);
        assert_eq!(made.basic.opponents, 5);
        assert_eq!(made.wizards.starting_gold.human, 300);
        assert!(made.basic.diagonal_extra_cost);
        // A new difficulty fills in its figures and keeps the player's own changes.
        o.difficulty = 1;
        o.changed_here(true, settings);
        let made = o.settings(settings);
        assert_eq!(made.basic.difficulty, 1);
        assert_eq!(made.ai.production_percent, 125);
        assert_eq!(made.wizards.starting_gold.human, 300);
        assert_eq!((made.basic.opponents, made.basic.map_width), (5, 75));
    }

    #[test]
    fn default_game_settings_start_a_new_game_and_survive_a_new_difficulty() {
        use f4x_def::settings::DefaultGame;
        let mut app = crate::view::App::for_test();
        // The game's own settings: the shipped base with the version the game is played in.
        let settings = app.game.content().as_loaded().settings.clone();
        let mut rec = DefaultGame::factory(&settings);
        let shipped = rec.settings.rules.limit_ai_races;
        // Untouched defaults change nothing.
        app.apply_default_game(rec.clone());
        assert!(app.options.custom.is_none());
        // "Limit AI races" changed in the defaults: the new game has it so, at any difficulty.
        rec.settings.rules.limit_ai_races = !shipped;
        app.apply_default_game(rec);
        let o = &mut app.options;
        assert_eq!(o.settings(&settings).rules.limit_ai_races, !shipped);
        let hardest = settings.last_level();
        o.difficulty = hardest;
        o.changed_here(true, &settings);
        let made = o.settings(&settings);
        assert_eq!(made.rules.limit_ai_races, !shipped);
        assert_eq!(made.basic.difficulty, hardest, "the level's own figures");
        assert_eq!(
            made.ai.production_percent,
            settings
                .level(hardest)
                .expect("the level is listed")
                .ai
                .production_percent
        );
    }
}
