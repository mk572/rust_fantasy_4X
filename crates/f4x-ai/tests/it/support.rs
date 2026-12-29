//! The played games the classes share (`docs/f4x-ai-test-design.md`, "The play matrix").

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
use f4x_def::settings::{GameSettings, SpellAccess};
use f4x_def::testdir::{sample, shipped};
use f4x_master::Entry;
use f4x_master::{Controller, Game, Master, Pass, PlayerSeat, Replay, Seat, Status, Until};
use f4x_newgame::setup::{new_game, NewGame};

#[derive(Clone, Copy)]
pub struct Spec {
    pub name: &'static str,
    pub seed: u64,
    pub wizards: u8,
    pub settings: fn(&mut GameSettings),
}

fn shipped_settings(_: &mut GameSettings) {}

pub fn cut() -> Vec<Spec> {
    let most = GameSettings::range_of::<u8>("basic.opponents").end() + 1;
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
                s.basic.map_width =
                    *f4x_def::settings::GameSettings::range_of::<u16>("basic.map_width").end();
                s.basic.map_height =
                    *f4x_def::settings::GameSettings::range_of::<u16>("basic.map_height").end();
            },
        },
        Spec {
            name: "the smallest map",
            seed: 3,
            wizards: 2,
            settings: |s| {
                s.basic.map_width =
                    *f4x_def::settings::GameSettings::range_of::<u16>("basic.map_width").start();
                s.basic.map_height =
                    *f4x_def::settings::GameSettings::range_of::<u16>("basic.map_height").start();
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

pub fn rounds() -> u32 {
    u32::try_from(sample(300, 15)).expect("a count of rounds")
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Asked {
    Play,
    React,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Call {
    pub round: u32,
    pub player: PlayerId,
    pub asked: Asked,
    pub sent: usize,
    pub own: usize,
    pub units: usize,
    pub cities: usize,
    pub defeated: bool,
    pub over: bool,
    pub problems: Vec<String>,
    pub micros: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Refused {
    pub round: u32,
    pub player: PlayerId,
    pub source: String,
    pub command: String,
    pub reason: String,
}

impl Refused {
    pub fn why(&self) -> &str {
        self.reason
            .split(f4x_ai::DETAIL_SEPARATOR)
            .next()
            .unwrap_or_default()
    }
}

#[derive(Serialize, Deserialize)]
pub struct Played {
    pub name: String,
    /// The commands of the game in stretches, one after the other.
    pub stretches: Vec<Stretch>,
    pub end: String,
    pub save: String,
    pub plans: Vec<(PlayerId, String)>,
    pub calls: Vec<Call>,
    pub refused: Vec<Refused>,
    pub rounds: Vec<(u32, u32, bool)>,
    pub plan_problems: Vec<String>,
}

/// Some rounds of a game as its commands. Each starts from the state the one before ended in, so the stretches
/// can be played again beside each other and prove what the whole game in one piece would.
#[derive(Serialize, Deserialize)]
pub struct Stretch {
    /// None when a command could not be written.
    pub replay: Option<Replay>,
    pub end: u64,
}

const STRETCH_ROUNDS: usize = 30;

fn stretch(game: &mut Game) -> Stretch {
    Stretch {
        replay: game.stop_recording(),
        end: digest(&end_text(game)),
    }
}

pub fn digest(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

pub fn end_text(game: &Game) -> String {
    let world = game.snapshot().to_text().expect("a world writes as text");
    format!("draws {}\n{world}", game.draws())
}

struct Watched<'a> {
    inner: Box<dyn Controller + 'a>,
    calls: Rc<RefCell<Vec<Call>>>,
    checked: (&'static str, Rc<RefCell<Vec<String>>>),
    /// Whether each call is checked and noted; a play that is only compared at its end does without.
    checks: bool,
}

impl Watched<'_> {
    #[allow(clippy::disallowed_methods)]
    fn watch(
        &mut self,
        asked: Asked,
        seat: &mut Seat,
        call: impl FnOnce(&mut dyn Controller, &mut Seat) -> Status,
    ) -> Status {
        if !self.checks {
            return call(self.inner.as_mut(), seat);
        }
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
    #[allow(clippy::disallowed_methods)]
    fn play(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        let status = self.watch(Asked::Play, seat, |c, s| c.play(s, events));
        if status == Status::Done && self.checks {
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

pub fn watched_round(
    game: &mut Game,
    ais: &mut [Ai],
    calls: &Rc<RefCell<Vec<Call>>>,
    checked: &(&'static str, Rc<RefCell<Vec<String>>>),
    checks: bool,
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
                checks,
            };
            PlayerSeat::new(p, Box::new(watched))
        })
        .collect();
    Master::new(seats).run(game, Until::Rounds(1));
}

pub fn play(spec: &Spec, between: impl FnMut(&mut Game, &mut Vec<Ai>)) -> Played {
    play_with(spec, true, between)
}

/// A play that is only compared with another at its end: its turns are not checked.
pub fn play_to_compare(spec: &Spec, between: impl FnMut(&mut Game, &mut Vec<Ai>)) -> Played {
    play_with(spec, false, between)
}

fn play_with(
    spec: &Spec,
    checks: bool,
    mut between: impl FnMut(&mut Game, &mut Vec<Ai>),
) -> Played {
    let mut game = start(spec);
    let mut ais = computer_ais(&game);
    game.start_recording();
    let mut refused = Vec::new();
    let calls = Rc::new(RefCell::new(Vec::new()));
    let checked = (spec.name, Rc::new(RefCell::new(Vec::new())));
    let mut played = Vec::new();
    let mut stretches = Vec::new();
    for n in 0..rounds() {
        if game.game_over().is_some() {
            break;
        }
        if n > 0 && (n as usize).is_multiple_of(STRETCH_ROUNDS) {
            stretches.push(stretch(&mut game));
            game.start_recording();
        }
        let before = game.round();
        for ai in &mut ais {
            ai.record_refusals(true);
        }
        watched_round(&mut game, &mut ais, &calls, &checked, checks);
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
    stretches.push(stretch(&mut game));
    Played {
        name: spec.name.to_string(),
        stretches,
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

pub fn played() -> &'static [Played] {
    static PLAYED: OnceLock<Vec<Played>> = OnceLock::new();
    PLAYED.get_or_init(shared)
}

fn shared() -> Vec<Played> {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("ai_played");
    std::fs::create_dir_all(&dir).expect("the record's folder");
    let record = dir.join(format!("{}.ron", key()));
    let lock = record.with_extension("lock");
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
    format!("{:016x}", digest(&text))
}

fn read(record: &Path) -> Option<Vec<Played>> {
    let text = std::fs::read_to_string(record).ok()?;
    ron::from_str(&text).ok()
}

fn write(dir: &Path, record: &Path, games: &[Played]) {
    let text = ron::to_string(games).expect("the record writes");
    let part = record.with_extension("part");
    std::fs::write(&part, text).expect("the record writes");
    std::fs::rename(&part, record).expect("the record is put in place");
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

fn age(path: &Path) -> Option<Duration> {
    std::fs::metadata(path)
        .ok()?
        .modified()
        .ok()?
        .elapsed()
        .ok()
}
