//! The scripted strategic AI in its two versions: the live crate (`f4x-ai`, being worked on) and
//! the frozen reference (`f4x-ai-ref`, made by `scripts/fork_ai.py`). The soak plays either, or
//! both in one game, through the small surface the two share.
//!
//! Tests: none of its own, because it only picks between the two AI crates; `metrics` plays it in a test.

use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::world::{Event, World};
use f4x_master::{Controller, Game, Master, PlayerSeat, Seat, Status, Until};
use std::cell::RefCell;

/// Which copy of the AI plays a wizard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    /// `f4x-ai`, the AI under work.
    New,
    /// `f4x-ai-ref`, the frozen copy to measure against.
    Reference,
}

/// A command the game refused, as the soak's refused-order log keeps it.
pub struct Refused {
    pub turn: u32,
    pub player: PlayerId,
    pub source: String,
    pub command: String,
    pub reason: String,
}

/// What the soak needs from an AI player, whichever crate it comes from.
pub trait Contestant {
    fn player(&self) -> PlayerId;
    fn play_turn(&mut self, seat: &mut Seat) -> Vec<Event>;
    fn record_refusals(&mut self, on: bool);
    fn take_refusals(&self) -> Vec<Refused>;
    /// The AI's own state for the soak's detail lines: the tail of the player's line.
    fn describe(&self, world: &World) -> String;
    /// The diplomacy system the wizard plays and its state, for the detail lines (empty for a version
    /// without systems).
    fn diplomacy_note(&self, _world: &World, _round: u32) -> String {
        String::new()
    }
    /// The turns a situation called for a kind of spell the wizard did not know, by the kind; none
    /// for a version without the count.
    fn unmet_spell_wants(&self) -> Vec<(&'static str, u32)> {
        Vec::new()
    }
    /// The plans the AI's time limit has dropped, by kind (task 515); none for a version without it.
    fn plans_dropped(&self) -> Vec<(&'static str, u32)> {
        Vec::new()
    }
    /// Why settlers' plans have ended without a city, by reason (task 515); none for a version
    /// without it.
    fn settler_failures(&self) -> Vec<(&'static str, u32)> {
        Vec::new()
    }
    /// What the AI has in mind, as text for a save; `None` for a version that
    /// cannot write it (a reference forked before plans existed).
    fn plans(&self) -> Option<String> {
        None
    }
    /// Take back the plans a loaded game carries for this player; a version that cannot read them
    /// starts afresh.
    fn recall(&mut self, _plans: &[(PlayerId, String)]) {}
    /// Join its version's table of the game's memories ([`Memories`]), hear the events of the
    /// turns and answer proposals on another player's turn, as the live AI does; a version forked
    /// before these existed does none of them.
    fn join(&mut self, _memories: &Memories) {}
    fn notice(&mut self, _game: &Game, _events: &[Event]) {}
    fn react(&mut self, _seat: &mut Seat) -> Vec<Event> {
        Vec::new()
    }
}

/// How the host hands each AI what it reads: the AI its player's view and its seat (task 906), the
/// reference the world and a seat of its own, as it took them when it was frozen.
trait Reads {
    fn play_turn(&mut self, seat: &mut Seat) -> Vec<Event>;
    fn react(&mut self, seat: &mut Seat) -> Vec<Event>;
    fn notice(&mut self, game: &Game, events: &[Event]);
    fn diplomacy_note(&self, world: &World, round: u32) -> String;
    fn scout_targets(&self, world: &World) -> Vec<(u64, f4x_core::map::Position)>;
    #[allow(clippy::type_complexity)]
    fn landing(
        &self,
        world: &World,
    ) -> Option<(f4x_core::map::Position, f4x_core::map::Position, bool)>;
}

impl Reads for f4x_ai::Ai {
    fn play_turn(&mut self, seat: &mut Seat) -> Vec<Event> {
        f4x_ai::Ai::play_turn(self, seat)
    }
    fn react(&mut self, seat: &mut Seat) -> Vec<Event> {
        f4x_ai::Ai::react(self, seat)
    }
    fn notice(&mut self, game: &Game, events: &[Event]) {
        let view = PlayerView::new(game, self.player);
        f4x_ai::Ai::notice(self, &view, game.round(), events);
    }
    fn diplomacy_note(&self, world: &World, round: u32) -> String {
        f4x_ai::Ai::diplomacy_note(self, &PlayerView::new(world, self.player), round)
    }
    fn scout_targets(&self, world: &World) -> Vec<(u64, f4x_core::map::Position)> {
        f4x_ai::Ai::scout_targets(self, &PlayerView::new(world, self.player))
    }
    fn landing(
        &self,
        world: &World,
    ) -> Option<(f4x_core::map::Position, f4x_core::map::Position, bool)> {
        f4x_ai::Ai::landing(self, &PlayerView::new(world, self.player))
    }
}

