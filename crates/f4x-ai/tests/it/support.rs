//! The play matrix's cut (`docs/f4x-ai-test-design.md`, "The play matrix"): the games the classes
//! play, played by the AIs as a soak plays them, each turn watched. They are played once for the
//! test binary and its content ([`played`]): nextest runs each test in a process of its own, so the
//! first process plays them and writes the record under the target folder, and the others read it.
//! A class that plays them another way (two plays, a save at every round) calls [`play`] itself
//! and compares.
//!
//! The normal run plays each setting once for a few dozen rounds; the deep run (`F4X_DEEP=1`) plays
//! hundreds of rounds.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};

use f4x_ai::{computer_ais, Ai, AiController};
use f4x_core::check::world_problems;
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::world::Event;
use f4x_def::settings::{GameSettings, SpellAccess, MAP_HEIGHTS, MAP_WIDTHS};
use f4x_def::testdir::{sample, shipped};
use f4x_master::Entry;
use f4x_master::{Controller, Game, Master, Pass, PlayerSeat, Replay, Seat, Status, Until};
use f4x_newgame::setup::{new_game, NewGame};

/// A game of the cut: its name, its seed, how many wizards play, and its settings beyond the
/// defaults.
#[derive(Clone, Copy)]
pub struct Spec {
    pub name: &'static str,
    pub seed: u64,
    pub wizards: u8,
    pub settings: fn(&mut GameSettings),
}

/// The settings as shipped.
fn shipped_settings(_: &mut GameSettings) {}

/// The cut of the matrix: each setting once. The seeds put the wizards apart (5, 9) or close (3).
pub fn cut() -> Vec<Spec> {
    let most = f4x_def::settings::MAX_OPPONENTS + 1;
    vec![
        Spec {
            name: "2 wizards",
            seed: 5,
            wizards: 2,
            settings: shipped_settings,
        },
        Spec {
            name: "4 wizards",
            seed: 9,
            wizards: 4,
            settings: shipped_settings,
        },
        Spec {
            name: "the most wizards, the largest map",
            seed: 3,
            wizards: most,
            settings: |s| {
                s.basic.map_width = *MAP_WIDTHS.end();
                s.basic.map_height = *MAP_HEIGHTS.end();
            },
        },
        Spec {
            name: "the smallest map",
            seed: 3,
            wizards: 2,
            settings: |s| {
                s.basic.map_width = *MAP_WIDTHS.start();
                s.basic.map_height = *MAP_HEIGHTS.start();
            },
        },
        Spec {
            name: "the easiest level",
            seed: 7,
            wizards: 3,
            settings: |s| s.basic.difficulty = 0,
        },
        Spec {
            name: "the hardest level",
            seed: 7,
            wizards: 3,
            settings: |s| s.basic.difficulty = f4x_def::testdir::shipped().settings.last_level(),
        },
        Spec {
            name: "no heroes, no lairs, no Mastery",
            seed: 11,
            wizards: 3,
            settings: |s| {
                s.world.heroes_enabled = false;
                s.world.lairs_enabled = false;
                s.rules.spell_of_mastery = SpellAccess::Off;
            },
        },
    ]
}

/// How many rounds a game of the cut is played.
pub fn rounds() -> u32 {
    u32::try_from(sample(300, 15)).expect("a count of rounds")
}

/// A new game of `spec`, every wizard played by a computer.
pub fn start(spec: &Spec) -> Game {
    let mut new = NewGame::with_wizards(spec.wizards);
    new.seed = spec.seed;
    new.all_ai = true;
    (spec.settings)(&mut new.settings);
    let made = new_game(shipped(), &new).unwrap_or_else(|e| panic!("{}: {e:?}", spec.name));
    let mut game = Game::from(made);
    game.set_battle_brain(Some(f4x_ai::battle::brain()));
    game
}

/// What a controller was asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Asked {
    /// To play its turn.
    Play,
    /// To answer what waits for it on another's turn.
    React,
}

