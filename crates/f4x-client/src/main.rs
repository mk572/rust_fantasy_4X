//! The desktop client: reads the core's state and draws it, never mutating the
//! world except by sending commands.

mod action_button_art;
mod advisor;
mod advisor_screen;
mod alchemy_art;
mod alias;
mod army_screen;
mod art;
mod asset_check;
mod attack_prompt;
mod attack_war;
mod audio;
mod autobuild_dialog;
mod battle_anim;
mod battle_city_base;
mod battle_ground;
mod battle_info;
mod battle_screen;
mod battle_turn;
mod bigbook;
mod built_popup;
mod cast_anyway;
mod chancellor;
mod city_border;
mod city_list_screen;
mod city_pick;
mod city_screen;
mod city_scroll;
mod city_select;
mod cityscape;
mod client_settings;
mod combat_result;
mod console_screen;
mod craft_art;
mod craft_screen;
mod create_screen;
mod credits_screen;
mod custom_screen;
mod cycle;
mod diplomacy_list_screen;
mod diplomacy_prompt;
mod diplomacy_screen;
mod diplomacy_text;
mod diplomacy_trade;
mod edge_scroll;
mod end_scene;
mod enemy_city_screen;
mod event_message;
mod event_popup;
mod extra_mana;
mod fighter_pick;
mod finished_city;
mod first_run;
mod fled_notice;
mod font;
mod font_ramp;
mod frame;
mod frame_cache;
mod game_over_screen;
mod gem;
mod global_pick;
mod global_spell;
mod hall_of_fame;
mod help_check;
mod help_popup;
mod hotkeys;
mod icon_art;
mod input;
mod intro_screen;
mod issue_screen;
mod item_screen;
mod language;
mod learn_spell;
mod level_up;
mod magic_screen;
mod map_draw;
mod map_slide;
mod menu_bar_art;
mod menu_screen;
mod modal;
mod mods_screen;
mod neutral_art;
mod newgame_button_art;
mod newgame_flow;
mod newgame_picks;
mod offer_prompt;
mod options_screen;
mod order_menu;
mod outpost_screen;
mod pack_set;
mod page;
mod page_turn;
mod panel_button_art;
mod plane_shift_anim;
mod plank_button_art;
mod player_files;
mod pointer;
mod preferences;
mod production_screen;
mod queue_draft;
mod resolution;
mod resource_breakdown;
mod resurrect_prompt;
mod revised;
mod river_art;
mod road_plan;
mod scroll;
mod sell_prompt;
mod setting_set_box;
mod settings_screen;
mod ship_art;
mod site_prompt;
mod spell_fx;
mod spell_help;
mod spell_sight;
mod spellbook;
mod square_anim;
mod start_menu_art;
mod step_view;
mod summon_scene;
mod surveyor;
mod temp_effect_view;
mod terrain_pick;
#[cfg(test)]
mod test_app;
use f4x_lang::{names, text};
mod turn_seats;
mod ui;
mod undead_scene;
mod unit_list_screen;
mod unit_screen;
mod unit_sheet;
mod unit_task;
mod unit_window;
mod upkeep_prompt;
mod view;
mod wizard_anim;
mod wizard_pick;
mod wizard_screen;
mod wood_button_art;
mod wrath_scene;

use std::path::{Path, PathBuf};

use input::Input;
use macroquad::prelude::*;

use view::App;

/// The client's own tables (which asset a game element uses, the keys): shipped with the client,
/// not with the rules. Nothing overrides them yet (modding comes later); the pictures and sounds are
/// the only files read from outside the repository (`--assets`, `--audio`).
const CLIENT_CONTENT: &str = "crates/f4x-client/content";

/// A shipped file of the game, under the game folder (`f4x_extract::paths`).
fn shipped(relative: &str) -> PathBuf {
    f4x_extract::paths::game_file(relative)
}

