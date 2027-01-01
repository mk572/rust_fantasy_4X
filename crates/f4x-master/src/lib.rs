//! The master owns the flow of a game (`docs/turn-structure.md`):
//!
//! ```text
//! round start   (once: the round counter, world events)
//!   for each player, in the order of the turns (`turn_players`):
//!     turn start   (moves refilled, offers)
//!     the player's controller plays (a human may take many calls; an AI plays at once)
//!     turn end     (the player's cities, treasury, magic, healing)
//! round end     (once: durations and world-wide work)
//! ```

// `docs/rust_coding_rules.md`, "Safe coding". Tests may.
#![cfg_attr(
    not(test),
    warn(
        clippy::unwrap_used,
        clippy::expect_used,
        clippy::panic,
        clippy::unreachable,
        clippy::let_underscore_must_use,
        clippy::unused_result_ok
    )
)]

pub mod console;
mod game;
mod seat;

pub use game::attack::{self, Attack, HeldAttack};
pub use game::end::{self, GameOver};
pub use game::reaction::{self, Reaction};
pub use game::replay::{self, Entry, Replay, ReplayError};
pub use game::save::{
    self, load_game, save_game, saved_mods, summarize_save, GameState, Loaded, Plans, Restored,
    SaveFile, SaveSummary,
};
pub use game::step::{self, turn_order, turn_players, Step};
pub use game::undo::{self, UndoError};
pub use game::{BattleBrain, Game};
pub use seat::Seat;

use f4x_core::diplomacy::Proposal;
use f4x_core::player::offer::Offer;
use f4x_core::player::view::PlayerView;
use f4x_core::player::{PlayerId, MONSTERS};
use f4x_core::world::Event;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Done,
    Waiting,
}

pub trait Controller {
    fn play(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status;

    fn react(&mut self, _seat: &mut Seat, _events: &mut Vec<Event>) -> Status {
        Status::Done
    }

    fn defers_fights(&self) -> bool {
        false
    }

    fn fight(&mut self, _seat: &mut Seat, _events: &mut Vec<Event>) -> Status {
        Status::Done
    }

    fn plans(&self) -> Vec<(PlayerId, String)> {
        Vec::new()
    }

    /// Takes up the plans a save held for the player.
    fn recall(&mut self, _plans: &Plans) {}

    fn notice(&mut self, _game: &Game, _events: &[Event]) {}

    /// How the player feels about another. `None` where nobody keeps count, as for a human.
    fn feeling(&self, _game: &Game, _toward: PlayerId) -> Option<i32> {
        None
    }

    /// For tests and staged screens.
    fn set_feeling(&mut self, _game: &Game, _toward: PlayerId, _to: i32) {}

    fn refuses_audience(&self, _game: &Game, _other: PlayerId) -> bool {
        false
    }

    /// Buys or turns down an item another player put on sale.
    fn answer_resale(&mut self, _seat: &mut Seat, _events: &mut Vec<Event>) {}
}

pub struct Pass;

impl Controller for Pass {
    fn play(&mut self, _: &mut Seat, _: &mut Vec<Event>) -> Status {
        Status::Done
    }
}

pub struct PlayerSeat<'a> {
    player: PlayerId,
    controller: Box<dyn Controller + 'a>,
}

impl<'a> PlayerSeat<'a> {
    pub fn new(player: PlayerId, controller: Box<dyn Controller + 'a>) -> Self {
        Self { player, controller }
    }

    pub fn player(&self) -> PlayerId {
        self.player
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Phase {
    RoundStart,
    TurnStart(PlayerId),
    Acting(PlayerId),
    TurnEnd(PlayerId),
    RoundEnd,
    Over,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct State {
    pub phase: Phase,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlowError {
    NoSeat { player: PlayerId },
}

impl std::fmt::Display for FlowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FlowError::NoSeat { player } => {
                write!(
                    f,
                    "the saved round state is at player {}, who has no seat here",
                    player.0
                )
            }
        }
    }
}

impl std::error::Error for FlowError {}

#[derive(Debug, Clone, PartialEq)]
pub struct Progress {
    pub events: Vec<Event>,
    pub stopped: Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    Ready,
    Waiting(PlayerId),
    Over,
    RoundStart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Until {
    Waiting,
    Rounds(u32),
}

fn requests(game: &Game, active: PlayerId) -> Vec<Proposal> {
    let open = game.diplomacy.proposals().iter();
    open.filter(|p| p.from == active || p.to == active)
        .copied()
        .collect()
}

fn first_wizard(seats: &[PlayerSeat]) -> PlayerId {
    seats
        .iter()
        .map(PlayerSeat::player)
        .min_by_key(|&p| turn_order(p))
        .unwrap_or(MONSTERS)
}

pub struct Master<'a> {
    seats: Vec<PlayerSeat<'a>>,
    state: State,
    checkpoints: bool,
}

impl<'a> Master<'a> {
    pub fn new(seats: Vec<PlayerSeat<'a>>) -> Self {
        let phase = Phase::TurnStart(first_wizard(&seats));
        Self::resume(seats, State { phase })
    }

