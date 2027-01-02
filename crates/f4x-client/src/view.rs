//! The overworld: map, units, fog, selection and orders.

use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::Realm;
use std::collections::HashMap;
use std::path::Path;

use crate::text::Args;
use f4x_core::map::{Plane, Position};
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::unit::task::Role;
use f4x_core::unit::Standby;
use f4x_core::world::rng::GameRng;
use f4x_def::content::Content;
use f4x_newgame::setup::{self, HumanChoice, NewGame};

use crate::font::Style;
use crate::gfx::{
    clear_background, clip, draw_rectangle, draw_rectangle_lines, draw_texture_ex, get_frame_time,
    get_time, screen_dpi_scale, screen_height, screen_width,
};
use crate::input::Input;
use f4x_core::world::{Command, Event, World};
use macroquad::prelude::*;

use crate::art::{Art, TILE_H, TILE_W};
use crate::frame::spot;
use crate::modal::{keep, Modal};
use crate::options_screen::OptionsState;
use crate::preferences::Pref;
use crate::ui::GOLD;
use f4x_master::Game;

pub const QUICKSAVE: &str = "saves/quick.ron";
pub const AUTOSAVE: &str = "saves/autosave.ron";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Screen {
    Map,
    City(hecs::Entity),
    Magic,
    Wizard,
    Diplomacy,
    DiplomacyList,
    Spellbook,
    Apprentice,
    Research,
    Battle,
    Create,
    Options,
    Settings,
    GameSettings,
    Cartographer,
    History,
    Astrologer,
    GameOver,
    Console,
    MainMenu,
    Intro,
    Slots,
    UnitSheet,
    ArmyList,
    CityList,
    Outpost,
    EnemyCity,
    HallOfFame,
    Credits,
    Items,
    Craft,
}

const MONTHS: &[&str] = &[
    "month.january",
    "month.february",
    "month.march",
    "month.april",
    "month.may",
    "month.june",
    "month.july",
    "month.august",
    "month.september",
    "month.october",
    "month.november",
    "month.december",
];

impl Screen {
    pub(crate) fn over_battle(self) -> bool {
        matches!(
            self,
            Screen::Battle
                | Screen::Console
                | Screen::UnitSheet
                | Screen::Slots
                | Screen::Settings
                | Screen::GameSettings
                | Screen::MainMenu
                | Screen::HallOfFame
                | Screen::Credits
                | Screen::Options
                | Screen::Create
                | Screen::Intro
        )
    }
}

pub struct App {
    pub(crate) game: crate::revised::Revised<Game>,
    pub(crate) art: Art,
    pub(crate) options: OptionsState,
    pub(crate) default_game: f4x_def::settings::DefaultGame,
    pub(crate) prefs: crate::preferences::Preferences,
    pub(crate) audio: crate::audio::Audio,
    pub(crate) hero_levels: std::collections::HashMap<hecs::Entity, usize>,
    pub(crate) levels_turn: u32,
    pub(crate) last_news: Vec<crate::chancellor::Section>,
    pub(crate) seed: u64,
    pub(crate) seed_fixed: bool,
    pub(crate) seed_chosen: bool,
    pub(crate) issue_dialog: Option<crate::issue_screen::Dialog>,
    pub(crate) plane: Plane,
    pub(crate) cam: Vec2,
    zoom: f32,
    pub(crate) race: f4x_core::rules::RaceId,
    pub(crate) screen: Screen,
    pub(crate) selection: Vec<hecs::Entity>,
    pub(crate) stack_page: usize,
    pub(crate) garrison_row: usize,
    pub(crate) log: Vec<String>,
    pub(crate) choosing: bool,
    pub(crate) greetings: std::collections::VecDeque<PlayerId>,
    pub(crate) greetings_due: Vec<PlayerId>,
    pub(crate) hero_summon_due: Option<(PlayerId, f4x_def::rules::SpellId)>,
    pub(crate) offer_ui: crate::offer_prompt::OfferUi,
    pub(crate) cache: crate::frame_cache::FrameCache,
    borders: crate::city_border::BorderCache,
    pub(crate) turn_events: Option<Vec<Event>>,
    pub(crate) autosave: std::path::PathBuf,
    pub(crate) player_dir: std::path::PathBuf,
    #[cfg(test)]
    pub(crate) test_dir: Option<f4x_def::testdir::TestDir>,
    /// The player at this screen.
    pub(crate) me: PlayerId,
    /// The other humans of a game of several (`hotseat.rs`), and the one the screen waits for.
    pub(crate) chairs: std::collections::BTreeMap<PlayerId, crate::hotseat::Chair>,
    pub(crate) hand_over: Option<PlayerId>,
    /// Whose turn was interrupted by their attack on another human.
    pub(crate) mid_turn: Option<PlayerId>,
    /// Each human names their capital as they first sit down.
    pub(crate) names_capitals: bool,
    /// Runs the turns and holds the computer players.
    pub(crate) master: f4x_master::Master<'static>,
    pub(crate) seating: std::rc::Rc<crate::turn_seats::Seating>,
    pub(crate) book_prefs: crate::spellbook::BookPrefs,
    pub(crate) queued_research: Option<f4x_def::rules::SpellId>,
    pub(crate) help: f4x_def::help::Help,
    pub(crate) event_texts: Vec<crate::event_message::EventText>,
    pub(crate) lang_dirs: Vec<std::path::PathBuf>,
    pub(crate) mod_pool: Vec<std::path::PathBuf>,
    pub(crate) client_dir: std::path::PathBuf,
    pub(crate) lang_dir: std::path::PathBuf,
    pub(crate) cli_mods: Vec<std::path::PathBuf>,
    pub(crate) accepted_mods: Vec<f4x_def::modding::Pair>,
    pub(crate) active_mods: Vec<std::path::PathBuf>,
    pub(crate) sound_on: bool,
    pub(crate) content_dir: std::path::PathBuf,
    pub(crate) audio_dir: std::path::PathBuf,
    pub(crate) mods_root: std::path::PathBuf,
    pub(crate) item_pool_warning: bool,
    pub(crate) end_scenes: std::collections::VecDeque<crate::end_scene::Scene>,
    pub(crate) end_scene_queued: bool,
    pub(crate) build_in: Option<crate::built_popup::BuildIn>,
    pub(crate) targeting: Option<crate::spellbook::Targeting>,
    pub(crate) cast_extra: i32,
    pub(crate) turn_pending: u8,
    pub(crate) units_waited: bool,
    pub(crate) pointer_walk: Option<(crate::pointer::WalkKey, bool)>,
    pub(crate) road_plan: Option<crate::road_plan::RoadPlan>,
    pub(crate) order_target: Option<crate::order_menu::OrderTarget>,
    pub(crate) city_select: Option<crate::city_select::CitySelect>,
    pub(crate) surveyor: bool,
    pub(crate) survey_probe: Option<Position>,
    pub(crate) human_build: Option<f4x_core::wizard::WizardBuild>,
    pub(crate) human_preset: Option<u16>,
    /// What the humans after the first chose for the new game.
    pub(crate) more_humans: Vec<HumanChoice>,
    pub(crate) slides: Vec<crate::map_slide::Slide>,
    pub(crate) item_pool_pending: bool,
    pub(crate) finished_cities:
        std::collections::VecDeque<(hecs::Entity, f4x_core::city::production::ProductionItem)>,
    pub(crate) test_sea: bool,
    pub(crate) pages: crate::page::Pages,
    pub(crate) quit: bool,
    army_cursor: Option<Position>,
    city_cursor: Option<Position>,
    location_pending: Option<bool>,
    edge_scroll: crate::edge_scroll::EdgeScroll,
    pub(crate) game_over_seen: bool,
    pub(crate) menu: crate::menu_screen::MenuState,
    pub(crate) help_ui: crate::help_popup::HelpUi,
    pub(crate) hotkeys: crate::hotkeys::Hotkeys,
    pub(crate) names: crate::names::Names,
    pub(crate) texts: crate::text::Texts,
    pub(crate) console: crate::console_screen::ConsoleUi,
    pub(crate) combat_results: Option<crate::combat_result::CombatResults>,
    pub(crate) battle_site: Option<crate::combat_result::BattleSite>,
    pub(crate) modals: crate::modal::ModalStack,
    pub(crate) under_modal: bool,
}

pub fn fresh_seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |d| d.as_nanos() as u64);
    (nanos ^ (nanos >> 29)).wrapping_mul(0x9E37_79B9_7F4A_7C15) % 1_000_000
}

const DIM: f32 = 0.45;

pub(crate) struct Resign;

impl Modal for Resign {
    fn kind(&self) -> &'static str {
        "resign"
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.resign_prompt_frame(input))
    }
}

pub(crate) struct Ward {
    pub(crate) spell: f4x_def::rules::SpellId,
    pub(crate) city: hecs::Entity,
    pub(crate) resolve: bool,
}

impl Modal for Ward {
    fn kind(&self) -> &'static str {
        "ward"
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.ward_prompt_frame(*self, input))
    }
}

pub(crate) struct NoTarget(pub(crate) f4x_def::rules::SpellId);

impl Modal for NoTarget {
    fn kind(&self) -> &'static str {
        "no_target"
    }
    fn frame(self: Box<Self>, app: &mut App, input: &Input) -> Option<Box<dyn Modal>> {
        keep(app.no_target_frame(*self, input))
    }
}

impl App {
    /// The month (0 is January) and year of a turn.
    pub(crate) fn date(&self, turn: u32) -> (u32, u32) {
        self.game.content().as_loaded().rules.config.date(turn)
    }

    pub(crate) fn date_text(&self, turn: u32) -> String {
        let (month, year) = self.date(turn);
        let args = Args::new()
            .term("month", self.names.word(MONTHS[month as usize]))
            .count("year", year);
        self.text_with("advisor.date", &args)
    }

    pub(crate) fn retort_name(&self, retort: f4x_core::wizard::magic::Retort) -> String {
        self.names
            .retort(self.game.content().rules.retorts.get(retort).num)
            .to_string()
    }

    pub(crate) fn retort_term(
        &self,
        retort: f4x_core::wizard::magic::Retort,
    ) -> f4x_lang::text::Term {
        self.names
            .retort_term(self.game.content().rules.retorts.get(retort).num)
    }

    pub(crate) fn spell_term_of(&self, id: &str) -> f4x_lang::text::Term {
        let spells = &self.game.content().rules.spells;
        spells.defs().iter().find(|d| d.id == id).map_or_else(
            || f4x_lang::text::Term::plain(id),
            |d| self.names.spell_term(d.num),
        )
    }

    pub(crate) fn texts(&self) -> &crate::text::Texts {
        &self.texts
    }

    pub(crate) fn text(&self, key: &str) -> String {
        self.text_with(key, &Args::new())
    }

    pub(crate) fn text_with(&self, key: &str, args: &Args) -> String {
        self.texts.get(key, args)
    }

    pub fn new(
        content: impl Into<std::sync::Arc<Content>>,
        names: crate::names::Names,
        texts: crate::text::Texts,
        art: Art,
        seed: u64,
    ) -> Result<Self, String> {
        let content = content.into();
        let race = Self::first_race(&content);
        let options = OptionsState::from_settings(&content.settings);
        let default_game = f4x_def::settings::DefaultGame::factory(&content.settings);
        let prefs = crate::preferences::Preferences::default();
        let world = Self::new_game(seed, &options, &content, &names.bundle(), &[], race, true)
            .map_err(|e| e.to_string())?;
        let game = Self::played(world);
        let me = Self::player_here(&game);
        let mut app = Self {
            me,
            chairs: Default::default(),
            hand_over: None,
            mid_turn: None,
            names_capitals: false,
            game: crate::revised::Revised::new(game),
            art,
            options,
            default_game,
            prefs,
            audio: crate::audio::Audio::silent(),
            hero_levels: Default::default(),
            levels_turn: u32::MAX,
            last_news: Vec::new(),
            seed,
            seed_fixed: false,
            seed_chosen: false,
            issue_dialog: None,
            plane: Plane::Arcanus,
            cam: Vec2::ZERO,
            zoom: 4.0,
            race,
            screen: Screen::Map,
            selection: Vec::new(),
            stack_page: 0,
            garrison_row: 0,
            log: Vec::new(),
            choosing: false,
            greetings: Default::default(),
            greetings_due: Vec::new(),
            hero_summon_due: None,
            offer_ui: Default::default(),
            cache: Default::default(),
            borders: Default::default(),
            turn_events: None,
            autosave: std::path::PathBuf::from(AUTOSAVE),
            player_dir: std::path::PathBuf::from("."),
            #[cfg(test)]
            test_dir: None,
            master: f4x_master::Master::new(Vec::new()),
            seating: Default::default(),
            book_prefs: Default::default(),
            queued_research: None,
            help: Default::default(),
            event_texts: Vec::new(),
            lang_dirs: Vec::new(),
            mod_pool: Vec::new(),
            client_dir: std::path::PathBuf::from(crate::CLIENT_CONTENT),
            lang_dir: std::path::PathBuf::from(f4x_lang::LANG_CONTENT),
            cli_mods: Vec::new(),
            accepted_mods: Vec::new(),
            active_mods: Vec::new(),
            sound_on: false,
            content_dir: std::path::PathBuf::from(f4x_def::SHIPPED_CONTENT),
            audio_dir: std::path::PathBuf::new(),
            mods_root: std::path::PathBuf::from(crate::mods_screen::FOLDER),
            item_pool_warning: false,
            build_in: None,
            end_scenes: Default::default(),
            end_scene_queued: false,
            targeting: None,
            cast_extra: 0,
            turn_pending: 0,
            units_waited: false,
            pointer_walk: None,
            road_plan: None,
            order_target: None,
            city_select: None,
            surveyor: false,
            survey_probe: None,
            human_build: None,
            human_preset: None,
            more_humans: Vec::new(),
            slides: Vec::new(),
            test_sea: false,
            item_pool_pending: false,
            finished_cities: std::collections::VecDeque::new(),
            pages: Default::default(),
            quit: false,
            army_cursor: None,
            city_cursor: None,
            location_pending: None,
            edge_scroll: Default::default(),
            game_over_seen: false,
            menu: Default::default(),
            help_ui: Default::default(),
            hotkeys: Default::default(),
            names,
            texts,
            console: crate::console_screen::ConsoleUi::new(me),
            combat_results: None,
            battle_site: None,
            modals: Default::default(),
            under_modal: false,
        };
        app.start_game();
        Ok(app)
    }