/// One call of a player's controller, as the watcher saw it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Call {
    pub round: u32,
    pub player: PlayerId,
    pub asked: Asked,
    /// The commands the game took from the call (a refused one leaves the record), the battle
    /// orders of both sides of a battle fought in it included.
    pub sent: usize,
    /// Of those, the player's own, without the battle orders (task 981): what its turn sends.
    pub own: usize,
    /// The player's units and cities when it was asked.
    pub units: usize,
    pub cities: usize,
    /// Whether the player was out of the game (a defeated wizard, a race with nothing left), or the
    /// game over, when it was asked.
    pub defeated: bool,
    pub over: bool,
    /// What core's checker found wrong with the world after the call.
    pub problems: Vec<String>,
    /// How long the call took, in microseconds (the deep run reports the slowest, `c3_robust.rs`;
    /// no test asserts it).
    pub micros: u64,
}

/// A command the game refused one of the AIs, or a failure the AI logged as one (its refused-order
/// log, `Ai::take_refusals`).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Refused {
    pub round: u32,
    pub player: PlayerId,
    /// `file:line` of the AI's line that sent it.
    pub source: String,
    pub command: String,
    /// The refusal's variant, then its detail after `f4x_ai::DETAIL_SEPARATOR`.
    pub reason: String,
}

impl Refused {
    /// The reason without its detail.
    pub fn why(&self) -> &str {
        self.reason
            .split(f4x_ai::DETAIL_SEPARATOR)
            .next()
            .unwrap_or_default()
    }
}

/// A game of the cut, played.
#[derive(Serialize, Deserialize)]
pub struct Played {
    pub name: String,
    /// Everything done from the first round to the last; none when the play was not recorded.
    pub replay: Option<Replay>,
    /// The game at its end ([`end_text`]).
    pub end: String,
    /// The game at its end as a save, with the plans of its AIs: what a test that goes on from the end loads
    /// instead of playing the whole record again.
    pub save: String,
    /// The plans of each AI at the end, as text.
    pub plans: Vec<(PlayerId, String)>,
    /// Every call of a computer player's controller.
    pub calls: Vec<Call>,
    /// What the AIs' refused-order logs kept.
    pub refused: Vec<Refused>,
    /// The round before and after each round played, and whether the game was over after it.
    pub rounds: Vec<(u32, u32, bool)>,
    /// What the checker of the plans (`c6_plans.rs`) found after each AI's turn, as
    /// "game, round N: problem".
    pub plan_problems: Vec<String>,
}

/// The world as a save writes it, and how many numbers the game has drawn: what the players'
/// commands make of a game. The master's own state (where its turn order stands) is left out: a
/// game played again from its record has no master.
pub fn end_text(game: &Game) -> String {
    let world = game.snapshot().to_text().expect("a world writes as text");
    format!("draws {}\n{world}", game.draws())
}

/// A controller that hands every call on to the one it watches and writes down what each did.
struct Watched<'a> {
    inner: Box<dyn Controller + 'a>,
    calls: Rc<RefCell<Vec<Call>>>,
    /// The game's name and what the checker of the plans finds after each turn played.
    checked: (&'static str, Rc<RefCell<Vec<String>>>),
}

impl Watched<'_> {
    /// Hand the call on, and note what the game was before it and what it sent. The watcher is the
    /// host's side: it reads the game around the AI's call.
    #[allow(clippy::disallowed_methods)]
    fn watch(
        &mut self,
        asked: Asked,
        seat: &mut Seat,
        call: impl FnOnce(&mut dyn Controller, &mut Seat) -> Status,
    ) -> Status {
        let player = seat.player();
        let game = seat.game_mut();
        let before = game.recorded_entries();
        let view = PlayerView::new(game, player);
        let (units, cities) = (
            game.units().player_units(player).len(),
            game.city_count(player),
        );
        let (defeated, over) = (view.out_of_diplomacy(), game.game_over().is_some());
        let round = game.round();
        let started = std::time::Instant::now();
        let status = call(self.inner.as_mut(), seat);
        let micros = u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX);
        let game = seat.game_mut();
        let own = game
            .recorded_since(before)
            .iter()
            .filter(|e| {
                matches!(e, Entry::Command(who, text) if *who == player && !text.starts_with("Battle("))
            })
            .count();
        self.calls.borrow_mut().push(Call {
            round,
            player,
            asked,
            sent: game.recorded_entries() - before,
            own,
            units,
            cities,
            defeated,
            over,
            problems: world_problems(game),
            micros,
        });
        status
    }
}

