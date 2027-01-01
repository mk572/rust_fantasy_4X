//! The new-game options step: difficulty, opponents, land size and node strength, shown before the
//! wizard is made (the original's `Newgame_Screen_0`).

use crate::gfx::{clear_background, draw_rectangle};
use crate::input::Input;
use crate::newgame_button_art::option_row;
use crate::page::Page;
use crate::text::Args;
use f4x_core::world::setting::row::rebased;
use f4x_core::world::setting::score_option::ChosenOptions;
use f4x_core::world::setting::set::SettingSet;
use f4x_core::world::setting::{BasicSettings, GameSettings, SettingsDef};
use macroquad::prelude::*;

use crate::frame::Layout;
use crate::newgame_flow::ng_ink;
use crate::ui::{self, PANEL};
use crate::view::{App, Screen};

pub(crate) fn difficulty_key(settings: &SettingsDef, level: u8) -> String {
    let id = settings.level(level).map_or("", |l| l.id.as_str());
    format!("options.difficulty_{id}")
}

pub(crate) fn level_key(settings: &SettingsDef, level: u8) -> String {
    let id = settings.level(level).map_or("", |l| l.id.as_str());
    format!("options.level_{id}")
}
/// Where the buttons of the rows and their words are.
/// How far below the top of each of the four button pictures its text is.
const TEXT_BELOW: &[f32] = &[4.0, 4.0, 3.0, 3.0];
const MINERAL_NAMES: &[&str] = &[
    "custom.mineral_poor",
    "custom.mineral_fair",
    "custom.mineral_rich",
];
const BONUS_NAMES: &[&str; 2] = &["options.mineral_bonus_off", "options.mineral_bonus_on"];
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OptionsState {
    pub difficulty: u8,
    pub opponents: u8,
    /// The people at this screen, who count among the wizards of the game.
    pub people: u8,
    pub land: u8,
    pub magic: u8,
    pub minerals: u8,
    pub climate: u8,
    pub mineral_bonus: bool,
    pub map: u8,
    pub original_generator: bool,
    pub custom: Option<f4x_core::world::setting::GameSettings>,
    pub set: SettingSet,
    pub score: ChosenOptions,
}

impl OptionsState {
    pub fn from_settings(settings: &SettingsDef) -> Self {
        let b = settings.new_game;
        let land = (0..settings.land_sizes.len())
            .min_by_key(|&i| settings.land_sizes[i].land_percent.abs_diff(b.land_percent))
            .unwrap_or(0);
        let world = settings
            .level(b.difficulty.min(settings.last_level()))
            .map_or((1, 1, true), |l| {
                let w = &l.world;
                (w.mineral_level, w.climate, w.mineral_bonus)
            });
        Self {
            minerals: world.0,
            climate: world.1,
            mineral_bonus: world.2,
            difficulty: b.difficulty.min(settings.last_level()),
            opponents: b.opponents.clamp(1, settings.max_opponents),
            people: 1,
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
            score: ChosenOptions::default(),
        }
    }