#[cfg(feature = "reference")]
impl Reads for f4x_ai_ref::Ai {
    fn play_turn(&mut self, seat: &mut Seat) -> Vec<Event> {
        let player = seat.player();
        f4x_ai_ref::Ai::play_turn(
            self,
            &mut f4x_ai_ref::seat::Seat::new(seat.game_mut(), player),
        )
    }
    fn react(&mut self, seat: &mut Seat) -> Vec<Event> {
        let player = seat.player();
        f4x_ai_ref::Ai::react(
            self,
            &mut f4x_ai_ref::seat::Seat::new(seat.game_mut(), player),
        )
    }
    fn notice(&mut self, game: &Game, events: &[Event]) {
        f4x_ai_ref::Ai::notice(self, game, events);
    }
    fn diplomacy_note(&self, world: &World, round: u32) -> String {
        f4x_ai_ref::Ai::diplomacy_note(self, world, round)
    }
    fn scout_targets(&self, world: &World) -> Vec<(u64, f4x_core::map::Position)> {
        f4x_ai_ref::Ai::scout_targets(self, world)
    }
    fn landing(
        &self,
        world: &World,
    ) -> Option<(f4x_core::map::Position, f4x_core::map::Position, bool)> {
        f4x_ai_ref::Ai::landing(self, world)
    }
}

macro_rules! contestant {
    ($krate:ident $(, game $game:ident)? $(, memory $memory:ident $table:ident)? $(, plans $plans:ident)? $(, dropped $dropped:ident)? $(, settlers $settlers:ident)? $(, unmet $unmet:ident)?) => {
        impl Contestant for $krate::Ai {
            fn player(&self) -> PlayerId {
                self.player
            }
            fn play_turn(&mut self, seat: &mut Seat) -> Vec<Event> {
                // An AI that still takes the whole game (`game game_mut`) gets it from the seat.
                $(let seat = seat.$game();)?
                Reads::play_turn(self, seat)
            }
            fn record_refusals(&mut self, on: bool) {
                $krate::Ai::record_refusals(self, on);
            }
            fn take_refusals(&self) -> Vec<Refused> {
                $krate::Ai::take_refusals(self)
                    .into_iter()
                    .map(|r| Refused {
                        turn: r.turn,
                        player: r.player,
                        source: r.source,
                        command: r.command,
                        reason: r.reason,
                    })
                    .collect()
            }
            fn describe(&self, world: &World) -> String {
                format!(
                    ", scouts {:?}, campaign {:?}, landing {:?}",
                    Reads::scout_targets(self, world)
                        .into_iter()
                        .map(|(_, p)| (p.x, p.y))
                        .collect::<Vec<_>>(),
                    self.campaign().map(|c| (c.x, c.y)),
                    Reads::landing(self, world)
                        .map(|(t, port, f)| ((t.x, t.y), (port.x, port.y), f))
                )
            }
            $(
                fn plans_dropped(&self) -> Vec<(&'static str, u32)> {
                    self.$dropped()
                }
            )?
            $(
                fn unmet_spell_wants(&self) -> Vec<(&'static str, u32)> {
                    self.$unmet()
                }
            )?
            $(
                fn settler_failures(&self) -> Vec<(&'static str, u32)> {
                    self.$settlers()
                }
            )?
            $(
                fn join(&mut self, memories: &Memories) {
                    $krate::Ai::$memory(self, &memories.$table);
                }
            )?
            fn notice(&mut self, game: &Game, events: &[Event]) {
                Reads::notice(self, game, events);
            }
            fn react(&mut self, seat: &mut Seat) -> Vec<Event> {
                Reads::react(self, seat)
            }
            fn diplomacy_note(&self, world: &World, round: u32) -> String {
                Reads::diplomacy_note(self, world, round)
            }
            $(
                fn plans(&self) -> Option<String> {
                    self.$plans().ok()
                }
                fn recall(&mut self, plans: &[(PlayerId, String)]) {
                    $krate::Ai::recall(plans, std::slice::from_mut(self));
                }
            )?
        }
    };
}

contestant!(f4x_ai, plans to_text, dropped plans_dropped, settlers settler_failures, unmet unmet_spell_wants);
#[cfg(feature = "reference")]
contestant!(f4x_ai_ref, memory join reference, plans to_text, dropped plans_dropped, settlers settler_failures, unmet unmet_spell_wants);

/// The table of memories of a game (task 760) for the reference AI, whose AIs share theirs; the
/// live AI keeps each memory to its own player (task 906).
pub struct Memories {
    #[cfg(feature = "reference")]
    pub reference: f4x_ai_ref::Diplomats,
}

