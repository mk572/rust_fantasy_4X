//! A random policy and the scripted battle AI.

use f4x_ai::battle::order as ai;
use f4x_core::battle::{Battle, BattleCommand};
use rand::Rng;

fn class(c: &BattleCommand) -> usize {
    match c {
        BattleCommand::Move { .. } => 0,
        BattleCommand::Attack { .. } => 1,
        BattleCommand::Shoot { .. } => 2,
        BattleCommand::AttackWall { .. } | BattleCommand::ShootWall { .. } => 3,
        BattleCommand::Cast { .. }
        | BattleCommand::UnitCast { .. }
        | BattleCommand::SummonDemon { .. } => 4,
        BattleCommand::Done { .. }
        | BattleCommand::MoveVortex { .. }
        | BattleCommand::Merge { .. }
        | BattleCommand::Surface { .. } => 5,
        BattleCommand::EndTurn => 6,
        BattleCommand::Flee => 7,
    }
}

pub fn random_command<R: Rng>(actions: &[BattleCommand], rng: &mut R) -> BattleCommand {
    let mut present = [false; 8];
    for c in actions {
        present[class(c)] = true;
    }
    let kinds: Vec<usize> = (0..8)
        .filter(|&k| present[k] && (k != 7 || rng.gen_bool(0.01)))
        .collect();
    let kind = kinds
        .get(rng.gen_range(0..kinds.len().max(1)))
        .copied()
        .unwrap_or(6);
    let of_kind: Vec<&BattleCommand> = actions.iter().filter(|c| class(c) == kind).collect();
    of_kind
        .get(rng.gen_range(0..of_kind.len().max(1)))
        .map_or(BattleCommand::EndTurn, |c| (*c).clone())
}

pub fn scripted_command(battle: &Battle) -> BattleCommand {
    ai::next_command(battle)
}
