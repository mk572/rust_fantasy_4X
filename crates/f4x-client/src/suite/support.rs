//! What every class of the suite builds on: an app that draws to nothing, a frame to run, and the
//! table of everything the client can open.

use crate::gfx::{headless, Draw};
use crate::input::Input;
use crate::view::App;

pub(super) fn app() -> App {
    let app = App::for_test();
    headless::take_draws();
    app
}

pub(super) fn app_with_rivals(rivals: u8) -> App {
    let mut app = app();
    let mut options =
        crate::options_screen::OptionsState::from_settings(&app.game.content().settings);
    options.opponents = rivals;
    let world = App::new_game(
        app.seed,
        &options,
        app.game.content(),
        &app.names.bundle(),
        None,
        App::first_race(app.game.content()),
        true,
    )
    .expect("a game with more rivals starts");
    app.options = options;
    app.sit_at(App::played(world));
    headless::take_draws();
    app
}

/// The same game with the human in another wizard's place, as a save of such a game loads.
pub(super) fn take_another_seat(app: &mut App) {
    let before = app.me;
    let other = app
        .game
        .player_ids()
        .into_iter()
        .find(|&p| p != before && app.game.is_wizard(p))
        .expect("another wizard");
    app.game.world_mut().set_human(Some(other));
    let dir = f4x_def::testdir::TestDir::new("client-seat");
    let file = dir.join("seat.save");
    app.save_to(&file);
    app.load_from(&file).expect("the game loads");
    assert_eq!(app.me, other, "the client sits where the human is");
    headless::take_draws();
}

pub(super) fn app_with_art(test: &str) -> Option<App> {
    let app = App::for_test_with_art();
    if app.is_none() {
        eprintln!("SKIPPED {test}: no local art (assets-local/art)");
    }
    headless::take_draws();
    app
}

pub(super) fn frame(app: &mut App, input: &Input) -> Vec<Draw> {
    headless::take_draws();
    app.frame(input);
    headless::take_draws()
}

pub(super) fn finite(draws: &[Draw]) -> bool {
    let ok = |v: f32| v.is_finite();
    draws.iter().all(|d| match d {
        Draw::Rect { rect, .. } => ok(rect.0) && ok(rect.1) && ok(rect.2) && ok(rect.3),
        Draw::Line { from, to, .. } => ok(from.0) && ok(from.1) && ok(to.0) && ok(to.1),
        Draw::Circle { at, radius, .. } => ok(at.0) && ok(at.1) && ok(*radius),
        Draw::Texture { at, size } => ok(at.0) && ok(at.1) && ok(size.0) && ok(size.1),
        Draw::Text { at, .. } => ok(at.0) && ok(at.1),
        Draw::Triangle(_) | Draw::Clear(_) | Draw::Clip(_) => true,
    })
}

pub(super) struct Opener {
    pub name: &'static str,
    pub open: fn(&mut App),
}

macro_rules! openers {
    ($($name:literal => |$app:ident| $body:expr),* $(,)?) => {
        &[$(Opener { name: $name, open: |$app| { $body; } }),*]
    };
}

pub(super) const OPENERS: &[Opener] = openers![
    "city" => |a| a.open_first_city(),
    "magic" => |a| a.open_magic(),
    "alchemy" => |a| a.open_magic_alchemy(),
    "diplomacy list" => |a| a.open_test_diplomacy_list(),
    "astrologer" => |a| a.open_test_astrologer(),
    "spellbook" => |a| a.open_spellbook(),
    "apprentice" => |a| a.open_apprentice(),
    "research" => |a| a.open_research_choice(),
    "army list" => |a| a.open_army_list(),
    "items" => |a| a.open_item_screen(),
    "game over" => |a| a.open_test_game_over(),
    "hall of fame" => |a| a.open_hall_of_fame(),
    "credits" => |a| a.open_credits(),
    "enemy city" => |a| a.open_first_enemy_city(),
    "outpost" => |a| a.open_first_outpost(false),
    "new outpost" => |a| a.open_first_outpost(true),
    "unit list" => |a| a.open_first_unit_list(),
    "city list" => |a| a.open_city_list(),
    "upkeep" => |a| a.open_test_upkeep(),
    "extra mana" => |a| a.open_test_extra_mana(),
    "wizard pick" => |a| a.open_test_wizard_pick(),
    "global pick" => |a| a.open_test_global_pick(),
    "level up" => |a| a.open_test_level_up(),
    "fizzle" => |a| a.open_test_fizzle(),
    "city select" => |a| a.open_test_city_select(),
    "pick box" => |a| a.open_test_pick(),
    "attack box" => |a| a.open_test_auto_attack(false),
    "creation" => |a| a.open_creation(),
    "options" => |a| a.open_options(),
    "slots" => |a| a.open_slots(true),
    "settings" => |a| a.open_settings(),
    "main menu" => |a| a.open_main_menu(),
    "intro" => |a| a.open_intro(),
    "advisor menu" => |a| a.open_advisor_menu(),
    "craft enchant" => |a| a.open_craft(f4x_core::item::crafting::Craft::EnchantItem),
    "craft artifact" => |a| a.open_craft(f4x_core::item::crafting::Craft::CreateArtifact),
    "warning" => |a| a.open_test_warning(),
    "chancellor" => |a| a.open_test_chancellor(false),
    "chancellor long" => |a| a.open_test_chancellor(true),
];
