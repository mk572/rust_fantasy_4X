//! The text console (`docs/console.md`): every action of the game as a line of text, as query,
//! legal or override (cheat) commands.

pub mod args;
mod cheat;
pub mod describe;
mod legal;
mod meta;
mod query;
pub mod talk;

use f4x_core::player::PlayerId;
use f4x_core::world::{Command, Event, Rejection};
use std::path::PathBuf;

use crate::{Game, Master};
use args::Args;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Query,
    Legal,
    Override,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Mode {
    Legal,
    Override,
}

impl Mode {
    /// The mode is the player's own: whether they have their cheats on, which the game saves.
    pub fn of(game: &Game, player: PlayerId) -> Mode {
        match game.is_cheating(player) {
            true => Mode::Override,
            false => Mode::Legal,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Mode::Legal => "legal",
            Mode::Override => "override",
        }
    }

    pub fn parse(word: &str) -> Option<Mode> {
        match word {
            "legal" => Some(Mode::Legal),
            "override" => Some(Mode::Override),
            _ => None,
        }
    }
}

/// What a command asks of the front end, which shows the turn and holds the game.
pub enum Request {
    EndTurn,
    Load(PathBuf),
    /// Go on with this game, its players seated anew.
    Play(Box<Game>),
    Quit,
}

impl std::fmt::Debug for Request {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Request::EndTurn => write!(f, "EndTurn"),
            Request::Load(path) => write!(f, "Load({path:?})"),
            Request::Play(_) => write!(f, "Play"),
            Request::Quit => write!(f, "Quit"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsoleError {
    Empty,
    Unknown(String),
    Usage(String),
    Parse(String),
    NoSuch(String),
    NotAllowed(String),
    Refused(String),
    Failed(String),
}

impl std::fmt::Display for ConsoleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConsoleError::Empty => write!(f, "empty line"),
            ConsoleError::Unknown(c) => write!(f, "unknown command {c:?} (try `help`)"),
            ConsoleError::Usage(m)
            | ConsoleError::Parse(m)
            | ConsoleError::NotAllowed(m)
            | ConsoleError::Failed(m) => write!(f, "{m}"),
            ConsoleError::NoSuch(m) => write!(f, "no such {m}"),
            ConsoleError::Refused(m) => write!(f, "refused: {m}"),
        }
    }
}

impl std::error::Error for ConsoleError {}

#[derive(Debug)]
pub struct Reply {
    pub ok: bool,
    pub lines: Vec<String>,
    pub events: Vec<Event>,
    pub error: Option<ConsoleError>,
    pub request: Option<Request>,
}

impl Reply {
    pub fn text(&self) -> String {
        let mut out = self.lines.join("\n");
        if let Some(e) = &self.error {
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&format!("error: {e}"));
        }
        out
    }
}

pub struct Ctx<'a> {
    pub game: &'a mut Game,
    pub session: &'a mut Session,
    pub master: &'a mut Master<'static>,
    pub request: Option<Request>,
    pub out: Vec<String>,
    pub events: Vec<Event>,
    pub bypassed: bool,
}

type Run = fn(&mut Ctx, &Args) -> Result<(), ConsoleError>;

pub struct CommandDef {
    pub name: &'static str,
    pub kind: Kind,
    pub usage: &'static str,
    pub help: &'static str,
    pub run: Run,
}

#[derive(Debug, Clone)]
pub struct Session {
    /// Whom the commands are for: the one at the console, or whom they play with `as`.
    pub player: PlayerId,
    pub home: PlayerId,
    pub saves_dir: PathBuf,
}

pub struct Console {
    pub session: Session,
    pub history: Vec<(String, bool)>,
}

pub fn commands() -> Vec<&'static CommandDef> {
    let mut all: Vec<&'static CommandDef> = Vec::new();
    for table in [
        meta::TABLE,
        query::TABLE,
        legal::TABLE,
        talk::TABLE,
        cheat::TABLE,
    ] {
        all.extend(table.iter());
    }
    all
}

pub fn find(name: &str) -> Option<&'static CommandDef> {
    commands().into_iter().find(|c| c.name == name)
}

impl Console {
    pub fn new(player: PlayerId) -> Self {
        Self {
            session: Session {
                player,
                home: player,
                saves_dir: PathBuf::from("saves"),
            },
            history: Vec::new(),
        }
    }

    pub fn mode(&self, game: &Game) -> Mode {
        self.session.mode(game)
    }