struct Options {
    /// `--data DIR`: the folder of the pictures, sounds and saves, instead of the per-user one.
    data: Option<PathBuf>,
    /// `--mod DIR`, as often as wanted: the folders of the mods, in load order (the last wins;
    /// `docs/modding.md`). Each has a `mod.ron`.
    mod_dirs: Vec<PathBuf>,
    assets: PathBuf,
    seed: u64,
    /// `--seed` was given: every new game uses it. Without it each game gets a seed of its own.
    seed_given: bool,
    /// Save a screenshot after a few frames and quit (for automated checks).
    shot: Option<PathBuf>,
    /// With `--shot`, open the city screen first.
    city: bool,
    /// With `--shot --city`, open the auto-builder dialog over it.
    autobuild: bool,
    /// With `--shot --city`, open the question to sell the city's first building.
    sell: bool,
    /// With `--shot --city`, open the list to choose what to build.
    choose: bool,
    /// With `--choose`, pick the first unit in the list instead of the current production.
    choose_unit: bool,
    /// With `--shot`, open the magic screen first.
    magic: bool,
    /// With `--shot`, open the diplomacy list with every rival met.
    diplomacy: bool,
    /// With `--shot`, open the Astrologer with every rival met.
    astrologer: bool,
    /// With `--shot`, open the magic screen with the alchemy window.
    alchemy: bool,
    /// With `--shot`, open this wizard's sheet first (0 is you; a rival's shows as if met).
    wizard: Option<u8>,
    /// With `--shot`, open the diplomacy screen with the first rival (`--talk MENU`, `--mood N`).
    talk: Option<String>,
    /// With `--talk`, make the relation about this much (-100 to 100).
    mood: i32,
    /// With `--shot`, open the spell book, the Apprentice or the research choice first.
    spells: bool,
    /// With `--spells`, the filter of the book (all, known, overland or battle) and its sort (name or cost).
    spells_view: Option<String>,
    apprentice: bool,
    research: bool,
    /// With `--shot`, warp the magic nodes and show the first one.
    warp_nodes: bool,
    /// With `--shot`, show this scene: win, lose, conquest or return.
    scene: Option<String>,
    /// With `--shot`, take it this many seconds after the start instead of at the third frame.
    shot_after: Option<f64>,
    /// With `--shot`, explore the whole map first.
    reveal: bool,
    /// With `--shot`, put the top-left of the map view at this tile.
    at: Option<(f32, f32)>,
    /// Open the wizard creation screen at once, skipping the start menu.
    create: bool,
    create_step: Option<String>,
    /// With `--shot`, show the start menu.
    menu: bool,
    /// With `--shot`, show the new-game options.
    options: bool,
    custom: bool,
    /// With `--custom` or `--game-settings`, the tab to show, or `load` or `save`.
    custom_tab: Option<String>,
    /// With `--shot`, show the save slots (as if opened from the start menu).
    slots: bool,
    /// With `--shot`, show the Settings screen.
    settings: bool,
    game_settings: bool,
    /// With `--shot`, open an advisor: 0 to 8 for the advisors, 9 for the list.
    advisor: Option<usize>,
    /// With `--shot`, ask how much mana an automatic fight may spend.
    auto_attack: bool,
    attack_box: bool,
    pick_box: bool,
    crowd: bool,
    /// With `--shot`, open the help for this point of the screen (320 by 200 coordinates).
    help_at: Option<(i32, i32)>,
    /// With `--shot --city`, open the description of this building (an id) in a help pop-up.
    help_building: Option<String>,
    /// With `--shot`, show this scene of the opening movie (0 to 12), at full brightness.
    intro: Option<usize>,
    /// With `--advisor 0`: describe the square at this column and row.
    survey_at: Option<(u32, u32)>,
    /// With `--shot`, open the city picker in the side panel, listing every city.
    pick_city: bool,
    /// With `--shot`, show the Chancellor's scroll with made-up news (`--long` for a tall one).
    scroll: Option<bool>,
    /// Skip the creation screen and play the default wizard.
    quick: bool,
    /// With `--shot`, fight a test battle first.
    battle: bool,
    /// With `--shot`, select the starting stack first.
    select: bool,
    /// With `--shot`, open the army list first.
    armies: bool,
    cities: bool,
    outpost: Option<bool>,
    capital_name: bool,
    unit_list: bool,
    site: Option<String>,
    battle_site: Option<String>,
    battle_field: Option<String>,
    enemy_city: bool,
    score: bool,
    items: bool,
    hall: bool,
    hall_demo: bool,
    credits: bool,
    warn_box: bool,
    road: bool,
    craft: Option<f4x_core::item::crafting::Craft>,
    /// With `--shot`, run the human out of gold and mana and open the upkeep prompt.
    upkeep: bool,
    /// With `--shot`, open the extra-mana slider of Disenchant Area, a third of the way along.
    extra_mana: bool,
    breakdown: Option<String>,
    /// With `--shot`, open the portrait picker of a spell aimed at a wizard.
    wizard_pick: bool,
    global_pick: bool,
    /// With `--shot`, make the human wizard this offer first: `hero`, `mercenaries` or `item`.
    offer: Option<String>,
    event: Option<String>,
    /// With `--shot`, announce this finished building (an id).
    built: Option<String>,
    /// With `--shot --city`, dress the city: spells, `ward:REALM`, `sold`, `built:ID`.
    city_fx: Option<String>,
    /// Announce this spell (an id) as just learned; `--learn-at` starts the animation that many seconds in.
    learn: Option<String>,
    /// With `--spells` or `--apprentice`: show a page turn (`forward` or `back`) `--turn-at` seconds in.
    turn: Option<String>,
    turn_at: f64,
    /// Show this global spell (an id) being cast, by `--global-by` (a player number, 0 you) and `--global-at` seconds in.
    global: Option<String>,
    /// Show the summon scene of this spell (an id), by `--global-by` and `--global-at`.
    summon: Option<String>,
    /// Show the undead rising scene: `zombies` or `undead`, by `--global-at`.
    undead: Option<String>,
    /// Show the city-spell scroll of this spell (an id) on the first city, by `--global-by` and `--global-at`.
    city_scroll: Option<String>,
    /// Show the square animation of this spell (an id) on the first city, `--global-at` seconds in.
    square: Option<String>,
    /// Show the animation of this spell (an id) on wizard `--global-by`, `--global-at` seconds in.
    wizard_spell: Option<String>,
    global_by: u8,
    global_at: f64,
    learn_at: f64,
    /// With `--shot`, show the Spell of Mastery announcement of `--global-by`, `--global-at` seconds in.
    mastery: bool,
    /// With `--shot`, show the box of a spell that fizzled.
    fizzle: bool,
    /// With `--shot`, show Nature's Wrath striking player `--global-by`.
    wrath: bool,
    /// With `--shot`, show the box that announces a hero's new level.
    level_up: bool,
    /// With `--shot`, show the notices of a dispel: `city`, `unit`, `battle` or `field`.
    dispelled: Option<String>,
    /// With `--shot`, show the combat results scroll: `won`, `lost`, `fled`, `exhausted`, `rampage`, `ruins`, `raiders`, `city` or `raze`.
    results: Option<String>,
    /// With `--shot`, open the sheet of this unit of the stack (or of the test battle).
    sheet: Option<usize>,
    /// With `--sheet`, first put this lasting spell (an id) on the unit, cast by you.
    sheet_spell: Option<String>,
    /// With `--sheet-spell`, also click the spell's line so the question is open.
    sheet_ask: bool,
    /// With `--shot`, end this many turns first.
    turns: u32,
    audio: PathBuf,
    /// Play no sound.
    mute: bool,
    art_scale: Option<u8>,
    /// Play one sound at start-up and quit after three seconds: `--hear soundfx:2`.
    hear: Option<(audio::Archive, u16)>,
    /// Start from a saved game.
    load: Option<PathBuf>,
    /// Save the game (after any `--turns`) before carrying on.
    save: Option<PathBuf>,
}

