//! Commands about the console and the game as a whole: help, mode, save, load, new.
//!
//! Tests: in `tests.rs`, through the console.

use std::path::PathBuf;

use f4x_core::world::setting::EventFrequency;

use crate::args::{resolve, Args};
use crate::setup::{new_game, parse_retort, NewGame};
use crate::{commands, find, CommandDef, ConsoleError, Ctx, Kind, Mode};
use f4x_master::Game;

pub const TABLE: &[CommandDef] = &[
    CommandDef {
        name: "help",
        kind: Kind::Query,
        usage: "help [command]",
        help: "List the commands, or describe one.",
        run: help,
    },
    CommandDef {
        name: "commands",
        kind: Kind::Query,
        usage: "commands",
        help: "One line per command: name, kind (query, legal, override) and usage, tab separated.",
        run: list,
    },
    CommandDef {
        name: "mode",
        kind: Kind::Query,
        usage: "mode [readonly|legal|override]",
        help: "Show or set the mode. In readonly mode only queries run; legal allows normal play; override also allows cheats, and switching it on is written to the game's override log. A game made with console cheats off refuses it.",
        run: mode,
    },
    CommandDef {
        name: "history",
        kind: Kind::Query,
        usage: "history",
        help: "The override commands used in this game.",
        run: history,
    },
    CommandDef {
        name: "settings",
        kind: Kind::Query,
        usage: "settings",
        help: "The settings this game is played with (difficulty, opponents, land, magic power).",
        run: settings,
    },
    CommandDef {
        name: "save",
        kind: Kind::Legal,
        usage: "save [name]",
        help: "Save the game to saves/<name>.ron (default quick).",
        run: save,
    },
    CommandDef {
        name: "load",
        kind: Kind::Legal,
        usage: "load [name]",
        help: "Replace the game with saves/<name>.ron (default quick).",
        run: load,
    },
    CommandDef {
        name: "record",
        kind: Kind::Legal,
        usage: "record [start|stop [name]|status]",
        help: "Record the commands played from now on. `stop` writes the record, with the game as it was at the start, to saves/<name>.replay.ron (default quick); `status` says how many commands are in it.",
        run: record,
    },
    CommandDef {
        name: "replay",
        kind: Kind::Legal,
        usage: "replay [name] [count]",
        help: "Replace the game with a record from saves/<name>.replay.ron played to its end, or through its first <count> commands. The game goes on recording.",
        run: replay,
    },
    CommandDef {
        name: "new",
        kind: Kind::Legal,
        usage: "new [seed] [wizard=<preset>] [name=<text>] [books=life:3,nature:2] [retorts=alchemy,...] [race=<id>] [players=2..10] [land=small|medium|large|<percent>] [map=small|medium|large|huge|<width>x<height>] [difficulty=intro|easy|average|hard|impossible] [magic=weak|normal|powerful] [generator=custom|original]",
        help: "Start a new game on a generated map, replacing this one. Without wizard or books, a fixed wizard is used.",
        run: new,
    },
    CommandDef {
        name: "quit",
        kind: Kind::Query,
        usage: "quit",
        help: "Close the console (the front end decides what that means).",
        run: quit,
    },
];

fn help(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    if let Some(name) = a.get(0) {
        let def = find(name).ok_or_else(|| ConsoleError::NoSuch(format!("command {name:?}")))?;
        ctx.say(format!("{}  [{}]", def.usage, kind_name(def.kind)));
        ctx.say(def.help.to_string());
        ctx.say(match def.kind {
            Kind::Query => "A query only reads the game; it runs in either mode.".to_string(),
            Kind::Legal => {
                "A legal command plays the game; it needs the mode `legal` (see `mode`)."
                    .to_string()
            }
            Kind::Override => {
                "An override command is a cheat; it needs the mode `override` (see `mode`), and every use is logged in the game."
                    .to_string()
            }
        });
        return Ok(());
    }
    ctx.say(format!(
        "Mode: {}. A query reads the game; a legal command plays it. `help <command>` gives the usage and the full description.",
        ctx.session.mode.name()
    ));
    for def in commands() {
        ctx.say(format!(
            "{:<10} {:<6} {}",
            def.name,
            kind_name(def.kind),
            first_sentence(def.help)
        ));
    }
    Ok(())
}

