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

    fn plain_command(
        &mut self,
        battle: &f4x_battle::battle::Battle,
    ) -> Option<f4x_battle::battle::BattleCommand> {
        Some(order::next_command(battle))
    }
}

pub fn play_side(seat: &mut f4x_master::Seat) -> Vec<f4x_core::world::Event> {
    use f4x_battle::battle::BattleCommand;
    use f4x_core::world::{Command, Event};
    let refused = |events: &[Event]| events.iter().any(|e| matches!(e, Event::Rejected(_)));
    let plain = seat.spells_given_up();
    let Some(command) = seat.battle().and_then(|b| {
        (b.player_of(b.active) == seat.player()).then(|| {
            if plain {
                Some(order::next_command(b))
            } else {
                cast::next_command(b)
            }
        })
    }) else {
        return Vec::new();
    };
    let command = command.unwrap_or(BattleCommand::Flee);
    let spell = command.is_spell();
    let mut events = seat.send(Command::Battle(command));
    if spell && refused(&events) && seat.give_up_spells() {
        if let Some(command) = seat.battle().map(order::next_command) {
            events = seat.send(Command::Battle(command));
        }
    }
    if refused(&events) && seat.battle().is_some() {
        events.extend(seat.send(Command::Battle(BattleCommand::Flee)));
    }
    events
}