fn parse_args(args: impl Iterator<Item = String>) -> Result<Options, String> {
    let mut args = args;
    let mut o = Options {
        data: None,
        mod_dirs: Vec::new(),
        assets: "assets-local/art".into(),
        audio: "assets-local/audio".into(),
        mute: false,
        art_scale: None,
        hear: None,
        seed: 1,
        seed_given: false,
        shot: None,
        city: false,
        autobuild: false,
        sell: false,
        choose: false,
        choose_unit: false,
        warp_nodes: false,
        scene: None,
        shot_after: None,
        magic: false,
        diplomacy: false,
        astrologer: false,
        alchemy: false,
        wizard: None,
        talk: None,
        mood: 0,
        spells: false,
        spells_view: None,
        apprentice: false,
        research: false,
        create: false,
        create_step: None,
        menu: false,
        options: false,
        custom: false,
        custom_tab: None,
        slots: false,
        settings: false,
        game_settings: false,
        advisor: None,
        intro: None,
        auto_attack: false,
        attack_box: false,
        pick_box: false,
        crowd: false,
        help_at: None,
        help_building: None,
        survey_at: None,
        pick_city: false,
        scroll: None,
        reveal: false,
        at: None,
        quick: false,
        select: false,
        battle: false,
        turns: 0,
        load: None,
        save: None,
        sheet: None,
        sheet_spell: None,
        sheet_ask: false,
        armies: false,
        cities: false,
        outpost: None,
        capital_name: false,
        unit_list: false,
        site: None,
        battle_site: None,
        battle_field: None,
        enemy_city: false,
        score: false,
        items: false,
        hall: false,
        hall_demo: false,
        credits: false,
        warn_box: false,
        road: false,
        craft: None,
        offer: None,
        event: None,
        built: None,
        city_fx: None,
        learn: None,
        turn: None,
        turn_at: 0.0,
        global: None,
        summon: None,
        undead: None,
        city_scroll: None,
        square: None,
        wizard_spell: None,
        global_by: 0,
        global_at: 0.0,
        learn_at: 0.0,
        mastery: false,
        fizzle: false,
        wrath: false,
        level_up: false,
        dispelled: None,
        results: None,
        upkeep: false,
        extra_mana: false,
        breakdown: None,
        wizard_pick: false,
        global_pick: false,
    };
    while let Some(a) = args.next() {
        let mut value = |name: &str| args.next().ok_or(format!("{name} needs a value"));
        match a.as_str() {
            "--data" => o.data = Some(value("--data")?.into()),
            "--mod" => o.mod_dirs.push(value("--mod")?.into()),
            "--assets" => o.assets = value("--assets")?.into(),
            "--audio" => o.audio = value("--audio")?.into(),
            "--mute" => o.mute = true,
            "--art-scale" => {
                o.art_scale = Some(
                    value("--art-scale")?
                        .parse()
                        .map_err(|_| "--art-scale takes 1, 2 or 4".to_string())?,
                )
            }
            "--hear" => {
                let v = value("--hear")?;
                o.hear = v
                    .split_once(':')
                    .and_then(|(a, n)| Some((audio::Archive::named(a)?, n.parse().ok()?)));
                if o.hear.is_none() {
                    return Err("--hear takes ARCHIVE:ENTRY, e.g. soundfx:2".into());
                }
            }
            "--seed" => {
                o.seed_given = true;
                o.seed = value("--seed")?
                    .parse()
                    .map_err(|_| "--seed must be a number")?
            }
            "--shot" => o.shot = Some(value("--shot")?.into()),
            "--city" => o.city = true,
            "--autobuild" => o.autobuild = true,
            "--sell" => o.sell = true,
            "--choose" => o.choose = true,
            "--choose-unit" => {
                o.choose = true;
                o.choose_unit = true;
            }
            "--warp-nodes" => o.warp_nodes = true,
            "--scene" => o.scene = Some(value("--scene")?),
            "--shot-after" => {
                o.shot_after = Some(
                    value("--shot-after")?
                        .parse()
                        .map_err(|_| "--shot-after must be a number of seconds")?,
                )
            }
            "--select" => o.select = true,
            "--armies" => o.armies = true,
            "--cities" => o.cities = true,
            "--score" => o.score = true,
            "--items" => o.items = true,
            "--hall" => o.hall = true,
            "--hall-demo" => o.hall_demo = true,
            "--credits" => o.credits = true,
            "--warn-box" => o.warn_box = true,
            "--road" => o.road = true,
            "--craft" => {
                o.craft = Some(match value("--craft")?.as_str() {
                    "enchant" => f4x_core::item::crafting::Craft::EnchantItem,
                    "artifact" => f4x_core::item::crafting::Craft::CreateArtifact,
                    _ => return Err("--craft must be enchant or artifact".into()),
                })
            }
            "--enemy-city" => o.enemy_city = true,
            "--capital-name" => o.capital_name = true,
            "--unit-list" => o.unit_list = true,
            "--battle-site" => o.battle_site = Some(value("--battle-site")?),
            "--battle-field" => o.battle_field = Some(value("--battle-field")?),
            "--site" => o.site = Some(value("--site")?),
            "--outpost" => o.outpost = Some(false),
            "--outpost-new" => o.outpost = Some(true),
            "--upkeep" => o.upkeep = true,
            "--extra-mana" => o.extra_mana = true,
            "--breakdown" => o.breakdown = Some(value("--breakdown")?),
            "--wizard-pick" => o.wizard_pick = true,
            "--global-pick" => o.global_pick = true,
            "--offer" => o.offer = Some(value("--offer")?),
            "--event" => o.event = Some(value("--event")?),
            "--dispelled" => o.dispelled = Some(value("--dispelled")?),
            "--fizzle" => o.fizzle = true,
            "--wrath" => o.wrath = true,
            "--mastery" => o.mastery = true,
            "--level-up" => o.level_up = true,
            "--built" => o.built = Some(value("--built")?),
            "--city-fx" => o.city_fx = Some(value("--city-fx")?),
            "--learn" => o.learn = Some(value("--learn")?),
            "--turn" => o.turn = Some(value("--turn")?),
            "--turn-at" => {
                o.turn_at = value("--turn-at")?
                    .parse()
                    .map_err(|_| "--turn-at must be a number of seconds")?
            }
            "--global" => o.global = Some(value("--global")?),
            "--summon" => o.summon = Some(value("--summon")?),
            "--undead" => o.undead = Some(value("--undead")?),
            "--square" => o.square = Some(value("--square")?),
            "--wizard-spell" => o.wizard_spell = Some(value("--wizard-spell")?),
            "--city-scroll" => o.city_scroll = Some(value("--city-scroll")?),
            "--global-by" => {
                o.global_by = value("--global-by")?
                    .parse()
                    .map_err(|_| "--global-by must be a player number")?
            }
            "--global-at" => {
                o.global_at = value("--global-at")?
                    .parse()
                    .map_err(|_| "--global-at must be a number of seconds")?
            }
            "--learn-at" => {
                o.learn_at = value("--learn-at")?
                    .parse()
                    .map_err(|_| "--learn-at must be a number of seconds")?
            }
            "--results" => o.results = Some(value("--results")?),
            "--sheet" => {
                o.sheet = Some(
                    value("--sheet")?
                        .parse()
                        .map_err(|_| "--sheet must be a unit number")?,
                )
            }
            "--sheet-spell" => o.sheet_spell = Some(value("--sheet-spell")?),
            "--sheet-ask" => o.sheet_ask = true,
            "--battle" => o.battle = true,
            "--magic" => o.magic = true,
            "--diplomacy" => o.diplomacy = true,
            "--astrologer" => o.astrologer = true,
            "--alchemy" => o.alchemy = true,
            "--wizard" => {
                o.wizard = Some(
                    value("--wizard")?
                        .parse()
                        .map_err(|_| "--wizard must be a player number")?,
                )
            }
            "--talk" => o.talk = Some(value("--talk")?),
            "--mood" => {
                o.mood = value("--mood")?
                    .parse()
                    .map_err(|_| "--mood must be a number")?
            }
            "--spells" => o.spells = true,
            "--spells-view" => o.spells_view = Some(value("--spells-view")?),
            "--apprentice" => o.apprentice = true,
            "--research" => o.research = true,
            "--create" => o.create = true,
            "--create-step" => {
                o.create = true;
                o.create_step = Some(value("--create-step")?);
            }
            "--menu" => o.menu = true,
            "--pick-city" => o.pick_city = true,
            "--options" => o.options = true,
            "--custom" => o.custom = true,
            "--custom-tab" => o.custom_tab = Some(value("--custom-tab")?),
            "--slots" => o.slots = true,
            "--settings" => o.settings = true,
            "--game-settings" => o.game_settings = true,
            "--survey-at" => {
                let v = value("--survey-at")?;
                // "city" is the first city's square.
                o.survey_at = if v == "city" {
                    Some((u32::MAX, 0))
                } else {
                    v.split_once(',')
                        .and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?)))
                };
                if o.survey_at.is_none() {
                    return Err("--survey-at takes X,Y or city".into());
                }
            }
            "--advisor" => {
                o.advisor = Some(
                    value("--advisor")?
                        .parse()
                        .map_err(|_| "--advisor must be a number, 0 to 8")?,
                )
            }
            "--auto-attack" => o.auto_attack = true,
            "--attack-box" => o.attack_box = true,
            "--pick-box" => o.pick_box = true,
            "--crowd" => o.crowd = true,
            "--help-at" => {
                let v = value("--help-at")?;
                let (x, y) = v.split_once(',').ok_or("--help-at takes X,Y")?;
                o.help_at = Some((
                    x.parse().map_err(|_| "--help-at takes X,Y")?,
                    y.parse().map_err(|_| "--help-at takes X,Y")?,
                ));
            }
            "--help-building" => o.help_building = Some(value("--help-building")?),
            "--intro" => {
                o.intro = Some(
                    value("--intro")?
                        .parse()
                        .map_err(|_| "--intro must be a scene number, 0 to 12")?,
                )
            }
            "--scroll" => o.scroll = Some(false),
            "--scroll-long" => o.scroll = Some(true),
            "--reveal" => o.reveal = true,
            "--at" => {
                let v = value("--at")?;
                let (x, y) = v.split_once(',').ok_or("--at wants X,Y")?;
                o.at = Some((
                    x.parse().map_err(|_| "--at X is a number")?,
                    y.parse().map_err(|_| "--at Y is a number")?,
                ));
            }
            "--quick" => o.quick = true,
            "--load" => o.load = Some(value("--load")?.into()),
            "--save" => o.save = Some(value("--save")?.into()),
            "--turns" => {
                o.turns = value("--turns")?
                    .parse()
                    .map_err(|_| "--turns must be a number")?
            }
            other => return Err(format!("unknown argument {other:?}")),
        }
    }
    Ok(o)
}