    pub fn complete(&self, game: &Game, prefix: &str) -> Vec<&'static str> {
        commands()
            .into_iter()
            .filter(|c| self.permitted(game, c.kind).is_ok() && c.name.starts_with(prefix))
            .map(|c| c.name)
            .collect()
    }

    fn permitted(&self, game: &Game, kind: Kind) -> Result<(), ConsoleError> {
        match kind {
            Kind::Query | Kind::Legal => Ok(()),
            Kind::Override if !game.settings().console_cheats => {
                Err(ConsoleError::NotAllowed(NO_CHEATS.into()))
            }
            Kind::Override if self.mode(game) != Mode::Override => Err(ConsoleError::NotAllowed(
                "override command: switch on override mode first (`mode override`)".into(),
            )),
            Kind::Override => Ok(()),
        }
    }

    pub fn sync(&mut self, game: &Game) -> Option<String> {
        self.session.sync(game)
    }

    pub fn execute(&mut self, game: &mut Game, master: &mut Master<'static>, line: &str) -> Reply {
        let mut request = None;
        let result = self.run(game, master, line, &mut request);
        let (ok, lines, events, error) = match result {
            Ok((lines, events)) => (true, lines, events, None),
            Err((lines, events, e)) => (false, lines, events, Some(e)),
        };
        if !line.trim().is_empty() {
            self.history.push((line.trim().to_string(), ok));
        }
        Reply {
            ok,
            lines,
            events,
            error,
            request,
        }
    }

    #[allow(clippy::type_complexity)]
    fn run(
        &mut self,
        game: &mut Game,
        master: &mut Master<'static>,
        line: &str,
        request: &mut Option<Request>,
    ) -> Result<(Vec<String>, Vec<Event>), (Vec<String>, Vec<Event>, ConsoleError)> {
        let fail = |e| (Vec::new(), Vec::new(), e);
        let words = args::tokenize(line).map_err(fail)?;
        let Some((name, rest)) = words.split_first() else {
            return Err(fail(ConsoleError::Empty));
        };
        let def =
            find(&name.to_lowercase()).ok_or_else(|| fail(ConsoleError::Unknown(name.clone())))?;
        // The front end may have replaced the game.
        let left = Vec::from_iter(self.session.sync(game));
        self.permitted(game, def.kind)
            .map_err(|e| (left.clone(), Vec::new(), e))?;
        let mut ctx = Ctx {
            game,
            session: &mut self.session,
            master,
            request: None,
            out: left,
            events: Vec::new(),
            bypassed: false,
        };
        let result = (def.run)(&mut ctx, &Args { words: rest });
        let (mut out, mut events, bypassed) = (ctx.out, ctx.events, ctx.bypassed);
        *request = ctx.request.filter(|_| result.is_ok());
        for event in game.check_end() {
            out.push(describe::event(game, &event));
            events.push(event);
        }
        if result.is_ok() && out.is_empty() && request.is_none() && def.kind != Kind::Query {
            out.push("ok".into());
        }
        match result {
            Ok(()) => {
                if def.kind == Kind::Override || bypassed {
                    let entry = format!("turn {}: {}", game.round(), line.trim());
                    game.world_mut().record_override(&entry);
                }
                Ok((out, events))
            }
            Err(e) => Err((out, events, e)),
        }
    }
}

impl Session {
    fn mode(&self, game: &Game) -> Mode {
        Mode::of(game, self.home)
    }

    /// Only a cheat plays another player: without cheats the console is its own player's again.
    fn sync(&mut self, game: &Game) -> Option<String> {
        if self.player == self.home || self.mode(game) == Mode::Override {
            return None;
        }
        self.player = self.home;
        let why = match game.settings().console_cheats {
            true => "cheats are off",
            false => NO_CHEATS,
        };
        let me = describe::player(game, self.home);
        Some(format!("now playing {me}: {why}"))
    }
}

pub(crate) const NO_CHEATS: &str = "this game was made with console cheats off";

impl Ctx<'_> {
    pub fn say(&mut self, line: impl Into<String>) {
        self.out.push(line.into());
    }

    pub fn overriding(&self) -> bool {
        self.session.mode(self.game) == Mode::Override
    }

    pub fn cheat(&mut self, command: Command) -> Result<(), ConsoleError> {
        let (world, rng) = self.game.world_and_rng();
        let events = world.apply(command, rng);
        let mut refused = None;
        for e in &events {
            if let Event::Rejected(why) = e {
                refused.get_or_insert_with(|| format!("{why:?}"));
            }
            let text = describe::event(self.game, e);
            self.out.push(text);
        }
        self.events.extend(events);
        match refused {
            Some(why) => Err(ConsoleError::Refused(why)),
            None => Ok(()),
        }
    }

    pub fn apply(&mut self, command: Command) -> Result<(), ConsoleError> {
        let mut queue = vec![command];
        let mut refused = None;
        while let Some(cmd) = queue.pop() {
            let me = self.session.player;
            let sender = match self.overriding() {
                true => self.game.command_actor(&cmd).unwrap_or(me),
                false => me,
            };
            let mut events = self.game.apply(sender, cmd.clone());
            if self.overriding() && events == [Event::Rejected(Rejection::NotYourTurn)] {
                let (world, rng) = self.game.world_and_rng();
                events = world.apply(cmd, rng);
            }
            for e in &events {
                match e {
                    Event::Rejected(why) => {
                        refused.get_or_insert_with(|| format!("{why:?}"));
                    }
                    Event::AttackRequested {
                        attackers,
                        defenders,
                        ..
                    } if attackers
                        .first()
                        .and_then(|&u| self.game.units().unit_owner(u))
                        == Some(self.session.player) =>
                    {
                        queue.push(Command::BeginBattle {
                            attackers: attackers.clone(),
                            defenders: defenders.clone(),
                        });
                    }
                    Event::SiteEncounter { units, to, .. }
                        if units.first().and_then(|&u| self.game.units().unit_owner(u))
                            == Some(self.session.player) =>
                    {
                        queue.push(Command::EnterSite {
                            units: units.clone(),
                            to: *to,
                        });
                    }
                    _ => {}
                }
                let text = describe::event(self.game, e);
                self.out.push(text);
            }
            self.events.extend(events);
        }
        // The console cannot answer an attack on the human: the computer fights it.
        while let Some(attack) = self.game.waiting_attack() {
            let events = self.game.leave_attack(&attack);
            for e in &events {
                let text = describe::event(self.game, e);
                self.out.push(text);
            }
            self.events.extend(events);
        }
        match refused {
            Some(why) => Err(ConsoleError::Refused(why)),
            None => Ok(()),
        }
    }
}
