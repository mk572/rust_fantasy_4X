//! AI players: they look at the game the way a player does and answer with `Command`s sent
//! through `World::apply`. Nothing here reaches into the game's internals.
//!
//! One [`Ai`] plays one player, a wizard or the player of a race. [`Ai::play_turn`] does that
//! player's whole turn (research, spells, city production, settlers, the army) and leaves the
//! turn's boundaries to `f4x-master`, which runs the rounds and the turn of each seat in order;
//! [`AiController`] is the controller it calls, and [`play_round`]
//! plays one round for a list of AIs.
//!
//! Tests: in the modules (each decision has its own file and tests); `tests/it/` has the rules of
//! the ships and the slow whole-game behaviour tests (ignored by default).

mod alchemy;
mod assault;
mod assembly;
mod attack;
mod bargain;
pub mod battle;
mod bridge;
mod budget;
mod builder;
mod change_terrain;
mod city_site;
mod city_value;
mod crowd;
mod turn;
// The host's side: it holds the game and seats each AI at it (`Master`).
#[allow(clippy::disallowed_types)]
mod controller;
mod craft;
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
mod garrison;
mod gateway;
mod intent;
mod known;
mod lever;
mod map_swap;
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
mod settler_fate;
mod shortfall;
mod site;
mod spellhelper;
mod statecraft;
mod task_writer;
// `testworld` is also built into the integration tests (`tests/it/ships.rs`), which name the crate.
#[cfg(test)]
extern crate self as f4x_ai;
#[cfg(test)]
#[allow(clippy::disallowed_types)] // a test builds the world, then plays through a seat (task 906)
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
use f4x_core::unit::task::{Assembly, Tasks};
use f4x_core::unit::task_walk::Check;
use f4x_core::unit::voyage_walk::PassengerFault;
use f4x_core::world::serial::Serial;
use f4x_core::world::{Command, Event};
use f4x_master::{Plans, Seat};

use crate::lever::Levered;

/// A command the game refused, with where in the AI it was sent from (for finding out why the AI
/// sends orders the game will not take).
#[derive(Debug, Clone)]
pub struct Refusal {
    pub turn: u32,
    pub player: PlayerId,
    /// `file:line` of the `send` call.
    pub source: String,
    pub command: String,
    pub reason: String,
}

/// The refusal's reason and the facts of the failure, in one string: the soak's refused-order log
/// splits it at [`DETAIL_SEPARATOR`] into the reason and detail columns.
pub const DETAIL_SEPARATOR: &str = " | ";

fn with_detail(reason: String, detail: Option<String>) -> String {
    match detail {
        Some(d) => format!("{reason}{DETAIL_SEPARATOR}{d}"),
        None => reason,
    }
}

thread_local! {
    /// The last command any wizard of this thread sent, for the report of a panic.
    static LAST_ORDER: RefCell<Option<Command>> = const { RefCell::new(None) };
}

/// The last command sent on this thread (`Debug` form), to say which order a panic came with.
pub fn last_order() -> Option<String> {
    LAST_ORDER.with(|l| l.borrow().as_ref().map(|c| format!("{c:?}")))
}

/// What the refused-order log says of a passenger the helper took off its ship's list.
fn passenger_fault(fault: &PassengerFault) -> String {
    match fault {
        PassengerFault::NoWalker => "it is no walker (it flies, walks on water or the like)".into(),
        PassengerFault::NoSeaTag => "it has no sea tag".into(),
        PassengerFault::Astray { ship, tile, at } => format!(
            "not aboard ship {ship:?} and not on the way to its boarding tile {tile:?} (at {at:?})"
        ),
    }
}

/// What stopped a standing order on its step: the square it could not enter and what is there.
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

/// What a command that moves or fights is aimed at, for the facts of its refusal.
enum Aim {
    /// A stack sent to a square.
    Walk(Vec<hecs::Entity>, Position),
    /// A battle between two stacks.
    Fight(Vec<hecs::Entity>, Vec<hecs::Entity>),
}