    pub fn resume(seats: Vec<PlayerSeat<'a>>, state: State) -> Self {
        Self {
            seats,
            state,
            checkpoints: false,
        }
    }

    /// A game without a phase was saved on the first wizard's (the human's) turn.
    pub fn from_game(seats: Vec<PlayerSeat<'a>>, game: &Game) -> Result<Self, FlowError> {
        let phase = game
            .phase()
            .unwrap_or_else(|| Phase::Acting(first_wizard(&seats)));
        let master = Self::resume(seats, State { phase });
        if let Phase::TurnStart(player) | Phase::Acting(player) | Phase::TurnEnd(player) = phase {
            if master.seat_of(player).is_none() {
                return Err(FlowError::NoSeat { player });
            }
        }
        Ok(master)
    }

    pub fn checkpoints(mut self) -> Self {
        self.checkpoints = true;
        self
    }

    pub fn plans(&self) -> Plans {
        self.seats
            .iter()
            .flat_map(|s| s.controller.plans())
            .collect()
    }

    pub fn recall(&mut self, plans: &Plans) {
        for seat in &mut self.seats {
            seat.controller.recall(plans);
        }
    }

    pub fn feeling(&self, game: &Game, of: PlayerId, toward: PlayerId) -> Option<i32> {
        let seat = self.seat_of(of)?;
        self.seats[seat].controller.feeling(game, toward)
    }

    /// For tests and staged screens.
    pub fn set_feeling(&mut self, game: &Game, of: PlayerId, toward: PlayerId, to: i32) {
        if let Some(seat) = self.seat_of(of) {
            self.seats[seat].controller.set_feeling(game, toward, to);
        }
    }

    pub fn refuses_audience(&self, game: &Game, of: PlayerId, other: PlayerId) -> bool {
        self.seat_of(of)
            .is_some_and(|seat| self.seats[seat].controller.refuses_audience(game, other))
    }

    /// An item one player turns down goes on to the next, so the players are asked in turn.
    pub fn answer_resales(&mut self, game: &mut Game) -> Vec<Event> {
        let mut events = Vec::new();
        for _ in 0..game.player_ids().len() {
            let waiting: Vec<(PlayerId, usize)> = game
                .player_ids()
                .into_iter()
                .filter_map(|p| Some((p, self.seat_of(p)?)))
                .filter(|&(p, _)| {
                    PlayerView::new(game, p)
                        .offers()
                        .iter()
                        .any(|o| matches!(o, Offer::Resale { .. }))
                })
                .collect();
            if waiting.is_empty() {
                break;
            }
            for (player, seat) in waiting {
                self.seats[seat]
                    .controller
                    .answer_resale(&mut Seat::new(game, player), &mut events);
            }
        }
        events
    }

    pub fn state(&self) -> State {
        self.state
    }

    pub fn seats(&self) -> &[PlayerSeat<'a>] {
        &self.seats
    }

    pub fn active_player(&self) -> Option<PlayerId> {
        match self.state.phase {
            Phase::Acting(player) => Some(player),
            _ => None,
        }
    }

    fn seat_of(&self, player: PlayerId) -> Option<usize> {
        self.seats.iter().position(|s| s.player == player)
    }

    fn eligible(&self, game: &Game, player: PlayerId) -> bool {
        game.takes_turn(player) && self.seat_of(player).is_some()
    }

    fn next_turn(&self, game: &Game, last: Option<PlayerId>) -> Phase {
        let order = game.turn_players();
        let from = last.map_or(0, |last| {
            let place = order.iter().position(|&p| p == last);
            place.map_or(order.len(), |i| i + 1)
        });
        order[from..]
            .iter()
            .copied()
            .find(|&p| self.eligible(game, p))
            .map_or(Phase::RoundEnd, Phase::TurnStart)
    }

    /// Has a player answer what waits for them on another's turn: a proposal or an attack.
    pub fn ask(&mut self, game: &mut Game, player: PlayerId, events: &mut Vec<Event>) -> Status {
        let seat = self.seat_of(player);
        seat.map_or(Status::Done, |seat| {
            self.seats[seat]
                .controller
                .react(&mut Seat::new(game, player), events)
        })
    }

    fn fought_by(&mut self, game: &mut Game, events: &mut Vec<Event>) -> Option<PlayerId> {
        let battle = game.battle()?;
        let (first, second) = (
            battle.player_of(f4x_battle::side::Side::Defender),
            battle.player_of(f4x_battle::side::Side::Attacker),
        );
        for player in [first, second] {
            let Some(seat) = self.seat_of(player) else {
                continue;
            };
            let before = events.len();
            let status = self.seats[seat]
                .controller
                .fight(&mut Seat::new(game, player), events);
            if status == Status::Waiting {
                return Some(player);
            }
            if !game.in_battle() || events.len() > before {
                return None;
            }
        }
        events.extend(game.play_battle_command());
        None
    }