    pub(crate) fn played((world, rng): (World, GameRng)) -> Game {
        let mut game = Game::new(world, rng);
        game.set_undo(true);
        game.set_battle_brain(Some(f4x_ai::battle::brain()));
        game
    }

    /// Who sits at this screen: the human whose turn it is, else the first one, or the first player where the game
    /// has none.
    fn player_here(game: &Game) -> PlayerId {
        (game.waiting_attack().map(|a| a.defender))
            .or_else(|| game.turn())
            .filter(|&p| game.is_human(p))
            .or_else(|| game.human())
            .or_else(|| game.turn_players().first().copied())
            .unwrap_or(f4x_core::player::MONSTERS)
    }

    /// Takes up another game in place of this one, and the place of its human.
    pub(crate) fn sit_at(&mut self, game: Game) {
        let me = Self::player_here(&game);
        if me != self.me {
            self.console = crate::console_screen::ConsoleUi::new(me);
        }
        self.me = me;
        self.game = crate::revised::Revised::new(game);
        self.names_capitals = false;
        self.place_chairs();
    }

    pub(crate) fn first_race(content: &Content) -> f4x_core::rules::RaceId {
        f4x_core::rules::RaceId::new(content.rules.races.defs().first().map_or(0, |r| r.num))
    }

    pub(crate) fn new_game(
        seed: u64,
        options: &OptionsState,
        content: &std::sync::Arc<Content>,
        names: &f4x_def::names::NameBundle,
        humans: &[HumanChoice],
        race: f4x_core::rules::RaceId,
        random_events: bool,
    ) -> Result<(World, GameRng), f4x_newgame::error::NewGameError> {
        let content = content.loaded.as_ref().unwrap_or(content);
        let first = humans.first();
        let spec = NewGame {
            seed,
            preset: first.filter(|h| h.build.preset).and_then(|h| h.preset),
            build: first.map(|h| h.build.clone()),
            race: Some(race.num()),
            more_humans: humans.iter().skip(1).cloned().collect(),
            settings: {
                let mut s = options.settings(&content.settings);
                s.events.random_events &= random_events;
                s
            },
            names: names.clone(),
            ..NewGame::default()
        };
        setup::new_game(content, &spec)
    }

    fn start_game(&mut self) {
        self.seat_players(&Vec::new());
        let fortress = self
            .game
            .economy()
            .cities()
            .into_iter()
            .find(|(_, c, _)| c.owner == self.me)
            .map(|(_, _, pos)| pos);
        if let Some(pos) = fortress {
            self.center_on(pos);
        }
    }

    pub(crate) fn feeling(&self, with: PlayerId) -> i32 {
        self.master.feeling(&self.game, with, self.me).unwrap_or(0)
    }

    pub(crate) fn answer_proposals(&mut self, player: PlayerId) -> Vec<Event> {
        let mut events = Vec::new();
        self.master.ask(&mut self.game, player, &mut events);
        events
    }

    pub(crate) fn answer_resales(&mut self) -> Vec<Event> {
        self.master.answer_resales(&mut self.game)
    }

    pub(crate) fn center_on(&mut self, pos: Position) {
        self.plane = pos.plane;
        let (cols, rows) = self.visible_tiles();
        self.cam = vec2(pos.x as f32 - cols / 2.0, pos.y as f32 - rows / 2.0);
        self.clamp_camera();
    }

    pub(crate) fn banner_color(&self, owner: u8) -> Color {
        let banner = self
            .game
            .wizard(PlayerId(owner))
            .map_or(f4x_core::player::NEUTRAL_BANNER, |w| w.banner());
        self.art.banner_color(banner)
    }

    pub(crate) fn banner_index(&self, owner: u8) -> u8 {
        self.game
            .wizard(PlayerId(owner))
            .map_or(f4x_core::player::NEUTRAL_BANNER, |w| w.banner())
    }

    fn next_city_name(&self) -> String {
        let capital = self.game.wizard(self.me).and_then(|w| w.capital_race());
        let races = &self.game.content().rules.races;
        let race = races.get(capital.unwrap_or(self.race));
        let used = self.game.economy().cities().len();
        self.game.names().city(race.num, &race.id, used)
    }

    pub(crate) fn note(&mut self, events: Vec<Event>) -> bool {
        self.master.tell(&self.game, &events);
        self.note_shown(events)
    }