/// One side of a battle for the log: how many units, whose, and where they stand.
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

/// The facts of a refused order: why a go-to found no way, what blocks the square of a refused
/// move, which units had no moves left, or how the sides of a refused battle stood.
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
            // The kinds of unit in the stack (their content numbers): one that cannot go where the
            // others can is a common cause.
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

/// One computer-played wizard.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Ai {
    pub player: PlayerId,
    /// The enemy city the army is gathering to attack, once it has chosen one.
    campaign: Option<Position>,
    /// The ranked places for the next cities (`city_site.rs`).
    #[serde(default)]
    sites: city_site::SiteBook,
    /// Why settlers' plans ended without a city, for the soak (`settler_fate.rs`).
    #[serde(default)]
    settler_fates: settler_fate::SettlerFates,
    /// Targets scouts could not get to.
    bad_scout_targets: Vec<Position>,
    /// The turn the units on the march against `march_target` set out.
    march_started: u32,
    march_target: Option<Position>,
    /// The landing the AI is working towards when the enemy lives on another land mass, the ship
    /// on a voyage, and ports or targets that did not work out.
    naval: Option<naval::Plan>,
    naval_bad: Vec<Position>,
    /// Turns a loaded ship has waited for a stronger landing party.
    naval_wait: u32,
    /// Looking for the rest of the world by ship: the city that builds it, whether a ship is out
    /// scouting, and whether that is over.
    sea_port: Option<Position>,
    sea_scouting: bool,
    sea_done: bool,
    /// The sea scouting was ended by the plan clock (`plan_clock.rs`), not by finding nothing:
    /// it is tried again when the failure lists are forgiven.
    #[serde(default)]
    sea_gave_up: bool,
    /// The open tower the planar scout is bound for, to be set aside when it does not get there.
    #[serde(default)]
    planar_tower: Option<Position>,
    /// The planes where a rival's city blocks the clearing of towers this turn (`raid.rs`).
    #[serde(skip)]
    tower_blocked: Vec<f4x_core::map::Plane>,
    /// The sites a raiding party lost its assault on, and the strength (with the wizard's spells)
    /// of the party that lost: the estimate of the guards was wrong for them (guards that weapons
    /// cannot hurt, say), so only a party much stronger goes again (`raid.rs`).
    #[serde(default)]
    site_losses: Vec<(Position, f32)>,
    /// The square an army crosses by to reach a rival's city on the other plane: an open tower,
    /// an Astral Gate city or the square a Plane Shift is cast on (`war.rs`).
    #[serde(default)]
    crossing: Option<Position>,
    /// The gatherings (`Tasks::assemblies`) as the plans of an older save have them, until they go
    /// into the army ledger.
    #[serde(default, rename = "assemblies", skip_serializing_if = "Vec::is_empty")]
    old_assemblies: Vec<Assembly>,
    /// Own cities the engineers found no road to build at, and how many cities there were then
    /// (`road.rs`).
    #[serde(default)]
    road_checked: Vec<f4x_core::world::serial::Serial>,
    #[serde(default)]
    road_cities: usize,
    /// Own cities with a stack of a wizard at war near and too few defenders, this turn.
    threatened: Vec<Position>,
    /// The strength last seen in each enemy city and the turn it was seen.
    #[serde(serialize_with = "persist::sorted")]
    city_memory: HashMap<Position, (f32, u32)>,
    /// The war plan (task 648): the goal of the war, the next target and the towns to look at.
    #[serde(default)]
    war_plan: war_plan::WarPlan,
    /// Enemy cities no march found a way to, and when the last was added.
    unreachable: Vec<Position>,
    unreachable_since: u32,
    /// This turn no scout had new ground in walking reach (worked out each turn by `scout.rs`,
    /// read by the search by sea; task 898).
    #[serde(default)]
    nothing_on_foot: bool,
    /// The overland spells the wizard has begun to cast, by number (task 891: Awareness is worth
    /// casting once).
    #[serde(default)]
    pub(crate) spells_cast: Vec<u16>,
    /// Whether refused commands are kept (see [`Ai::take_refusals`]) and the ones kept so far.
    /// What was last seen of each rival casting the Spell of Mastery (`race.rs`).
    #[serde(serialize_with = "persist::sorted")]
    mastery_seen: HashMap<PlayerId, race::Sighting>,
    /// The AI means to win the race for the Spell of Mastery, or has declared war on the wizard
    /// it cannot beat to it.
    racing: bool,
    war_on: Option<PlayerId>,
    /// What it remembers of its dealings with the others (`memory.rs`, task 760): its own, which
    /// no other AI reads (task 906).
    #[serde(default, with = "memory::shared")]
    memory: memory::Shared,
    /// Units whose mission the dispatcher found over this turn (`dispatch::revalidate`); counted
    /// in the audit.
    #[serde(skip)]
    missions_reset: u32,
    #[serde(skip)]
    record_refusals: bool,
    #[serde(skip)]
    refusals: RefCell<Vec<Refusal>>,
    /// The walking orders this turn that the game stopped for lack of room on a square (a full
    /// stack), each with the line that sent it: `dispatch::run` sends them again once the other
    /// jobs have moved their units (`Ai::retry_blocked`).
    #[serde(skip)]
    blocked: RefCell<Vec<(Sender, Command)>>,
    /// Set while a blocked order is being sent again, to the line that sent it first: one still
    /// blocked is not kept twice, and a refusal is logged under that line.
    #[serde(skip)]
    retrying: RefCell<Option<Sender>>,
    /// What the commands that changed the unit tasks raised this turn (`task_writer.rs`).
    #[serde(skip)]
    task_events: RefCell<Vec<Event>>,
    /// The unit roles (`Tasks::roles`) as the plans of an older save have them, until they go into
    /// the army ledger.
    #[serde(default, rename = "roles", skip_serializing_if = "is_default")]
    old_roles: roles::Registry,
    /// When each plan began, for the time limit on all of them (`plan_clock.rs`).
    #[serde(default)]
    clock: plan_clock::PlanClock,
    /// Where the turn in progress stands, for a turn that stops at an attack (`turn.rs`).
    #[serde(default, skip_serializing_if = "is_default")]
    turn: turn::TurnState,
    /// The turns the wizard had a situation for a kind of spell and knew none of the kind, by
    /// the kind's name (`wizardry::note_unmet`), for the soak.
    #[serde(skip)]
    unmet_spells: RefCell<std::collections::BTreeMap<&'static str, u32>>,
}

