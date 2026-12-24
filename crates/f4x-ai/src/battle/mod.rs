//! The scripted battle player (`docs/ai-design.md` 9).

pub mod cast;
mod lever;
pub mod order;

pub fn brain() -> Box<dyn f4x_master::BattleBrain> {
    Box::new(Scripted)
}

pub struct Scripted;

impl f4x_master::BattleBrain for Scripted {
    fn command(
        &mut self,
        battle: &f4x_battle::battle::Battle,
    ) -> Option<f4x_battle::battle::BattleCommand> {
        cast::next_command(battle)
    }
}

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
