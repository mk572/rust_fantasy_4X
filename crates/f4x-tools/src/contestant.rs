//! The live AI (`f4x-ai`) and the frozen reference (`f4x-ai-ref`, `scripts/fork_ai.py`) behind one
//! surface for the soak.

use f4x_battle::battle::{Battle, BattleCommand};
use f4x_core::player::view::PlayerView;
use f4x_core::player::PlayerId;
use f4x_core::world::{Event, World};
use f4x_master::{BattleBrain, Controller, Game, Master, PlayerSeat, Seat, Status, Until};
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
    fn diplomacy_note(&self, _world: &World) -> String {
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
    fn notice(&mut self, _game: &Game, _events: &[Event]) {}
    fn react(&mut self, _seat: &mut Seat) -> Vec<Event> {
        Vec::new()
    }
}

trait Reads {
    fn play_turn(&mut self, seat: &mut Seat) -> Vec<Event>;
    fn react(&mut self, seat: &mut Seat) -> Vec<Event>;
    fn notice(&mut self, game: &Game, events: &[Event]);
    fn diplomacy_note(&self, world: &World) -> String;
    fn scout_targets(&self, world: &World) -> Vec<(u64, f4x_core::map::Position)>;
    #[allow(clippy::type_complexity)]
    fn landing(
        &self,
        world: &World,
    ) -> Option<(f4x_core::map::Position, f4x_core::map::Position, bool)>;
}

/// A fork of the live AI has its surface. When the live one changes, the reference gets an `impl` of its own.
macro_rules! reads {
    ($krate:ident) => {
        impl Reads for $krate::Ai {
            fn play_turn(&mut self, seat: &mut Seat) -> Vec<Event> {
                $krate::Ai::play_turn(self, seat)
            }
            fn react(&mut self, seat: &mut Seat) -> Vec<Event> {
                $krate::Ai::react(self, seat)
            }
            fn notice(&mut self, game: &Game, events: &[Event]) {
                let view = PlayerView::new(game, self.player);
                $krate::Ai::notice(self, &view, events);
            }
            fn diplomacy_note(&self, world: &World) -> String {
                $krate::Ai::diplomacy_note(self, &PlayerView::new(world, self.player))
            }
            fn scout_targets(&self, world: &World) -> Vec<(u64, f4x_core::map::Position)> {
                $krate::Ai::scout_targets(self, &PlayerView::new(world, self.player))
            }
            fn landing(
                &self,
                world: &World,
            ) -> Option<(f4x_core::map::Position, f4x_core::map::Position, bool)> {
                $krate::Ai::landing(self, &PlayerView::new(world, self.player))
            }
        }
    };
}

reads!(f4x_ai);
#[cfg(feature = "reference")]
reads!(f4x_ai_ref);

macro_rules! contestant {
    ($krate:ident $(, game $game:ident)? $(, plans $plans:ident)? $(, dropped $dropped:ident)? $(, settlers $settlers:ident)? $(, unmet $unmet:ident)?) => {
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
            fn notice(&mut self, game: &Game, events: &[Event]) {
                Reads::notice(self, game, events);
            }
            fn react(&mut self, seat: &mut Seat) -> Vec<Event> {
                Reads::react(self, seat)
            }
            fn diplomacy_note(&self, world: &World) -> String {
                Reads::diplomacy_note(self, world)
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
contestant!(f4x_ai_ref, plans to_text, dropped plans_dropped, settlers settler_failures, unmet unmet_spell_wants);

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

/// Fights every battle, each side with the battle AI of its player's version.
struct Brains {
    live: Box<dyn BattleBrain>,
    reference: Option<Box<dyn BattleBrain>>,
    versions: Vec<Version>,
    neutrals: Version,
}

impl Brains {
    fn of(&mut self, battle: &Battle) -> &mut dyn BattleBrain {
        let player = usize::from(battle.player_of(battle.active).0);
        let version = self.versions.get(player).copied();
        match (version.unwrap_or(self.neutrals), &mut self.reference) {
            (Version::Reference, Some(reference)) => reference.as_mut(),
            _ => self.live.as_mut(),
        }
    }
}

impl BattleBrain for Brains {
    fn command(&mut self, battle: &Battle) -> Option<BattleCommand> {
        self.of(battle).command(battle)
    }

    fn plain_command(&mut self, battle: &Battle) -> Option<BattleCommand> {
        self.of(battle).plain_command(battle)
    }
}

pub fn brains(versions: &[Version], neutrals: Version) -> Box<dyn BattleBrain> {
    #[cfg(feature = "reference")]
    let reference = Some(f4x_ai_ref::battle::brain());
    #[cfg(not(feature = "reference"))]
    let reference = None;
    Box::new(Brains {
        live: f4x_ai::battle::brain(),
        reference,
        versions: versions.to_vec(),
        neutrals,
    })
}

pub struct Neutrals {
    ais: Vec<Box<dyn Contestant>>,
}

impl Neutrals {
    pub fn new(version: Version, game: &Game) -> Self {
        // Not `player_ids`, which leaves the monsters out.
        let ais = game
            .turn_players()
            .iter()
            .copied()
            .filter(|&p| game.race_of_player(p).is_some() || p == f4x_core::player::MONSTERS)
            .map(|p| make(version, p))
            .collect();
        Self { ais }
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
                seat.view().round(),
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
