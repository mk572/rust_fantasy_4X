//! AI players: they see what a player sees and answer with [`f4x_core`] commands.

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

mod alchemy;
mod assault;
mod assembly;
mod attack;
mod bargain;
pub mod battle;
mod bridge;
mod budget;
mod build_order;
mod builder;
mod change_terrain;
mod city_site;
mod city_value;
#[allow(clippy::disallowed_types)]
mod controller;
mod craft;
mod crowd;
mod diplo_b;
mod diplo_b_stance;
mod diplo_b_talk;
mod diplomacy;
mod dispatch;
mod econ_pact;
mod economy;
mod enchant_road;
mod escort;
mod expand;
mod forge;
mod fortress;
mod front;
mod garrison;
mod gateway;
mod intent;
mod known;
mod lever;
mod map_swap;
mod mastery;
mod meld;
mod memory;
mod military;
mod monster;
mod naval;
mod niche;
mod objective;
mod offer;
mod opinion;
mod overrides;
mod perimeter;
mod persist;
mod phase;
mod pickup;
mod plan_clock;
mod race;
mod raid;
mod rank;
mod raze;
mod recover;
mod reinforce;
mod road;
pub mod roles;
mod scout;
pub mod setting;
mod settler_fate;
mod shortfall;
mod siege;
mod site;
mod spellhelper;
mod statecraft;
mod task_writer;
mod turn;
#[cfg(test)]
extern crate self as f4x_ai;
#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod testworld;
mod trade;
mod view;
mod war;
mod war_call;
mod war_plan;
mod wizardry;

use std::cell::RefCell;
use std::collections::HashMap;

use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::unit::task_walk::Check;
use f4x_core::unit::voyage_walk::PassengerFault;
use f4x_core::world::serial::Serial;
use f4x_core::world::{Command, Event};
use f4x_master::{Plans, Seat};

use crate::lever::Levered;

#[derive(Debug, Clone)]
pub struct Refusal {
    pub turn: u32,
    pub player: PlayerId,
    pub source: String,
    pub command: String,
    pub reason: String,
}

pub const DETAIL_SEPARATOR: &str = " | ";

fn with_detail(reason: String, detail: Option<String>) -> String {
    match detail {
        Some(d) => format!("{reason}{DETAIL_SEPARATOR}{d}"),
        None => reason,
    }
}

/// For an order or a claim that may fail without changing the plan: the unit stays where it is, or on the
/// more pressing work it has, and is planned for again next turn. What the game refuses is on record
/// (`record_refusals`); a failure the plan must answer is matched on instead.
pub(crate) fn go_on<E>(done: Result<(), E>) {
    match done {
        Ok(()) | Err(_) => {}
    }
}

thread_local! {
    static LAST_ORDER: RefCell<Option<Command>> = const { RefCell::new(None) };
}

pub fn last_order() -> Option<String> {
    LAST_ORDER.with(|l| l.borrow().as_ref().map(|c| format!("{c:?}")))
}

fn passenger_fault(fault: &PassengerFault) -> String {
    match fault {
        PassengerFault::NoWalker => "it is no walker (it flies, walks on water or the like)".into(),
        PassengerFault::NoSeaTag => "it has no sea tag".into(),
        PassengerFault::Astray { ship, tile, at } => format!(
            "not aboard ship {ship:?} and not on the way to its boarding tile {tile:?} (at {at:?})"
        ),
    }
}