/// The text up to the end of its first sentence.
fn first_sentence(text: &str) -> &str {
    text.find(". ").map_or(text, |i| &text[..=i])
}

pub fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Query => "query",
        Kind::Legal => "legal",
        Kind::Override => "override",
    }
}

fn list(ctx: &mut Ctx, _: &Args) -> Result<(), ConsoleError> {
    for def in commands() {
        ctx.say(format!(
            "{}\t{}\t{}",
            def.name,
            kind_name(def.kind),
            def.usage
        ));
    }
    Ok(())
}

fn mode(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let Some(word) = a.get(0) else {
        ctx.say(format!("mode {}", ctx.session.mode.name()));
        return Ok(());
    };
    let wanted = Mode::parse(word).ok_or_else(|| {
        ConsoleError::Usage(format!("mode is readonly, legal or override, not {word:?}"))
    })?;
    // Going down is always allowed; going up is limited by the console's access.
    let needed = match wanted {
        Mode::ReadOnly => crate::Access::ReadOnly,
        Mode::Legal => crate::Access::Play,
        Mode::Override => crate::Access::Full,
    };
    if ctx.session.access < needed {
        return Err(ConsoleError::NotAllowed(format!(
            "{} mode is not available to this console",
            wanted.name()
        )));
    }
    if wanted == Mode::Override && !ctx.game.settings().console_cheats {
        return Err(ConsoleError::NotAllowed(format!(
            "{} mode is off: {}",
            wanted.name(),
            crate::NO_CHEATS
        )));
    }
    if wanted == Mode::Override && ctx.session.mode != Mode::Override {
        let entry = format!("turn {}: mode override", ctx.game.round());
        ctx.game.world_mut().record_override(&entry);
    }
    ctx.session.mode = wanted;
    ctx.say(match wanted {
        Mode::ReadOnly => "mode readonly: only queries run".to_string(),
        Mode::Legal => "mode legal".to_string(),
        Mode::Override => "mode override: cheats are on, logged in the game, and this game no longer enters the Hall of Fame".to_string(),
    });
    Ok(())
}

fn history(ctx: &mut Ctx, _: &Args) -> Result<(), ConsoleError> {
    let log: Vec<String> = ctx.game.override_log().to_vec();
    if log.is_empty() {
        ctx.say("no override commands used");
    }
    for l in log {
        ctx.say(l);
    }
    Ok(())
}

fn settings(ctx: &mut Ctx, _: &Args) -> Result<(), ConsoleError> {
    let b = ctx.game.settings().basic;
    ctx.say(format!(
        "difficulty {} ({})",
        b.difficulty,
        ctx.game
            .content()
            .settings
            .level(b.difficulty)
            .map_or("?", |l| l.id.as_str())
    ));
    ctx.say(format!("opponents {}", b.opponents));
    ctx.say(format!(
        "diagonal steps cost {}",
        if b.diagonal_extra_cost {
            "50% more"
        } else {
            "the same"
        }
    ));
    ctx.say(format!("land {}%", b.land_percent));
    ctx.say(format!(
        "map generator {}",
        if b.original_map_generator {
            "original"
        } else {
            "custom"
        }
    ));
    ctx.say(format!("map {} by {} squares", b.map_width, b.map_height));
    let magic = {
        let config = &ctx.game.content().rules.config;
        config
            .magic_levels
            .get(usize::from(config.magic_level(b.magic_strength)))
            .map_or("?", |l| l.id.as_str())
            .to_string()
    };
    ctx.say(format!("magic power {} ({magic})", b.magic_strength));
    let e = ctx.game.settings().events;
    if e.random_events {
        let die = ctx.game.content().rules.config.events.pressure_die as f32;
        let chance = |turns| {
            f4x_core::world_event::scaled_pressure(turns, e.pressure_percent, e.frequency) as f32
                * 100.0
                / die
        };
        ctx.say(format!(
            "random events on, {:?} frequency: a chance of {:.1}% after 10 quiet turns, {:.1}% after 20, {:.1}% after 40",
            e.frequency,
            chance(10),
            chance(20),
            chance(40)
        ));
    } else {
        ctx.say("random events off");
    }
    let cheats = ctx.game.settings().console_cheats;
    ctx.say(format!(
        "console cheats {}",
        if cheats { "on" } else { "off" }
    ));
    Ok(())
}