    pub(crate) fn note_shown(&mut self, events: Vec<Event>) -> bool {
        let mut founded = false;
        let mut dispelled = 0;
        for event in events {
            self.start_slide(&event);
            if let Event::SpellCast { player, spell } = &event {
                if *player == self.me || self.prefs.get(crate::preferences::Pref::EnemySpells) {
                    let num = self.game.content().rules.spells.get(*spell).num;
                    let key = self.audio.table.spells.get(&num).cloned();
                    self.audio.effect(key);
                }
            }
            if let Event::PlaneShifted {
                player,
                from,
                to,
                units,
            } = &event
            {
                self.announce_plane_shift(*player, *from, *to, units.clone());
            }
            if let Event::SpellCastAt { player, spell, at } = &event {
                self.announce_city_spell(*player, *spell, *at);
                self.announce_square_spell(*player, *spell, *at);
            }
            if let Event::SpellCastOnWizard {
                player,
                spell,
                victim,
            } = &event
            {
                self.announce_wizard_spell(*player, *spell, *victim);
            }
            match &event {
                Event::WizardBanished { player, by } => {
                    self.queue_conquest_scene(*player, Some(*by), true)
                }
                Event::WizardDefeated { player } => {
                    let by = self.game.player(*player).and_then(|p| p.defeated_by());
                    self.queue_conquest_scene(*player, by, false);
                }
                _ => {}
            }
            let line = match event {
                Event::EnchantmentDispelled {
                    victim,
                    spell,
                    site,
                } => {
                    if victim == self.me {
                        self.announce_dispelled(spell, site, &mut dispelled);
                    }
                    None
                }
                Event::CityFounded { city, .. } => {
                    founded = true;
                    Some(self.text_with(
                        "log.founded",
                        &Args::new().text("city", self.city_name(city)),
                    ))
                }
                Event::Rejected(why) => Some(self.text(why.key())),
                Event::OrderOver {
                    player, at, why, ..
                } if player == self.me => Some(
                    self.text_with(
                        "log.order_over",
                        &Args::new()
                            .count("x", at.x)
                            .count("y", at.y)
                            .text("reason", self.text(why.key())),
                    ),
                ),
                Event::OrderFailed {
                    player, at, why, ..
                } if player == self.me => Some(
                    self.text_with(
                        "log.order_failed",
                        &Args::new()
                            .count("x", at.x)
                            .count("y", at.y)
                            .text("reason", self.text(why.key())),
                    ),
                ),
                Event::ItemMade { player, .. } => {
                    self.item_pool_pending |= player == self.me;
                    None
                }
                Event::ItemsAwarded {
                    player,
                    items,
                    lost,
                } => {
                    if player == self.me {
                        self.item_pool_pending = true;
                        self.item_pool_warning = true;
                    }
                    let args = Args::new().list("items", items).count("lost", lost);
                    Some(self.text_with("log.items_awarded", &args))
                }
                Event::RandomEvent(notice) => {
                    if notice.kind == f4x_core::world_event::EventKind::Gift
                        && notice.voice == f4x_core::world_event::Voice::Started
                    {
                        self.item_pool_pending = true;
                    }
                    let gift = self.gift_name(&notice);
                    let line = crate::event_message::compose(
                        &self.event_texts,
                        &self.texts,
                        &self.names,
                        &notice,
                        &gift,
                    );
                    self.modals.enqueue(crate::event_popup::EventBox(notice));
                    line
                }
                Event::ProductionCompleted { city, item } => {
                    self.note_finished(city, item);
                    let args = Args::new()
                        .text("city", self.city_name(city))
                        .term("item", self.item_term(item));
                    Some(self.text_with("log.production_complete", &args))
                }
                Event::ProductionBlocked { city, item } => {
                    let args = Args::new()
                        .text("city", self.city_name(city))
                        .term("item", self.item_term(item));
                    Some(self.text_with("log.production_blocked", &args))
                }
                Event::QueueDropped { city, item } => {
                    let args = Args::new()
                        .text("city", self.city_name(city))
                        .term("item", self.item_term(item));
                    Some(self.text_with("log.queue_dropped", &args))
                }
                Event::ProductionImpossible { city, item } => {
                    let args = Args::new()
                        .text("city", self.city_name(city))
                        .term("item", self.item_term(item));
                    Some(self.text_with("log.production_impossible", &args))
                }
                Event::ChaosRiftStrikes {
                    city,
                    units_lost,
                    building,
                } => {
                    let building = building.map(|b| {
                        self.names
                            .building_term(self.game.content().rules.buildings.get(b).num)
                    });
                    let args = Args::new()
                        .text("city", self.city_name(city))
                        .count("units", units_lost)
                        .term("building", building.clone().unwrap_or_default());
                    Some(self.text_with(
                        match (units_lost > 0, building.is_some()) {
                            (false, false) => "log.rift",
                            (true, false) => "log.rift_units",
                            (false, true) => "log.rift_building",
                            (true, true) => "log.rift_units_building",
                        },
                        &args,
                    ))
                }
                Event::CityGrew { city, figures } => {
                    let args = Args::new()
                        .text("city", self.city_name(city))
                        .count("figures", figures);
                    Some(self.text_with("log.city_grew", &args))
                }
                Event::CityShrank { city, figures } => {
                    let args = Args::new()
                        .text("city", self.city_name(city))
                        .count("figures", figures);
                    Some(self.text_with("log.city_shrank", &args))
                }
                Event::UnitsDisbanded { units, .. } => {
                    Some(self.text_with("log.units_disbanded", &Args::new().count("n", units)))
                }
                Event::AttackRequested {
                    attackers,
                    defenders,
                    ..
                } => {
                    if attackers
                        .first()
                        .is_some_and(|&u| self.game.units().unit_owner(u) == Some(self.me))
                    {
                        self.modals.open(crate::attack_prompt::AttackAsk::new(
                            crate::attack_prompt::PendingAttack {
                                attackers,
                                defenders,
                                defending: false,
                            },
                        ));
                    }
                    None
                }
                Event::SiteEncounter { units, to, .. } => {
                    if units
                        .first()
                        .is_some_and(|&u| self.game.units().unit_owner(u) == Some(self.me))
                    {
                        self.site_encounter(units, to);
                    }
                    None
                }
                Event::SiteCleared {
                    player,
                    site,
                    guarded,
                    loot,
                    ..
                } => {
                    if player == self.me {
                        self.site_cleared(site, guarded, &loot);
                    }
                    Some(self.loot_line(&loot))
                }
                Event::CityLooted {
                    city,
                    gold,
                    citizens_lost,
                    buildings_lost,
                    ..
                } => {
                    let mine = self.game.economy().city_owner(city) == Some(self.me);
                    let args = Args::new()
                        .text("city", self.city_name(city))
                        .count("gold", gold)
                        .count("citizens", citizens_lost)
                        .count("buildings", buildings_lost.len());
                    Some(self.text_with(
                        if mine {
                            "log.city_looted_yours"
                        } else {
                            "log.city_looted"
                        },
                        &args,
                    ))
                }
                Event::BattleStarted {
                    attacker,
                    defender,
                    site,
                } => {
                    self.note_battle_start(attacker, defender, site);
                    None
                }
                Event::CityRazed { gold, .. } => {
                    Some(self.text_with("log.city_razed", &Args::new().count("gold", gold)))
                }
                Event::CityDestroyed { .. } => Some(self.text("log.city_destroyed")),
                Event::RaidersRaised { city, count, .. } => {
                    let seen = self
                        .game
                        .economy()
                        .cities()
                        .into_iter()
                        .find(|(e, ..)| *e == city)
                        .is_some_and(|(.., p)| self.game.is_explored(self.me, p));
                    seen.then(|| {
                        let args = Args::new()
                            .text("city", self.city_name(city))
                            .count("n", count);
                        self.text_with("log.raiders", &args)
                    })
                }
                Event::SeaRaidLanded { at, count, .. } => self
                    .game
                    .is_explored(self.me, at)
                    .then(|| self.text_with("log.sea_raid", &Args::new().count("n", count))),
                Event::MonstersSettled { pos, site, count }
                | Event::MonstersRaided { pos, site, count } => {
                    self.game.is_explored(self.me, pos).then(|| {
                        let name = self.game.content().features.try_get(site).map_or_else(
                            || f4x_lang::text::Term::plain(site.num().to_string()),
                            |def| self.names.feature_term(def.num),
                        );
                        let args = Args::new().term("site", name).count("n", count);
                        let key = if matches!(event, Event::MonstersRaided { .. }) {
                            "log.monsters_raided"
                        } else {
                            "log.monsters_settled"
                        };
                        self.text_with(key, &args)
                    })
                }
                Event::CityRampaged {
                    name,
                    owner,
                    ruined,
                    ..
                } => {
                    let key = match (owner == self.me, ruined) {
                        (true, true) => "log.city_ruined_yours",
                        (true, false) => "log.city_rampaged_yours",
                        (false, true) => "log.city_ruined",
                        (false, false) => "log.city_rampaged",
                    };
                    Some(self.text_with(key, &Args::new().text("city", name)))
                }
                Event::WizardBanished { player, .. } if player == self.me => {
                    self.modals.open(Resign);
                    Some(self.text("log.banished_you"))
                }
                Event::WizardBanished { .. } => Some(self.text("log.banished_rival")),
                Event::WizardReturned { player, .. } if player == self.me => {
                    Some(self.text("log.returned"))
                }
                Event::WizardDefeated { player } => {
                    let args = self.wizard_arg(Args::new(), "wizard", player);
                    Some(self.text_with("log.wizard_defeated", &args))
                }
                Event::ConquestSpells { winner, spells, .. } => {
                    if winner == self.me {
                        self.announce_conquest_spells(&spells);
                    }
                    None
                }
                Event::ConquestBook {
                    winner,
                    loser,
                    realm,
                    retort,
                } if winner == self.me || loser == self.me => {
                    let other = if winner == self.me { loser } else { winner };
                    if winner == self.me {
                        self.announce_prize(realm, retort);
                    }
                    let args = self.wizard_arg(Args::new(), "wizard", other);
                    match (realm, retort) {
                        (Some(r), _) => {
                            let args = args.term("realm", self.names.realm_term(r));
                            let key = if winner == self.me {
                                "log.book_taken"
                            } else {
                                "log.book_lost"
                            };
                            Some(self.text_with(key, &args))
                        }
                        (_, Some(r)) if winner == self.me => {
                            let args = args.term("retort", self.names.retort_term(r.num()));
                            Some(self.text_with("log.retort_from_wizard", &args))
                        }
                        _ => None,
                    }
                }
                Event::FortressMoved { .. } => Some(self.text("log.fortress_moved")),
                Event::UnitsLostFleeing { player, units } if player == self.me => {
                    self.announce_fled_losses(units);
                    Some(self.text_with("battle.fled_losses", &Args::new().count("n", units)))
                }
                Event::UnitsDrowned { units, .. } => {
                    Some(self.text_with("log.units_drowned", &Args::new().count("n", units)))
                }
                Event::ShipStranded { units, .. } => {
                    Some(self.text_with("log.ship_stranded", &Args::new().count("n", units)))
                }
                Event::RoadBuilt { .. } => Some(self.text("log.road_built")),
                Event::RoadsEnchanted { .. } => Some(self.text("log.roads_enchanted")),
                Event::VolcanoRaised { .. } => Some(self.text("log.volcano_raised")),
                Event::NodeMelded { .. } => Some(self.text("log.node_melded")),
                Event::MeldFailed { .. } => Some(self.text("log.meld_failed")),
                Event::BuildingsCollapsed { count, .. } => {
                    Some(self.text_with("log.buildings_collapsed", &Args::new().count("n", count)))
                }
                Event::TerrainChanged { .. } => Some(self.text("log.terrain_changed")),
                Event::SummoningCircleMoved { .. } => Some(self.text("log.circle_moved")),
                Event::SpellLearned { player, spell } => {
                    if player == self.me {
                        self.modals.enqueue(crate::learn_spell::Learned::new(spell));
                    }
                    Some(self.text_with("log.learned", &self.spell_arg(Args::new(), spell)))
                }
                Event::Diplomacy(d) => self.diplomacy_line(d),
                Event::TurnStarted { .. } => {
                    let due = std::mem::take(&mut self.greetings_due);
                    self.greetings.extend(due);
                    None
                }
                Event::SpellCast { player, spell } => {
                    self.announce_global_cast(player, spell);
                    self.announce_summon(player, spell);
                    Some(self.text_with("log.cast", &self.spell_arg(Args::new(), spell)))
                }
                Event::SpellFizzled { spell, city, .. } => {
                    let args = self
                        .spell_arg(Args::new(), spell)
                        .text("city", self.city_name(city));
                    Some(self.text_with("log.fizzled_nightshade", &args))
                }
                Event::SpellSuppressed {
                    spell,
                    by,
                    player,
                    counter,
                } => {
                    let counter_spell = self.spell_term_of(
                        match self.game.content().rules.spells.get(counter).id.as_str() {
                            "life_force" => "life_force",
                            "tranquility" => "tranquility",
                            _ => "suppress_magic",
                        },
                    );
                    self.announce_fizzle(player, by, spell, counter_spell.clone());
                    let args = self.wizard_arg(self.spell_arg(Args::new(), spell), "wizard", by);
                    let args = args.term("counter", counter_spell);
                    Some(self.text_with("log.suppressed", &args))
                }
                Event::SpellFailed {
                    spell,
                    reason,
                    refunded,
                    ..
                } => {
                    let args = self
                        .spell_arg(Args::new(), spell)
                        .text("reason", self.text(reason.key()))
                        .count("mana", refunded as u32);
                    Some(self.text_with("log.spell_failed", &args))
                }
                Event::PowerDrained { victim, amount, .. } => {
                    let args = self
                        .wizard_arg(Args::new(), "wizard", victim)
                        .text("amount", self.texts.half_amount(amount));
                    Some(self.text_with("log.power_drained", &args))
                }
                Event::SkillDestroyed { victim, amount, .. } => {
                    let args = self
                        .wizard_arg(Args::new(), "wizard", victim)
                        .count("amount", amount);
                    Some(self.text_with("log.skill_destroyed", &args))
                }
                Event::UnitsSlain { spell, count, .. } => {
                    let args = self.spell_arg(Args::new(), spell).count("n", count);
                    Some(self.text_with("log.units_slain", &args))
                }
                Event::UnitLost {
                    player,
                    unit,
                    cause: f4x_core::world::LossCause::Crowded,
                } if player == self.me => {
                    let units = &self.game.content().rules.units;
                    let args = Args::new().term("unit", self.names.unit_term(units.get(unit).num));
                    Some(self.text_with("log.unit_crowded_out", &args))
                }
                Event::UnitTransformed { from, to, .. } => {
                    let units = &self.game.content().rules.units;
                    let args = Args::new()
                        .term("from", self.names.unit_term(units.get(from).num))
                        .term("to", self.names.unit_term(units.get(to).num));
                    Some(self.text_with("log.unit_transformed", &args))
                }
                Event::EarthquakeStruck {
                    units_lost,
                    buildings_lost,
                    ..
                } => {
                    let args = Args::new()
                        .count("units", units_lost)
                        .count("buildings", buildings_lost);
                    Some(self.text_with("log.earthquake", &args))
                }
                Event::MasteryStarted { caster } => {
                    self.modals
                        .enqueue(crate::bigbook::MasteryNotice::new(caster));
                    let args = self.wizard_arg(Args::new(), "wizard", caster);
                    Some(self.text_with("log.mastery_started", &args))
                }
                Event::FinalWarStarted => {
                    self.modals.enqueue(crate::final_war_notice::FinalWarNotice);
                    Some(self.text("diplomacy.final_war"))
                }
                Event::StasisEnded { unit } => {
                    let stasis = UnitEffect::Stasis.spell_in(&self.game.content().rules);
                    if let Some(spell) = stasis {
                        if self.game.units().unit_owner(unit) == Some(self.me) {
                            self.announce_dispelled(
                                spell,
                                f4x_core::world::DispelSite::Unit,
                                &mut dispelled,
                            );
                        }
                    }
                    Some(self.text("log.stasis_ended"))
                }
                Event::UnitMutated { .. } => Some(self.text("log.unit_mutated")),
                Event::WorldSpellStruck {
                    spell,
                    victim,
                    units_lost,
                    buildings_lost,
                    population_lost,
                } => {
                    if let Some(victim) = victim {
                        if self.game.content().rules.spells.get(spell).id == "natures_wrath" {
                            self.announce_wrath(victim);
                        }
                    }
                    let args = self
                        .spell_arg(Args::new(), spell)
                        .count("units", units_lost)
                        .count("citizens", population_lost)
                        .count("buildings", buildings_lost);
                    Some(self.text_with("log.world_spell_struck", &args))
                }
                Event::SpellBlasted {
                    spell,
                    victim,
                    mana,
                    player,
                } => {
                    self.announce_fizzle(victim, player, spell, self.spell_term_of("spell_blast"));
                    let args = self
                        .wizard_arg(self.spell_arg(Args::new(), spell), "wizard", victim)
                        .count("mana", mana);
                    Some(self.text_with("log.spell_blasted", &args))
                }
                Event::GlobalSpellRemoved {
                    victim,
                    spell,
                    player,
                } => {
                    self.announce_fizzle(victim, player, spell, self.spell_term_of("disjunction"));
                    let args =
                        self.wizard_arg(self.spell_arg(Args::new(), spell), "wizard", victim);
                    Some(self.text_with("log.global_removed", &args))
                }
                Event::GlobalSpellTaken { victim, spell, .. } => {
                    let args =
                        self.wizard_arg(self.spell_arg(Args::new(), spell), "wizard", victim);
                    Some(self.text_with("log.global_taken", &args))
                }
                Event::DispelFailed { spell, .. } => {
                    Some(self.text_with("log.dispel_failed", &self.spell_arg(Args::new(), spell)))
                }
                Event::Dispelled { removed, .. } => {
                    Some(self.text_with("log.dispelled", &Args::new().count("n", removed)))
                }
                Event::NoTargetForCast { player, spell } => {
                    if player == self.me {
                        self.modals.open(NoTarget(spell));
                    }
                    None
                }
                Event::SpellReady { player, spell } => {
                    if player == self.me {
                        self.aim_paid_spell(spell);
                    }
                    Some(self.text_with("log.spell_ready", &self.spell_arg(Args::new(), spell)))
                }
                Event::HeroSummoned { player, kind } => {
                    self.announce_hero_summon(player, kind);
                    None
                }
                Event::HeroJoined { player, kind, .. } => {
                    self.announce_hero_summon(player, kind);
                    let hero = self.game.units().hero_for(player, kind);
                    let args = match hero.and_then(|h| self.game.units().hero_name(h)) {
                        Some(name) => Args::new().named(
                            "hero",
                            name,
                            hero.map_or_else(Default::default, |h| {
                                self.game.units().hero_gender(h)
                            }),
                        ),
                        None => Args::new().text("hero", self.text("log.a_hero")),
                    };
                    Some(self.text_with("log.hero_joined", &args))
                }
                Event::HeroSpellFailed { spell, .. } => Some({
                    self.hero_summon_due = None;
                    self.text_with("log.hero_spell_failed", &self.spell_arg(Args::new(), spell))
                }),
                Event::SpellHasNoEffectYet { spell } => {
                    Some(self.text_with("log.no_effect_yet", &self.spell_arg(Args::new(), spell)))
                }
                Event::EnchantmentLapsed { spell, .. } => {
                    Some(self.text_with("log.lapsed", &self.spell_arg(Args::new(), spell)))
                }
                _ => None,
            };
            if let Some(line) = line {
                self.log.push(line);
            }
        }
        if self.log.len() > 40 {
            self.log.drain(..self.log.len() - 40);
        }
        founded
    }

    pub(crate) fn wizard_arg(&self, args: Args, name: &'static str, player: PlayerId) -> Args {
        match (self.game.wizard(player), self.player_name(player)) {
            (Some(w), _) => args.named(name, w.name(), w.gender()),
            (None, Some(neutral)) => args.text(name, neutral),
            (None, None) => args.text(name, self.text("log.a_rival")),
        }
    }

    pub(crate) fn spell_arg(&self, args: Args, spell: f4x_def::rules::SpellId) -> Args {
        args.term(
            "spell",
            self.names
                .spell_term(self.game.content().rules.spells.get(spell).num),
        )
    }

    fn loot_line(&self, loot: &f4x_core::feature::lair::Loot) -> String {
        let none = Args::new();
        let mut parts = Vec::new();
        if loot.gold > 0 {
            parts.push(self.text_with("log.loot_gold", &Args::new().count("n", loot.gold)));
        }
        if loot.mana > 0 {
            parts.push(self.text_with("log.loot_mana", &Args::new().count("n", loot.mana)));
        }
        if !loot.items.is_empty() {
            parts.push(self.text_with("log.loot_items", &Args::new().count("n", loot.items.len())));
        }
        if loot.prisoner {
            parts.push(self.text_with("log.loot_prisoner", &none));
        }
        if loot.spell.is_some() {
            parts.push(self.text_with("log.loot_spell", &none));
        }
        for book in &loot.books {
            let realm = self.names.realm_term(*book);
            parts.push(self.text_with("log.loot_book", &Args::new().term("realm", realm)));
        }
        for _ in &loot.retorts {
            parts.push(self.text_with("log.loot_retort", &none));
        }
        if parts.is_empty() {
            self.text_with("log.site_cleared_empty", &none)
        } else {
            self.text_with("log.site_cleared", &Args::new().list("things", parts))
        }
    }

    pub(crate) fn realm_alias(&self, realm: Realm) -> String {
        realm.alias().to_string()
    }

    pub(crate) fn city_name(&self, city: hecs::Entity) -> String {
        self.game.city_name(city).unwrap_or_else(|| "?".to_string())
    }

    pub(crate) fn gift_name(&self, notice: &f4x_core::world_event::EventNotice) -> String {
        notice
            .item
            .as_ref()
            .map_or_else(String::new, |i| self.names.item_name(i, &self.texts))
    }

    pub(crate) fn item_name(&self, item: f4x_core::city::production::ProductionItem) -> String {
        self.item_term(item).text
    }

    pub(crate) fn item_short_name(
        &self,
        item: f4x_core::city::production::ProductionItem,
    ) -> String {
        self.item_term(item).short().to_string()
    }

    pub(crate) fn item_term(
        &self,
        item: f4x_core::city::production::ProductionItem,
    ) -> f4x_lang::text::Term {
        use f4x_core::city::production::ProductionItem::*;
        let rules = &self.game.content().rules;
        match item {
            Building(b) => self.names.building_term(rules.buildings.get(b).num),
            Unit(u) => self.names.unit_term(rules.units.get(u).num),
            TradeGoods => f4x_lang::text::Term {
                plural: true,
                ..f4x_lang::text::Term::plain(self.text("city.trade_goods"))
            },
            Housing => f4x_lang::text::Term::plain(self.text("city.housing")),
        }
    }

    pub(crate) fn open_city_or_outpost(&mut self, city: hecs::Entity) {
        let outpost = self
            .game
            .economy()
            .city_economy(city)
            .is_some_and(|e| e.figures == 0);
        if outpost {
            self.open_outpost(city, false);
        } else {
            self.open_city_screen(city);
        }
    }

    pub fn open_first_city(&mut self) {
        if let Some((city, _)) = self.first_own_city() {
            self.open_city_screen(city);
        }
    }

    pub(crate) fn first_own_city(&self) -> Option<(hecs::Entity, Position)> {
        let cities = self.game.economy().cities();
        let own = cities.into_iter().find(|(_, c, _)| c.owner == self.me);
        own.map(|(city, _, at)| (city, at))
    }