    /// Goes on with an attack or its battle. Returns who has to act first.
    fn fight_on(&mut self, game: &mut Game, events: &mut Vec<Event>) -> Option<PlayerId> {
        if game.in_battle() {
            return self.fought_by(game, events);
        }
        let attack = game.waiting_attack()?;
        if self.ask(game, attack.defender, events) == Status::Waiting {
            return Some(attack.defender);
        }
        if !game.in_battle() && game.waiting_attack().as_ref() == Some(&attack) {
            events.extend(game.leave_attack(&attack));
        }
        None
    }

    fn held_by(
        &mut self,
        game: &mut Game,
        active: PlayerId,
        events: &mut Vec<Event>,
    ) -> Option<PlayerId> {
        loop {
            if game.fight_is_open() {
                if let Some(player) = self.fight_on(game, events) {
                    return Some(player);
                }
                continue;
            }
            let open = requests(game, active);
            let mut asked: Vec<PlayerId> = open.iter().map(|p| p.to).collect();
            asked.sort_by_key(|&p| turn_order(p));
            asked.dedup();
            for player in asked {
                if self.ask(game, player, events) == Status::Waiting {
                    return Some(player);
                }
            }
            if requests(game, active) == open {
                return None;
            }
        }
    }

    pub fn step(&mut self, game: &mut Game) -> Progress {
        let mut events = Vec::new();
        let mut stopped = Stopped::Ready;
        if game.game_over().is_some() {
            self.state.phase = Phase::Over;
        }
        match self.state.phase {
            Phase::Over => stopped = Stopped::Over,
            Phase::RoundStart => {
                events.extend(game.start_round());
                self.state.phase = match self.next_turn(game, None) {
                    Phase::RoundEnd => Phase::Over,
                    first => first,
                };
            }
            Phase::TurnStart(player) => {
                if self.eligible(game, player) {
                    events.extend(game.start_player_turn(player));
                    self.state.phase = Phase::Acting(player);
                } else {
                    self.state.phase = self.next_turn(game, Some(player));
                }
            }
            Phase::Acting(_) if game.fight_is_open() => {
                if let Some(other) = self.fight_on(game, &mut events) {
                    stopped = Stopped::Waiting(other);
                }
            }
            Phase::Acting(player) => {
                let seat = self.seat_of(player);
                let status = seat.map_or(Status::Done, |i| {
                    let defers = self.seats[i].controller.defers_fights();
                    game.set_defer_fights(defers);
                    let status = self.seats[i]
                        .controller
                        .play(&mut Seat::new(game, player), &mut events);
                    game.set_defer_fights(false);
                    status
                });
                match status {
                    Status::Done => self.state.phase = Phase::TurnEnd(player),
                    Status::Waiting if game.fight_is_open() => {}
                    Status::Waiting => stopped = Stopped::Waiting(player),
                }
            }
            Phase::TurnEnd(player) => match self.held_by(game, player, &mut events) {
                Some(other) => stopped = Stopped::Waiting(other),
                None if game.game_over().is_some() => self.state.phase = Phase::Over,
                None => {
                    events.extend(game.end_player_turn(player));
                    self.state.phase = self.next_turn(game, Some(player));
                }
            },
            Phase::RoundEnd => {
                events.extend(game.end_round());
                self.state.phase = if game.game_over().is_some() {
                    Phase::Over
                } else {
                    Phase::RoundStart
                };
                if self.checkpoints && self.state.phase == Phase::RoundStart {
                    stopped = Stopped::RoundStart;
                }
            }
        }
        if self.state.phase == Phase::Over {
            stopped = Stopped::Over;
        }
        game.set_phase(self.state.phase);
        self.tell(game, &events);
        Progress { events, stopped }
    }

    pub fn tell(&mut self, game: &Game, events: &[Event]) {
        if events.is_empty() {
            return;
        }
        for seat in &mut self.seats {
            seat.controller.notice(game, events);
        }
    }

    pub fn run(&mut self, game: &mut Game, until: Until) -> Progress {
        let mut events = Vec::new();
        let mut begun = 0;
        loop {
            let starting = self.state.phase == Phase::RoundStart;
            let p = self.step(game);
            events.extend(p.events);
            if starting {
                begun += 1;
            }
            match p.stopped {
                Stopped::Ready => {}
                stopped => return Progress { events, stopped },
            }
            if matches!(until, Until::Rounds(n) if begun >= n) {
                return Progress {
                    events,
                    stopped: Stopped::Ready,
                };
            }
        }
    }
}