    pub fn humans(&self) -> u8 {
        self.people.clamp(1, self.opponents.saturating_add(1))
    }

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
        self.put_terrain(&mut s, settings);
        settings.with_score_options(s, self.score)
    }

    fn put_terrain(&self, s: &mut GameSettings, settings: &SettingsDef) {
        if settings.options_minerals_climate {
            s.world.mineral_level = self.minerals;
            s.world.climate = self.climate;
            s.world.mineral_bonus = self.mineral_bonus;
        }
    }

    pub fn click_terrain(
        &mut self,
        button: usize,
        settings: &SettingsDef,
        mineral_levels: usize,
        climates: usize,
    ) {
        let next = |now: u8, count: usize| (now + 1) % count.max(1) as u8;
        match button {
            4 => self.minerals = next(self.minerals, mineral_levels),
            5 => self.climate = next(self.climate, climates),
            6 => self.mineral_bonus = !self.mineral_bonus,
            _ => return,
        }
        self.changed_here(false, settings);
    }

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
        self.minerals = custom.world.mineral_level;
        self.climate = custom.world.climate;
        self.mineral_bonus = custom.world.mineral_bonus;
        self.land = nearest.land;
        self.map = nearest.map;
        self.custom = Some(custom);
    }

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

    pub fn changed_here(&mut self, difficulty_changed: bool, settings: &SettingsDef) {
        let Some(custom) = self.custom else {
            return;
        };
        if difficulty_changed {
            let old = self.set.settings(settings, custom.basic.difficulty);
            let new = self.set.settings(settings, self.difficulty);
            let mut next = rebased(&custom, &old, new);
            self.put_terrain(&mut next, settings);
            self.custom = Some(next);
        } else {
            let mut fresh = self.clone();
            fresh.custom = None;
            let base = fresh.settings(settings);
            let mut next = GameSettings {
                basic: BasicSettings {
                    diagonal_extra_cost: custom.basic.diagonal_extra_cost,
                    ..base.basic
                },
                ..custom
            };
            self.put_terrain(&mut next, settings);
            self.custom = Some(next);
        }
    }

    pub fn map_size(&self, settings: &SettingsDef) -> (u16, u16) {
        let sizes = &settings.map_sizes;
        let m = &sizes[usize::from(self.map).min(sizes.len() - 1)];
        (m.width, m.height)
    }

    pub fn map_counts(&self, settings: &SettingsDef) -> (u8, u8) {
        let sizes = &settings.map_sizes;
        let m = &sizes[usize::from(self.map).min(sizes.len() - 1)];
        (m.towers, m.neutral_cities)
    }

    pub fn land_percent(&self, settings: &SettingsDef) -> u8 {
        let sizes = &settings.land_sizes;
        sizes[usize::from(self.land).min(sizes.len() - 1)].land_percent
    }
}

