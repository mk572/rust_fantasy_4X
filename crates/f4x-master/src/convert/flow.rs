//! The place in the round as an old save names it: by seat number, one seat shared by all players
//! without a wizard.

use f4x_core::player::{PlayerId, MONSTERS};
use f4x_core::world::save::PlayerSave;
use serde::Deserialize;

use crate::{turn_order, Phase};

#[derive(Deserialize)]
#[serde(rename = "State")]
struct OldState {
    phase: OldPhase,
}

#[derive(Deserialize)]
#[serde(rename = "Phase")]
enum OldPhase {
    RoundStart,
    TurnStart(usize),
    Acting(usize),
    TurnEnd(usize),
    RoundEnd,
    Over,
}

/// A save made during the shared seat's turns goes on in the monsters' turn, so no turn starts twice.
pub(super) fn phase(flow: &str, players: &[PlayerSave]) -> Option<Phase> {
    let state: OldState = ron::from_str(flow).ok()?;
    let ids = |neutral: bool| {
        let mut ids: Vec<PlayerId> = players
            .iter()
            .filter(|p| p.neutral == neutral && p.id != MONSTERS.0)
            .map(|p| PlayerId(p.id))
            .collect();
        ids.sort_by_key(|&p| turn_order(p));
        ids
    };
    let wizards = ids(false);
    let shared = wizards.len();
    let wizard = |seat: usize| wizards.get(seat).copied();
    Some(match state.phase {
        OldPhase::RoundStart => Phase::RoundStart,
        OldPhase::TurnStart(seat) if seat == shared => {
            Phase::TurnStart(ids(true).first().copied().unwrap_or(MONSTERS))
        }
        OldPhase::TurnStart(seat) => Phase::TurnStart(wizard(seat)?),
        OldPhase::Acting(seat) if seat == shared => Phase::Acting(MONSTERS),
        OldPhase::Acting(seat) => Phase::Acting(wizard(seat)?),
        OldPhase::TurnEnd(seat) if seat == shared => Phase::TurnEnd(MONSTERS),
        OldPhase::TurnEnd(seat) => Phase::TurnEnd(wizard(seat)?),
        OldPhase::RoundEnd => Phase::RoundEnd,
        OldPhase::Over => Phase::Over,
    })
}