    pub fn save_to(&mut self, path: &Path) {
        match f4x_master::save_game(path, &self.game, self.master.plans()) {
            Ok(()) => {
                let args = Args::new()
                    .count("turn", self.game.round())
                    .text("path", path.display().to_string());
                self.log.push(self.text_with("log.saved", &args));
            }
            Err(e) => {
                let args = Args::new().text("why", e.to_string());
                self.log.push(self.text_with("log.save_failed", &args));
            }
        }
    }

    pub fn load_from(&mut self, path: &Path) -> Result<(), String> {
        self.load_checked(path, f4x_core::world::save::ContentCheck::Strict)
    }

    pub(crate) fn load_checked(
        &mut self,
        path: &Path,
        check: f4x_core::world::save::ContentCheck,
    ) -> Result<(), String> {
        let content = self.game.content().clone();
        self.load_with_content(path, content, check, true)
    }

    pub(crate) fn load_with_saved_mods(&mut self, path: &Path) -> Result<(), String> {
        let wanted = f4x_master::saved_mods(path).map_err(|e| e.to_string())?;
        let dirs: Vec<std::path::PathBuf> = wanted
            .iter()
            .filter_map(|r| {
                self.mod_pool
                    .iter()
                    .find(|d| d.file_name().and_then(|n| n.to_str()) == Some(r.id.as_str()))
            })
            .cloned()
            .collect();
        let ids: Vec<String> = wanted.iter().map(|r| r.id.clone()).collect();
        self.accepted_mods.extend(f4x_def::modding::pairs(&ids));
        let before = self.active_mods.clone();
        self.apply_mods(dirs)?;
        let content = self.game.content().clone();
        let loaded = self.load_with_content(
            path,
            content,
            f4x_core::world::save::ContentCheck::Strict,
            false,
        );
        if loaded.is_err() && before != self.active_mods {
            if let Err(e) = self.apply_mods(before) {
                eprintln!("could not go back to the mods that were on: {e}");
            }
        }
        loaded
    }

    fn load_with_content(
        &mut self,
        path: &Path,
        content: std::sync::Arc<Content>,
        check: f4x_core::world::save::ContentCheck,
        offer: bool,
    ) -> Result<(), String> {
        use f4x_core::world::save::{LoadError, SaveError};
        let loaded = f4x_def::settings::with_fallback(self.default_game.settings, || {
            f4x_master::load_game(path, content, check)
        });
        let loaded = match loaded {
            Ok(l) => l,
            Err(SaveError::Load(LoadError::Content(e))) => {
                self.issue_dialog = Some(crate::issue_screen::Dialog::refused_load(
                    &e.issues,
                    &self.texts,
                    path,
                    offer,
                ));
                return Err(e.to_string());
            }
            Err(e) => return Err(e.to_string()),
        };
        let (game, plans) = (loaded.game, loaded.plans);
        let (integrity, notes) = (loaded.integrity, loaded.notes);
        if !notes.is_empty() {
            self.issue_dialog = Some(crate::issue_screen::Dialog::notes(&notes, &self.texts));
        }
        self.install_game(game, &plans);
        let args = Args::new()
            .count("turn", self.game.round())
            .text("path", path.display().to_string());
        self.log.push(self.text_with("log.loaded", &args));
        if integrity != f4x_core::world::save::Integrity::Intact {
            self.log.push(self.text("log.save_edited"));
        }
        if self.master.state().phase != f4x_master::Phase::Acting(self.me) {
            self.mid_turn = self.master.active_player();
            self.turn_events = Some(Vec::new());
            self.resume_turn();
        }
        Ok(())
    }

    /// Goes on with this game in place of the one played, with AIs that recall their plans.
    pub(crate) fn install_game(&mut self, mut game: f4x_master::Game, plans: &f4x_master::Plans) {
        game.set_undo(true);
        game.set_battle_brain(Some(f4x_ai::battle::brain()));
        self.sit_at(game);
        if let Some(r) = self.game.wizard(self.me).and_then(|w| w.capital_race()) {
            self.race = r;
        }
        self.game.world_mut().set_names(self.names.bundle());
        self.game.world_mut().ensure_human(self.me);
        self.seat_players(plans);
        self.close_page(&Screen::Battle);
        self.game_over_seen = false;
        self.end_scenes.clear();
        self.end_scene_queued = false;
        self.screen = Screen::Map;
        self.choosing = false;
        self.selection.clear();
        let home = self
            .game
            .economy()
            .cities()
            .into_iter()
            .find(|(_, c, _)| c.owner == self.me)
            .map(|(_, _, p)| p);
        if let Some(pos) = home {
            self.center_on(pos);
        }
    }

    fn undo_last(&mut self) {
        let serials: Vec<_> = self
            .selection
            .iter()
            .map(|&u| self.game.units().serial_of(u))
            .collect();
        match self.game.undo() {
            Ok(label) => {
                self.selection = serials
                    .into_iter()
                    .filter_map(|s| self.game.units().entity_of_serial(s))
                    .collect();
                self.targeting = None;
                self.log
                    .push(self.text_with("log.undid", &Args::new().text("what", label)));
            }
            Err(_) => self.log.push(self.text("log.nothing_to_undo")),
        }
    }