impl App {
    pub(crate) fn apply_default_game(&mut self, rec: f4x_def::settings::DefaultGame) {
        let def = self.game.content().as_loaded().settings.clone();
        let mut o = OptionsState::from_settings(&def);
        if def.offers_score_options() {
            o.score = rec.settings.score_options;
        } else if rec != f4x_def::settings::DefaultGame::factory(&def) {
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

pub(crate) struct OptionsPage;

const CUSTOM_AT: (f32, f32) = (50.0, 139.0);

impl Page for OptionsPage {
    fn frame(&mut self, app: &mut App, input: &Input) {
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
        let terrain = settings.options_minerals_climate;
        let scored = settings.offers_score_options();
        let mut labels = vec![
            app.text(&difficulty_key(settings, o.difficulty)),
            app.text(OPPONENT_NAMES[usize::from(o.opponents.clamp(1, most)) - 1]),
            land,
            magic,
        ];
        let mut names = vec![
            app.text("options.difficulty"),
            app.text("options.opponents"),
            app.text("options.land_size"),
            app.text("options.magic"),
        ];
        if terrain {
            let word =
                |words: &[&str], at: u8| app.text(words[usize::from(at).min(words.len() - 1)]);
            labels.push(word(MINERAL_NAMES, o.minerals));
            let climates = app.game.content().as_loaded().rules.config.climate_keys();
            labels.push(app.text(&climates[usize::from(o.climate).min(climates.len() - 1)]));
            names.push(app.text("options.minerals"));
            names.push(app.text("options.climate"));
            let config = &app.game.content().as_loaded().rules.config;
            if !config.mineral_bonus.is_empty() {
                labels.push(app.text(BONUS_NAMES[usize::from(o.mineral_bonus)]));
                names.push(app.text("options.mineral_bonus"));
            }
        }
        let players = labels.len();
        labels.push(o.humans().to_string());
        names.push(app.text("options.players"));
        let game = app.text("options.game_name");
        app.draw_name_plaque(&lay, &game);
        let title = app.text("options.title");
        let names: Vec<&str> = names.iter().map(|n| &**n).collect();
        app.draw_options_frame(&lay, &names, &title);
        let mut changed = None;
        let count = labels.len();
        for (i, label) in labels.into_iter().enumerate() {
            let y = option_row(i, count);
            let picture = i % TEXT_BELOW.len();
            let text_y = y + TEXT_BELOW[picture];
            let state = ui::hit(lay.rect((250.0, y - 1.0, 66.0, 17.0)), true, input);
            let shift = state.push();
            let at = (251.0 + shift, y + shift);
            app.draw_pic(&lay, "newgame", 4 + picture, 0, at.0, at.1);
            app.light_pic(&lay, ("newgame", 4 + picture, 0), at, state);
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
            if state.clicked() {
                changed = Some(i);
            }
        }
        let crowded = {
            o.settings(&app.game.content().as_loaded().settings)
                .basic
                .crowding()
        };
        if let Some(each) = crowded {
            let text = app.text_with("options.crowded", &Args::new().count("n", each));
            // The two rows below the four leave no room on the right.
            let (x, top, width) = if terrain {
                (22.0, 182.0, 140.0)
            } else {
                (167.0, 170.0, 150.0)
            };
            for (i, line) in app.bm_wrap(1, &text, width).iter().enumerate() {
                app.draw_styled(view, &ng_ink(1, 201), line, x, top + 8.0 * i as f32);
            }
        }
        if changed == Some(players) {
            app.options.people = o.humans() % (o.opponents + 1) + 1;
        } else if let Some(button) = changed {
            let settings = app.game.content().as_loaded().settings.clone();
            let config = &app.game.content().as_loaded().rules.config;
            let levels = config.magic_level_count();
            let (minerals, climates) = (config.mineral_level_count(), config.climate_level_count());
            app.options.click(button, &settings, levels);
            app.options
                .click_terrain(button, &settings, minerals, climates);
        }
        if app.menu.sandbox {
            let note = app.text("options.sandbox");
            for (i, line) in app.bm_wrap(1, &note, 120.0).iter().enumerate() {
                app.draw_styled(view, &ng_ink(1, 201), line, 82.0, 166.0 + 8.0 * i as f32);
            }
        }
        if app.options.custom.is_some() || !app.options.score.is_empty() {
            let text = app.text(if scored {
                "options.score_active"
            } else {
                "custom.active"
            });
            app.draw_styled(view, &ng_ink(3, 201).center(), &text, 82.0, 156.0);
        }
        let custom = {
            let key = if scored {
                "options.score_button"
            } else {
                "custom.button"
            };
            app.board_button_gold(&lay, key, CUSTOM_AT, input)
        };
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
    fn a_new_game_starts_with_the_choices_of_the_settings() {
        let settings = shipped_settings();
        let o = OptionsState::from_settings(settings);
        assert_eq!(o.opponents, settings.new_game.opponents);
        assert_eq!(o.land_percent(settings), settings.new_game.land_percent);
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
        let texts = crate::test_app::shipped::version_texts();
        for key in config.magic_keys() {
            assert!(texts.has(&key), "no text for {key}");
        }
    }

    #[test]
    fn the_minerals_and_the_climate_are_asked_where_the_content_says_so() {
        let mut settings = shipped_settings().clone();
        let (minerals, climates) = (MINERAL_NAMES.len(), 3);
        for asked in [false, true] {
            settings.options_minerals_climate = asked;
            let mut o = OptionsState::from_settings(&settings);
            let before = o.settings(&settings).world;
            o.click_terrain(4, &settings, minerals, climates);
            o.click_terrain(5, &settings, minerals, climates);
            o.click_terrain(6, &settings, minerals, climates);
            let after = o.settings(&settings).world;
            assert_eq!(after.mineral_level != before.mineral_level, asked);
            assert_eq!(after.climate != before.climate, asked);
            assert_eq!(after.mineral_bonus != before.mineral_bonus, asked);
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
            if loaded.settings.options_minerals_climate {
                let config = &loaded.rules.config;
                assert_eq!(config.mineral_level_count(), MINERAL_NAMES.len());
                keys.extend(MINERAL_NAMES.iter().map(|w| w.to_string()));
                keys.extend(config.climate_keys());
                keys.extend(["options.minerals".into(), "options.climate".into()]);
                keys.push("options.mineral_bonus".into());
                keys.extend(BONUS_NAMES.map(String::from));
            }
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
        assert_eq!((o.opponents, o.map_size(settings)), (3, (75, 50)));
        assert_eq!(o.difficulty, 5);
        o.opponents = 5;
        o.changed_here(false, settings);
        let made = o.settings(settings);
        assert_eq!(made.basic.opponents, 5);
        assert_eq!(made.wizards.starting_gold.human, 300);
        assert!(made.basic.diagonal_extra_cost);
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
        let settings = app.game.content().as_loaded().settings.clone();
        let mut rec = DefaultGame::factory(&settings);
        let shipped = rec.settings.rules.limit_ai_races;
        app.apply_default_game(rec.clone());
        assert!(app.options.custom.is_none());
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
