//! The scripted battle player (`docs/ai-design.md` section 6): [`order`] moves and attacks with the
//! units, [`cast`] chooses the wizard's spell once a turn and falls back on the orders. The game
//! asks for the next command through [`brain`], which the host gives its `Game` for the sides
//! nobody sits for (`Game::set_battle_brain`); a seat plays its own side with [`play_side`].
//!
//! Tests: in the modules.

pub mod cast;
mod lever;
pub mod order;

/// The scripted battle player as a brain for a game ([`f4x_master::Game::set_battle_brain`]): the
/// host names it for the battles nobody sits for (a human's auto-resolve, a seat that sends
/// nothing).
pub fn brain() -> Box<dyn f4x_master::BattleBrain> {
    Box::new(Scripted)
}

/// [`brain`]: [`cast::next_command`] for whichever side is to play.
pub struct Scripted;

impl f4x_master::BattleBrain for Scripted {
    fn command(
        &mut self,
        battle: &f4x_battle::battle::Battle,
    ) -> Option<f4x_battle::battle::BattleCommand> {
        cast::next_command(battle)
    }
}

/// The seat's turn in the battle being fought: when its player is the side to play, the scripted
/// battle player's next command, sent as the seat's own player; a command the game refuses is
/// followed by a flight, so the battle ends. Nothing when it is the other side's turn.
pub fn play_side(seat: &mut f4x_master::Seat) -> Vec<f4x_core::world::Event> {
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
