//! The turn order: the steps that advance the game. A step is not a command; it is recorded and
//! ends the undo history.

use f4x_core::player::{PlayerId, MONSTERS};
use f4x_core::world::rng::GameRng;
use f4x_core::world::{Event, Rejection, World};
use serde::{Deserialize, Serialize};

use super::end::{judge, GameOver};
use super::Game;
use crate::Phase;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Step {
    StartRound,
    StartTurn(PlayerId),
    EndTurn(PlayerId),
    EndRound,
    PlayRound,
}

pub fn turn_order(player: PlayerId) -> (bool, u8) {
    (player == MONSTERS, player.0)
}

pub fn turn_players(world: &World) -> Vec<PlayerId> {
    let mut players = world.player_ids();
    if world.player(MONSTERS).is_some() {
        players.push(MONSTERS);
    }
    players.sort_by_key(|&p| turn_order(p));
    players
}

impl Game {
    pub fn phase(&self) -> Option<Phase> {
        self.state.phase
    }

    pub fn turn(&self) -> Option<PlayerId> {
        match self.state.phase {
            Some(Phase::Acting(player) | Phase::TurnEnd(player)) => Some(player),
            _ => None,
        }
    }

    pub(crate) fn set_phase(&mut self, phase: Phase) {
        self.state.phase = Some(phase);
    }

    pub fn turn_players(&self) -> &[PlayerId] {
        &self.state.players
    }

    pub fn takes_turn(&self, player: PlayerId) -> bool {
        self.world.player(player).is_some_and(|p| !p.is_defeated())
            && !self.world.is_dormant(player)
    }

    pub fn start_round(&mut self) -> Vec<Event> {
        self.take(Step::StartRound)
    }

    pub fn start_player_turn(&mut self, player: PlayerId) -> Vec<Event> {
        self.take(Step::StartTurn(player))
    }

    pub fn end_player_turn(&mut self, player: PlayerId) -> Vec<Event> {
        self.take(Step::EndTurn(player))
    }

    pub fn end_round(&mut self) -> Vec<Event> {
        self.take(Step::EndRound)
    }

    pub fn play_round(&mut self) -> Vec<Event> {
        self.take(Step::PlayRound)
    }

    pub(super) fn take(&mut self, step: Step) -> Vec<Event> {
        if self.state.game_over.is_some() {
            return vec![Event::Rejected(Rejection::GameOver)];
        }
        if let Step::StartTurn(player) | Step::EndTurn(player) = step {
            if self.world.player(player).is_none() {
                return vec![Event::Rejected(Rejection::NoSuchPlayer)];
            }
        }
        self.record_step(step);
        self.forget_history();
        self.state.phase = None;
        self.state.reactions.clear();
        self.state.attacks.clear();
        let players = match step {
            Step::PlayRound => self.turn_players().to_vec(),
            _ => Vec::new(),
        };
        let (rng, over) = (&mut self.state.rng, &mut self.state.game_over);
        let mut events = self.world.advance(|world| match step {
            Step::StartRound => open_round(world, rng),
            Step::StartTurn(player) => world.start_player_turn(player, rng),
            Step::EndTurn(player) => world.end_player_turn(player, rng),
            Step::EndRound => world.end_round(rng),
            Step::PlayRound => whole_round(world, rng, &players, over),
        });
        self.open_reactions(&events);
        events.extend(self.check_end());
        self.post(&events, &[]);
        events
    }
}

/// The round number moves on here and nowhere else.
fn open_round(world: &mut World, rng: &mut GameRng) -> Vec<Event> {
    world.advance_round();
    world.start_round(rng)
}

fn whole_round(
    world: &mut World,
    rng: &mut GameRng,
    players: &[PlayerId],
    over: &mut Option<GameOver>,
) -> Vec<Event> {
    let mut events = Vec::new();
    for &p in players {
        if !world.is_dormant(p) {
            events.extend(world.end_player_turn(p, rng));
        }
    }
    events.extend(world.end_round(rng));
    events.extend(judge(world, over));
    events.extend(open_round(world, rng));
    for &p in players {
        if !world.is_dormant(p) {
            events.extend(world.start_player_turn(p, rng));
        }
    }
    events
}