fn step_detail(view: &PlayerView, event: &Event) -> Option<String> {
    let Event::OrderFailed { units, to, .. } = event else {
        return None;
    };
    let (x, y) = (to.x, to.y);
    Some(match view.blocker_at(units, *to) {
        Some(why) => format!("step ({x}, {y}): {why}"),
        None => format!("step ({x}, {y}): free now"),
    })
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

enum Aim {
    Walk(Vec<hecs::Entity>, Position),
    Fight(Vec<hecs::Entity>, Vec<hecs::Entity>),
}

fn side_detail(view: &PlayerView, units: &[hecs::Entity]) -> String {
    if units.is_empty() {
        return "no units".to_string();
    }
    let mut owners: Vec<u32> = Vec::new();
    let mut squares: Vec<String> = Vec::new();
    for &u in units {
        let owner = view.owner_of(u).map_or(u32::MAX, |p| p.0.into());
        if !owners.contains(&owner) {
            owners.push(owner);
        }
        let square = view.own_position(u).map_or("nowhere".to_string(), |p| {
            format!("({}, {}) {:?}", p.x, p.y, p.plane)
        });
        if !squares.contains(&square) {
            squares.push(square);
        }
    }
    format!(
        "{} units of players {owners:?} on {}",
        units.len(),
        squares.join(" and ")
    )
}

fn rejection_detail(
    view: &PlayerView,
    why: &f4x_core::world::Rejection,
    aim: Option<&Aim>,
) -> Option<String> {
    use f4x_core::unit::movement::MoveError;
    use f4x_core::world::Rejection;
    let walk = match aim {
        Some(Aim::Walk(units, to)) => Some((units, to)),
        _ => None,
    };
    match why {
        Rejection::BattleStart(_) => {
            let Some(Aim::Fight(attackers, defenders)) = aim else {
                return None;
            };
            Some(format!(
                "attackers: {}; defenders: {}",
                side_detail(view, attackers),
                side_detail(view, defenders)
            ))
        }
        Rejection::Move(MoveError::NoMovesLeft) => {
            let (units, to) = walk?;
            let spent: Vec<String> = units
                .iter()
                .filter(|&&u| view.unit_moves_left(u) == 0)
                .map(|&u| {
                    view.unit_def(u)
                        .map_or("?".to_string(), |d| d.num.to_string())
                })
                .collect();
            Some(format!(
                "to ({}, {}): {} of {} units have no moves left (kinds {}); a Wind Walker's allowance counts for the stack",
                to.x,
                to.y,
                spent.len(),
                units.len(),
                spent.join(",")
            ))
        }
        Rejection::NoPath(no_path) => {
            let (units, to) = walk?;
            let kinds: Vec<String> = units
                .iter()
                .map(|&u| {
                    view.unit_def(u)
                        .map_or("?".to_string(), |d| d.num.to_string())
                })
                .collect();
            Some(format!(
                "to ({}, {}): {no_path}; units {}",
                to.x,
                to.y,
                kinds.join(",")
            ))
        }
        Rejection::Move(MoveError::Impassable | MoveError::StackFull | MoveError::NoRoom) => {
            let (units, to) = walk?;
            let why = view.blocker_at(units, *to)?;
            Some(format!("to ({}, {}): {why}", to.x, to.y))
        }
        _ => None,
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Ai {
    pub player: PlayerId,
    campaign: Option<Position>,
    #[serde(default)]
    sites: city_site::SiteBook,
    #[serde(default)]
    settler_fates: settler_fate::SettlerFates,
    bad_scout_targets: Vec<Position>,
    march_started: u32,
    march_target: Option<Position>,
    #[serde(default)]
    fronts: Vec<front::Front>,
    #[serde(default)]
    siege: Option<siege::Siege>,
    naval: Option<naval::Plan>,
    naval_bad: Vec<Position>,
    naval_wait: u32,
    sea_port: Option<Position>,
    sea_scouting: bool,
    sea_done: bool,
    #[serde(default)]
    sea_gave_up: bool,
    #[serde(default)]
    planar_tower: Option<Position>,
    #[serde(skip)]
    tower_blocked: Vec<f4x_core::map::Plane>,
    #[serde(default)]
    site_losses: Vec<(Position, f32)>,
    /// Sites a raid could not march to because others held the way, and the round it was told so.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    site_barred: Vec<(Position, u32)>,
    #[serde(default)]
    crossing: Option<Position>,
    #[serde(default)]
    road_checked: Vec<f4x_core::world::serial::Serial>,
    #[serde(default)]
    road_cities: usize,
    threatened: Vec<Position>,
    #[serde(serialize_with = "persist::sorted")]
    city_memory: HashMap<Position, (f32, u32)>,
    #[serde(default)]
    war_plan: war_plan::WarPlan,
    unreachable: Vec<Position>,
    unreachable_since: u32,
    #[serde(default)]
    nothing_on_foot: bool,
    #[serde(default)]
    pub(crate) spells_cast: Vec<u16>,
    #[serde(serialize_with = "persist::sorted")]
    mastery_seen: HashMap<PlayerId, race::Sighting>,
    racing: bool,
    war_on: Option<PlayerId>,
    #[serde(default, with = "memory::shared")]
    memory: memory::Shared,
    #[serde(skip)]
    missions_reset: u32,
    #[serde(skip)]
    record_refusals: bool,
    #[serde(skip)]
    refusals: RefCell<Vec<Refusal>>,
    #[serde(skip)]
    blocked: RefCell<Vec<(Sender, Command)>>,
    #[serde(skip)]
    retrying: RefCell<Option<Sender>>,
    #[serde(skip)]
    task_events: RefCell<Vec<Event>>,
    #[serde(default)]
    clock: plan_clock::PlanClock,
    #[serde(default, skip_serializing_if = "is_default")]
    turn: turn::TurnState,
    #[serde(skip)]
    unmet_spells: RefCell<std::collections::BTreeMap<&'static str, u32>>,
}

impl Ai {
    pub fn to_text(&self) -> Result<String, ron::Error> {
        ron::ser::to_string(self)
    }

    pub fn from_text(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::de::from_str(text)
    }

    pub fn plans_of(ais: &[Ai]) -> Plans {
        ais.iter()
            .filter_map(|ai| Some((ai.player, ai.to_text().ok()?)))
            .collect()
    }

    pub fn recall(plans: &[(PlayerId, String)], ais: &mut [Ai]) {
        for ai in ais {
            let saved = plans
                .iter()
                .find(|(player, _)| *player == ai.player)
                .and_then(|(_, text)| Ai::from_text(text).ok());
            if let Some(saved) = saved {
                *ai = saved;
            }
        }
    }

    pub(crate) fn minds(&self) -> Diplomats {
        let table = Diplomats::new(self.player);
        table.add(self.player, &self.memory);
        table
    }

    pub fn feeling(&self, view: &PlayerView, other: PlayerId) -> i32 {
        self.minds().feeling(view, self.player, other)
    }

    pub fn set_feeling(&self, view: &PlayerView, other: PlayerId, to: i32) {
        self.minds().set_feeling(view, self.player, other, to);
    }

    pub fn refuses_audience(&self, view: &PlayerView, other: PlayerId) -> bool {
        self.minds().refuses_audience(view, self.player, other)
    }

    pub fn diplomacy_note(&self, view: &PlayerView, round: u32) -> String {
        let m = self.memory.get();
        let enemy = m.enemy.map_or("-".to_string(), |(p, since)| {
            format!("p{} since {since}", p.0)
        });
        let seen: Vec<String> = m
            .acts
            .iter()
            .map(|a| {
                format!(
                    "p{} razed {} wars {} broken {} ({})",
                    a.who.0,
                    a.razed,
                    a.wars,
                    a.broken,
                    m.ruthlessness(a.who, round, view.levers().diplomacy_b.ruth_half)
                )
            })
            .collect();
        let weary: Vec<String> = m
            .dealings
            .iter()
            .filter(|d| view.treaty_with(d.with) == f4x_core::diplomacy::Treaty::War)
            .map(|d| format!("p{} {}", d.with.0, d.weary))
            .collect();
        let scene = statecraft::Scene::new(view);
        let regard: Vec<String> = view
            .wizards_known()
            .into_iter()
            .filter(|&w| w != self.player)
            .map(|w| {
                let o = m.opinion(view, self.player, w);
                let r = diplo_b::regard(view, self.player, w, &scene, &m, round);
                format!(
                    "p{} friendship {} (feeling {}, regard {}) fear {} strategic {}",
                    w.0, r.friendship, o.friendship, o.hidden, r.fear, r.strategic
                )
            })
            .collect();
        format!(
            "diplomacy B, enemy {enemy}, weary [{}], seen [{}], regard [{}]",
            weary.join(", "),
            seen.join("; "),
            regard.join("; ")
        )
    }

    pub fn notice(&mut self, view: &PlayerView, round: u32, events: &[Event]) {
        let told: Vec<Event> = events.iter().filter(|e| view.told(e)).cloned().collect();
        let events = &told[..];
        if !self.turn.after.is_empty() {
            for e in events {
                match e {
                    Event::BattleEnded { loser, .. } if *loser == self.player => {
                        self.turn.fought.lost = true
                    }
                    Event::SiteCleared { player, .. } if *player == self.player => {
                        self.turn.fought.cleared = true
                    }
                    _ => {}
                }
            }
        }
        self.memory.put().notice(self.player, view, round, events);
        self.forget_lost_threats(view);
    }

    fn forget_lost_threats(&mut self, view: &PlayerView) {
        if self.threatened.is_empty() {
            return;
        }
        let mine: Vec<Position> = view.my_cities().into_iter().map(|(_, p)| p).collect();
        self.threatened.retain(|p| mine.contains(p));
    }

    pub fn new(player: PlayerId) -> Self {
        Self {
            player,
            campaign: None,
            sites: city_site::SiteBook::default(),
            settler_fates: settler_fate::SettlerFates::default(),
            bad_scout_targets: Vec::new(),
            nothing_on_foot: false,
            spells_cast: Vec::new(),
            march_started: 0,
            march_target: None,
            fronts: Vec::new(),
            siege: None,
            naval: None,
            naval_bad: Vec::new(),
            naval_wait: 0,
            sea_port: None,
            sea_scouting: false,
            sea_done: false,
            sea_gave_up: false,
            planar_tower: None,
            tower_blocked: Vec::new(),
            crossing: None,
            site_losses: Vec::new(),
            site_barred: Vec::new(),
            road_checked: Vec::new(),
            road_cities: 0,
            city_memory: HashMap::new(),
            threatened: Vec::new(),
            war_plan: war_plan::WarPlan::default(),
            unreachable: Vec::new(),
            unreachable_since: 0,
            mastery_seen: HashMap::new(),
            racing: false,
            war_on: None,
            memory: Default::default(),
            missions_reset: 0,
            turn: turn::TurnState::default(),
            record_refusals: false,
            refusals: RefCell::new(Vec::new()),
            blocked: RefCell::new(Vec::new()),
            retrying: RefCell::new(None),
            task_events: RefCell::new(Vec::new()),
            clock: plan_clock::PlanClock::default(),
            unmet_spells: RefCell::default(),
        }
    }

    pub(crate) fn note_unmet_spell(&self, kind: &'static str) {
        *self.unmet_spells.borrow_mut().entry(kind).or_default() += 1;
    }

    pub fn unmet_spell_wants(&self) -> Vec<(&'static str, u32)> {
        self.unmet_spells
            .borrow()
            .iter()
            .map(|(k, n)| (*k, *n))
            .collect()
    }

    pub fn record_refusals(&mut self, on: bool) {
        self.record_refusals = on;
    }

    pub fn take_refusals(&self) -> Vec<Refusal> {
        std::mem::take(&mut *self.refusals.borrow_mut())
    }

    pub fn campaign(&self) -> Option<Position> {
        self.campaign
    }

    pub fn scout_targets(&self, view: &PlayerView) -> Vec<(u64, Position)> {
        self.tasks(view)
            .roles
            .targeted(roles::Role::Scout)
            .into_iter()
            .map(|(s, p)| (s.0, p))
            .collect()
    }

    pub fn landing(&self, view: &PlayerView) -> Option<(Position, Position, bool)> {
        self.naval.map(|p| {
            let sailing = !pickup::voyages(self, view).is_empty();
            (p.target, p.port, sailing)
        })
    }

    pub fn settler_failures(&self) -> Vec<(&'static str, u32)> {
        self.settler_fates.counts()
    }

    pub fn react(&self, game: &mut Seat) -> Vec<Event> {
        let mut events = Vec::new();
        diplomacy::answer(self, game, &mut events);
        events
    }

    #[cfg(test)]
    #[allow(clippy::disallowed_types)]
    pub(crate) fn answer_in(&self, game: &mut f4x_master::Game) -> Vec<Event> {
        self.react(&mut Seat::new(game, self.player))
    }

    pub fn play_turn(&mut self, game: &mut Seat) -> Vec<Event> {
        self.play_turn_step(game).0
    }

    pub fn play_turn_step(&mut self, game: &mut Seat) -> (Vec<Event>, bool) {
        self.recall_turn(game);
        let (mut events, flow) = game.kept_turn(|game| {
            let mut events = Vec::new();
            let flow = self.play_kept(game, &mut events);
            (events, flow)
        });
        events.append(&mut self.task_events.borrow_mut());
        let over = flow == turn::Flow::Done;
        if over {
            self.turn = turn::TurnState::default();
        } else {
            self.keep_turn(game);
        }
        (events, over)
    }

    fn keep_turn(&mut self, game: &Seat) {
        self.turn.blocked = self
            .blocked
            .borrow()
            .iter()
            .filter_map(|(at, command)| {
                Some((at.file.to_string(), at.line, game.command_text(command)?))
            })
            .collect();
        self.turn.tower_blocked = self.tower_blocked.clone();
        self.turn.missions_reset = self.missions_reset;
    }

    fn recall_turn(&mut self, game: &Seat) {
        if self.turn.stage == 0 {
            return;
        }
        let kept = std::mem::take(&mut self.turn.blocked);
        if self.blocked.borrow().is_empty() {
            *self.blocked.borrow_mut() = kept
                .into_iter()
                .filter_map(|(file, line, text)| {
                    Some((
                        Sender::restored(&file, line),
                        game.command_from_text(&text)?,
                    ))
                })
                .collect();
            self.tower_blocked = self.turn.tower_blocked.clone();
            self.missions_reset = self.turn.missions_reset;
        }
    }

    fn play_kept(&mut self, game: &mut Seat, events: &mut Vec<Event>) -> turn::Flow {
        use turn::Flow;
        if self.turn.stage == 0 {
            if !self.begin_turn(game, events) {
                return Flow::Done;
            }
            self.turn.stage = 1;
        }
        if self.turn.stage == 1 {
            let stopped = game
                .view()
                .time_stopper()
                .is_some_and(|keeper| keeper != self.player);
            if !stopped && dispatch::run(self, game, events) == Flow::Fighting {
                return Flow::Fighting;
            }
            self.turn.stage = 2;
        }
        self.end_turn(game, events);
        Flow::Done
    }

    fn begin_turn(&mut self, game: &mut Seat, events: &mut Vec<Event>) -> bool {
        {
            let view = game.view();
            let plays = view.wizard().is_some()
                || view.race_of_player(self.player).is_some()
                || self.player == f4x_core::player::MONSTERS;
            if game.game_over().is_some() || !plays || view.out_of_diplomacy() {
                return false;
            }
        }
        if self.player == f4x_core::player::MONSTERS {
            roles::register(self, game);
            return true;
        }
        roles::register(self, game);
        let planning = game.levers().planning;
        let dropped = self.drop_stale_plans(game, &planning);
        if dropped.sea {
            naval::release_scouts(self, game, events);
        }
        if !dropped.release.is_empty() {
            let units: Vec<hecs::Entity> = {
                let view = game.view();
                view.my_units()
                    .into_iter()
                    .filter(|&u| dropped.release.contains(&view.serial_of(u)))
                    .collect()
            };
            if !units.is_empty() {
                self.order(game, Command::ClearOrders { units }, events);
            }
        }
        let round = game.round();
        self.memory.put().look(&game.view(), self.player, round);
        diplomacy::answer(self, game, events);
        diplo_b_talk::judge_trespass(self, game, events);
        statecraft::run(self, game, events);
        offer::answer(self, game, events);
        offer::equip(self, game, events);
        self.order(
            game,
            Command::BalanceFarmers {
                player: self.player,
            },
            events,
        );
        economy::taxes(self, game, events);
        alchemy::run(self, game, events);
        race::run(self, game, events);
        self.tower_blocked = site::blocked_planes(
            &game.view(),
            &self.unreachable,
            self.naval.map(|p| p.target),
        );
        wizardry::run(self, game, events);
        true
    }

    fn end_turn(&mut self, game: &mut Seat, events: &mut Vec<Event>) {
        if self.player == f4x_core::player::MONSTERS {
            return;
        }
        raze::run(self, game, events);
        self.forget_lost_threats(&game.view());
        economy::cities(self, game, events);
        road::build_engineer(self, game, events);
        shortfall::run(self, game, events);
        diplo_b_talk::approach(self, game, events);
    }

    #[track_caller]
    pub(crate) fn note_failure(&self, game: &Seat, what: String, reason: String) {
        self.note_failure_at(
            &Sender::here(std::panic::Location::caller()),
            game,
            what,
            reason,
        );
    }

    fn note_failure_at(&self, at: &Sender, game: &Seat, what: String, reason: String) {
        if !self.record_refusals {
            return;
        }
        self.refusals.borrow_mut().push(Refusal {
            turn: game.round(),
            player: self.player,
            source: format!("{}:{}", at.file, at.line),
            command: what,
            reason,
        });
    }

    #[track_caller]
    fn walk(
        &self,
        game: &mut Seat,
        units: Vec<hecs::Entity>,
        events: &mut Vec<Event>,
    ) -> Result<(), SendError> {
        let command = Command::WalkTasks {
            player: self.player,
            units,
            door: self.crossing,
        };
        self.submit(game, command, events, Keep::All)
    }

    #[track_caller]
    pub(crate) fn look_over_passengers(&self, game: &mut Seat) {
        let has_work = {
            let view = game.view();
            let tasks = view.tasks();
            let ship_roles = [
                roles::Role::TransportSpace,
                roles::Role::TransportReady,
                roles::Role::Transporting,
            ];
            ship_roles
                .iter()
                .any(|&r| !tasks.roles.members(r).is_empty())
                || view.my_units().into_iter().any(|u| {
                    let s = view.serial_of(u);
                    tasks.roles.crossing_of(s) == Some(roles::Crossing::Sea)
                        || tasks.roles.boarding_of(s).is_some()
                })
        };
        if !has_work {
            return;
        }
        let command = self.check_command(Check::Passengers);
        let mut events = Vec::new();
        go_on(self.submit(game, command, &mut events, Keep::All));
        for e in events {
            if let Event::PassengerLeft { unit, faults, .. } = &e {
                let why: Vec<String> = faults.iter().map(passenger_fault).collect();
                self.note_failure(
                    game,
                    format!("passenger {unit:?} booked on a ship"),
                    with_detail("BadPassenger".to_string(), Some(why.join("; "))),
                );
            }
        }
    }

    #[track_caller]
    pub(crate) fn walk_to_boarding(&self, game: &mut Seat, events: &mut Vec<Event>) {
        let command = self.check_command(Check::Boarding);
        go_on(self.submit(game, command, events, Keep::All));
    }

    #[track_caller]
    pub(crate) fn sail_voyages(&self, game: &mut Seat, events: &mut Vec<Event>) {
        let command = self.check_command(Check::Voyages);
        go_on(self.submit(game, command, events, Keep::All));
    }

    #[track_caller]
    pub(crate) fn keep_bridges(&self, game: &mut Seat, events: &mut Vec<Event>) {
        let command = self.check_command(Check::Bridges);
        go_on(self.submit(game, command, events, Keep::All));
    }

    fn check_command(&self, check: Check) -> Command {
        Command::CheckTasks {
            player: self.player,
            check,
            door: self.crossing,
        }
    }

    #[track_caller]
    fn try_walk(
        &self,
        game: &mut Seat,
        units: Vec<hecs::Entity>,
        events: &mut Vec<Event>,
    ) -> Result<(), SendError> {
        let command = Command::WalkTasks {
            player: self.player,
            units,
            door: self.crossing,
        };
        self.submit(game, command, events, Keep::AllButAnswers)
    }

    #[track_caller]
    fn send(
        &self,
        game: &mut Seat,
        command: Command,
        events: &mut Vec<Event>,
    ) -> Result<(), SendError> {
        self.submit(game, command, events, Keep::All)
    }

    #[track_caller]
    fn order(&self, game: &mut Seat, command: Command, events: &mut Vec<Event>) {
        go_on(self.submit(game, command, events, Keep::All));
    }

    #[track_caller]
    fn probe(
        &self,
        game: &mut Seat,
        command: Command,
        events: &mut Vec<Event>,
    ) -> Result<(), SendError> {
        self.submit(game, command, events, Keep::SiteAndMove)
    }

    #[track_caller]
    fn submit(
        &self,
        game: &mut Seat,
        command: Command,
        events: &mut Vec<Event>,
        keep: Keep,
    ) -> Result<(), SendError> {
        if game.game_over().is_some() {
            return Err(SendError::GameOver);
        }
        let caller = Sender::here(std::panic::Location::caller());
        let at = self.retrying.borrow().clone().unwrap_or(caller);
        let kept = self.record_refusals.then(|| format!("{command:?}"));
        LAST_ORDER.with(|l| *l.borrow_mut() = Some(command.clone()));
        let target = match &command {
            Command::GoTo { units, to } | Command::MoveStack { units, to } => {
                Some(Aim::Walk(units.clone(), *to))
            }
            Command::WalkTasks { units, .. } => units
                .first()
                .and_then(|&u| game.view().task_destination(u))
                .map(|to| Aim::Walk(units.clone(), to)),
            Command::AutoResolve {
                attackers,
                defenders,
                ..
            }
            | Command::BeginBattle {
                attackers,
                defenders,
            } => Some(Aim::Fight(attackers.clone(), defenders.clone())),
            _ => None,
        };
        let walk_command = matches!(
            command,
            Command::GoTo { .. } | Command::MoveStack { .. } | Command::WalkTasks { .. }
        )
        .then(|| command.clone());
        let out = gateway::send(game, game.player(), command);
        let answered = keep == Keep::AllButAnswers
            && out.iter().any(|e| {
                matches!(
                    e,
                    Event::Rejected(
                        f4x_core::world::Rejection::NoPath(_)
                            | f4x_core::world::Rejection::Move(
                                f4x_core::unit::movement::MoveError::StackFull
                            )
                    )
                )
            });
        let refused = self.refusal_in(&out);
        if let Some(command) = kept.filter(|_| !answered) {
            let own = out
                .iter()
                .rposition(|e| matches!(e, Event::HelperOrderFailed { .. }))
                .map_or(0, |last| last + 1);
            self.log_refusals(&at, game, &command, target.as_ref(), &out[own..], keep);
        }
        self.heed_helper_orders(&at, game, &out);
        for e in &out {
            if let Event::BoardingBlocked {
                player,
                units,
                tile,
                why,
            } = e
            {
                if *player == self.player {
                    self.note_failure_at(
                        &at,
                        game,
                        format!("units {units:?} cannot walk to their boarding tile {tile:?}"),
                        format!("NoPath({}){DETAIL_SEPARATOR}{why}", why.name()),
                    );
                }
            }
        }
        events.extend(
            out.into_iter()
                .filter(|e| !(answered && matches!(e, Event::Rejected(_)))),
        );
        let retry = !answered && self.retrying.borrow().is_none();
        if let (Some(why), Some(Aim::Walk(..)), true) = (refused, &target, retry) {
            if let Some(walk) = walk_command.filter(|_| why.is_no_room()) {
                self.blocked.borrow_mut().push((at, walk));
            }
        }
        refused.map_or(Ok(()), Err)
    }

    fn refusal_in(&self, out: &[Event]) -> Option<SendError> {
        out.iter()
            .find_map(|e| match e {
                Event::Rejected(why) => Some(SendError::Rejected(*why)),
                _ => None,
            })
            .or_else(|| {
                out.iter().find_map(|e| match e {
                    Event::OrderFailed { player, why, .. } if *player == self.player => {
                        Some(SendError::Stopped(*why))
                    }
                    _ => None,
                })
            })
    }

    fn log_refusals(
        &self,
        at: &Sender,
        game: &Seat,
        command: &str,
        target: Option<&Aim>,
        out: &[Event],
        keep: Keep,
    ) {
        for e in out.iter().filter(|e| keep.logs(e)) {
            let reason = match e {
                Event::OrderFailed { why, player, .. } if *player == self.player => {
                    with_detail(format!("OrderFailed {why:?}"), step_detail(&game.view(), e))
                }
                Event::Rejected(reason) => with_detail(
                    match reason {
                        f4x_core::world::Rejection::NoPath(n) => format!("NoPath({})", n.name()),
                        other => format!("{other:?}"),
                    },
                    rejection_detail(&game.view(), reason, target),
                ),
                _ => continue,
            };
            self.note_failure_at(at, game, command.to_string(), reason);
        }
    }

    fn heed_helper_orders(&self, at: &Sender, game: &Seat, out: &[Event]) {
        let mut start = 0;
        for (i, e) in out.iter().enumerate() {
            let Event::HelperOrderFailed { player, order, why } = e else {
                continue;
            };
            let its: Vec<Event> = out[start..i]
                .iter()
                .cloned()
                .chain(why.map(Event::Rejected))
                .collect();
            let its = &its[..];
            start = i + 1;
            if *player != self.player {
                continue;
            }
            let aim = match &**order {
                Command::GoTo { units, to } => Some(Aim::Walk(units.clone(), *to)),
                _ => None,
            };
            if self.record_refusals {
                let order = format!("{order:?}");
                self.log_refusals(at, game, &order, aim.as_ref(), its, Keep::All);
            }
            let no_room = self.refusal_in(its).is_some_and(SendError::is_no_room);
            if aim.is_some() && no_room && self.retrying.borrow().is_none() {
                self.blocked
                    .borrow_mut()
                    .push((at.clone(), (**order).clone()));
            }
        }
    }

    pub(crate) fn retry_blocked(&self, game: &mut Seat, events: &mut Vec<Event>) {
        let mut waiting = std::mem::take(&mut *self.blocked.borrow_mut());
        while !waiting.is_empty() {
            let mut still = Vec::new();
            let mut sent = false;
            for (at, command) in waiting {
                *self.retrying.borrow_mut() = Some(at.clone());
                match self.submit(game, command.clone(), events, Keep::SiteAndMove) {
                    Err(why) if why.is_no_room() => still.push((at, command)),
                    Ok(()) => sent = true,
                    Err(_) => {}
                }
            }
            if !sent {
                break;
            }
            waiting = still;
        }
        *self.retrying.borrow_mut() = None;
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Sender {
    file: std::borrow::Cow<'static, str>,
    line: u32,
}

impl Sender {
    fn here(at: &'static std::panic::Location<'static>) -> Self {
        Self {
            file: std::borrow::Cow::Borrowed(at.file()),
            line: at.line(),
        }
    }

    fn restored(file: &str, line: u32) -> Self {
        Self {
            file: std::borrow::Cow::Owned(file.to_string()),
            line,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keep {
    All,
    SiteAndMove,
    AllButAnswers,
}

impl Keep {
    fn logs(self, event: &Event) -> bool {
        use f4x_core::unit::movement::MoveError;
        use f4x_core::world::Rejection;
        match self {
            Self::All | Self::AllButAnswers => true,
            Self::SiteAndMove => match event {
                Event::Rejected(Rejection::Site(_)) => true,
                Event::Rejected(Rejection::Move(why)) => {
                    !matches!(why, MoveError::StackFull | MoveError::NoRoom)
                }
                _ => false,
            },
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SendError {
    GameOver,
    Rejected(f4x_core::world::Rejection),
    Stopped(f4x_core::unit::movement::MoveError),
}

impl SendError {
    pub(crate) fn is_no_room(self) -> bool {
        use f4x_core::unit::movement::MoveError;
        use f4x_core::world::Rejection;
        matches!(
            self,
            Self::Stopped(MoveError::StackFull | MoveError::NoRoom)
                | Self::Rejected(Rejection::Move(MoveError::StackFull | MoveError::NoRoom))
        )
    }
}

pub use offer::answer_resales;

pub use controller::{computer_ais, computer_players, play_round, seats, AiController};
pub(crate) use memory::Diplomats;
pub use opinion::{relation_key, relation_level, RELATION_KEYS};

#[cfg(test)]
mod memory_tests {
    use super::*;

    const ME: PlayerId = crate::testworld::P0;
    const FOE: PlayerId = crate::testworld::P1;

    fn lost_a_battle(ai: &mut Ai, turn: u32) {
        let mut w = crate::testworld::game(crate::testworld::COAST_CITY, 8 /* high_men */);
        w.set_round(turn);
        ai.notice(
            &PlayerView::new(&w, ai.player),
            w.round(),
            &[Event::BattleEnded {
                winner: FOE,
                loser: ME,
            }],
        );
    }

    fn battles_lost(m: &memory::Memory) -> Option<u32> {
        m.with(FOE).map(|d| d.battles_lost)
    }

    #[test]
    fn a_wizard_hears_of_a_battle_it_lost_and_weighs_a_dealing_by_what_it_remembers() {
        let mut ai = Ai::new(ME);
        lost_a_battle(&mut ai, 4);
        assert_eq!(battles_lost(&ai.minds().of(ME)), Some(1));
        assert_eq!(ai.minds().of(FOE), memory::Memory::default());
    }

    #[test]
    fn a_copy_of_a_wizard_remembers_on_its_own() {
        let mut ai = Ai::new(ME);
        let copy = ai.clone();
        lost_a_battle(&mut ai, 2);
        assert_eq!(battles_lost(&copy.memory.get()), None);
    }
}

#[cfg(test)]
mod send_tests {
    use super::*;
    use crate::testworld::{at, game, spawn, COAST_CITY, P0, P1};
    use f4x_core::unit::movement::MoveError;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_square_marked_threatened_that_is_no_city_of_the_player_leaves_the_list_when_it_hears_of_it(
    ) {
        let w = game(COAST_CITY, 8 /* high_men */);
        let coast = at(COAST_CITY.0, COAST_CITY.1);
        let gone = at(5, 9);
        let mut ai = Ai::new(P0);
        ai.threatened = vec![gone, coast];
        ai.notice(&PlayerView::new(&w, P0), w.round(), &[]);
        assert_eq!(ai.threatened, vec![coast]);
    }

    #[test]
    fn a_command_that_goes_through_is_ok_and_a_refused_one_says_which_rule() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let units = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 1);
        let mut events = Vec::new();
        let go = Command::GoTo {
            units,
            to: at(5, 9),
        };
        assert_eq!(
            Ai::new(P0).send(&mut Seat::new(&mut w, P0), go.clone(), &mut events),
            Ok(())
        );
        let refused = Ai::new(P1).send(&mut Seat::new(&mut w, P1), go, &mut events);
        assert!(
            matches!(refused, Err(SendError::Rejected(_))),
            "{refused:?}"
        );
    }

    #[test]
    fn a_step_into_the_sea_is_refused_with_the_square_and_what_blocks_it() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let units = spawn(&mut w, P0, at(5, 10), 113 /* high_men_paladins */, 1);
        let sea = at(5, 11);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let mut events = Vec::new();
        let step = Command::MoveStack { units, to: sea };
        let sent = ai.send(&mut Seat::new(&mut w, P0), step, &mut events);
        assert!(matches!(sent, Err(SendError::Rejected(_))), "{sent:?}");
        let refusals = ai.take_refusals();
        assert_eq!(refusals.len(), 1, "{refusals:?}");
        let (reason, detail) = refusals[0]
            .reason
            .split_once(DETAIL_SEPARATOR)
            .unwrap_or_else(|| panic!("no detail in {:?}", refusals[0].reason));
        assert!(!reason.is_empty(), "{reason:?}");
        assert!(
            detail.contains(&format!("({}, {})", sea.x, sea.y)),
            "the detail names the square: {detail:?}"
        );
    }

    #[test]
    fn an_order_that_stops_on_its_first_step_is_an_error_with_the_reason() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let units = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 1);
        let limit = w.max_tile();
        spawn(&mut w, P0, at(5, 9), 113, limit);
        let mut events = Vec::new();
        let sent = Ai::new(P0).send(
            &mut Seat::new(&mut w, P0),
            Command::GoTo {
                units,
                to: at(5, 9),
            },
            &mut events,
        );
        assert_eq!(sent, Err(SendError::Stopped(MoveError::StackFull)));
        Ok(())
    }

    #[test]
    fn the_blocked_orders_of_a_waiting_turn_are_saved_with_the_plans() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let units = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 1);
        let mut ai = Ai::new(P0);
        let walk = Command::GoTo {
            units,
            to: at(5, 10),
        };
        let sender = Sender::here(std::panic::Location::caller());
        ai.blocked.borrow_mut().push((sender, walk));
        ai.tower_blocked = vec![f4x_core::map::Plane::Arcanus];
        ai.missions_reset = 3;
        ai.turn.stage = 1;
        ai.keep_turn(&Seat::new(&mut w, P0));
        let mut loaded = Ai::from_text(&ai.to_text()?)?;
        assert!(
            loaded.blocked.borrow().is_empty(),
            "the load has the text only"
        );
        loaded.recall_turn(&Seat::new(&mut w, P0));
        assert_eq!(*loaded.blocked.borrow(), *ai.blocked.borrow());
        assert_eq!(loaded.tower_blocked, ai.tower_blocked);
        assert_eq!(loaded.missions_reset, 3);
        Ok(())
    }

    #[test]
    #[allow(clippy::disallowed_types)]
    fn an_unseen_stack_on_a_site_is_fought_when_the_force_is_enough() -> TestResult {
        let stalker_on_site = |w: &mut f4x_master::Game| -> TestResult {
            crate::testworld::spawn_site(w, at(5, 9), Vec::new(), Vec::new())?;
            spawn(
                w,
                f4x_core::player::MONSTERS,
                at(5, 9),
                167, /* night_stalker */
                1,
            );
            Ok(())
        };
        let mut w = game(COAST_CITY, 8 /* high_men */);
        stalker_on_site(&mut w)?;
        let force = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 8);
        assert!(
            f4x_core::player::view::PlayerView::new(&w, P0)
                .hostile_at(at(5, 9))
                .is_none_or(|u| u.is_empty()),
            "the stalker is not seen"
        );
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        let left = crate::assault::assault(
            &mut ai,
            &mut Seat::new(&mut w, P0),
            &force,
            at(5, 9),
            false,
            &mut events,
        );
        assert_eq!(left, None);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::BattleEnded { .. }))
                || w.battle().is_some(),
            "a battle is fought: {events:?}"
        );

        let mut w = game(COAST_CITY, 8 /* high_men */);
        stalker_on_site(&mut w)?;
        let weak = spawn(&mut w, P0, at(5, 8), 104 /* high_men_spearmen */, 1);
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        let left = crate::assault::assault(
            &mut ai,
            &mut Seat::new(&mut w, P0),
            &weak,
            at(5, 9),
            false,
            &mut events,
        );
        assert!(left.is_some(), "{events:?}");
        assert!(!events
            .iter()
            .any(|e| matches!(e, Event::BattleEnded { .. })));
        assert_eq!(w.units().unit_position(weak[0]), Some(at(5, 8)));
        Ok(())
    }

    #[test]
    fn the_log_keeps_the_refusal_of_an_assault_on_a_site_with_no_guards() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let units = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 1);
        crate::testworld::spawn_site(&mut w, at(5, 9), Vec::new(), Vec::new())?;
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        crate::assault::assault(
            &mut ai,
            &mut Seat::new(&mut w, P0),
            &units,
            at(5, 9),
            false,
            &mut Vec::new(),
        );
        let refused = ai.take_refusals();
        assert!(
            refused
                .iter()
                .any(|r| r.reason.starts_with("Site(NoSite)") && r.source.contains("assault.rs")),
            "{refused:?}"
        );
        assert_eq!(w.units().unit_position(units[0]), Some(at(5, 9)));
        Ok(())
    }

    #[test]
    fn a_walk_sent_again_for_a_unit_that_lost_its_task_is_logged_under_the_line_that_sent_it() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let units = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 1);
        let limit = w.max_tile();
        spawn(&mut w, P0, at(5, 9), 113, limit);
        let serial = PlayerView::new(&w, P0).serial_of(units[0]);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        ai.write(&mut Seat::new(&mut w, P0))
            .claim(serial, roles::Role::Meld, Some(at(5, 9)))
            .expect("a free unit");
        let mut events = Vec::new();
        assert!(ai
            .walk(&mut Seat::new(&mut w, P0), units, &mut events)
            .is_err());
        let first = ai.take_refusals();
        ai.write(&mut Seat::new(&mut w, P0))
            .release_many(&[serial], roles::Role::Meld);
        ai.retry_blocked(&mut Seat::new(&mut w, P0), &mut events);
        let again = ai.take_refusals();
        assert!(
            matches!(&again[..], [r] if r.reason.starts_with("Move(BadSelection)")
                && r.source == first[0].source),
            "{first:?} then {again:?}"
        );
    }

    #[test]
    fn a_walk_that_still_finds_no_room_is_not_logged_again() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let rear = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 1);
        let limit = w.max_tile();
        spawn(&mut w, P0, at(5, 9), 113, limit);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let mut events = Vec::new();
        let to = at(5, 9);
        ai.order(
            &mut Seat::new(&mut w, P0),
            Command::GoTo { units: rear, to },
            &mut events,
        );
        assert_eq!(ai.take_refusals().len(), 1);
        ai.retry_blocked(&mut Seat::new(&mut w, P0), &mut events);
        let again = ai.take_refusals();
        assert!(again.is_empty(), "{again:?}");
    }

    #[test]
    fn an_order_stopped_by_a_full_square_goes_again_once_the_stack_on_it_has_moved_on() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let rear = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 1);
        let limit = w.max_tile();
        let head = spawn(&mut w, P0, at(5, 9), 113, limit);
        let ai = Ai::new(P0);
        let mut events = Vec::new();
        let first = ai.send(
            &mut Seat::new(&mut w, P0),
            Command::GoTo {
                units: rear.clone(),
                to: at(5, 9),
            },
            &mut events,
        );
        assert_eq!(first, Err(SendError::Stopped(MoveError::StackFull)));
        assert_eq!(w.units().unit_position(rear[0]), Some(at(5, 8)));
        ai.order(
            &mut Seat::new(&mut w, P0),
            Command::GoTo {
                units: head.clone(),
                to: at(5, 10),
            },
            &mut events,
        );
        assert_eq!(w.units().unit_position(head[0]), Some(at(5, 10)));
        ai.retry_blocked(&mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(w.units().unit_position(rear[0]), Some(at(5, 9)));
        let before = w.units().unit_position(rear[0]);
        ai.retry_blocked(&mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(w.units().unit_position(rear[0]), before);
    }

    /// The rear waits for the middle, and the middle for the head: the rear is asked first, finds the square still
    /// full, and goes once the middle has gone. A walk refused for another reason is asked once.
    #[test]
    fn a_column_of_blocked_stacks_closes_up_in_one_retry() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let paladins = 113 /* high_men_paladins */;
        let limit = w.max_tile();
        let rear = spawn(&mut w, P0, at(5, 8), paladins, 1);
        let middle = spawn(&mut w, P0, at(5, 9), paladins, limit);
        let head = spawn(&mut w, P0, at(5, 10), paladins, limit);
        let busy = spawn(&mut w, P0, at(4, 9), paladins, 1);
        let serial = PlayerView::new(&w, P0).serial_of(busy[0]);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        ai.write(&mut Seat::new(&mut w, P0))
            .claim(serial, roles::Role::Meld, Some(at(5, 9)))
            .expect("a free unit");
        let mut events = Vec::new();
        assert!(ai
            .walk(&mut Seat::new(&mut w, P0), busy, &mut events)
            .is_err());
        for (units, to) in [(rear.clone(), at(5, 9)), (middle.clone(), at(5, 10))] {
            let sent = ai.send(
                &mut Seat::new(&mut w, P0),
                Command::GoTo { units, to },
                &mut events,
            );
            assert_eq!(sent, Err(SendError::Stopped(MoveError::StackFull)));
        }
        ai.write(&mut Seat::new(&mut w, P0))
            .release_many(&[serial], roles::Role::Meld);
        ai.send(
            &mut Seat::new(&mut w, P0),
            Command::GoTo {
                units: head,
                to: at(6, 10),
            },
            &mut events,
        )
        .expect("the head can walk");
        ai.take_refusals();
        ai.retry_blocked(&mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(w.units().unit_position(middle[0]), Some(at(5, 10)));
        assert_eq!(w.units().unit_position(rear[0]), Some(at(5, 9)));
        let refused = ai.take_refusals();
        assert!(
            matches!(&refused[..], [r] if r.reason.starts_with("Move(BadSelection)")),
            "{refused:?}"
        );
    }

    #[test]
    fn a_move_with_no_moves_left_names_the_units_that_have_none() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let units = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 1);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let mut events = Vec::new();
        crate::testworld::set_moves(&mut w, &units, 0);
        let sent = ai.send(
            &mut Seat::new(&mut w, P0),
            Command::MoveStack {
                units,
                to: at(5, 9),
            },
            &mut events,
        );
        assert_eq!(
            sent,
            Err(SendError::Rejected(f4x_core::world::Rejection::Move(
                MoveError::NoMovesLeft
            )))
        );
        let reasons: Vec<String> = ai.take_refusals().into_iter().map(|r| r.reason).collect();
        assert!(
            reasons
                .iter()
                .any(|r| r.contains("1 of 1 units have no moves left (kinds 113)")),
            "{reasons:?}"
        );
        Ok(())
    }

    #[test]
    fn a_battle_with_bad_sides_says_who_stood_where() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let ours = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 2);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let mut events = Vec::new();
        let _ = ai.send(
            &mut Seat::new(&mut w, P0),
            Command::AutoResolve {
                attackers: ours,
                defenders: Vec::new(),
                mana_budget: None,
            },
            &mut events,
        );
        let reasons: Vec<String> = ai.take_refusals().into_iter().map(|r| r.reason).collect();
        assert!(
            reasons.iter().any(
                |r| r.contains("attackers: 2 units of players [0] on (5, 8)")
                    && r.contains("defenders: no units")
            ),
            "{reasons:?}"
        );
    }

    #[test]
    fn a_march_with_no_room_says_how_full_the_squares_beside_the_site_are() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let party = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 2);
        let limit = w.max_tile();
        spawn(&mut w, P0, at(5, 10), 113, limit);
        let said = crate::assembly::march_detail(&PlayerView::new(&w, P0), &party, at(5, 11));
        assert!(
            said.contains(&format!("(5, 10) holds {limit}")) && said.starts_with("party of 2"),
            "{said}"
        );
    }

    #[test]
    fn a_refused_order_logs_the_facts_of_the_failure() -> TestResult {
        use crate::testworld::ENEMY_CITY;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let units = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 1);
        let limit = w.max_tile();
        spawn(&mut w, P0, at(5, 9), 113, limit);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let mut events = Vec::new();
        let _ = ai.send(
            &mut Seat::new(&mut w, P0),
            Command::GoTo {
                units: units.clone(),
                to: at(5, 9),
            },
            &mut events,
        );
        let _ = ai.send(
            &mut Seat::new(&mut w, P0),
            Command::GoTo {
                units,
                to: at(ENEMY_CITY.0, ENEMY_CITY.1),
            },
            &mut events,
        );
        let reasons: Vec<String> = ai.take_refusals().into_iter().map(|r| r.reason).collect();
        assert!(
            reasons.iter().any(|r| r.contains(&format!(
                "OrderFailed StackFull{DETAIL_SEPARATOR}step (5, 9): full ({limit} of {limit})"
            ))),
            "{reasons:?}"
        );
        assert!(
            reasons.iter().any(|r| r.contains("NoPath(CutOff")
                && r.contains(&format!(
                    "{DETAIL_SEPARATOR}to ({}, {}): cut off at",
                    ENEMY_CITY.0, ENEMY_CITY.1
                ))
                && r.contains("is water")),
            "{reasons:?}"
        );
        Ok(())
    }

    #[test]
    fn only_a_full_square_or_ship_counts_as_no_room() {
        use f4x_core::world::Rejection;
        assert!(SendError::Stopped(MoveError::StackFull).is_no_room());
        assert!(SendError::Stopped(MoveError::NoRoom).is_no_room());
        assert!(SendError::Rejected(Rejection::Move(MoveError::StackFull)).is_no_room());
        assert!(!SendError::Stopped(MoveError::Impassable).is_no_room());
        assert!(!SendError::GameOver.is_no_room());
    }

    #[test]
    fn nothing_can_be_sent_once_the_game_is_over() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.complete_mastery(P0);
        w.check_end();
        let mut events = Vec::new();
        assert_eq!(
            Ai::new(P0).send(
                &mut Seat::new(&mut w, P0),
                Command::BalanceFarmers { player: P0 },
                &mut events
            ),
            Err(SendError::GameOver)
        );
    }
}

#[derive(Debug, Clone)]
pub struct SpellWeight {
    pub spell: f4x_def::rules::SpellId,
    pub kind: String,
    pub known: bool,
    pub score: f32,
    pub lifetime_mana: f32,
}

pub fn spell_weights(view: &PlayerView) -> Vec<SpellWeight> {
    let rules = &view.content().rules;
    rules
        .spells
        .iter()
        .filter(|(_, d)| d.contexts.contains(&f4x_def::rules::CastContext::Overland))
        .map(|(id, def)| {
            let kind = wizardry::kind(rules, def);
            SpellWeight {
                spell: id,
                kind: format!("{kind:?}"),
                known: view.wizard().is_some_and(|w| w.knows(id)),
                score: spellhelper::rate(view, id, kind),
                lifetime_mana: spellhelper::lifetime_mana(view, id, 0.0),
            }
        })
        .collect()
}