    pub(crate) fn seats(&self) -> Vec<f4x_master::PlayerSeat<'static>> {
        let mut humans = self.game.humans();
        if humans.is_empty() {
            humans.push(self.me);
        }
        let mut seats: Vec<_> = (humans.into_iter())
            .map(|human| {
                let seating = self.seating.clone();
                let seat = crate::turn_seats::HumanSeat { seating };
                f4x_master::PlayerSeat::new(human, Box::new(seat))
            })
            .collect();
        seats.extend(f4x_ai::computer_seats(&self.game));
        seats
    }

    /// A new master for the game, which goes on where the game is in its round.
    fn seat_players(&mut self, plans: &f4x_master::Plans) {
        use f4x_master::{Master, Phase, State};
        self.turn_events = None;
        self.mid_turn = None;
        self.seating = Default::default();
        let seats = self.seats();
        let human = State {
            phase: Phase::Acting(self.me),
        };
        let seated = |p: PlayerId| seats.iter().any(|s| s.player() == p);
        let state = self
            .game
            .phase()
            .map(|phase| State { phase })
            .filter(|state| match state.phase {
                Phase::TurnStart(p) | Phase::Acting(p) | Phase::TurnEnd(p) => seated(p),
                Phase::Over => false,
                _ => true,
            })
            .unwrap_or(human);
        self.master = Master::resume(seats, state).checkpoints();
        self.master.recall(plans);
    }

    pub(crate) fn end_turn(&mut self) {
        if self.turn_events.is_some() {
            return;
        }
        let t = self.cache.budget(&self.game, self.me);
        if t.food_surplus < t.food_upkeep {
            self.game
                .apply(self.me, Command::BalanceFarmers { player: self.me });
        }
        // They saw what happened on their own turn.
        self.game.take_mail(self.me);
        self.seating.human_done.set(true);
        self.turn_events = Some(Vec::new());
        self.resume_turn();
    }

    pub(crate) fn resume_turn(&mut self) {
        if self.modals.has(crate::modal::kind::ATTACK) || self.game.in_battle() {
            return;
        }
        if !self.seating.absent.get() && self.ask_defence() {
            return;
        }
        let Some(mut events) = self.turn_events.take() else {
            return;
        };
        let undo = self.game.undo_enabled();
        self.game.set_undo(false);
        let progress = self.run_master();
        events.extend(progress.events);
        if let f4x_master::Stopped::Waiting(other) = progress.stopped {
            if other != self.me && self.is_hotseat() {
                self.game.set_undo(undo);
                self.turn_events = Some(Vec::new());
                self.hand_over(other);
                return;
            }
        }
        let waits = matches!(progress.stopped, f4x_master::Stopped::Waiting(_));
        let own_turn = self.master.state().phase == f4x_master::Phase::Acting(self.me);
        if waits && own_turn && self.mid_turn.take() == Some(self.me) {
            self.game.set_undo(undo);
            self.back_to_turn();
            return;
        }
        let helped = if waits && own_turn {
            self.check_unit_tasks()
        } else {
            Vec::new()
        };
        self.game.set_undo(undo);
        self.master.tell(&self.game, &helped);
        let told = helped.len();
        events.extend(helped);
        if waits && !own_turn {
            self.turn_events = Some(events);
            self.ask_defence();
            return;
        }
        let events: Vec<Event> = if self.is_hotseat() {
            let helped = events.split_off(events.len() - told);
            let mut news = self.news_of_others();
            news.extend(helped);
            news
        } else {
            events
        };
        let events: Vec<Event> = events
            .into_iter()
            .filter(|e| self.concerns_human(e))
            .collect();
        let turn = self.game.round();
        let news = self.collect_report(&events);
        self.last_news = news.clone();
        self.note_shown(events);
        self.open_chancellor(news);
        self.log
            .push(self.text_with("log.turn", &Args::new().count("turn", turn)));
    }

    fn run_master(&mut self) -> f4x_master::Progress {
        let mut events = Vec::new();
        let mut autosave_failed: Option<String> = None;
        let stopped = loop {
            let progress = self
                .master
                .run(&mut self.game, f4x_master::Until::Rounds(2));
            events.extend(progress.events);
            if progress.stopped != f4x_master::Stopped::RoundStart {
                break progress.stopped;
            }
            if let Err(e) = f4x_master::save_game(&self.autosave, &self.game, self.master.plans()) {
                autosave_failed = Some(e.to_string());
            }
        };
        if let Some(why) = autosave_failed {
            let args = Args::new().text("why", why);
            self.log.push(self.text_with("log.save_failed", &args));
        }
        f4x_master::Progress { events, stopped }
    }

    pub(crate) fn next_defence(&self) -> Option<crate::attack_prompt::PendingAttack> {
        let attack = self
            .game
            .waiting_attack()
            .filter(|a| a.defender == self.me)?;
        Some(crate::attack_prompt::PendingAttack {
            attackers: attack.attackers,
            defenders: attack.defenders,
            defending: true,
        })
    }

    fn ask_defence(&mut self) -> bool {
        let Some(attack) = self.next_defence() else {
            return false;
        };
        self.modals
            .open(crate::attack_prompt::AttackAsk::new(attack));
        true
    }

    pub(crate) fn concerns_human(&self, event: &Event) -> bool {
        PlayerView::new(&self.game, self.me).told(event)
    }

    pub fn end_turns(&mut self, turns: u32) {
        self.seating.absent.set(true);
        for _ in 0..turns {
            self.end_turn();
            while self.turn_events.is_some() {
                self.resume_turn();
            }
        }
        self.modals.remove(crate::modal::kind::CHANCELLOR);
        self.seating.absent.set(false);
    }

    pub fn select_first_stack(&mut self) {
        if let Some(&u) = self.game.units().player_units(self.me).first() {
            if let Some(at) = self.game.units().unit_position(u) {
                self.select_at(at);
            }
        }
    }

    pub(crate) fn tile_size(&self) -> Vec2 {
        vec2(TILE_W * self.zoom, TILE_H * self.zoom)
    }

    pub(crate) fn map_rect(&self) -> Rect {
        crate::frame::Layout::new().rect(crate::frame::spot::MAP)
    }

    pub(crate) fn visible_tiles(&self) -> (f32, f32) {
        let r = self.map_rect();
        let t = self.tile_size();
        (r.w / t.x, r.h / t.y)
    }

    pub(crate) fn tile_at(&self, screen: Vec2) -> Option<Position> {
        let r = self.map_rect();
        if !r.contains(screen) {
            return None;
        }
        let t = self.tile_size();
        let x = ((screen.x - r.x) / t.x + self.cam.x).floor() as i32;
        let y = ((screen.y - r.y) / t.y + self.cam.y).floor() as i32;
        let grid = self.game.map()?.plane(self.plane);
        (y >= 0 && y < grid.height() as i32).then(|| Position {
            plane: self.plane,
            x: grid.wrap_x(x),
            y: y as u32,
        })
    }

    fn clamp_camera(&mut self) {
        let (_, rows) = self.visible_tiles();
        let Some(map) = self.game.map() else {
            return;
        };
        let grid = map.plane(self.plane);
        let (w, h) = (grid.width() as f32, grid.height() as f32);
        self.cam.y = self.cam.y.clamp(0.0, (h - rows).max(0.0));
        self.cam.x = self.cam.x.rem_euclid(w);
    }

    pub(crate) fn chosen_seed(&self) -> Option<u64> {
        (self.seed_fixed || self.seed_chosen).then_some(self.seed)
    }

    pub(crate) fn choose_seed(&mut self, seed: Option<u64>) {
        match seed {
            Some(seed) => {
                self.seed = seed;
                self.seed_chosen = true;
            }
            None if self.chosen_seed().is_some() => {
                self.seed = fresh_seed();
                self.seed_fixed = false;
                self.seed_chosen = false;
            }
            None => {}
        }
    }

    pub(crate) fn new_map(&mut self, seed: u64) -> Result<(), String> {
        let content = self.game.content().clone();
        let first = self.human_build.clone().map(|build| HumanChoice {
            build,
            preset: self.human_preset,
            race: None,
        });
        let more = self.more_humans.iter().cloned();
        let humans: Vec<HumanChoice> = first.into_iter().chain(more).collect();
        match Self::new_game(
            seed,
            &self.options,
            &content,
            &self.names.bundle(),
            &humans,
            self.race,
            self.prefs.get(crate::preferences::Pref::RandomEvents),
        ) {
            Ok(world) => {
                self.sit_at(Self::played(world));
                self.seed = if self.seed_fixed { seed } else { fresh_seed() };
                self.seed_chosen = false;
                self.game_over_seen = false;
                self.end_scenes.clear();
                self.end_scene_queued = false;
                self.screen = Screen::Map;
                self.selection.clear();
                self.log.clear();
                self.start_game();
                self.names_capitals = true;
                self.offer_capital_naming();
                self.log
                    .push(self.text_with("log.new_map", &Args::new().count("seed", seed)));
                if let Some(each) = self.game.settings().basic.crowding() {
                    self.log
                        .push(self.text_with("log.crowded", &Args::new().count("n", each)));
                }
                if self.game.settings().starting_units.trireme && !self.has_coastal_fortress() {
                    self.log.push(self.text("log.no_start_ship"));
                }
                Ok(())
            }
            Err(e) => {
                let reason = e
                    .args()
                    .into_iter()
                    .fold(Args::new(), |args, (name, value)| args.text(name, value));
                let why = self.text_with(e.text_key(), &reason);
                let args = Args::new().text("why", why.clone());
                self.log.push(self.text_with("log.map_failed", &args));
                Err(why)
            }
        }
    }

    fn has_coastal_fortress(&self) -> bool {
        let Some(at) = self.game.wizard(self.me).and_then(|w| w.fortress()) else {
            return false;
        };
        let economy = self.game.economy();
        economy
            .city_at(at)
            .is_some_and(|city| economy.city_is_coastal(city))
    }

    pub fn reveal_all(&mut self) {
        self.game.world_mut().reveal_map(self.me);
    }

    pub fn set_camera(&mut self, x: f32, y: f32) {
        self.cam = vec2(x, y);
    }

    pub fn open_test_warped_nodes(&mut self) {
        let nodes = self.game.economy().nodes();
        for node in &nodes {
            self.game.world_mut().warp_node(node.pos, None);
        }
        self.game.world_mut().reveal_map(self.me);
        if let Some(node) = nodes.first() {
            self.set_camera(node.pos.x as f32 - 4.0, node.pos.y as f32 - 3.0);
        }
    }

    fn last_order_given(&mut self) -> bool {
        let waits = !self.all_units_moved();
        let was = std::mem::replace(&mut self.units_waited, waits);
        was && !waits
            && !self.prefs.get(Pref::EndOfTurnWait)
            && matches!(self.screen, Screen::Map)
            && self.turn_pending == 0
            && self.turn_events.is_none()
            && !self.modals.blocks_turn()
            && self.next_defence().is_none()
            && !self.game.in_battle()
    }

    /// A battle is fought, or its last blows are still to be seen.
    fn battle_is_shown(&self) -> bool {
        let page = self.pages.get(&Screen::Battle);
        self.game.in_battle()
            || (matches!(self.screen, Screen::Battle) && page.is_some_and(|p| p.animating()))
    }

    pub fn frame(&mut self, input: &Input) -> bool {
        self.update_audio(input);
        if let Some(to) = self.hand_over.filter(|_| !self.battle_is_shown()) {
            self.hand_over_frame(to, input);
            return !self.quit;
        }
        if self.turn_pending > 0 {
            self.run_pending_turn();
        }
        self.selection
            .retain(|&u| self.game.units().unit_position(u).is_some());
        if self.game.in_battle() {
            if self.pages.get(&Screen::Battle).is_none() {
                self.open_battle_screen();
            } else if !self.screen.over_battle() {
                self.screen = Screen::Battle;
            }
        } else if !matches!(self.screen, Screen::Battle) {
            self.close_page(&Screen::Battle);
        }
        if self.hotkeys.pressed("console", input) {
            self.toggle_console();
        }
        if !self.battle_is_shown() {
            if let Some(results) = self.combat_results.take() {
                self.modals.open(results);
            }
        }
        self.queue_proposal();
        self.queue_trespass();
        self.queue_offer();
        if !self.modals.is_empty() && !matches!(self.screen, Screen::Console) {
            return self.modal_frame(input) && !self.quit;
        }
        if self.item_pool_frame(input) {
            return true;
        }
        if self.finished_city_frame() {
            return true;
        }
        if matches!(self.screen, Screen::Map) && !self.game.in_battle() {
            if let Some(w) = self.greetings.pop_front() {
                self.try_open_diplomacy(w);
                return true;
            }
        }
        if self.turn_events.is_some() && matches!(self.screen, Screen::Map) {
            self.resume_turn();
        }
        if matches!(self.screen, Screen::Map)
            && !self.game.in_battle()
            && self.turn_events.is_none()
        {
            self.check_hero_levels();
        }
        self.maybe_ask_for_research();
        if self.game.game_over().is_some()
            && !self.game_over_seen
            && !self.game.in_battle()
            && !matches!(self.screen, Screen::GameOver | Screen::Console)
        {
            if !self.end_scene_queued {
                self.end_scene_queued = true;
                self.queue_game_over_scene();
            }
            if self.end_scenes.is_empty() {
                self.open_page(Screen::GameOver, crate::game_over_screen::GameOverPage);
            }
        }
        if !matches!(self.screen, Screen::Console | Screen::MainMenu) && self.end_scene_frame(input)
        {
            return true;
        }
        self.watch_for_help(input);
        self.screen_frame(input)
    }

    fn screen_frame(&mut self, input: &Input) -> bool {
        match self.screen {
            Screen::GameOver => self.page_frame(input),
            Screen::Console => self.page_frame(input),
            Screen::City(_) => self.page_frame(input),
            Screen::Magic => self.page_frame(input),
            Screen::Wizard => self.page_frame(input),
            Screen::UnitSheet => self.page_frame(input),
            Screen::ArmyList => self.page_frame(input),
            Screen::CityList => self.page_frame(input),
            Screen::Outpost => self.page_frame(input),
            Screen::EnemyCity => self.page_frame(input),
            Screen::HallOfFame => self.page_frame(input),
            Screen::Credits => self.page_frame(input),
            Screen::Items => self.page_frame(input),
            Screen::Craft => self.page_frame(input),
            Screen::Diplomacy => self.page_frame(input),
            Screen::DiplomacyList => self.page_frame(input),
            Screen::Spellbook => self.page_frame(input),
            Screen::Apprentice => self.page_frame(input),
            Screen::Research => self.page_frame(input),
            Screen::Battle => self.page_frame(input),
            Screen::Create => self.page_frame(input),
            Screen::Options => self.page_frame(input),
            Screen::Cartographer => self.page_frame(input),
            Screen::History => self.page_frame(input),
            Screen::Astrologer => self.page_frame(input),
            Screen::Settings => self.page_frame(input),
            Screen::GameSettings => self.page_frame(input),
            Screen::MainMenu => {
                self.page_frame(input);
                return !self.quit;
            }
            Screen::Intro => self.page_frame(input),
            Screen::Slots => self.page_frame(input),
            Screen::Map => {
                if input.key_pressed(KeyCode::Escape) {
                    if self.city_select.is_some() {
                    } else if self.targeting.take().is_some() {
                        self.log.push(self.text("log.cast_cancelled"));
                    } else if self.cancel_order_target() {
                    } else if self.road_plan.is_some() {
                        self.road_plan_cancel();
                    } else if self.surveyor {
                        self.stop_surveyor();
                    } else {
                        self.open_slots(false);
                    }
                }
                self.overworld_input(input);
                clear_background(Color::new(0.03, 0.03, 0.05, 1.0));
                self.draw_map();
                self.draw_bars(input);
                self.road_plan_bar(input);
                self.surveyor_bar(input);
                self.city_select_bar(input);
            }
        }
        true
    }

    fn modal_frame(&mut self, input: &Input) -> bool {
        let Some((at, modal)) = self.modals.take_top() else {
            return false;
        };
        if !modal.covers_screen() {
            self.under_modal = true;
            self.screen_frame(&Input::default());
            self.under_modal = false;
        }
        if !modal.covers_screen() && self.prefs.get(crate::preferences::Pref::DimBehindBoxes) {
            draw_rectangle(
                0.0,
                0.0,
                screen_width(),
                screen_height(),
                Color::new(0.0, 0.0, 0.0, DIM),
            );
        }
        let left = modal.frame(self, input);
        self.modals.restore(at, left);
        true
    }

    fn ward_prompt_frame(&mut self, ward: Ward, input: &Input) -> Option<Ward> {
        let Ward {
            spell,
            city,
            resolve,
        } = ward;
        const KEYS: &[(KeyCode, Realm)] = &[
            (KeyCode::N, Realm::Nature),
            (KeyCode::S, Realm::Sorcery),
            (KeyCode::C, Realm::Chaos),
            (KeyCode::L, Realm::Life),
            (KeyCode::D, Realm::Death),
        ];
        let open: Vec<(KeyCode, Realm)> = KEYS
            .iter()
            .copied()
            .filter(|&(_, r)| !self.game.economy().city_warded_against(city, r))
            .collect();
        let mut left = Some(Ward {
            spell,
            city,
            resolve,
        });
        if input.key_pressed(KeyCode::Escape) || open.is_empty() {
            left = None;
            self.log.push(self.text("log.cast_cancelled"));
        } else if let Some(&(_, realm)) = open.iter().find(|(k, _)| input.key_pressed(*k)) {
            left = None;
            {
                let target = f4x_core::rules::exec::Target::CityRealm(city, realm);
                let cmd = if resolve {
                    Command::ResolveCast {
                        player: self.me,
                        target,
                    }
                } else {
                    Command::CastSpell {
                        extra: 0,
                        player: self.me,
                        spell,
                        target: Some(target),
                    }
                };
                let events = self.game.apply(self.me, cmd);
                self.note(events);
            }
        }
        let (w, h) = (screen_width(), screen_height());
        draw_rectangle(
            w / 2.0 - 260.0,
            h / 2.0 - 70.0,
            520.0,
            140.0,
            Color::new(0.08, 0.06, 0.04, 0.95),
        );
        draw_rectangle_lines(w / 2.0 - 260.0, h / 2.0 - 70.0, 520.0, 140.0, 3.0, GOLD);
        let name = self.city_name(city);
        crate::frame::text_centered(
            &self.text_with("spell.ward_select", &Args::new().text("city", &name)),
            w / 2.0,
            h / 2.0 - 25.0,
            22.0,
            WHITE,
        );
        let choices: Vec<String> = open
            .iter()
            .map(|&(_, r)| {
                let r = self.realm_alias(r);
                let mut c = r.chars();
                let first = c.next().map(|f| f.to_ascii_uppercase()).unwrap_or(' ');
                format!("{first}: {r}")
            })
            .collect();
        crate::frame::text_centered(&choices.join("   "), w / 2.0, h / 2.0 + 15.0, 22.0, GOLD);
        crate::frame::text_centered(
            &self.text("ui.esc_cancel"),
            w / 2.0,
            h / 2.0 + 50.0,
            18.0,
            WHITE,
        );
        left
    }

    fn no_target_frame(&mut self, no_target: NoTarget, input: &Input) -> Option<NoTarget> {
        let NoTarget(spell) = no_target;
        let casting = self.game.wizard(self.me).and_then(|m| m.casting());
        if casting.is_none_or(|c| c.spell != spell) {
            return None;
        }
        let lay = crate::frame::Layout::new();
        let name_term = self
            .names
            .spell_term(self.game.content().rules.spells.get(spell).num);
        let text = self.text_with("spell.no_target", &Args::new().term("spell", name_term));
        match self.confirmation_box(&lay, &text, input) {
            Some(true) => None,
            Some(false) => {
                let events = self
                    .game
                    .apply(self.me, Command::CancelCast { player: self.me });
                self.note(events);
                None
            }
            None => Some(NoTarget(spell)),
        }
    }

    fn turns_to_return(&self, remaining: i32) -> i32 {
        let skill = self
            .game
            .wizard(self.me)
            .map_or(1, |m| m.casting_skill(&self.game.content().rules))
            .max(1);
        (remaining + skill - 1) / skill
    }

    pub(crate) fn refuse_banished_spells(&mut self) -> bool {
        let Some(wizard) = self.game.wizard(self.me).filter(|w| w.is_banished()) else {
            return false;
        };
        let remaining = wizard.casting().map_or(0, |c| c.remaining);
        let turns = self.turns_to_return(remaining);
        let line = self.text_with("log.banished_spells", &Args::new().count("turns", turns));
        self.log.push(line);
        true
    }

    pub(crate) fn resign_answer(&mut self, input: &Input) -> bool {
        if input.key_pressed(KeyCode::Y) {
            let events = self
                .game
                .apply(self.me, Command::Resign { player: self.me });
            self.note(events);
            return false;
        }
        !(input.key_pressed(KeyCode::Enter)
            || input.key_pressed(KeyCode::N)
            || input.key_pressed(KeyCode::Escape))
    }

    fn resign_prompt_frame(&mut self, input: &Input) -> Option<Resign> {
        let casting = self.game.wizard(self.me).and_then(|m| m.casting());
        let casting = casting.filter(|_| self.game.casting_return(self.me))?;
        let left = self.resign_answer(input).then_some(Resign);
        let (w, h) = (screen_width(), screen_height());
        draw_rectangle(
            w / 2.0 - 300.0,
            h / 2.0 - 60.0,
            600.0,
            120.0,
            Color::new(0.08, 0.06, 0.04, 0.95),
        );
        draw_rectangle_lines(w / 2.0 - 300.0, h / 2.0 - 60.0, 600.0, 120.0, 3.0, GOLD);
        let turns = self.turns_to_return(casting.remaining);
        crate::frame::text_centered(
            &self.text_with("log.resign_question", &Args::new().count("turns", turns)),
            w / 2.0,
            h / 2.0 - 15.0,
            20.0,
            WHITE,
        );
        crate::frame::text_centered(
            &self.text("log.resign_keys"),
            w / 2.0,
            h / 2.0 + 30.0,
            22.0,
            GOLD,
        );
        left
    }

    fn toggle_plane(&mut self) {
        self.plane = if self.plane == Plane::Arcanus {
            Plane::Myrror
        } else {
            Plane::Arcanus
        };
    }

    fn stack_keys(&mut self, input: &Input) {
        let Some(from) = self.selection_position() else {
            return;
        };
        if !keys_move_stack(from.plane, self.plane) {
            return;
        }
        let shift = input.key_down(KeyCode::LeftShift) || input.key_down(KeyCode::RightShift);
        let Some(&(_, (dx, dy))) = [
            ("move_down_left", (-1, 1)),
            ("move_down", (0, 1)),
            ("move_down_right", (1, 1)),
            ("move_left", (-1, 0)),
            ("move_right", (1, 0)),
            ("move_up_left", (-1, -1)),
            ("move_up", (0, -1)),
            ("move_up_right", (1, -1)),
        ]
        .iter()
        .find(|(action, _)| self.hotkeys.pressed_moving(action, shift, input)) else {
            return;
        };
        let Some(map) = self.game.map() else {
            return;
        };
        let (w, h) = (map.width() as i32, map.height() as i32);
        let y = from.y as i32 + dy;
        if !(0..h).contains(&y) {
            return;
        }
        let to = Position {
            plane: from.plane,
            x: (from.x as i32 + dx).rem_euclid(w) as u32,
            y: y as u32,
        };
        let units = self.units_that_can_move();
        self.send_attack_checked(Command::MoveStack { units, to }, to);
        let spent = self
            .selection
            .iter()
            .all(|&u| self.game.units().unit_moves_left(u) == 0);
        if spent {
            self.select_next_idle(false);
        }
    }

    pub(crate) fn select_at(&mut self, pos: Position) {
        let mine: Vec<_> = self
            .game
            .units()
            .units_at(pos)
            .into_iter()
            .filter(|&u| self.game.units().unit_owner(u) == Some(self.me))
            .collect();
        self.stack_page = 0;
        self.selection = mine;
    }

    pub(crate) fn own_units_at(&self, pos: Position) -> Vec<hecs::Entity> {
        self.game
            .economy()
            .army_at(pos)
            .into_iter()
            .filter(|&u| self.game.units().unit_owner(u) == Some(self.me))
            .collect()
    }

    fn next_stack_page(&mut self) {
        let Some(at) = self.selection_position() else {
            return;
        };
        let units = self.own_units_at(at);
        let pages = units.len().div_ceil(f4x_core::unit::MAX_STACK);
        if pages > 1 {
            self.stack_page = (self.stack_page + 1) % pages;
        }
    }

    pub(crate) fn in_tower_of_plane(&self, at: Position, plane: Plane) -> bool {
        self.game
            .economy()
            .tower_mirror(at)
            .is_some_and(|m| m.plane == plane)
    }

    fn selection_in_view(&self) -> bool {
        self.selection_position().is_some_and(|p| {
            keys_move_stack(p.plane, self.plane) || self.in_tower_of_plane(p, self.plane)
        })
    }

    fn view_centre(&self) -> Position {
        let (cols, rows) = self.visible_tiles();
        let plane = self.game.map().map(|m| m.plane(self.plane));
        let (w, h) = plane.map_or((1, 1), |p| (p.width() as i32, p.height() as i32));
        Position {
            plane: self.plane,
            x: (self.cam.x + cols / 2.0).floor().rem_euclid(w as f32) as u32,
            y: ((self.cam.y + rows / 2.0).floor() as i32).clamp(0, h - 1) as u32,
        }
    }

    fn view_step_keys(&mut self, input: &Input) -> bool {
        const KEYS: [&str; 4] = [
            "find_previous_army",
            "find_next_army",
            "previous_city",
            "next_city",
        ];
        if !KEYS.iter().any(|a| self.hotkeys.pressed(a, input)) {
            return false;
        }
        let cities: Vec<Position> = self
            .game
            .economy()
            .cities_of(self.me)
            .into_iter()
            .map(|(_, at)| at)
            .collect();
        for (action, forward, army) in [
            ("find_previous_army", false, true),
            ("find_next_army", true, true),
            ("previous_city", false, false),
            ("next_city", true, false),
        ] {
            if !self.hotkeys.pressed(action, input) {
                continue;
            }
            let squares: Vec<Position> = if army {
                self.game
                    .units()
                    .player_units(self.me)
                    .into_iter()
                    .filter_map(|u| self.game.units().unit_position(u))
                    .filter(|at| !cities.contains(at))
                    .collect()
            } else {
                cities
            };
            let cursor = if army {
                &mut self.army_cursor
            } else {
                &mut self.city_cursor
            };
            match crate::step_view::step(&squares, *cursor, forward) {
                Some(at) => {
                    *cursor = Some(at);
                    self.center_on(at);
                }
                None => self.log.push(self.text("log.nothing_to_find")),
            }
            return true;
        }
        false
    }

    fn location_keys(&mut self, input: &Input) -> bool {
        const DIGITS: [KeyCode; 8] = [
            KeyCode::Key1,
            KeyCode::Key2,
            KeyCode::Key3,
            KeyCode::Key4,
            KeyCode::Key5,
            KeyCode::Key6,
            KeyCode::Key7,
            KeyCode::Key8,
        ];
        let Some(save) = self.location_pending else {
            let save = self.hotkeys.pressed("save_location", input);
            if save || self.hotkeys.pressed("recall_location", input) {
                self.location_pending = Some(save);
                let key = if save {
                    "log.location_pick_save"
                } else {
                    "log.location_pick_recall"
                };
                self.log.push(self.text(key));
                return true;
            }
            return false;
        };
        let Some(slot) = DIGITS.iter().position(|&k| input.key_pressed(k)) else {
            if !input.keys_pressed.is_empty() {
                self.location_pending = None;
            }
            return !input.keys_pressed.is_empty();
        };
        self.location_pending = None;
        let args = Args::new().count("slot", slot as u32 + 1);
        if save {
            let at = self.view_centre();
            let command = Command::SaveLocation {
                player: self.me,
                slot: slot as u8,
                at,
            };
            if self.game.apply(self.me, command).is_empty() {
                self.log.push(self.text_with("log.location_saved", &args));
            }
        } else if let Some(&(_, at)) = self
            .game
            .locations(self.me)
            .iter()
            .find(|&&(s, _)| usize::from(s) == slot)
        {
            self.center_on(at);
        } else {
            self.log.push(self.text_with("log.location_empty", &args));
        }
        true
    }

    pub(crate) fn selection_position(&self) -> Option<Position> {
        self.selection
            .first()
            .and_then(|&u| self.game.units().unit_position(u))
    }

    fn overworld_input(&mut self, input: &Input) {
        let step = 12.0 * get_frame_time();
        let mut pan = Vec2::ZERO;
        let shift = input.key_down(KeyCode::LeftShift) || input.key_down(KeyCode::RightShift);
        let scrolls = !self.selection_in_view() || shift;
        if scrolls {
            for (action, dir) in [
                ("scroll_left", vec2(-1.0, 0.0)),
                ("scroll_right", vec2(1.0, 0.0)),
                ("scroll_up", vec2(0.0, -1.0)),
                ("scroll_down", vec2(0.0, 1.0)),
            ] {
                if self.hotkeys.down(action, input) {
                    pan += dir;
                }
            }
        }
        self.cam += pan * step;
        if self.prefs.get(crate::preferences::Pref::EdgeScrolling) {
            let edge = self.edge_scroll.step(
                crate::edge_scroll::direction(
                    input.mouse_position(),
                    (screen_width(), screen_height()),
                ),
                get_frame_time(),
            );
            self.cam += edge * step;
        }
        if self.location_keys(input) || self.view_step_keys(input) {
            return;
        }
        if self.hotkeys.pressed("quit_without_saving", input) {
            self.modals
                .open(crate::menu_screen::QuitAsk("menu.quit_unsaved_question"));
        }
        if self.hotkeys.pressed("next_page", input) {
            self.next_stack_page();
        }
        if self.hotkeys.pressed("other_plane", input) {
            self.toggle_plane();
        }
        if self.hotkeys.pressed("zoom_in", input) {
            self.zoom = (self.zoom + 1.0).min(6.0);
        }
        if self.hotkeys.pressed("zoom_out", input) {
            self.zoom = (self.zoom - 1.0).max(1.0);
        }
        if self.hotkeys.pressed("end_turn", input) {
            self.request_end_turn();
        }
        if self.hotkeys.pressed("undo", input) {
            self.undo_last();
        }
        if self.hotkeys.pressed("quick_save", input) {
            self.save_to(&self.player_dir.join(QUICKSAVE));
        }
        if self.hotkeys.pressed("quick_load", input) {
            if let Err(e) = self.load_from(&self.player_dir.join(QUICKSAVE)) {
                self.log
                    .push(self.text_with("log.load_failed", &Args::new().text("why", e)));
            }
        }
        if self.hotkeys.pressed("magic", input) {
            self.open_magic();
        }
        if self.hotkeys.pressed("diplomacy", input) {
            self.open_diplomacy_list();
        }
        if self.hotkeys.pressed("spellbook", input) {
            self.open_spellbook();
        }
        if self.hotkeys.pressed("army_list", input) {
            self.open_army_list();
        }
        if self.hotkeys.pressed("game_menu", input) {
            self.open_slots(false);
        }
        for (action, advisor) in [
            ("surveyor", 0),
            ("cartographer", 1),
            ("apprentice", 2),
            ("history", 3),
            ("chancellor", 5),
            ("tax_collector", 6),
            ("grand_vizier", 7),
            ("mirror", 8),
        ] {
            if self.hotkeys.pressed(action, input) {
                self.open_advisor(advisor);
            }
        }
        if self.hotkeys.pressed("advisors", input) {
            self.open_advisor_menu();
        }
        self.road_plan_keys(input);
        if self.hotkeys.pressed("special", input) && self.road_plan.is_some() {
            self.road_plan_confirm();
        } else if self.hotkeys.pressed("special", input) {
            self.special_button();
        }
        if self.hotkeys.pressed("unselect", input) {
            self.selection.clear();
        }
        if self.hotkeys.pressed("plane_shift", input) {
            let shifted = !self.selection.is_empty() && {
                let events = self.command_by_hand(Command::ShiftPlane {
                    units: self.selection.clone(),
                });
                let ok = !events
                    .iter()
                    .any(|e| matches!(e, f4x_core::world::Event::Rejected(_)));
                self.note(events);
                ok
            };
            if shifted {
                if let Some(at) = self.selection_position() {
                    self.plane = at.plane;
                }
            } else {
                self.toggle_plane();
            }
        }
        self.stack_keys(input);
        if self.hotkeys.pressed("balance_farmers", input) {
            self.game
                .apply(self.me, Command::BalanceFarmers { player: self.me });
            self.log.push(self.text("log.farmers_balanced"));
        }
        if self.hotkeys.pressed("wait", input) && !self.selection.is_empty() {
            self.select_next_idle(true);
        }
        if self.hotkeys.pressed("done", input) && !self.selection.is_empty() {
            self.stand_by(self.selection.clone(), Standby::Done);
        }
        if self.hotkeys.pressed("centre", input) {
            if let Some(at) = self.selection_position() {
                self.center_on(at);
            }
        }
        self.clamp_camera();

        let hovered = self.tile_at(input.mouse_position().into());
        if let Some(pos) = hovered {
            if input.mouse_pressed(MouseButton::Left) {
                self.click(pos, input);
            }
            if input.mouse_pressed(MouseButton::Right) && self.city_select_open(pos) {
            } else if input.mouse_pressed(MouseButton::Right) && self.surveyor {
                self.stop_surveyor();
            } else if input.mouse_pressed(MouseButton::Right) && self.road_plan.is_some() {
                self.road_plan_cancel();
            } else if input.mouse_pressed(MouseButton::Right)
                && (self.cancel_order_target()
                    || self.game.is_explored(self.me, pos)
                        && self.foreign_stack_at(pos)
                        && self.open_unit_list(pos))
            {
            } else if input.mouse_pressed(MouseButton::Right)
                && !self.selection.is_empty()
                && !self.prefs.get(Pref::LeftClickMoves)
                && self.selection_position() != Some(pos)
            {
                self.go_to(pos);
            } else if input.mouse_pressed(MouseButton::Right) {
                let stack = self.own_stack_at(pos);
                if let Some(&first) = stack.first() {
                    self.open_unit_sheet_of(first, stack);
                }
            }
        }
    }

    pub(crate) fn units_that_can_move(&self) -> Vec<hecs::Entity> {
        let able: Vec<_> = self
            .selection
            .iter()
            .copied()
            .filter(|&u| self.game.units().unit_moves_left(u) > 0)
            .collect();
        if able.is_empty() {
            self.selection.clone()
        } else {
            able
        }
    }

    fn go_to(&mut self, pos: Position) {
        let units = self.units_that_can_move();
        self.send_go_to(units, pos);
    }

    pub(crate) fn send_go_to(&mut self, units: Vec<hecs::Entity>, pos: Position) {
        if self.game.can_use_earth_gate(&self.selection, pos).is_ok() {
            let events = self.command_by_hand(Command::EarthGate {
                units: self.selection.clone(),
                to: pos,
            });
            self.note(events);
            if let Some(at) = self.selection_position() {
                self.center_on(at);
            }
            return;
        }
        self.send_attack_checked(Command::GoTo { units, to: pos }, pos);
    }

    fn click(&mut self, pos: Position, input: &Input) {
        if self.city_select.is_some() {
            self.city_select_click(pos);
            return;
        }
        if let Some(t) = self.targeting.take() {
            self.order_target = None;
            self.aim_at(t, pos);
            return;
        }
        if self.road_plan.is_some() {
            if !self.road_plan_on_button(input) {
                self.road_plan_click(pos);
            }
            return;
        }
        if self.order_target_click(pos) {
            return;
        }
        if self.surveyor {
            let (cols, rows) = self.visible_tiles();
            self.cam = vec2(pos.x as f32 - cols / 2.0, pos.y as f32 - rows / 2.0);
            self.clamp_camera();
            return;
        }
        let has_mine = self
            .game
            .units()
            .units_at(pos)
            .iter()
            .any(|&u| self.game.units().unit_owner(u) == Some(self.me));
        if has_mine {
            self.select_at(pos);
        } else if !self.selection.is_empty() && self.prefs.get(Pref::LeftClickMoves) {
            self.go_to(pos);
        } else if let Some(city) = self.game.economy().city_at(pos) {
            self.selection.clear();
            if self.game.economy().city_owner(city) == Some(self.me) {
                self.open_city_or_outpost(city);
            } else if self.game.is_explored(self.me, pos) {
                let neutral = self
                    .game
                    .economy()
                    .city_owner(city)
                    .filter(|&o| self.game.race_of_player(o).is_some());
                if !neutral.is_some_and(|o| self.try_open_diplomacy(o)) {
                    self.open_enemy_city(city);
                }
            }
        } else {
            self.selection.clear();
        }
    }

    fn own_stack_at(&self, pos: Position) -> Vec<hecs::Entity> {
        self.game
            .economy()
            .army_at(pos)
            .into_iter()
            .filter(|&u| self.game.units().unit_owner(u) == Some(self.me))
            .collect()
    }

    fn foreign_stack_at(&self, pos: Position) -> bool {
        self.game
            .economy()
            .army_at(pos)
            .iter()
            .any(|&u| self.game.units().unit_owner(u) != Some(self.me))
    }

    pub(crate) fn special_button(&mut self) {
        use crate::unit_window::Special;
        match self.special_action() {
            Special::Build => self.settle(),
            Special::Meld => {
                let events = self.command_by_hand(Command::Meld {
                    units: self.selection.clone(),
                });
                self.note(events);
            }
            Special::Purify => {
                let events = self.command_by_hand(Command::Purify {
                    units: self.selection.clone(),
                });
                self.note(events);
            }
            Special::None if self.selection.is_empty() => self.settle(),
            Special::None => {}
        }
    }

    fn settle(&mut self) {
        let builders: Vec<_> = self
            .selection
            .iter()
            .copied()
            .filter(|&u| {
                self.game
                    .units()
                    .unit_stat(u, f4x_def::rules::Stat::Construction)
                    > 0
            })
            .collect();
        let has_settlers = self
            .selection
            .iter()
            .any(|&u| self.game.units().unit_is_settler(u));
        if !builders.is_empty() && !has_settlers {
            self.start_road_plan();
            return;
        }
        let settler = self
            .selection
            .iter()
            .copied()
            .find(|&u| self.game.units().unit_is_settler(u));
        let Some(unit) = settler else {
            self.log.push(self.text("log.select_settlers"));
            return;
        };
        let name = self.next_city_name();
        let events = self.command_by_hand(Command::SettleOutpost { unit, name });
        let founded = events.iter().find_map(|e| match e {
            Event::CityFounded { city, .. } => Some(*city),
            _ => None,
        });
        self.note(events);
        if let Some(city) = founded {
            self.open_outpost(city, true);
        }
    }

    pub(crate) fn draw_map(&mut self) {
        let Some(map) = self.game.map() else {
            return;
        };
        let grid = map.plane(self.plane);
        let r = self.map_rect();
        let t = self.tile_size();
        let (cols, rows) = self.visible_tiles();
        let (x0, y0) = (self.cam.x.floor() as i32, self.cam.y.floor() as i32);
        let off = vec2(
            (self.cam.x - x0 as f32) * t.x,
            (self.cam.y - y0 as f32) * t.y,
        );
        let width = grid.width();
        let visible = self.cache.visibility(&self.game, self.me, self.plane);
        let cities = self.game.economy().cities();
        let anim = (get_time() * 2.5) as usize;

        let dpi = screen_dpi_scale();
        clip(Some((
            (r.x * dpi) as i32,
            (r.y * dpi) as i32,
            (r.w * dpi) as i32,
            (r.h * dpi) as i32,
        )));
        let screen_of = |x: u32, y: u32| -> Vec2 {
            let mut dx = x as f32 - x0 as f32;
            if dx < -1.0 {
                dx += width as f32;
            }
            vec2(
                r.x + dx * t.x - off.x,
                r.y + (y as f32 - y0 as f32) * t.y - off.y,
            )
        };
        for j in 0..=(rows.ceil() as i32) {
            let y = y0 + j;
            if y < 0 || y >= grid.height() as i32 {
                continue;
            }
            for i in 0..=(cols.ceil() as i32) {
                let wx = grid.wrap_x(x0 + i);
                let (sx, sy) = (r.x + i as f32 * t.x - off.x, r.y + j as f32 * t.y - off.y);
                let corners = self.game.explored_corners(
                    self.me,
                    Position {
                        plane: self.plane,
                        x: wx,
                        y: y as u32,
                    },
                );
                if corners == 0 {
                    draw_rectangle(sx, sy, t.x, t.y, BLACK);
                    continue;
                }
                crate::map_draw::draw_square(
                    &self.game,
                    &mut self.art,
                    self.plane,
                    wx,
                    y as u32,
                    sx,
                    sy,
                    t,
                    anim,
                );
                if corners != 15 {
                    crate::map_draw::draw_unexplored_edge(
                        &mut self.art,
                        corners,
                        sx,
                        sy,
                        t.x / TILE_W,
                    );
                }
            }
        }
        if self.prefs.get(crate::preferences::Pref::CityBorders) {
            self.draw_city_borders(&screen_of, t);
        }
        for (entity, city, pos) in &cities {
            if pos.plane != self.plane
                || !self.game.is_explored(
                    self.me,
                    Position {
                        plane: self.plane,
                        x: pos.x,
                        y: pos.y,
                    },
                )
            {
                continue;
            }
            let at = screen_of(pos.x, pos.y);
            crate::map_draw::draw_city(&self.game, &mut self.art, *entity, at.x, at.y, t);
            let k = t.x / TILE_W;
            let name = city.name.clone();
            let (cx, cy) = ((at.x + t.x / 2.0) / k, (at.y + t.y) / k - 2.0);
            self.draw_styled((0.0, 0.0, k), &Style::outlined(1).center(), &name, cx, cy);
        }
        self.draw_units(&screen_of, &visible, t);
        clip(None);
    }

    pub(crate) fn cities_with_owners(&self, plane: Plane) -> Vec<(Position, PlayerId)> {
        let economy = self.game.economy();
        economy
            .cities()
            .into_iter()
            .filter(|(_, _, at)| at.plane == plane)
            .filter_map(|(city, _, at)| Some((at, economy.city_owner(city)?)))
            .collect()
    }

    fn draw_city_borders(&mut self, screen_of: &dyn Fn(u32, u32) -> Vec2, t: Vec2) {
        let Some(map) = self.game.map() else {
            return;
        };
        let (width, height) = (map.width(), map.height());
        let cities = self.cities_with_owners(self.plane);
        let radius = self.game.content().rules.config.city.area_radius;
        let edges = self.borders.get(radius, self.plane, width, height, cities);
        let pixel = crate::frame::Layout::new().scale;
        let r = self.map_rect();
        for edge in edges.iter() {
            let (x, y) = edge.square;
            let at = screen_of(x, y);
            let off_map =
                at.x + t.x < r.x || at.x > r.x + r.w || at.y + t.y < r.y || at.y > r.y + r.h;
            let square = Position {
                plane: self.plane,
                x,
                y,
            };
            if off_map || !self.game.is_explored(self.me, square) {
                continue;
            }
            let color = self.banner_color(edge.owner.0);
            let origin = at - vec2(x as f32, y as f32) * t;
            for dot in crate::city_border::dashes(edge, t, pixel) {
                draw_rectangle(origin.x + dot.x, origin.y + dot.y, pixel, pixel, color);
            }
        }
    }

    fn draw_units(
        &mut self,
        screen_of: &dyn Fn(u32, u32) -> Vec2,
        visible: &f4x_core::map::layer::Layer<bool>,
        t: Vec2,
    ) {
        self.finish_slides();
        let mut stacks: HashMap<(u32, u32), Vec<hecs::Entity>> = HashMap::new();
        for unit in self.game.units().all_units() {
            let Some(at) = self.game.units().unit_position(unit) else {
                continue;
            };
            if !(at.plane == self.plane || self.in_tower_of_plane(at, self.plane))
                || self.is_sliding(unit)
            {
                continue;
            }
            let mine = self.game.units().unit_owner(unit) == Some(self.me);
            if !mine
                && (!visible.at(at).copied().unwrap_or(false)
                    || !self.game.economy().unit_visible_to(unit, self.me))
            {
                continue;
            }
            stacks.entry((at.x, at.y)).or_default().push(unit);
        }
        self.draw_road_plan(&screen_of, t);
        let blink = (get_time() * 3.0) as i64 % 2 == 0;
        for ((x, y), units) in stacks {
            let at = screen_of(x, y);
            self.draw_stack_icon(at, t, &units, blink);
        }
        let sliding: Vec<(Vec2, Vec<hecs::Entity>)> = self
            .sliding(self.plane)
            .into_iter()
            .map(|(square, s)| (square, s.units.clone()))
            .collect();
        for (square, units) in sliding {
            let from = screen_of(square.x.floor() as u32, square.y.floor() as u32);
            let at = from + vec2(square.x.fract() * t.x, square.y.fract() * t.y);
            self.draw_stack_icon(at, t, &units, blink);
        }
    }

    pub(crate) fn draw_stack_icon(
        &mut self,
        at: Vec2,
        t: Vec2,
        units: &[hecs::Entity],
        blink: bool,
    ) {
        let top = units
            .iter()
            .copied()
            .find(|u| self.selection.contains(u))
            .unwrap_or(units[0]);
        let owner = self.game.units().unit_owner(top).map_or(u8::MAX, |o| o.0);
        let art = self
            .game
            .units()
            .unit_def(top)
            .and_then(|d| self.art.unit_row(d.num));
        let banner = self
            .banner_index(owner)
            .min(f4x_core::player::NEUTRAL_BANNER);
        let k = t.x / TILE_W;
        if let Some(tex) = self
            .art
            .picture("mapback", crate::art::background_entry(banner), 0)
        {
            draw_texture_ex(
                tex,
                at.x,
                at.y,
                WHITE,
                DrawTextureParams {
                    dest_size: Some(crate::resolution::logical_size(tex) * k),
                    ..Default::default()
                },
            );
        }
        let glow = self.unit_glow_realm(top);
        let patrolling = owner == self.me.0
            && self.game.units().unit_standby(top) == Some(f4x_core::unit::Standby::Patrol);
        let tint = if self.game.unit_in_stasis(top) {
            Color::new(0.65, 0.8, 1.0, 0.75)
        } else if patrolling {
            Color::new(0.6, 0.6, 0.6, 1.0)
        } else {
            WHITE
        };
        let icon = art.and_then(|row| match glow {
            Some(realm) => self
                .art
                .unit_glow(row, banner, realm, crate::map_slide::glow_step()),
            None => self.art.unit_picture(row, banner),
        });
        match icon {
            Some(tex) => draw_texture_ex(
                tex,
                at.x + k,
                at.y + k,
                tint,
                DrawTextureParams {
                    dest_size: Some(crate::resolution::logical_size(tex) * k),
                    ..Default::default()
                },
            ),
            None => draw_rectangle(
                at.x + t.x * 0.25,
                at.y + t.y * 0.25,
                t.x * 0.5,
                t.y * 0.5,
                self.banner_color(owner),
            ),
        }
        if units.iter().any(|u| self.selection.contains(u)) && blink {
            // One pixel of the map's pictures: the library draws a frame half as thick as it is told.
            draw_rectangle_lines(at.x, at.y, t.x, t.y, 2.0 * k, GOLD);
        }
        if units.len() > 1 {
            let view = (at.x, at.y, k);
            let count = units.len().to_string();
            self.draw_styled(view, &Style::outlined(1).right(), &count, 19.0, 11.0);
        }
        let transport = owner == self.me.0
            && units
                .iter()
                .any(|&u| self.unit_task(u).is_some_and(Role::is_transport));
        if transport {
            let view = (at.x, at.y, k);
            self.draw_styled(view, &Style::outlined(1), "T", 2.0, 2.0);
        }
    }

    pub(crate) fn draw_bars(&mut self, input: &Input) {
        let click = self.draw_frame(input);
        self.unit_window_click(click);
        match click.menu {
            Some(0) => self.open_slots(false),
            Some(1) => self.open_spellbook(),
            Some(2) => self.open_army_list(),
            Some(4) => self.open_magic(),
            Some(5) => self.open_advisor_menu(),
            Some(3) => self.open_city_list(),
            Some(6) => {
                self.plane = if self.plane == Plane::Arcanus {
                    Plane::Myrror
                } else {
                    Plane::Arcanus
                };
            }
            Some(_) => self.log.push(self.text("log.not_in_game")),
            None => {}
        }
        if click.next_turn || self.last_order_given() {
            self.request_end_turn();
        }

        let lay = crate::frame::Layout::new();
        let plane = self.text(if self.plane == Plane::Arcanus {
            "ui.arcanus"
        } else {
            "ui.myrror"
        });
        let view = (lay.origin.x, lay.origin.y, lay.scale);
        let mut y = 2.0;
        let turn = self.text_with(
            "ui.status_line",
            &Args::new()
                .count("turn", self.game.round())
                .text("date", self.date_text(self.game.round()))
                .text("plane", plane),
        );
        self.overlay_line(view, &mut y, &turn, GOLD);
        if !self.art.available() {
            self.overlay_line(view, &mut y, &self.text("ui.no_art"), RED);
        }
        self.draw_selection(view, &mut y);
        self.draw_hover(view, &mut y, input);
        let line = self.art.text_height(1) + 2.0;
        let bottom = spot::MAP.1 + spot::MAP.3 - 2.0;
        let messages = Color::new(0.95, 0.9, 0.65, 1.0);
        let shown: Vec<String> = self.log.iter().rev().take(5).cloned().collect();
        for (i, text) in shown.iter().enumerate() {
            let at = bottom - line * (i + 1) as f32;
            self.draw_styled(
                view,
                &Style::flat(1, messages).shadow(),
                text,
                spot::MAP.0 + 4.0,
                at,
            );
        }
    }

    fn overlay_line(&mut self, view: (f32, f32, f32), y: &mut f32, text: &str, color: Color) {
        let at = (spot::MAP.0 + 4.0, spot::MAP.1 + *y);
        self.draw_styled(view, &Style::flat(1, color).shadow(), text, at.0, at.1);
        *y += self.art.text_height(1) + 2.0;
    }

    fn draw_selection(&mut self, view: (f32, f32, f32), y: &mut f32) {
        if self.selection.is_empty() {
            self.overlay_line(view, y, &self.text("ui.no_units_selected"), GRAY);
        }
    }

    fn hover_lines(&self, input: &Input) -> Vec<(String, Color)> {
        let Some(pos) = self.tile_at(input.mouse_position().into()) else {
            return Vec::new();
        };
        let content = self.game.content();
        let Some(map) = self.game.map() else {
            return Vec::new();
        };
        let grid = map.plane(self.plane);
        let at = Position {
            plane: self.plane,
            x: pos.x,
            y: pos.y,
        };
        if !self.game.is_explored(self.me, at) {
            return vec![(self.text("ui.unexplored"), GRAY)];
        }
        let tile = Args::new().count("x", pos.x).count("y", pos.y);
        let mut lines = vec![(self.text_with("ui.tile", &tile), GOLD)];
        if let Some(def) = grid
            .get(pos.x as i32, pos.y as i32)
            .and_then(|id| content.terrains.get(id))
        {
            let args = Args::new()
                .term("terrain", self.names.terrain_term(def.num))
                .count("cost", def.move_cost);
            lines.push((self.text_with("ui.terrain_move", &args), WHITE));
        }
        if let Some(f) = self.game.economy().feature_at(pos) {
            lines.push((
                self.names.feature(f.num).to_string(),
                Color::new(0.6, 0.9, 1.0, 1.0),
            ));
        }
        if let Some(guards) = self.game.economy().lair_guards_known_to(at, self.me) {
            for (id, n) in guards {
                let u = content.rules.units.get(id);
                let args = Args::new()
                    .term("unit", self.names.unit_term(u.num))
                    .count("n", n);
                lines.push((self.text_with("ui.lair_guard", &args), RED));
            }
        }
        if let Some(city) = self.game.economy().city_at(pos) {
            let name = self.city_name(city);
            let pop = self.game.city_population(city).figures;
            let args = Args::new().text("city", name).count("size", pop);
            lines.push((self.text_with("ui.city_size", &args), GOLD));
        }
        let foreign = self
            .game
            .units()
            .units_at(pos)
            .into_iter()
            .filter(|&u| self.game.units().unit_owner(u) != Some(self.me));
        for u in foreign.take(4) {
            if let Some(def) = self.game.units().unit_def(u) {
                let args = Args::new().term("unit", self.names.unit_term(def.num));
                lines.push((self.text_with("ui.foreign_unit", &args), RED));
            }
        }
        lines
    }

    fn draw_hover(&mut self, view: (f32, f32, f32), y: &mut f32, input: &Input) {
        for (text, color) in self.hover_lines(input) {
            self.overlay_line(view, y, &text, color);
        }
    }
}