impl Memories {
    pub fn new() -> Self {
        Self {
            #[cfg(feature = "reference")]
            reference: f4x_ai_ref::Diplomats::new(),
        }
    }
}

impl Default for Memories {
    fn default() -> Self {
        Self::new()
    }
}

/// The reference AI is not built in: say how to get it, rather than play something else.
#[cfg(not(feature = "reference"))]
fn without_reference() -> ! {
    panic!(
        "the reference AI is not built in; run this through `python3 scripts/ai_battle.py` \
         (or build f4x-tools with `--features reference`)"
    )
}

/// A player of the given version.
pub fn make(version: Version, player: PlayerId) -> Box<dyn Contestant> {
    match version {
        Version::New => Box::new(f4x_ai::Ai::new(player)),
        #[cfg(feature = "reference")]
        Version::Reference => Box::new(f4x_ai_ref::Ai::new(player)),
        #[cfg(not(feature = "reference"))]
        Version::Reference => without_reference(),
    }
}

/// The players of the races, each played by its own AI of one version, as the wizards are
/// (task 908), and the roaming monsters, played by the `MonsterController` of the same version.
/// A game keeps one of these for as long as it runs.
pub struct Neutrals {
    ais: Vec<Box<dyn Contestant>>,
    version: Version,
}

impl Neutrals {
    /// An AI of `version` for each race player of `game`.
    pub fn new(version: Version, game: &Game) -> Self {
        let ais = game
            .player_ids()
            .into_iter()
            // The monsters' player is played by the AI of the current version like the others; the
            // reference version plays it with its own controller (`MonsterTurns`).
            .filter(|&p| {
                game.race_of_player(p).is_some()
                    || (p == f4x_core::player::MONSTERS && version == Version::New)
            })
            .map(|p| make(version, p))
            .collect();
        Self { ais, version }
    }

    /// Keep the commands the game refuses, as the wizards' AIs do.
    pub fn record_refusals(&mut self, on: bool) {
        for ai in &mut self.ais {
            ai.record_refusals(on);
        }
    }

    /// The refused commands since the last call.
    pub fn take_refusals(&self) -> Vec<Refused> {
        self.ais.iter().flat_map(|ai| ai.take_refusals()).collect()
    }

    /// What the race players have in mind, as text for a save.
    pub fn plans(&self) -> Vec<(PlayerId, String)> {
        self.ais
            .iter()
            .filter_map(|ai| Some((ai.player(), ai.plans()?)))
            .collect()
    }

    /// Give the race players the plans a loaded game carries.
    pub fn recall(&mut self, plans: &[(PlayerId, String)]) {
        for ai in &mut self.ais {
            ai.recall(plans);
        }
    }

    /// The race players join the game's table of memories.
    pub fn share(&mut self, memories: &Memories) {
        for ai in &mut self.ais {
            ai.join(memories);
        }
    }
}

thread_local! {
    /// Whose turn this thread is playing: the seed, the turn and the player, for a panic's report.
    static PLAYING: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Where this thread is in a game, as `seed S turn T player P`; empty outside a turn.
pub fn playing() -> String {
    PLAYING.with(|p| p.borrow().clone())
}

/// A contestant at its seat: it plays when the master calls. A wizard's events are kept apart
/// from the master's (the soak reports each contestant's turn on its own), and its time is its
/// own; a race player's time is the neutrals'.
struct ContestantSeat<'a> {
    contestant: &'a mut dyn Contestant,
    /// The wizards' turns; `None` for a race player.
    turns: Option<&'a RefCell<PlayerTurns>>,
    times: &'a RefCell<RoundTimes>,
}

impl Controller for ContestantSeat<'_> {
    fn play(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        let started = std::time::Instant::now();
        PLAYING.with(|p| {
            *p.borrow_mut() = format!(
                "seed {} turn {} player {}",
                seat.game_mut().seed(),
                seat.round(),
                self.contestant.player().0
            );
        });
        let played = self.contestant.play_turn(seat);
        let took = started.elapsed();
        match self.turns {
            Some(turns) => {
                let player = self.contestant.player();
                self.times.borrow_mut().players.push((player, took));
                turns.borrow_mut().push((player, played));
            }
            None => {
                self.times.borrow_mut().neutrals += took;
                events.extend(played);
            }
        }
        Status::Done
    }

    fn react(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        events.extend(self.contestant.react(seat));
        Status::Done
    }

    fn plans(&self) -> Vec<(PlayerId, String)> {
        let player = self.contestant.player();
        self.contestant
            .plans()
            .map(|p| (player, p))
            .into_iter()
            .collect()
    }

    fn notice(&mut self, game: &Game, events: &[Event]) {
        self.contestant.notice(game, events);
    }
}