fn window_conf() -> Conf {
    Conf {
        window_title: "Fantasy 4X".to_string(),
        window_width: 1280,
        window_height: 800,
        high_dpi: true,
        ..Default::default()
    }
}

/// Decide the game and data folders (`f4x_extract::paths`), make the data folder with its `saves/`
/// and make it the working directory, so `assets-local/` and `saves/` resolve there.
fn enter_data_folder(data: Option<&Path>) -> Result<f4x_extract::paths::Roots, String> {
    use f4x_extract::paths;
    let cwd = std::env::current_dir().map_err(|e| format!("no working directory: {e}"))?;
    let exe = std::env::current_exe().map_err(|e| format!("no program path: {e}"))?;
    let env = |name: &str| std::env::var(name).ok();
    let roots = paths::locate(&paths::Inputs {
        os: paths::Os::current(),
        cwd: &cwd,
        exe: &exe,
        env: &env,
        data_override: data,
    })?;
    // An absolute game folder: the working directory is about to change.
    let game = std::fs::canonicalize(&roots.game).unwrap_or(roots.game);
    std::fs::create_dir_all(roots.data.join("saves"))
        .map_err(|e| format!("cannot make {}: {e}", roots.data.display()))?;
    std::env::set_current_dir(&roots.data)
        .map_err(|e| format!("cannot enter {}: {e}", roots.data.display()))?;
    // Settings an earlier version kept in `saves/` move to `settings/`.
    if let Err(e) = player_files::migrate(Path::new(".")) {
        eprintln!("could not move the settings from saves/ to settings/: {e}");
    }
    paths::set_game_dir(game.clone());
    let data = std::fs::canonicalize(&roots.data).unwrap_or(roots.data);
    Ok(f4x_extract::paths::Roots { game, data })
}