impl Controller for Watched<'_> {
    /// The turn, and once it is done the check of the plans the AI keeps (`c6_plans.rs`), read
    /// from the game as it stands at the end of that turn.
    #[allow(clippy::disallowed_methods)]
    fn play(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        let status = self.watch(Asked::Play, seat, |c, s| c.play(s, events));
        if status == Status::Done {
            let round = seat.game_mut().round();
            let (name, found) = &self.checked;
            for (_, text) in self.inner.plans() {
                for line in crate::c6_plans::problems_of(&text, seat.game_mut()) {
                    found
                        .borrow_mut()
                        .push(format!("{name}, round {round}: {line}"));
                }
            }
        }
        status
    }

    fn react(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        self.watch(Asked::React, seat, |c, s| c.react(s, events))
    }

    // The AI fights its own battles, as in a game (`AiController`).
    fn defers_fights(&self) -> bool {
        self.inner.defers_fights()
    }

    fn fight(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        self.inner.fight(seat, events)
    }

    fn plans(&self) -> Vec<(PlayerId, String)> {
        self.inner.plans()
    }

    fn notice(&mut self, game: &Game, events: &[Event]) {
        self.inner.notice(game, events);
    }
}

/// One round of `game` with these AIs, every computer player's controller watched: the seats of
/// `f4x_ai::seats`, each in a watcher.
pub fn watched_round(
    game: &mut Game,
    ais: &mut [Ai],
    calls: &Rc<RefCell<Vec<Call>>>,
    checked: &(&'static str, Rc<RefCell<Vec<String>>>),
) {
    let mut by_player: std::collections::BTreeMap<PlayerId, &mut Ai> =
        ais.iter_mut().map(|ai| (ai.player, ai)).collect();
    let seats: Vec<PlayerSeat> = game
        .turn_players()
        .iter()
        .map(|&p| {
            let inner: Box<dyn Controller> = match by_player.remove(&p) {
                Some(ai) => Box::new(AiController(ai)),
                None => Box::new(Pass),
            };
            let watched = Watched {
                inner,
                calls: Rc::clone(calls),
                checked: (checked.0, Rc::clone(&checked.1)),
            };
            PlayerSeat::new(p, Box::new(watched))
        })
        .collect();
    Master::new(seats).run(game, Until::Rounds(1));
}

/// Play `spec` for [`rounds`], recorded from the start, each turn watched. `between` is called
/// after every round with the game and the AIs, and may replace them (a test that saves and
/// loads); the recording then ends.
pub fn play(spec: &Spec, mut between: impl FnMut(&mut Game, &mut Vec<Ai>)) -> Played {
    let mut game = start(spec);
    let mut ais = computer_ais(&game);
    game.start_recording();
    let mut refused = Vec::new();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let checked = (spec.name, Rc::new(RefCell::new(Vec::new())));
    let mut played = Vec::new();
    for _ in 0..rounds() {
        if game.game_over().is_some() {
            break;
        }
        let before = game.round();
        // Every round: an AI made anew from a save keeps no log until told.
        for ai in &mut ais {
            ai.record_refusals(true);
        }
        watched_round(&mut game, &mut ais, &calls, &checked);
        played.push((before, game.round(), game.game_over().is_some()));
        for ai in &mut ais {
            refused.extend(ai.take_refusals().into_iter().map(|r| Refused {
                round: r.turn,
                player: r.player,
                source: r.source,
                command: r.command,
                reason: r.reason,
            }));
        }
        between(&mut game, &mut ais);
    }
    let calls = calls.borrow().clone();
    let plan_problems = checked.1.borrow().clone();
    Played {
        name: spec.name.to_string(),
        replay: game.replay_so_far().ok(),
        end: end_text(&game),
        save: game
            .save_file(Ai::plans_of(&ais))
            .to_text()
            .expect("the game saves"),
        plans: Ai::plans_of(&ais),
        calls,
        refused,
        rounds: played,
        plan_problems,
    }
}

/// Each game of the cut played by `how`, each in a thread of its own.
pub fn play_all(how: impl Fn(&Spec) -> Played + Sync) -> Vec<Played> {
    let specs = cut();
    std::thread::scope(|s| {
        let threads: Vec<_> = specs.iter().map(|spec| s.spawn(|| how(spec))).collect();
        threads
            .into_iter()
            .map(|t| t.join().expect("a game of the cut played"))
            .collect()
    })
}

/// The games of the cut, played once for this test binary and its content (see the top).
pub fn played() -> &'static [Played] {
    static PLAYED: OnceLock<Vec<Played>> = OnceLock::new();
    PLAYED.get_or_init(shared)
}

