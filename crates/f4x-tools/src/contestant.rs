//! The live AI (`f4x-ai`) and the frozen reference (`f4x-ai-ref`, `scripts/fork_ai.py`) behind one
//! surface for the soak.

use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::world::{Event, World};
use f4x_master::{Controller, Game, Master, PlayerSeat, Seat, Status, Until};
use std::cell::RefCell;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Version {
    New,
    Reference,
}

pub struct Refused {
    pub turn: u32,
    pub player: PlayerId,
    pub source: String,
    pub command: String,
    pub reason: String,
}

pub trait Contestant {
    fn player(&self) -> PlayerId;
    fn play_turn(&mut self, seat: &mut Seat) -> Vec<Event>;
    fn record_refusals(&mut self, on: bool);
    fn take_refusals(&self) -> Vec<Refused>;
    fn describe(&self, world: &World) -> String;
    fn diplomacy_note(&self, _world: &World, _round: u32) -> String {
        String::new()
    }
    fn unmet_spell_wants(&self) -> Vec<(&'static str, u32)> {
        Vec::new()
    }
    fn plans_dropped(&self) -> Vec<(&'static str, u32)> {
        Vec::new()
    }
    fn settler_failures(&self) -> Vec<(&'static str, u32)> {
        Vec::new()
    }
    fn plans(&self) -> Option<String> {
        None
    }
    fn recall(&mut self, _plans: &[(PlayerId, String)]) {}
    fn join(&mut self, _memories: &Memories) {}
    fn notice(&mut self, _game: &Game, _events: &[Event]) {}
    fn react(&mut self, _seat: &mut Seat) -> Vec<Event> {
        Vec::new()
    }
}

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

#[cfg(not(feature = "reference"))]
#[expect(
    clippy::panic,
    reason = "the tool was built without what it was asked to run"
)]
fn without_reference() -> ! {
    panic!(
        "the reference AI is not built in; run this through `python3 scripts/ai_battle.py` \
         (or build f4x-tools with `--features reference`)"
    )
}

pub fn make(version: Version, player: PlayerId) -> Box<dyn Contestant> {
    match version {
        Version::New => Box::new(f4x_ai::Ai::new(player)),
        #[cfg(feature = "reference")]
        Version::Reference => Box::new(f4x_ai_ref::Ai::new(player)),
        #[cfg(not(feature = "reference"))]
        Version::Reference => without_reference(),
    }
}

pub struct Neutrals {
    ais: Vec<Box<dyn Contestant>>,
    version: Version,
}

impl Neutrals {
    pub fn new(version: Version, game: &Game) -> Self {
        let ais = game
            .player_ids()
            .into_iter()
            .filter(|&p| {
                game.race_of_player(p).is_some()
                    || (p == f4x_core::player::MONSTERS && version == Version::New)
            })
            .map(|p| make(version, p))
            .collect();
        Self { ais, version }
    }

    pub fn record_refusals(&mut self, on: bool) {
        for ai in &mut self.ais {
            ai.record_refusals(on);
        }
    }

    pub fn take_refusals(&self) -> Vec<Refused> {
        self.ais.iter().flat_map(|ai| ai.take_refusals()).collect()
    }

    pub fn plans(&self) -> Vec<(PlayerId, String)> {
        self.ais
            .iter()
            .filter_map(|ai| Some((ai.player(), ai.plans()?)))
            .collect()
    }

    pub fn recall(&mut self, plans: &[(PlayerId, String)]) {
        for ai in &mut self.ais {
            ai.recall(plans);
        }
    }

    pub fn share(&mut self, memories: &Memories) {
        for ai in &mut self.ais {
            ai.join(memories);
        }
    }
}

thread_local! {
    static PLAYING: RefCell<String> = const { RefCell::new(String::new()) };
}

pub fn playing() -> String {
    PLAYING.with(|p| p.borrow().clone())
}

struct ContestantSeat<'a> {
    contestant: &'a mut dyn Contestant,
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

struct MonsterTurns<'a>(&'a RefCell<RoundTimes>, Version);

impl Controller for MonsterTurns<'_> {
    #[cfg_attr(not(feature = "reference"), allow(unused_variables))]
    fn play(&mut self, seat: &mut Seat, events: &mut Vec<Event>) -> Status {
        let started = std::time::Instant::now();
        let status = match self.1 {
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

pub type PlayerTurns = Vec<(PlayerId, Vec<Event>)>;

#[derive(Debug, Default, Clone)]
pub struct RoundTimes {
    pub players: Vec<(PlayerId, std::time::Duration)>,
    pub neutrals: std::time::Duration,
    pub total: std::time::Duration,
}

impl RoundTimes {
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