#[macroquad::main(window_conf)]
async fn main() {
    let options = match parse_args(std::env::args().skip(1)) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("{e}\nusage: f4x-client [--data DIR] [--mod DIR]... [--assets DIR] [--audio DIR] [--mute] [--art-scale 1|2|4] [--hear ARCHIVE:ENTRY] [--seed N] [--load FILE] [--save FILE] [--shot FILE [--city [--autobuild|--sell|--choose|--choose-unit] [--city-fx LIST]] [--warp-nodes] [--scene win|lose|mastery_lost|conquest|conquest_by_wizard|return|parade] [--shot-after SECONDS] [--magic] [--diplomacy] [--astrologer] [--alchemy] [--wizard N] [--talk MENU [--mood N]] [--spells [--spells-view all|known|overland|battle[,cost]]] [--apprentice] [--research] [--create] [--create-step wizard|portrait|name|picks|spells|race|banner|custom-NAME] [--options] [--custom | --game-settings [--custom-tab TAB|load|save]] [--menu] [--slots] [--settings] [--advisor N [--survey-at X,Y]] [--scroll|--scroll-long] [--quick] [--select] [--armies] [--cities] [--outpost|--outpost-new] [--capital-name] [--unit-list] [--site ask|found|treasure] [--battle-site FEATURE] [--enemy-city] [--score] [--items] [--hall] [--hall-demo] [--warn-box] [--craft enchant|artifact] [--offer KIND] [--event KIND] [--fizzle] [--wrath [--global-by N] [--global-at SECONDS]] [--mastery [--global-by N] [--global-at SECONDS]] [--level-up] [--dispelled city|unit|battle|field] [--built ID] [--learn SPELL [--learn-at SECONDS]] [--turn forward|back [--turn-at SECONDS]] [--global SPELL [--global-by N] [--global-at SECONDS]] [--summon SPELL [--global-by N] [--global-at SECONDS]] [--undead zombies|undead [--global-at SECONDS]] [--square SPELL [--global-at SECONDS]] [--wizard-spell SPELL [--global-by N] [--global-at SECONDS]] [--city-scroll SPELL [--global-by N] [--global-at SECONDS]] [--results won|lost|fled|exhausted|rampage|ruins|raiders|city|raze] [--upkeep] [--extra-mana] [--breakdown food|production|gold|power|research (with --city)] [--wizard-pick] [--global-pick] [--attack-box] [--pick-box] [--crowd (with --city: fourteen units in the city, list scrolled one row)] [--sheet N [--sheet-spell ID [--sheet-ask]]] [--turns N]]");
            std::process::exit(2);
        }
    };
    // Find the shipped files and the player's folder (saves, pictures) and work from the latter.
    let roots = match enter_data_folder(options.data.as_deref()) {
        Ok(roots) => roots,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    let client_content = shipped(CLIENT_CONTENT);
    let layers = [client_content.as_path()];
    let settings = match client_settings::ClientSettings::load(&layers) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("could not load the client settings: {e}");
            std::process::exit(1);
        }
    };
    let lang_content = shipped(f4x_lang::LANG_CONTENT);
    let lang_layers = [lang_content.as_path()];
    let language = language::initial(
        &lang_layers,
        language::saved(Path::new(language::FILE)),
        &settings.language,
    );
    let texts = match text::load_texts(&lang_layers, &language) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("could not load the messages: {e}");
            std::process::exit(1);
        }
    };
    // A player with no pictures yet is offered the setup program (it needs the messages, so it is here).
    let facts = first_run::Facts {
        game: &roots.game,
        data: &roots.data,
        automated: options.shot.is_some() || options.hear.is_some(),
    };
    let exe = std::env::current_exe().unwrap_or_default();
    if first_run::offer(&facts, &exe, f4x_extract::paths::Os::current(), &texts) {
        return;
    }
    let automated = options.shot.is_some() || options.hear.is_some();
    // The mods, then the content: each mod's `content/` folder, the last mod first, then the shipped
    // one. Every problem of every manifest and file is shown at once, with the layer each came from.
    // (The mods' client data and text are read by tasks 1001 and 1002.)
    // The mods the player turned on (`settings/mods.ron`, the screen of the start menu), then the ones
    // given with `--mod`, which load after them.
    let mods_root = shipped(mods_screen::FOLDER);
    let found_mods = mods_screen::discover(&mods_root);
    let mod_dirs: Vec<PathBuf> = mods_screen::dirs_of(
        &found_mods,
        &mods_screen::saved(Path::new(mods_screen::FILE)),
    )
    .into_iter()
    .chain(options.mod_dirs.iter().cloned())
    .collect();
    let mods = match f4x_def::modding::ModList::load(&mod_dirs, f4x_def::modding::GAME_VERSION) {
        Ok(m) => m,
        Err(e) => {
            let rows = issue_screen::rows(&e.issues, &texts, |file| {
                issue_screen::unloaded_mod_layer(file, &texts)
            });
            issue_screen::stop(
                &texts,
                automated,
                "content_issue.title_start_refused",
                "content_issue.intro_refused",
                rows,
            )
            .await
        }
    };
    let shipped_content = shipped(f4x_def::SHIPPED_CONTENT);
    let mod_content = mods.layers(f4x_def::modding::Part::Content);
    let content_dirs: Vec<&Path> = mod_content
        .iter()
        .map(PathBuf::as_path)
        .chain([shipped_content.as_path()])
        .collect();
    // The art and sounds of the mods, the winner first: each is looked up there before the player's own
    // tree (`docs/modding.md` "Assets").
    let mod_assets = mods.layers(f4x_def::modding::Part::Assets);
    let mod_art: Vec<PathBuf> = mod_assets.iter().map(|d| d.join("art")).collect();
    // The mods' text, names and languages go before the game's (`docs/modding.md`). The messages of the
    // screens above were the game's alone, as the mods were not known yet.
    let mod_text = mods.layers(f4x_def::modding::Part::Text);
    // The client's data (`client/` of each mod over the game's own).
    let client_dirs: Vec<PathBuf> = mods
        .layers(f4x_def::modding::Part::Client)
        .into_iter()
        .chain([client_content.clone()])
        .collect();
    let layers: Vec<&Path> = client_dirs.iter().map(PathBuf::as_path).collect();
    let settings = match client_settings::ClientSettings::load(&layers) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("could not load the client settings: {e}");
            std::process::exit(1);
        }
    };
    let lang_dirs: Vec<PathBuf> = mod_text
        .iter()
        .cloned()
        .chain([lang_content.clone()])
        .collect();
    let lang_layers: Vec<&Path> = lang_dirs.iter().map(PathBuf::as_path).collect();
    let language = language::initial(
        &lang_layers,
        language::saved(Path::new(language::FILE)),
        &settings.language,
    );
    let texts = match text::load_texts(&lang_layers, &language) {
        Ok(t) => t,
        Err(e) => {
            eprintln!("could not load the messages of the mods: {e}");
            std::process::exit(1);
        }
    };
    let layer = |file: &str| issue_screen::layer_name(file, &mods, &texts);
    let mut content = match f4x_def::load::load_content_layers(&content_dirs) {
        Ok(c) => c,
        Err(e) => {
            let rows = issue_screen::rows(&e.issues, &texts, layer);
            issue_screen::stop(
                &texts,
                automated,
                "content_issue.title_start_refused",
                "content_issue.intro_refused",
                rows,
            )
            .await
        }
    };
    // A save records the mods the game is played with.
    content.mods = mods.records();
    // A help that cannot be read stops the start, as the content does: the game does not go on
    // quietly without it. A bad topic inside a readable help is left out and reported.
    let (help, help_left_out) = match f4x_def::load::load_help_checked(
        &[&lang_layers[..], &layers[..]].concat(),
        &language,
    ) {
        Ok(h) => h,
        Err(e) => {
            let rows = issue_screen::rows(&e.issues, &texts, |_| {
                texts.get("content_issue.layer_shipped", &f4x_lang::text::Args::new())
            });
            issue_screen::stop(
                &texts,
                automated,
                "content_issue.title_start_refused",
                "content_issue.intro_refused",
                rows,
            )
            .await
        }
    };
    let help = match f4x_lang::symbol::expand_help(help) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("could not load the help: {e}");
            std::process::exit(1);
        }
    };
    let left_out: Vec<_> = content
        .rules
        .degraded
        .iter()
        .chain(&help_left_out)
        .cloned()
        .collect();
    if !left_out.is_empty() {
        let rows = issue_screen::rows(&left_out, &texts, layer);
        issue_screen::tell(
            &texts,
            automated,
            "content_issue.title_start_degraded",
            "content_issue.intro_degraded",
            rows,
        )
        .await;
    }
    let tables = match asset_check::load_tables(&layers, &lang_layers, &content, &language) {
        Ok(tables) => tables,
        Err(e) => {
            issue_screen::stop(
                &texts,
                automated,
                "content_issue.title_other",
                "content_issue.intro_refused",
                vec![issue_screen::plain_row(e.clone())],
            )
            .await
        }
    };
    let mut app = match App::new(
        content,
        tables.names,
        texts,
        art::Art::load(
            options.assets,
            tables.spells,
            tables.units,
            tables.wizards,
            tables.icons,
        )
        .with_mods(mod_art),
        if options.seed_given {
            options.seed
        } else {
            view::fresh_seed()
        },
    ) {
        Ok(mut app) => {
            app.seed_fixed = options.seed_given;
            app
        }
        Err(e) => {
            eprintln!("could not start a game: {e}");
            std::process::exit(1);
        }
    };
    app.help = help;
    app.lang_dirs = lang_dirs.clone();
    app.mod_pool = found_mods
        .iter()
        .map(|f| f.dir.clone())
        .chain(options.mod_dirs.iter().cloned())
        .collect();
    app.content_dir = shipped_content.clone();
    app.mods_root = mods_root.clone();
    app.audio_dir = options.audio.clone();
    // The mods' keys are defaults: they come after the game's and before the player's own.
    let key_folders: Vec<&Path> = layers
        .iter()
        .rev()
        .copied()
        .chain([Path::new(player_files::FOLDER)])
        .collect();
    match hotkeys::Hotkeys::load(&key_folders) {
        Ok(keys) => app.hotkeys = keys,
        Err(e) => {
            eprintln!("{e}; the shipped keys are used");
            let line = app.text_with("log.hotkeys_failed", &text::Args::new().text("why", e));
            app.log.push(line);
        }
    }
    if !options.mute && options.shot.is_none() {
        let sound_dirs: Vec<PathBuf> = mod_assets
            .iter()
            .map(|d| d.join("audio"))
            .chain([options.audio.clone()])
            .collect();
        app.audio = audio::Audio::scan(&sound_dirs, tables.sounds);
        if !app.audio.has_files() {
            eprintln!(
                "no sound files in {}: the game is silent (f4x-extract audio)",
                options.audio.display()
            );
        }
    }
    // The pictures and sounds the mods' rows name that no layer has: the rows play without them.
    let missing = asset_check::missing_assets(&mods, &app.art, &options.audio);
    if !missing.is_empty() {
        let rows = issue_screen::rows(&missing, &app.texts, |file| {
            issue_screen::layer_name(file, &mods, &app.texts)
        });
        issue_screen::tell(
            &app.texts,
            automated,
            "content_issue.title_start_degraded",
            "content_issue.intro_degraded",
            rows,
        )
        .await;
    }
    // The event sentences: the mods' over the game's, in the player's language, or in English where
    // no layer has the language's file.
    app.event_texts = match event_message::load_layers(&lang_layers, &language) {
        Ok(texts) => texts,
        Err(e) => {
            issue_screen::stop(
                &app.texts,
                automated,
                "content_issue.title_other",
                "content_issue.intro_refused",
                vec![issue_screen::plain_row(format!("event_texts.ron: {e}"))],
            )
            .await
        }
    };
    match preferences::Preferences::from_defaults(&settings.preferences) {
        Ok(base) => app.prefs = base,
        Err(e) => {
            eprintln!("could not load the client settings: {e}");
            std::process::exit(1);
        }
    }
    app.prefs = preferences::Preferences::load(Path::new(preferences::FILE), app.prefs.clone());
    if let Some(rec) =
        f4x_def::settings::DefaultGame::load(Path::new(f4x_def::settings::DEFAULT_GAME_FILE))
    {
        app.apply_default_game(rec);
    }
    resolution::set_art_scale(options.art_scale.unwrap_or(app.prefs.art_scale));
    if let Some(path) = &options.load {
        if let Err(e) = app.load_from(path) {
            eprintln!("could not load {}: {e}", path.display());
            std::process::exit(1);
        }
    }
    app.end_turns(options.turns);
    if let Some(path) = &options.save {
        app.save_to(path);
    }
    if options.select {
        app.select_first_stack();
    }
    if options.city {
        if options.crowd {
            app.crowd_first_city();
        }
        app.open_first_city();
        if options.autobuild {
            app.open_test_autobuild();
        }
        if options.sell {
            app.open_test_sale();
        }
        if options.choose {
            app.open_test_production(options.choose_unit);
        }
        if let Some(list) = &options.city_fx {
            app.open_test_city_fx(list);
        }
        if let Some(resource) = &options.breakdown {
            app.open_test_breakdown(resource);
        }
    }
    if options.reveal {
        app.reveal_all();
    }
    if options.warp_nodes {
        app.open_test_warped_nodes();
    }
    if let Some(name) = &options.scene {
        app.open_test_scene(name);
    }
    if let Some((x, y)) = options.at {
        app.set_camera(x, y);
    }
    if options.alchemy {
        app.open_magic_alchemy();
    } else if options.magic {
        app.open_magic();
    }
    if options.diplomacy {
        app.open_test_diplomacy_list();
    }
    if options.astrologer {
        app.open_test_astrologer();
    }
    if let Some(who) = options.wizard {
        app.open_test_wizard(who);
    }
    if let Some(menu) = &options.talk {
        app.open_test_talk(menu, options.mood);
    }
    if options.spells {
        if let Some(view) = &options.spells_view {
            app.test_book_view(view);
        }
        app.open_spellbook();
    }
    if options.apprentice {
        app.open_apprentice();
    }
    if options.research {
        app.open_research_choice();
    }
    if let Some(way) = &options.turn {
        app.open_test_page_turn(way == "forward", options.turn_at);
    }
    if let Some(id) = &options.battle_site {
        app.set_test_feature(id);
    }
    if let Some(kind) = &options.battle_field {
        app.set_test_field(kind);
    }
    if options.battle {
        if options.sheet_spell.as_deref() == Some("hero") {
            app.add_test_hero();
        }
        app.open_test_battle();
    }
    if let Some(kind) = &options.battle_field {
        app.set_test_effects(kind);
    }
    if options.armies {
        app.open_army_list();
    }
    if options.items {
        app.open_item_screen();
    }
    if options.score {
        app.open_test_game_over();
    }
    if options.hall {
        app.open_hall_of_fame();
    }
    if options.road {
        app.open_test_road();
    }
    if options.warn_box {
        app.open_test_warning();
    }
    if options.credits {
        app.open_credits();
    }
    if options.hall_demo {
        app.open_test_hall_of_fame();
    }
    if let Some(craft) = options.craft {
        app.open_craft(craft);
    }
    if options.enemy_city {
        app.open_first_enemy_city();
    }
    if let Some(new) = options.outpost {
        app.open_first_outpost(new);
    }
    if let Some(kind) = &options.site {
        app.open_test_site(kind);
    }
    if options.unit_list {
        app.open_first_unit_list();
    }
    if options.capital_name {
        app.offer_capital_naming();
    }
    if options.cities {
        app.open_city_list();
    }
    if options.upkeep {
        app.open_test_upkeep();
    }
    if options.extra_mana {
        app.open_test_extra_mana();
    }
    if options.wizard_pick {
        app.open_test_wizard_pick();
    }
    if options.global_pick {
        app.open_test_global_pick();
    }
    if let Some(kind) = &options.offer {
        app.open_test_offer(kind);
    }
    if let Some(kind) = &options.event {
        app.open_test_event(kind);
    }
    if let Some(kind) = &options.dispelled {
        app.open_test_dispelled(match kind.as_str() {
            "unit" => f4x_core::world::DispelSite::Unit,
            "battle" => f4x_core::world::DispelSite::BattleUnit,
            "field" => f4x_core::world::DispelSite::Field,
            _ => f4x_core::world::DispelSite::City,
        });
    }
    if options.mastery {
        app.open_test_mastery(options.global_by, options.global_at);
    }
    if options.fizzle {
        app.open_test_fizzle();
    }
    if options.wrath {
        app.open_test_wrath(options.global_by, options.global_at);
    }
    if options.level_up {
        app.open_test_level_up();
    }
    if let Some(kind) = &options.results {
        app.open_test_results(kind);
    }
    if let Some(id) = options.global.as_deref().and_then(|a| spell_num(&app, a)) {
        app.open_test_global(id, options.global_by, options.global_at);
    }
    if let Some(id) = options
        .wizard_spell
        .as_deref()
        .and_then(|a| spell_num(&app, a))
    {
        app.open_test_wizard_anim(id, options.global_by, options.global_at);
    }
    if let Some(id) = options.square.as_deref().and_then(|a| spell_num(&app, a)) {
        app.open_test_square(id, options.global_at);
    }
    if let Some(id) = options
        .city_scroll
        .as_deref()
        .and_then(|a| spell_num(&app, a))
    {
        app.open_test_city_scroll(id, options.global_by, options.global_at);
    }
    if let Some(id) = options.summon.as_deref().and_then(|a| spell_num(&app, a)) {
        app.open_test_summon(id, options.global_by, options.global_at);
    }
    if let Some(kind) = options.undead.as_deref() {
        app.open_test_undead(kind == "zombies", 3, options.global_at);
    }
    if let Some(id) = options.learn.as_deref().and_then(|a| spell_num(&app, a)) {
        app.open_test_learn(id, options.learn_at);
    }
    if let Some(id) = options.built.as_deref().and_then(|a| building_num(&app, a)) {
        app.open_test_built(id);
    }
    if let Some(n) = options.sheet {
        app.open_test_sheet(n, options.sheet_spell.as_deref(), options.sheet_ask);
    }
    if options.pick_city {
        app.open_test_city_select();
    }
    if let Some((x, y)) = options.survey_at {
        app.start_surveyor();
        app.survey_probe = if x == u32::MAX {
            app.game.economy().cities().first().map(|c| c.2)
        } else {
            Some(f4x_core::map::Position {
                plane: f4x_core::map::Plane::Arcanus,
                x,
                y,
            })
        };
    }
    if let Some(n) = options.advisor {
        if n > 8 {
            app.open_advisor_menu();
        } else {
            app.open_advisor(n);
        }
    }
    if let Some(long) = options.scroll {
        app.open_test_chancellor(long);
    }
    if options.create {
        match &options.create_step {
            Some(step) => app.open_creation_at(step),
            None => app.open_creation(),
        }
    } else if options.custom || options.game_settings {
        let tab = options.custom_tab.as_deref().unwrap_or("version");
        app.open_test_custom(options.game_settings, tab);
    } else if options.options {
        app.open_options();
    } else if options.slots {
        app.open_slots(true);
    } else if options.settings {
        app.open_settings();
    } else if options.pick_box {
        app.open_test_pick();
    } else if options.auto_attack || options.attack_box {
        app.open_test_auto_attack(options.attack_box);
    } else if let Some(scene) = options.intro {
        app.open_intro_at(scene);
    } else if options.menu {
        app.open_main_menu();
    } else if options.shot.is_none() && options.load.is_none() && !options.quick {
        app.open_intro();
    }
    app.help_ui.probe = options.help_at;
    app.help_ui.probe_building = options.help_building.clone();
    let mut frames = 0;
    if let Some(key) = options.hear {
        if app.audio.can_play(key) {
            println!("playing {key:?}");
        } else {
            eprintln!("{key:?}: no such sound file, or it does not decode");
        }
    }
    loop {
        let input = Input::read();
        // A list of what is wrong with a load is all the player sees until it is answered.
        if let Some(dialog) = app.issue_dialog.as_mut() {
            if let Some(button) = dialog.frame() {
                let then = dialog.then.clone();
                app.issue_dialog = None;
                let loaded = match (then, button) {
                    (issue_screen::Then::LoadAnyway(path), 1)
                    | (issue_screen::Then::LoadWithMods(path), 2) => Some((
                        app.load_checked(&path, f4x_core::world::save::ContentCheck::Ignore),
                        path,
                    )),
                    (issue_screen::Then::LoadWithMods(path), 1) => {
                        Some((app.load_with_saved_mods(&path), path))
                    }
                    _ => None,
                };
                if let Some((Err(e), path)) = loaded {
                    eprintln!("could not load {}: {e}", path.display());
                }
            }
            next_frame().await;
            continue;
        }
        if !app.frame(&input) {
            break;
        }
        app.open_help_after_frame();
        if let Some(key) = options.hear {
            if frames == 5 {
                app.audio.effects_on = true;
                app.audio.effect(Some(key));
            }
            if get_time() > 3.0 {
                break;
            }
        }
        frames += 1;
        if let Some(path) = &options.shot {
            let due = match options.shot_after {
                Some(seconds) => get_time() >= seconds,
                None => frames == 3,
            };
            if due {
                get_screen_data().export_png(&path.to_string_lossy());
                break;
            }
        }
        app.draw_pointer(&input);
        next_frame().await;
    }
}

