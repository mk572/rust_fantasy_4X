//! Whether the game is over, and who won (`docs/game-flow.md` 14).

use f4x_core::player::{PlayerId, MONSTERS};
use f4x_core::world::endgame::EndKind;
use f4x_core::world::{Event, World};
use serde::{Deserialize, Serialize};

use super::Game;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct GameOver {
    pub winner: PlayerId,
    pub kind: EndKind,
    pub turn: u32,
}

/// Of two conditions met at once the first counts: every human fallen, Spell of Mastery, one wizard left.
fn verdict(world: &World) -> Option<(PlayerId, EndKind)> {
    let defeated = |p: PlayerId| world.player(p).is_some_and(|pl| pl.is_defeated());
    let beaten_by = |p: PlayerId| world.player(p).and_then(|pl| pl.defeated_by());
    let humans = world.humans();
    if !humans.is_empty() && humans.iter().all(|&h| defeated(h)) {
        let victors = || humans.iter().filter_map(|&h| beaten_by(h));
        let winner = victors().find(|&v| !defeated(v)).or(victors().next());
        return Some((winner.unwrap_or(MONSTERS), EndKind::Conquest));
    }
    if let Some(caster) = world.mastered_by() {
        return Some((caster, EndKind::SpellOfMastery));
    }
    let fallen = world
        .player_ids()
        .into_iter()
        .find(|&p| world.is_wizard(p) && defeated(p))?;
    match world.living_wizards().as_slice() {
        [last] => Some((*last, EndKind::Conquest)),
        [] => Some((beaten_by(fallen).unwrap_or(MONSTERS), EndKind::Conquest)),
        _ => None,
    }
}

pub(super) fn judge(world: &World, over: &mut Option<GameOver>) -> Option<Event> {
    let round = world.round();
    if over.is_some() {
        return None;
    }
    let (winner, kind) = verdict(world)?;
    *over = Some(GameOver {
        winner,
        kind,
        turn: round,
    });
    Some(Event::GameOver {
        winner,
        kind,
        turn: round,
    })
}

impl Game {
    pub fn game_over(&self) -> Option<GameOver> {
        self.state.game_over
    }

    pub fn check_end(&mut self) -> Vec<Event> {
        let event = judge(&self.world, &mut self.state.game_over);
        if event.is_some() {
            self.forget_history();
        }
        event.into_iter().collect()
    }
}