impl Ai {
    /// The AI's plans as text (RON on one line), to be kept in a save.
    pub fn to_text(&self) -> Result<String, ron::Error> {
        ron::ser::to_string(self)
    }

    /// An AI from the text `to_text` wrote.
    pub fn from_text(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::de::from_str(text)
    }

    /// What every AI in `ais` has in mind, to be saved with the game.
    pub fn plans_of(ais: &[Ai]) -> Plans {
        ais.iter()
            .filter_map(|ai| Some((ai.player, ai.to_text().ok()?)))
            .collect()
    }

    /// Give each AI in `ais` the plans a saved game carries for its player. An AI it has no plans
    /// for, or plans that cannot be read, starts afresh.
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

    /// The memories the AI weighs a dealing with: its own, and no other's (task 906). What another
    /// will answer it weighs with a memory that has just begun, as a human must guess it.
    pub(crate) fn minds(&self) -> Diplomats {
        let table = Diplomats::new(self.player);
        table.add(self.player, &self.memory);
        table
    }

    /// How friendly the wizard feels about `other`, -100..=100: what the human is shown of its
    /// regard (task 784).
    /// `view` is the wizard's own.
    pub fn feeling(&self, view: &PlayerView, other: PlayerId) -> i32 {
        self.minds().feeling(view, self.player, other)
    }