/// The number of the spell with this alias, for the command-line flags that open a screen on one
/// (a developer aid: the alias is typed by hand, the game itself refers to spells by number).
fn spell_num(app: &App, alias: &str) -> Option<u16> {
    let spells = &app.game.content().rules.spells;
    spells
        .iter()
        .find(|(_, d)| d.id == alias)
        .map(|(_, d)| d.num)
}

/// [`spell_num`] for a building.
fn building_num(app: &App, alias: &str) -> Option<u16> {
    let buildings = &app.game.content().rules.buildings;
    buildings
        .iter()
        .find(|(_, d)| d.id == alias)
        .map(|(_, d)| d.num)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Options, String> {
        parse_args(args.iter().map(|a| a.to_string()))
    }

    #[test]
    fn flags_and_values_set_their_options() -> Result<(), String> {
        let o = parse(&[
            "--seed", "7", "--mute", "--shot", "a.png", "--at", "3,4", "--turns", "5",
        ])?;
        assert!(o.seed_given && o.seed == 7 && o.mute);
        assert_eq!(o.shot, Some("a.png".into()));
        assert_eq!(o.at, Some((3.0, 4.0)));
        assert_eq!(o.turns, 5);
        let o = parse(&["--outpost-new", "--create-step", "race"])?;
        assert_eq!(o.outpost, Some(true));
        assert!(o.create && o.create_step.as_deref() == Some("race"));
        Ok(())
    }

    #[test]
    fn no_arguments_leave_the_defaults() -> Result<(), String> {
        let o = parse(&[])?;
        assert!(!o.seed_given && !o.mute && o.shot.is_none() && o.turns == 0);
        Ok(())
    }

    #[test]
    fn a_pair_of_numbers_and_an_archive_entry_are_checked() -> Result<(), String> {
        let o = parse(&["--hear", "soundfx:2", "--survey-at", "city"])?;
        assert!(matches!(o.hear, Some((audio::Archive::SoundFx, 2))));
        assert_eq!(o.survey_at, Some((u32::MAX, 0)));
        assert_eq!(parse(&["--survey-at", "5,6"])?.survey_at, Some((5, 6)));
        assert!(parse(&["--hear", "soundfx"]).is_err());
        assert!(parse(&["--hear", "nowhere:2"]).is_err());
        assert!(parse(&["--survey-at", "5"]).is_err());
        assert!(parse(&["--help-at", "5"]).is_err());
        Ok(())
    }

    #[test]
    fn the_craft_flag_takes_the_two_spells_that_make_items() -> Result<(), String> {
        use f4x_core::item::crafting::Craft;
        assert_eq!(
            parse(&["--craft", "enchant"])?.craft,
            Some(Craft::EnchantItem)
        );
        assert_eq!(
            parse(&["--craft", "artifact"])?.craft,
            Some(Craft::CreateArtifact)
        );
        assert!(parse(&["--craft", "other"]).is_err());
        assert!(parse(&["--craft"]).is_err());
        Ok(())
    }

    #[test]
    fn a_spell_or_building_typed_by_its_alias_is_found_by_its_number() {
        let app = App::for_test();
        let rules = &app.game.content().rules;
        assert!(!rules.spells.is_empty() && !rules.buildings.is_empty());
        for (_, d) in rules.spells.iter() {
            assert_eq!(spell_num(&app, &d.id), Some(d.num), "{}", d.id);
        }
        for (_, d) in rules.buildings.iter() {
            assert_eq!(building_num(&app, &d.id), Some(d.num), "{}", d.id);
        }
        assert_eq!(spell_num(&app, "no_such_spell"), None);
        assert_eq!(building_num(&app, "no_such_building"), None);
    }

    #[test]
    fn a_bad_argument_says_what_is_wrong() {
        assert_eq!(
            parse(&["--seed"]).err(),
            Some("--seed needs a value".into())
        );
        assert_eq!(
            parse(&["--seed", "x"]).err(),
            Some("--seed must be a number".into())
        );
        assert!(parse(&["--nope"]).is_err_and(|e| e.contains("unknown argument")));
    }
}