/// The games of the cut: read from the record of an earlier process of this binary, or played and
/// recorded. One process plays at a time (the lock file); the others wait for its record.
fn shared() -> Vec<Played> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("ai_played");
    std::fs::create_dir_all(&dir).expect("the record's folder");
    let record = dir.join(format!("{}.ron", key()));
    let lock = record.with_extension("lock");
    // The player keeps its lock fresh (`play_holding`); a lock not touched for this long belongs to
    // a process that died while playing. (A fixed age was too short for the deep run's games: the
    // others took the lock of a live player and played them again.)
    let stale = Duration::from_secs(60);
    loop {
        if let Some(games) = read(&record) {
            return games;
        }
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock)
        {
            Ok(_) => {
                let games = play_holding(&lock);
                write(&dir, &record, &games);
                let _ = std::fs::remove_file(&lock);
                return games;
            }
            Err(_) if age(&lock).is_some_and(|a| a > stale) => {
                let _ = std::fs::remove_file(&lock);
            }
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

/// The games of the cut played while the lock is touched every few seconds, so that the processes
/// waiting for the record see that its player is alive.
fn play_holding(lock: &Path) -> Vec<Played> {
    let done = std::sync::atomic::AtomicBool::new(false);
    std::thread::scope(|s| {
        s.spawn(|| {
            let mut since = Duration::ZERO;
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(200));
                since += Duration::from_millis(200);
                if since >= Duration::from_secs(5) {
                    since = Duration::ZERO;
                    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(lock) {
                        let _ = f.set_modified(SystemTime::now());
                    }
                }
            }
        });
        // Stops the toucher also when a game panics, or the scope would wait for it for ever.
        struct Stop<'a>(&'a std::sync::atomic::AtomicBool);
        impl Drop for Stop<'_> {
            fn drop(&mut self) {
                self.0.store(true, std::sync::atomic::Ordering::Relaxed);
            }
        }
        let _stop = Stop(&done);
        play_all(|spec| play(spec, |_, _| {}))
    })
}

/// What the record is valid for: this test binary as built, the content's files, the rounds.
fn key() -> String {
    let exe = std::env::current_exe().expect("the test binary");
    let meta = std::fs::metadata(&exe).expect("the test binary's metadata");
    let built = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    let text = format!(
        "{} {built} {} {} {}",
        exe.display(),
        meta.len(),
        shipped().fingerprint,
        rounds()
    );
    let h = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{h:016x}")
}

/// The record, when there is one that reads.
fn read(record: &Path) -> Option<Vec<Played>> {
    let text = std::fs::read_to_string(record).ok()?;
    ron::from_str(&text).ok()
}

/// Write the record whole (through a file of its own, renamed), and remove the records of other
/// builds.
fn write(dir: &Path, record: &Path, games: &[Played]) {
    let text = ron::to_string(games).expect("the record writes");
    let part = record.with_extension("part");
    std::fs::write(&part, text).expect("the record writes");
    std::fs::rename(&part, record).expect("the record is put in place");
    // A record that does not read back would have every process play the games again.
    assert!(
        read(record).is_some(),
        "the record of the played games reads back"
    );
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = entry.path();
        if path.extension().is_some_and(|e| e == "ron") && path != record {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// How long ago a file was last changed.
fn age(path: &Path) -> Option<Duration> {
    std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .elapsed()
        .ok()
}
