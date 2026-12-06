//! The scripted battle player (`docs/ai-design.md` section 6): [`order`] moves and attacks with the
//! units, [`cast`] chooses the wizard's spell once a turn and falls back on the orders. The game
//! asks for the next command through [`install`], which names [`cast::next_command`] as the
//! scripted player of every side without a brain of its own (`World::set_battle_brain`).
//!
//! Tests: in the modules.

pub mod cast;
mod lever;
pub mod order;

use f4x_core::battle::world::set_battle_ai;

/// Make this the scripted battle player of the game (behaviour the game only asks for;
/// calling again does nothing). `Ai::new`, `MonsterController` and the apps call it, so any battle the
/// AI or an auto-resolve plays has its commands.
pub fn install() {
    set_battle_ai(cast::next_command);
}

/// The seat's turn in the battle being fought: when its player is the side to play, the scripted
/// battle player's next command, sent as the seat's own player; a command the game refuses is
/// followed by a flight, so the battle ends. Nothing when it is the other side's turn.
pub(crate) fn play_side(seat: &mut f4x_master::Seat) -> Vec<f4x_core::world::Event> {
    use f4x_battle::battle::BattleCommand;
    use f4x_core::world::{Command, Event};
    let Some(command) = seat
        .battle()
        .and_then(|b| (b.player_of(b.active) == seat.player()).then(|| cast::next_command(b)))
    else {
        return Vec::new();
    };
    let command = command.unwrap_or(BattleCommand::Flee);
    let mut events = seat.send(Command::Battle(command));
    if events.iter().any(|e| matches!(e, Event::Rejected(_))) && seat.battle().is_some() {
        events.extend(seat.send(Command::Battle(BattleCommand::Flee)));
    }
    events
}