    /// Set what the wizard feels about `other` outright: the demo screens and tests that need a
    /// wizard in a mood.
    /// `view` is the wizard's own.
    pub fn set_feeling(&self, view: &PlayerView, other: PlayerId, to: i32) {
        self.minds().set_feeling(view, self.player, other, to);
    }

    /// Whether the wizard will not see `other` to talk (the human's "will not see you").
    /// `view` is the wizard's own.
    pub fn refuses_audience(&self, view: &PlayerView, other: PlayerId) -> bool {
        self.minds().refuses_audience(view, self.player, other)
    }

    /// The main enemy, the weariness, what it has seen of the others and how it regards them, for the
    /// soak's detail lines. `view` is the wizard's own.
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
        // The three numbers its proposals and answers go by.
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

    /// Tell the wizard what has happened (the events of a turn): the battles it fought and the
    /// cities it won or lost go into its memory. What a human would be told of, and no more
    /// (`PlayerView::told`, task 951). `view` is the wizard's own.
    pub fn notice(&mut self, view: &PlayerView, round: u32, events: &[Event]) {
        let told: Vec<Event> = events.iter().filter(|e| view.told(e)).cloned().collect();
        let events = &told[..];
        // What a battle the turn stopped at came to (`turn.rs`).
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

    /// A city marked threatened that is no longer the player's (razed, or taken) leaves the list
    /// at once, not at the next threat check (task 983).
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
            old_assemblies: Vec::new(),
            site_losses: Vec::new(),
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
            old_roles: roles::Registry::default(),
            clock: plan_clock::PlanClock::default(),
            unmet_spells: RefCell::default(),
        }
    }

    /// Count a turn on which a situation called for a kind of spell the wizard does not know.
    pub(crate) fn note_unmet_spell(&self, kind: &'static str) {
        *self.unmet_spells.borrow_mut().entry(kind).or_default() += 1;
    }

    /// The turns the wizard had a situation for a kind of spell and knew none of the kind, by the
    /// kind (see `wizardry::situation`).
    pub fn unmet_spell_wants(&self) -> Vec<(&'static str, u32)> {
        self.unmet_spells
            .borrow()
            .iter()
            .map(|(k, n)| (*k, *n))
            .collect()
    }

    /// Keep every command the game refuses, for [`Ai::take_refusals`].
    pub fn record_refusals(&mut self, on: bool) {
        self.record_refusals = on;
    }

    /// The refused commands kept since the last call.
    pub fn take_refusals(&self) -> Vec<Refusal> {
        std::mem::take(&mut *self.refusals.borrow_mut())
    }

    /// The enemy city this AI is campaigning against, if any (for tools that watch it).
    pub fn campaign(&self) -> Option<Position> {
        self.campaign
    }

    /// How many units are out scouting and where each is heading.
    /// `view` is the wizard's own.
    pub fn scout_targets(&self, view: &PlayerView) -> Vec<(u64, Position)> {
        self.tasks(view)
            .roles
            .targeted(roles::Role::Scout)
            .into_iter()
            .map(|(s, p)| (s.0, p))
            .collect()
    }

    /// The landing the AI is preparing against a city on another land mass, as (target, port),
    /// and whether a ship is on a voyage.
    /// `view` is the wizard's own.
    pub fn landing(&self, view: &PlayerView) -> Option<(Position, Position, bool)> {
        self.naval.map(|p| {
            let sailing = !pickup::voyages(self, view).is_empty();
            (p.target, p.port, sailing)
        })
    }

    /// Why settlers' plans have ended without a city, by reason (`settler_fate.rs`), for the
    /// soak's summary.
    pub fn settler_failures(&self) -> Vec<(&'static str, u32)> {
        self.settler_fates.counts()
    }

    /// Answer what other players have proposed to this one, on a turn of theirs.
    pub fn react(&self, game: &mut Seat) -> Vec<Event> {
        let mut events = Vec::new();
        diplomacy::answer(self, game, &mut events);
        events
    }

    /// The tests' way to have the AI answer at once in `game`, at its own seat.
    #[cfg(test)]
    #[allow(clippy::disallowed_types)]
    pub(crate) fn answer_in(&self, game: &mut f4x_master::Game) -> Vec<Event> {
        self.react(&mut Seat::new(game, self.player))
    }

    /// Play this wizard's turn; returns the events the AI's own commands caused.
    pub fn play_turn(&mut self, game: &mut Seat) -> Vec<Event> {
        self.play_turn_step(game).0
    }

    /// Play this wizard's turn as far as it goes: to its end, or to an attack whose battle the
    /// master fights (task 942). The events its own commands caused, and whether the turn is over;
    /// when it is not, the next call goes on from where it stopped.
    pub fn play_turn_step(&mut self, game: &mut Seat) -> (Vec<Event>, bool) {
        // Every change in the game during the turn is a command this wizard sends, so what it
        // sees is counted once and patched (`Seat::kept_turn`); it is counted afresh after a stop.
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

    /// The working of the turn that is not in the plans, written into them while the turn waits
    /// for a battle, so that a game saved then goes on as it was.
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

    /// The reverse of [`Ai::keep_turn`], for a turn that goes on from a save: what is kept in the
    /// plans is put back where the jobs read it, unless the Ai has it already.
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
            // While another wizard keeps Time Stop going, none of this wizard's units can act
            // (`AIMOVE.c`, `AIDUDES.c`): its armies, settlers and ships wait.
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

    /// The first part of the turn, before the units move. Whether the turn goes on.
    fn begin_turn(&mut self, game: &mut Seat, events: &mut Vec<Event>) -> bool {
        {
            let view = game.view();
            // A player plays when it has a wizard or is the neutral player of a race (task 522).
            let plays = view.wizard().is_some()
                || view.race_of_player(self.player).is_some()
                || self.player == f4x_core::player::MONSTERS;
            // A defeated wizard, or a race with nothing left, has nothing to play.
            if game.game_over().is_some() || !plays || view.out_of_diplomacy() {
                return false;
            }
        }
        // The monsters' player has no cities, treasury, magic or diplomacy: it plays its units.
        if self.player == f4x_core::player::MONSTERS {
            roles::register(self, game);
            return true;
        }
        self.import_old_tasks(game);
        // Units built or hired since the last turn await orders from the first moment.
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

    /// The last part of the turn, after the units moved.
    fn end_turn(&mut self, game: &mut Seat, events: &mut Vec<Event>) {
        if self.player == f4x_core::player::MONSTERS {
            return;
        }
        raze::run(self, game, events);
        self.forget_lost_threats(&game.view());
        economy::cities(self, game, events);
        road::build_engineer(self, game, events);
        shortfall::run(self, game, events);
        // What it has to say to the others comes last: a war declared here leaves the other a
        // turn before the first attack, and the turn waits for a human's answer to a proposal.
        diplo_b_talk::approach(self, game, events);
    }

    /// A save from before the unit tasks were kept in the army ledger has them in the plans:
    /// they go into the ledger.
    fn import_old_tasks(&mut self, game: &mut Seat) {
        let old = Tasks {
            roles: std::mem::take(&mut self.old_roles),
            assemblies: std::mem::take(&mut self.old_assemblies),
        };
        if old != Tasks::default() && *self.tasks(game) == Tasks::default() {
            self.write(game).import(old);
        }
    }

    /// Keep a failure that is no refused command (a party that cannot be sent anywhere) in the
    /// refused-order log, with the line that asks.
    #[track_caller]
    pub(crate) fn note_failure(&self, game: &Seat, what: String, reason: String) {
        self.note_failure_at(
            &Sender::here(std::panic::Location::caller()),
            game,
            what,
            reason,
        );
    }

    /// [`Ai::note_failure`] under another place's name.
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

    /// Call the movement helper for units that stand together: they set out for where the task
    /// of the first of them sends them (`Command::WalkTasks`). Record the task first.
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

    /// Have the movement helper look the passengers over; a fault it finds goes into the
    /// refused-order log (`BadPassenger`).
    #[track_caller]
    pub(crate) fn look_over_passengers(&self, game: &mut Seat) {
        // The check has nothing to look over without a unit tagged for the sea or booked on a
        // ship, and no ship of a pickup (`unit/voyage_walk.rs`): no command then.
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
        // The check itself is never refused for a reason the plan should hear of.
        let _ = self.submit(game, command, &mut events, Keep::All);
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

    /// Have the movement helper walk the units booked on a ship to their boarding tiles.
    #[track_caller]
    pub(crate) fn walk_to_boarding(&self, game: &mut Seat, events: &mut Vec<Event>) {
        let command = self.check_command(Check::Boarding);
        let _ = self.submit(game, command, events, Keep::All);
    }

    /// Have the movement helper take every voyage a step on.
    #[track_caller]
    pub(crate) fn sail_voyages(&self, game: &mut Seat, events: &mut Vec<Event>) {
        let command = self.check_command(Check::Voyages);
        let _ = self.submit(game, command, events, Keep::All);
    }

    /// Have the movement helper sail and park the bridge ships.
    #[track_caller]
    pub(crate) fn keep_bridges(&self, game: &mut Seat, events: &mut Vec<Event>) {
        let command = self.check_command(Check::Bridges);
        let _ = self.submit(game, command, events, Keep::All);
    }

    fn check_command(&self, check: Check) -> Command {
        Command::CheckTasks {
            player: self.player,
            check,
            door: self.crossing,
        }
    }

    /// [`Ai::walk`] for a walk that may go through doors, where the AI leaves it to the helper to
    /// find out whether there is a way and room: those two refusals are its answers, not refused
    /// orders. They are not in the refused-order log or the events (so no soak counts them), and
    /// `retry_blocked` does not send the walk again.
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

    /// Send a command and keep its events.
    #[track_caller]
    fn send(
        &self,
        game: &mut Seat,
        command: Command,
        events: &mut Vec<Event>,
    ) -> Result<(), SendError> {
        self.submit(game, command, events, Keep::All)
    }

    /// Send a command whose refusal changes nothing in the plan: the refusal is in the refused-order
    /// log (as for [`Ai::send`]), and the next turn's plan starts from where the units really
    /// are. For a command whose success the caller needs to know, use `send`.
    #[track_caller]
    fn order(&self, game: &mut Seat, command: Command, events: &mut Vec<Event>) {
        let _ = self.submit(game, command, events, Keep::All);
    }

    /// Send a command that the game may refuse as the AI expects (it cannot know, say, that a site
    /// has no guards left): of its refusals the refused-order log keeps only those of a site or a
    /// move ([`Keep::SiteAndMove`]).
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
            // The other wizard's turn ended the game: nothing more can be ordered.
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
            // What an order of the helper's own was refused is logged under that order, below.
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
            if why.is_no_room() {
                self.blocked
                    .borrow_mut()
                    .push((at, walk_command.expect("a walking order")));
            }
        }
        refused.map_or(Ok(()), Err)
    }

    /// Why a command whose events these are did not go through: a refusal first; else an order
    /// that was taken and stopped on its first step.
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

    /// Every refusal among the events that `keep` wants goes into the refused-order log under
    /// `command`.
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
            // A standing order that stopped on a refused step is a refusal too.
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

    /// The orders the movement helper gave and the game refused or stopped
    /// (`Event::HelperOrderFailed`, after the game's own events): each is logged as the order it
    /// is, and a walk stopped for lack of room is sent again by `retry_blocked`.
    fn heed_helper_orders(&self, at: &Sender, game: &Seat, out: &[Event]) {
        let mut start = 0;
        for (i, e) in out.iter().enumerate() {
            let Event::HelperOrderFailed { player, order, why } = e else {
                continue;
            };
            // The game's own events of the order, and its refusal, which the event carries.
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

    /// Send again the walking orders the game stopped for lack of room, now that the other jobs
    /// have moved their units: the units that could move did, and a square they left has room for
    /// those that waited. Unblocked first, then the blocked, as long as one more gets through, so a
    /// column of big stacks walking one way clears from its head.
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
                    // Refused for another reason (the units have no moves left, say): over.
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

/// The line of the AI that sends a command, as the refused-order log names it.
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

    /// A line named in a save.
    fn restored(file: &str, line: u32) -> Self {
        Self {
            file: std::borrow::Cow::Owned(file.to_string()),
            line,
        }
    }
}

/// What the refused-order log keeps of a command the game refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Keep {
    /// Every refusal.
    All,
    /// For a command whose refusal the AI expects: only a refused site or move. A walk that
    /// still finds no room when sent again was logged the first time.
    SiteAndMove,
    /// Every refusal but "no way" and "no room", which the AI asks the movement helper to find
    /// out (`Ai::try_walk`).
    AllButAnswers,
}

impl Keep {
    /// Whether this refusal goes into the refused-order log.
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

/// Why a command the AI sent did not go through: the game was over already, a rule refused it
/// (the first refusal of its events), or a standing order was taken and then stopped on a refused
/// step at once (a full square, no room on the ship): the units stay where they are. The caller decides what that means for its plan: the next
/// candidate, a failure list, a wait, or [`Ai::note_failure`]; a caller that wants only yes or
/// no uses `.is_ok()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SendError {
    GameOver,
    Rejected(f4x_core::world::Rejection),
    Stopped(f4x_core::unit::movement::MoveError),
}

impl SendError {
    /// The square the units were sent to has no room for them (a full stack, no room on the
    /// ship): sending more there this turn only adds refusals.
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
        // What another wizard remembers it does not know: it weighs that with a memory just begun.
        assert_eq!(ai.minds().of(FOE), memory::Memory::default());
    }

    #[test]
    fn the_memory_is_saved_with_the_plans_and_comes_back() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut ai = Ai::new(ME);
        lost_a_battle(&mut ai, 9);
        let text = ai.to_text()?;
        // A game is loaded: a new AI for the wizard recalls the plans.
        let mut fresh = vec![Ai::new(ME)];
        Ai::recall(&[(ME, text)], &mut fresh);
        assert_eq!(battles_lost(&fresh[0].memory.get()), Some(1));
        Ok(())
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
        // Another wizard's units are not ours to order.
        let refused = Ai::new(P1).send(&mut Seat::new(&mut w, P1), go, &mut events);
        assert!(
            matches!(refused, Err(SendError::Rejected(_))),
            "{refused:?}"
        );
    }

    #[test]
    fn a_step_into_the_sea_is_refused_with_the_square_and_what_blocks_it() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        // The west island's southern shore is row 10; row 11 is sea.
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
    fn the_tasks_in_the_plans_of_an_older_save_go_into_the_army_ledger() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let units = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 1);
        let serial = PlayerView::new(&w, P0).serial_of(units[0]);
        // An older save keeps the tasks in the plans.
        let mut older = Ai::new(P0);
        older
            .old_roles
            .claim(serial, roles::Role::Meld, 1, Some(at(5, 9)))
            .expect("a free unit");
        older.old_assemblies.push(Assembly {
            target: at(5, 9),
            beside: None,
            rally: Some(at(5, 8)),
        });
        let expected = Tasks {
            roles: older.old_roles.clone(),
            assemblies: older.old_assemblies.clone(),
        };

        let mut loaded = Ai::from_text(&older.to_text()?)?;
        loaded.import_old_tasks(&mut Seat::new(&mut w, P0));
        assert!(loaded.task_events.borrow().is_empty());
        assert_eq!(*w.player_tasks(P0), expected);
        // From then on the ledger is their home: the plans no longer carry them.
        let mut next = Ai::from_text(&loaded.to_text()?)?;
        assert!(next.old_roles == roles::Registry::default() && next.old_assemblies.is_empty());
        next.import_old_tasks(&mut Seat::new(&mut w, P0));
        assert_eq!(*w.player_tasks(P0), expected);
        Ok(())
    }

    #[test]
    fn an_order_that_stops_on_its_first_step_is_an_error_with_the_reason() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let units = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 1);
        // The square next to it is full of its own units.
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

    /// A turn that waits for a battle keeps the walking orders the game stopped for lack of room, in
    /// the saved plans, and goes on with them from a load.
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

    /// Guards that came out of hiding after a fight stand on their site in the open; one the force
    /// cannot see (Invisibility) makes the step onto the site an attack on a stack, which the game
    /// names: a force that is enough fights it, one that is not reports it (task 982).
    #[test]
    #[allow(clippy::disallowed_types)] // the test builds the world, then plays through a seat (task 906)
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
            &mut Vec::new(),
        );
        let refused = ai.take_refusals();
        assert!(
            refused
                .iter()
                .any(|r| r.reason.starts_with("Site(NoSite)") && r.source.contains("assault.rs")),
            "{refused:?}"
        );
        // The stack walks onto the site all the same.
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
        // The task ends before the walk is sent again.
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
        // The rear stack is sent first and finds the square full; the head stack then moves on.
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
        // What went through is not kept to be sent again.
        let before = w.units().unit_position(rear[0]);
        ai.retry_blocked(&mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(w.units().unit_position(rear[0]), before);
    }

    #[test]
    fn a_move_with_no_moves_left_names_the_units_that_have_none() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let units = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 1);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let mut events = Vec::new();
        // Walk until the moves are spent, then ask for one more step.
        let mut y = 8;
        while w.units().unit_moves_left(units[0]) != 0 {
            y += 1;
            ai.order(
                &mut Seat::new(&mut w, P0),
                Command::MoveStack {
                    units: units.clone(),
                    to: at(5, y),
                },
                &mut events,
            );
            assert!(y < 20, "the moves never ran out");
        }
        ai.take_refusals();
        let sent = ai.send(
            &mut Seat::new(&mut w, P0),
            Command::MoveStack {
                units,
                to: at(5, y + 1),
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
        // The defenders are nobody at all.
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
        // The player knows the ground it plays on (task 953: it plans over what it has explored).
        w.reveal_map(P0);
        let units = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 1);
        let limit = w.max_tile();
        spawn(&mut w, P0, at(5, 9), 113, limit);
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        let mut events = Vec::new();
        // A full square on the way: the order is taken and stops at its step.
        let _ = ai.send(
            &mut Seat::new(&mut w, P0),
            Command::GoTo {
                units: units.clone(),
                to: at(5, 9),
            },
            &mut events,
        );
        // The other island: no walk, and the log says where the walk stopped.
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

/// One overland spell as the AI weighs it, for reports (`f4x-tools spell-values`, task 879).
#[derive(Debug, Clone)]
pub struct SpellWeight {
    pub spell: f4x_def::rules::SpellId,
    /// The AI's kind of the spell (`wizardry::Kind`), as its debug name.
    pub kind: String,
    /// Whether the wizard knows the spell.
    pub known: bool,
    /// The score the AI ranks it by: its value over its lifetime mana, times the wizard's affinity.
    pub score: f32,
    /// Its mana over its life: the cast and `upkeep_turns` of upkeep.
    pub lifetime_mana: f32,
}

/// Every overland spell as the viewer weighs it now (task 879).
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