fn save_path(ctx: &Ctx, a: &Args) -> Result<PathBuf, ConsoleError> {
    named_path(ctx, a.get(0))
}

fn named_path(ctx: &Ctx, name: Option<&str>) -> Result<PathBuf, ConsoleError> {
    let name = name.unwrap_or("quick");
    if name.is_empty()
        || !name
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
    {
        return Err(ConsoleError::Parse(
            "a save name is letters, digits, - and _".into(),
        ));
    }
    Ok(ctx.session.saves_dir.join(format!("{name}.ron")))
}

fn save(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    let path = save_path(ctx, a)?;
    f4x_master::save_game(&path, ctx.game, ctx.session.plans.clone())
        .map_err(|e| ConsoleError::Failed(e.to_string()))?;
    ctx.say(format!("saved to {}", path.display()));
    Ok(())
}

/// `new` and `load` replace the whole game: only a console with full access may.
fn replaces_game(ctx: &Ctx) -> Result<(), ConsoleError> {
    if ctx.session.access < crate::Access::Full {
        return Err(ConsoleError::NotAllowed(
            "this console may not replace the game".into(),
        ));
    }
    Ok(())
}

fn load(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    replaces_game(ctx)?;
    let path = save_path(ctx, a)?;
    let content = ctx.game.content().clone();
    let check = f4x_core::world::save::ContentCheck::Strict;
    let loaded = f4x_master::load_game(&path, content, check)
        .map_err(|e| ConsoleError::Failed(e.to_string()))?;
    let integrity = loaded.integrity;
    *ctx.game = loaded.game;
    ctx.game.world_mut().ensure_human(ctx.session.player);
    ctx.game.set_undo(true);
    ctx.session.plans = loaded.plans;
    ctx.say(format!(
        "loaded {} (turn {})",
        path.display(),
        ctx.game.round()
    ));
    if integrity != f4x_core::world::save::Integrity::Intact {
        ctx.say("warning: this save was edited since the game wrote it".to_string());
    }
    Ok(())
}

fn replay_path(ctx: &Ctx, name: Option<&str>) -> Result<PathBuf, ConsoleError> {
    let path = named_path(ctx, name)?;
    Ok(path.with_extension("replay.ron"))
}

fn record(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    match a.get(0).unwrap_or("start") {
        "start" => {
            ctx.game.start_recording();
            ctx.say("recording".to_string());
        }
        "status" => match ctx.game.replay_so_far() {
            Ok(r) => ctx.say(format!("recording, {} entries so far", r.entries.len())),
            Err(_) => ctx.say("not recording".to_string()),
        },
        "stop" => {
            let path = replay_path(ctx, a.get(1))?;
            let replay = ctx
                .game
                .stop_recording()
                .ok_or_else(|| ConsoleError::Refused("not recording".into()))?;
            let text = replay
                .to_text()
                .map_err(|e| ConsoleError::Failed(format!("{e:?}")))?;
            std::fs::create_dir_all(&ctx.session.saves_dir)
                .map_err(|e| ConsoleError::Failed(e.to_string()))?;
            std::fs::write(&path, text).map_err(|e| ConsoleError::Failed(e.to_string()))?;
            ctx.say(format!(
                "wrote {} ({} entries)",
                path.display(),
                replay.entries.len()
            ));
        }
        other => {
            return Err(ConsoleError::Usage(format!(
                "record start, stop or status, not {other:?}"
            )))
        }
    }
    Ok(())
}

fn replay(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    replaces_game(ctx)?;
    let path = replay_path(ctx, a.get(0))?;
    let count = match a.get(1) {
        Some(n) => n
            .parse()
            .map_err(|_| ConsoleError::Parse(format!("{n:?} is not a number")))?,
        None => usize::MAX,
    };
    let text = std::fs::read_to_string(&path).map_err(|e| ConsoleError::Failed(e.to_string()))?;
    let replay =
        f4x_master::Replay::from_text(&text).map_err(|e| ConsoleError::Failed(format!("{e:?}")))?;
    let (mut game, events) = replay
        .play(ctx.game.shared_content(), count)
        .map_err(|e| ConsoleError::Failed(format!("{e:?}")))?;
    game.world_mut().ensure_human(ctx.session.player);
    game.set_undo(true);
    *ctx.game = game;
    ctx.say(format!(
        "played {} entries from {} (turn {})",
        events.len(),
        path.display(),
        ctx.game.round()
    ));
    Ok(())
}