fn keys_move_stack(stack: Plane, view: Plane) -> bool {
    stack == view
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_game_revision_moves_for_every_change_and_for_nothing_else() {
        use f4x_core::world::Command;
        let mut app = App::for_test();
        let r = app.game.revision();
        let _ = app.game.economy().cities_of(app.me);
        let _ = app.game.units().player_units(app.me);
        app.screen = Screen::Map;
        app.selection.clear();
        app.view_step_keys(&press(&[KeyCode::V]));
        assert_eq!(app.game.revision(), r, "a read or a UI change");
        app.game
            .apply(app.me, Command::BalanceFarmers { player: app.me });
        let after_command = app.game.revision();
        assert_ne!(after_command, r, "a command");
        app.game.set_undo(false);
        let after_direct = app.game.revision();
        assert_ne!(after_direct, after_command, "a direct call");
        let path = std::env::temp_dir().join(format!("f4x-revision-{}.save", std::process::id()));
        app.save_to(&path);
        let saved = app.game.revision();
        app.load_from(&path).expect("the save loads");
        let _ = std::fs::remove_file(&path);
        assert_ne!(app.game.revision(), saved, "a load");
    }

    #[test]
    fn every_player_in_the_order_of_the_turns_has_a_seat_the_monsters_too() {
        let app = App::for_test();
        let order = app.game.turn_players();
        assert!(order.contains(&f4x_core::player::MONSTERS));
        let seated: Vec<_> = app.master.seats().iter().map(|s| s.player()).collect();
        assert_eq!(seated, order);
    }

    #[test]
    fn a_save_keeps_the_plans_of_every_computer_player_the_independent_ones_too(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use f4x_core::world::save::ContentCheck;
        let mut app = App::for_test();
        let independent: Vec<PlayerId> = app
            .game
            .player_ids()
            .into_iter()
            .filter(|&p| app.game.race_of_player(p).is_some())
            .collect();
        assert!(
            !independent.is_empty(),
            "the test game has no independent player"
        );
        app.end_turns(1);
        let path = std::env::temp_dir().join(format!("f4x-plans-{}.save", std::process::id()));
        let content = app.game.content().clone();
        let saved = |app: &mut App| {
            app.save_to(&path);
            f4x_master::load_game(&path, content.clone(), ContentCheck::Strict)
                .map(|loaded| loaded.plans)
        };
        let first = saved(&mut app)?;
        let computer: Vec<PlayerId> = app
            .game
            .turn_players()
            .iter()
            .copied()
            .filter(|&p| p != app.me)
            .collect();
        let planned: Vec<PlayerId> = first.iter().map(|(p, _)| *p).collect();
        assert_eq!(planned, computer);
        let untouched = f4x_master::Master::new(app.seats()).plans();
        assert_ne!(first, untouched, "the round left no plans");
        app.load_from(&path)?;
        assert_eq!(saved(&mut app)?, first);
        std::fs::remove_file(&path)?;
        Ok(())
    }

    #[test]
    fn a_save_made_with_other_content_files_opens_the_list_and_loads_when_the_player_says_so() {
        use crate::issue_screen::Then;
        use f4x_core::world::save::ContentCheck;
        let mut app = App::for_test();
        let path =
            std::env::temp_dir().join(format!("f4x-other-files-{}.save", std::process::id()));
        app.save_to(&path);
        let fingerprint = app.game.content().fingerprint.clone();
        assert!(
            !fingerprint.is_empty(),
            "the shipped content has a fingerprint"
        );
        let text = std::fs::read_to_string(&path).expect("the save");
        let other = "0".repeat(fingerprint.len());
        std::fs::write(&path, text.replace(&fingerprint, &other)).expect("edited");
        let error = app.load_from(&path).expect_err("other content files");
        assert!(error.contains("other content files"), "{error}");
        let dialog = app.issue_dialog.take().expect("the list opens");
        assert_eq!(dialog.then, Then::LoadAnyway(path.clone()));
        assert_eq!(dialog.view.buttons.len(), 2, "cancel and load anyway");
        assert!(
            dialog.view.rows[0].place.contains("saved game"),
            "{:?}",
            dialog.view.rows
        );
        app.load_checked(&path, ContentCheck::Ignore)
            .expect("loads when asked");
        assert!(app.issue_dialog.is_none(), "nothing to tell");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_save_made_with_mods_offers_to_load_with_them_and_does_when_the_player_says_so() {
        use crate::issue_screen::Then;
        use f4x_def::modding::{ModList, Part, GAME_VERSION};
        let mod_dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mods/half_upkeep");
        let mods = ModList::load(std::slice::from_ref(&mod_dir), GAME_VERSION).expect("the mod");
        let layers = mods.layers(Part::Content);
        let shipped = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../f4x-def/content");
        let dirs: Vec<&Path> = layers
            .iter()
            .map(std::path::PathBuf::as_path)
            .chain([shipped.as_path()])
            .collect();
        let mut content = f4x_ai::setting::load_game(&dirs, &[]).expect("loads with the mod");
        content.mods = mods.records();
        let path = std::env::temp_dir().join(format!("f4x-mods-{}.save", std::process::id()));
        App::for_test_with(content).save_to(&path);

        let mut app = App::for_test();
        let error = app.load_from(&path).expect_err("other mods");
        assert!(error.contains("half_upkeep"), "{error}");
        let dialog = app.issue_dialog.take().expect("the list opens");
        assert_eq!(dialog.then, Then::LoadWithMods(path.clone()));
        assert_eq!(dialog.view.buttons.len(), 3, "cancel, its mods, anyway");

        app.mod_pool = vec![mod_dir];
        app.load_with_saved_mods(&path)
            .expect("loads with its mods");
        assert!(app.issue_dialog.is_none(), "nothing to tell");
        assert_eq!(app.game.content().mods, mods.records());

        let mut app = App::for_test();
        let error = app.load_with_saved_mods(&path).expect_err("no folder");
        assert!(error.contains("half_upkeep"), "{error}");
        let dialog = app.issue_dialog.take().expect("the list opens");
        assert_eq!(dialog.then, Then::Nothing);
        assert_eq!(dialog.view.buttons.len(), 1);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_save_with_settings_out_of_range_is_refused_with_one_button_and_no_way_round() {
        use crate::issue_screen::Then;
        let mut app = App::for_test();
        let path =
            std::env::temp_dir().join(format!("f4x-bad-settings-{}.save", std::process::id()));
        app.save_to(&path);
        let text = std::fs::read_to_string(&path).expect("the save");
        std::fs::write(
            &path,
            text.replacen("difficulty:", "difficulty:9,was_difficulty:", 1),
        )
        .expect("edited");
        assert!(app.load_from(&path).is_err());
        let dialog = app.issue_dialog.take().expect("the list opens");
        assert_eq!(dialog.then, Then::Nothing);
        assert_eq!(dialog.view.buttons.len(), 1);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_movement_keys_move_only_a_stack_on_the_plane_in_view() {
        assert!(super::keys_move_stack(Plane::Arcanus, Plane::Arcanus));
        assert!(!super::keys_move_stack(Plane::Myrror, Plane::Arcanus));
        assert!(!super::keys_move_stack(Plane::Arcanus, Plane::Myrror));
    }

    fn press(keys: &[KeyCode]) -> Input {
        Input {
            keys_pressed: keys.iter().copied().collect(),
            keys_down: keys.iter().copied().collect(),
            ..Default::default()
        }
    }

    #[test]
    fn the_find_keys_step_the_view_through_the_cities_and_the_armies_outside_them() {
        let mut app = App::for_test();
        let cities = app.game.economy().cities_of(app.me);
        assert!(!cities.is_empty(), "the test game gives the human a city");
        let squares: Vec<Position> = cities.iter().map(|&(_, at)| at).collect();
        let city = crate::step_view::step(&squares, None, true).expect("a city");
        app.view_step_keys(&press(&[KeyCode::V]));
        assert_eq!(app.city_cursor, Some(city));
        assert_eq!(app.plane, city.plane);
        assert!(
            app.selection.is_empty(),
            "the view moves, nothing is selected"
        );
        app.view_step_keys(&press(&[KeyCode::LeftShift, KeyCode::V]));
        assert_eq!(
            app.city_cursor,
            crate::step_view::step(&squares, Some(city), false)
        );
        let armies: Vec<Position> = app
            .game
            .units()
            .player_units(app.me)
            .into_iter()
            .filter_map(|u| app.game.units().unit_position(u))
            .filter(|at| !cities.iter().any(|&(_, c)| c == *at))
            .collect();
        app.view_step_keys(&press(&[KeyCode::F]));
        assert_eq!(app.army_cursor, crate::step_view::step(&armies, None, true));
    }

    #[test]
    fn a_saved_location_is_recalled_with_the_digit_and_kept_in_the_game() {
        let mut app = App::for_test();
        let at = Position {
            plane: Plane::Arcanus,
            x: 20,
            y: 12,
        };
        app.center_on(at);
        let centre = app.view_centre();
        assert!(
            app.location_keys(&press(&[KeyCode::K])),
            "the key waits for a digit"
        );
        assert!(app.location_keys(&press(&[KeyCode::Key3])));
        assert_eq!(app.game.locations(app.me), vec![(2, centre)]);
        app.center_on(Position {
            plane: Plane::Arcanus,
            x: 2,
            y: 2,
        });
        app.location_keys(&press(&[KeyCode::L]));
        app.location_keys(&press(&[KeyCode::Key3]));
        assert_eq!(app.view_centre(), centre);
        app.location_keys(&press(&[KeyCode::L]));
        app.location_keys(&press(&[KeyCode::Key4]));
        assert!(app.log.last().is_some_and(|l| l.contains("empty")));
        app.location_keys(&press(&[KeyCode::K]));
        assert!(app.location_keys(&press(&[KeyCode::X])));
        assert!(app.location_pending.is_none());
        assert_eq!(app.game.locations(app.me).len(), 1);
    }

    #[test]
    fn a_cancelled_order_of_the_human_says_where_the_stack_stopped() {
        let mut app = App::for_test();
        let at = f4x_core::map::Position {
            plane: f4x_core::map::Plane::Arcanus,
            x: 12,
            y: 7,
        };
        let order = |player| Event::OrderFailed {
            player,
            units: Vec::new(),
            at,
            to: at,
            why: f4x_core::unit::movement::MoveError::StackFull,
        };
        app.note(vec![order(app.me)]);
        let line = app.log.last().cloned().unwrap_or_default();
        assert!(line.starts_with("Orders cancelled at 12, 7,"), "{line}");
        let before = app.log.len();
        app.note(vec![order(f4x_core::player::PlayerId(1))]);
        assert_eq!(app.log.len(), before);
    }

    use super::*;

    #[test]
    fn a_player_without_a_wizard_has_the_neutral_banner() {
        let app = App::for_test();
        assert_eq!(app.banner_index(255), f4x_core::player::NEUTRAL_BANNER);
        let human = app.game.wizard(app.me).map(|w| w.banner());
        assert_eq!(Some(app.banner_index(app.me.0)), human);
        assert_ne!(app.banner_color(app.me.0), app.banner_color(255));
    }

    #[test]
    fn centring_on_a_square_puts_it_in_the_middle_of_the_map_and_never_above_the_top() {
        let mut app = App::for_test();
        let at = Position {
            plane: f4x_core::map::Plane::Myrror,
            x: 20,
            y: 1,
        };
        app.center_on(at);
        let (cols, rows) = app.visible_tiles();
        assert_eq!(app.plane, at.plane);
        assert_eq!(app.cam.x, 20.0 - cols / 2.0);
        assert_eq!(app.cam.y, (1.0 - rows / 2.0).max(0.0));
        assert!(app.cam.y >= 0.0);
    }

    #[test]
    fn the_first_cities_of_a_race_take_its_names_in_order() {
        let app = App::for_test();
        let race = app.game.content().rules.races.get(app.race);
        let used = app.game.economy().cities().len();
        let names = &app.game.names().cities[&race.num];
        assert!(!names.is_empty());
        assert_eq!(app.next_city_name(), names[used % names.len()]);
    }
}