/// The monsters' turn, played by the `MonsterController` of the race players' version (which also
/// installs its battle AI) and timed as theirs. The current version plays them as any player.
struct MonsterTurns<'a>(&'a RefCell<RoundTimes>, Version);

impl Controller for MonsterTurns<'_> {
    #[cfg_attr(not(feature = "reference"), allow(unused_variables))]
    fn play(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        let started = std::time::Instant::now();
        let status = match self.1 {
            // The current version plays the monsters through a seat of its own (`Neutrals`).
            Version::New => Status::Done,
            #[cfg(feature = "reference")]
            Version::Reference => f4x_ai_ref::MonsterController.play(seat, events),
            #[cfg(not(feature = "reference"))]
            Version::Reference => without_reference(),
        };
        self.0.borrow_mut().neutrals += started.elapsed();
        status
    }
}

/// The rest of the current round is played by the master: each contestant in its turn, the
/// players without a wizard in theirs, then the round ends and the next one begins. Returns
/// the events of each contestant's turn, in order, and then those of the other players' turns and
/// the round boundaries. A wizard without a contestant takes no turn. Also returns the time each
/// seat took.
/// The events of each contestant's turn, in seat order.
pub type PlayerTurns = Vec<(PlayerId, Vec<Event>)>;

/// Where the time of one round went (the soak's `--every` line adds these up).
#[derive(Debug, Default, Clone)]
pub struct RoundTimes {
    /// Each contestant's own turn (its AI step and its battles).
    pub players: Vec<(PlayerId, std::time::Duration)>,
    /// The turns of the players without a wizard.
    pub neutrals: std::time::Duration,
    /// The whole round, `run` to `run`.
    pub total: std::time::Duration,
}

impl RoundTimes {
    /// What no seat played: the turn changes, the other players' turn ends, the master itself.
    pub fn rest(&self) -> std::time::Duration {
        let seats: std::time::Duration = self
            .players
            .iter()
            .map(|(_, d)| *d)
            .sum::<std::time::Duration>()
            + self.neutrals;
        self.total.saturating_sub(seats)
    }
}

/// [`play_round`] with the time each seat took.
pub fn play_round_timed(
    game: &mut Game,
    players: &mut [Box<dyn Contestant>],
    neutrals: &mut Neutrals,
) -> (PlayerTurns, Vec<Event>, RoundTimes) {
    let turns = RefCell::new(Vec::new());
    let times = RefCell::new(RoundTimes::default());
    let started = std::time::Instant::now();
    let mut seats: Vec<PlayerSeat> = Vec::new();
    for p in players.iter_mut() {
        let player = p.player();
        seats.push(PlayerSeat::new(
            player,
            Box::new(ContestantSeat {
                contestant: p.as_mut(),
                turns: Some(&turns),
                times: &times,
            }),
        ));
    }
    for ai in &mut neutrals.ais {
        let player = ai.player();
        seats.push(PlayerSeat::new(
            player,
            Box::new(ContestantSeat {
                contestant: ai.as_mut(),
                turns: None,
                times: &times,
            }),
        ));
    }
    if neutrals.version != Version::New && game.turn_players().contains(&f4x_core::player::MONSTERS)
    {
        seats.push(PlayerSeat::new(
            f4x_core::player::MONSTERS,
            Box::new(MonsterTurns(&times, neutrals.version)),
        ));
    }
    let rest = Master::new(seats).run(game, Until::Rounds(1)).events;
    let mut times = times.into_inner();
    times.total = started.elapsed();
    (turns.into_inner(), rest, times)
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_core::diplomacy::{DiplomacyCommand, ProposalKind};
    use f4x_core::player::view::PlayerView;
    use f4x_core::world::Command;
    use f4x_newgame::setup::{new_game, NewGame};

    /// The trait's defaults do nothing: a contestant that lost its `react` or `notice` would play on
    /// without a word, leaving every proposal made to it to lapse.
    #[test]
    fn the_live_ai_answers_a_proposal_made_to_its_player() {
        let spec = NewGame {
            seed: 3,
            all_ai: true,
            ..NewGame::default()
        };
        let mut game =
            Game::from(new_game(f4x_def::testdir::shipped(), &spec).expect("a new game"));
        let (asker, asked) = (PlayerId(0), PlayerId(1));
        game.make_contact(asker, asked);
        game.command(Command::Diplomacy(DiplomacyCommand::Propose {
            from: asker,
            to: asked,
            kind: ProposalKind::Pact,
        }));
        assert!(!PlayerView::new(&game, asked).proposals_to_me().is_empty());
        let mut ai = make(Version::New, asked);
        ai.react(&mut Seat::new(&mut game, asked));
        assert!(PlayerView::new(&game, asked).proposals_to_me().is_empty());
    }
}