fn new(ctx: &mut Ctx, a: &Args) -> Result<(), ConsoleError> {
    replaces_game(ctx)?;
    let (plain, opts) = a.split_options();
    let mut spec = NewGame {
        seed: match plain.first() {
            Some(s) => s
                .parse()
                .map_err(|_| ConsoleError::Parse(format!("{s:?} is not a seed")))?,
            None => ctx.game.seed().wrapping_add(1),
        },
        ..NewGame::default()
    };
    // The events' options apply after a difficulty has set the rest, whatever the order.
    let (mut events_on, mut frequency) = (None, None);
    for (k, v) in opts {
        match k {
            "events" => events_on = Some(parse_choice(v, "events", ON_OFF, 0, 1)? == 1),
            "event-frequency" => {
                frequency = Some(match v {
                    "half" => EventFrequency::Half,
                    "normal" => EventFrequency::Normal,
                    "double" => EventFrequency::Double,
                    _ => {
                        return Err(ConsoleError::Parse(
                            "event-frequency is half, normal or double".into(),
                        ))
                    }
                })
            }
            "wizard" => {
                let wizards = &ctx.game.content().rules.wizards;
                spec.preset = Some(resolve(wizards, v, |d| &d.id, "wizard")?.num());
            }
            "name" => spec.name = Some(v.to_string()),
            "race" => {
                let races = &ctx.game.content().rules.races;
                spec.race = Some(resolve(races, v, |d| &d.id, "race")?.num());
            }
            "players" => {
                let n: u8 = v.parse().map_err(|_| {
                    ConsoleError::Parse(format!("{v:?} is not a number of wizards"))
                })?;
                let most = ctx.game.content().settings.max_opponents + 1;
                if !(2..=most).contains(&n) {
                    return Err(ConsoleError::Parse(format!(
                        "a game has 2 to {most} wizards"
                    )));
                }
                spec.settings.basic.opponents = n - 1;
            }
            "land" => {
                // The sizes of `rules_settings.ron`, by lower-case name.
                let sizes = &ctx.game.content().settings.land_sizes;
                let names: Vec<String> = sizes.iter().map(|s| s.id.clone()).collect();
                let table: Vec<(&str, u8)> = names
                    .iter()
                    .map(String::as_str)
                    .zip(sizes.iter().map(|s| s.land_percent))
                    .collect();
                spec.settings.basic.land_percent = parse_choice(v, "land", &table, 1, 99)?;
            }
            "map" => {
                // A size of `rules_settings.ron` by lower-case name, or `<width>x<height>`.
                let lower = v.to_lowercase();
                let sizes = &ctx.game.content().settings.map_sizes;
                let by_name = sizes.iter().find(|s| s.id == lower);
                let (width, height) = match by_name {
                    Some(s) => (s.width, s.height),
                    None => lower
                        .split_once('x')
                        .and_then(|(w, h)| Some((w.parse().ok()?, h.parse().ok()?)))
                        .ok_or_else(|| {
                            ConsoleError::Parse(format!(
                                "{v:?} is not a map size: use a name or <width>x<height>"
                            ))
                        })?,
                };
                use f4x_core::world::setting::{MAP_HEIGHTS, MAP_WIDTHS};
                if !MAP_WIDTHS.contains(&width) || !MAP_HEIGHTS.contains(&height) {
                    return Err(ConsoleError::Parse(format!(
                        "a map is {MAP_WIDTHS:?} by {MAP_HEIGHTS:?} squares"
                    )));
                }
                (
                    spec.settings.basic.map_width,
                    spec.settings.basic.map_height,
                ) = (width, height);
            }
            "generator" => {
                spec.settings.basic.original_map_generator = match v.to_lowercase().as_str() {
                    "original" => true,
                    "custom" => false,
                    _ => {
                        return Err(ConsoleError::Parse(format!(
                            "{v:?} is not a generator: use custom or original"
                        )))
                    }
                };
            }
            "difficulty" => {
                // A level brings its figures for it; the other basic choices stay.
                let settings = &ctx.game.content().as_loaded().settings;
                let names: Vec<(&str, u8)> = settings
                    .levels
                    .iter()
                    .zip(0u8..)
                    .map(|(l, i)| (l.id.as_str(), i))
                    .collect();
                let level = parse_choice(v, "difficulty", &names, 0, settings.last_level())?;
                let basic = spec.settings.basic;
                spec.settings = f4x_core::world::setting::GameSettings::for_difficulty(
                    &ctx.game.content().as_loaded().settings,
                    level,
                );
                spec.settings.basic = f4x_core::world::setting::BasicSettings {
                    difficulty: level,
                    ..basic
                };
            }
            "magic" => {
                let config = &ctx.game.content().rules.config;
                let names: Vec<(&str, u8)> = config
                    .magic_levels
                    .iter()
                    .zip(0u8..)
                    .map(|(l, i)| (l.id.as_str(), i))
                    .collect();
                let last = u8::try_from(config.magic_level_count() - 1).unwrap_or(u8::MAX);
                spec.settings.basic.magic_strength = parse_choice(v, "magic", &names, 0, last)?;
            }
            "books" => {
                for part in v.split(',') {
                    let (realm, n) = part.split_once(':').ok_or_else(|| {
                        ConsoleError::Parse("books are realm:count, e.g. life:3,nature:2".into())
                    })?;
                    let n = n
                        .parse()
                        .map_err(|_| ConsoleError::Parse(format!("{n:?} is not a count")))?;
                    let realm = f4x_core::rules::Realm::from_alias(realm)
                        .ok_or_else(|| ConsoleError::NoSuch(format!("realm {realm:?}")))?;
                    spec.books.insert(realm, n);
                }
            }
            "retorts" => {
                for r in v.split(',').filter(|r| !r.is_empty()) {
                    let retort = parse_retort(&ctx.game.content().rules, r)
                        .ok_or_else(|| ConsoleError::NoSuch(format!("retort {r:?}")))?;
                    spec.retorts.insert(retort);
                }
            }
            other => return Err(ConsoleError::Usage(format!("unknown option {other:?}"))),
        }
    }
    if let Some(on) = events_on {
        spec.settings.events.random_events = on;
    }
    if let Some(f) = frequency {
        spec.settings.events.frequency = f;
    }
    let content = ctx.game.content().clone();
    let (world, rng) =
        new_game(&content, &spec).map_err(|e| ConsoleError::Failed(e.to_string()))?;
    *ctx.game = Game::new(world, rng);
    ctx.game.set_battle_brain(Some(f4x_ai::battle::brain()));
    ctx.session.plans.clear();
    // Undo takes a snapshot of the whole game for every command: only a person needs it.
    ctx.game.set_undo(!spec.all_ai);
    ctx.session.player = crate::setup::HUMAN;
    ctx.say(format!("new game, seed {}", spec.seed));
    if let Some(each) = spec.settings.basic.crowding() {
        ctx.say(format!(
            "warning: only {each} squares for each wizard, there may not be room to expand"
        ));
    }
    Ok(())
}

const ON_OFF: &[(&str, u8)] = &[("off", 0), ("on", 1)];

/// A setting given by name or as a number in `min..=max`.
fn parse_choice(
    v: &str,
    what: &str,
    names: &[(&str, u8)],
    min: u8,
    max: u8,
) -> Result<u8, ConsoleError> {
    let lower = v.to_lowercase();
    if let Some(&(_, n)) = names.iter().find(|(name, _)| *name == lower) {
        return Ok(n);
    }
    match lower.parse::<u8>() {
        Ok(n) if (min..=max).contains(&n) => Ok(n),
        _ => Err(ConsoleError::Parse(format!(
            "{v:?} is not a {what}: use a name or a number from {min} to {max}"
        ))),
    }
}

fn quit(ctx: &mut Ctx, _: &Args) -> Result<(), ConsoleError> {
    ctx.session.quit = true;
    Ok(())
}
