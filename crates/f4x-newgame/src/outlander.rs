//! The Outlanders of a new game (`WizardSettings::outlanders`): wizards with no book or realm
//! spell and the retort the content names.

use f4x_core::player::PlayerId;
use f4x_core::wizard::magic::{MagicError, Retort};
use f4x_core::world::rng::GameRng;
use f4x_core::world::World;
use f4x_def::settings::score_option::OutlanderOdds;

pub fn make_outlanders(
    world: &mut World,
    human: Option<PlayerId>,
    rng: &mut GameRng,
) -> Result<(), MagicError> {
    let Some(retort) = world.content().rules.config.wizard.outlander else {
        return Ok(());
    };
    let ask = world.settings().wizards.outlanders;
    if ask.human > 0 {
        if let Some(h) = human {
            world.make_outlander(h, &[], &[], rng)?;
        }
    }
    let excluded: Vec<Retort> = world
        .content()
        .rules
        .retorts
        .get(retort)
        .excludes
        .iter()
        .map(|&n| Retort::new(n))
        .collect();
    let computers: Vec<PlayerId> = world
        .player_ids()
        .into_iter()
        .filter(|&p| Some(p) != human && world.wizard(p).is_some())
        .collect();
    let mut made = match world.option_rules().outlander_odds {
        Some(odds) => by_odds(world, &odds, &computers, &excluded, rng)?,
        None => Vec::new(),
    };
    let mut eligible: Vec<PlayerId> = computers
        .iter()
        .copied()
        .filter(|p| !made.contains(p))
        .filter(|&p| {
            world
                .wizard(p)
                .is_some_and(|w| !w.retorts().iter().any(|r| excluded.contains(r)))
        })
        .collect();
    for _ in made.len()..usize::from(ask.ai).min(computers.len()) {
        if eligible.is_empty() {
            let Some(&last) = computers.iter().rev().find(|p| !made.contains(*p)) else {
                break;
            };
            world.make_outlander(last, &excluded, &[], rng)?;
            made.push(last);
        } else {
            let i = rng.roll(eligible.len() as u32) as usize - 1;
            let chosen = eligible.remove(i);
            world.make_outlander(chosen, &[], &[], rng)?;
            made.push(chosen);
        }
    }
    Ok(())
}

fn by_odds(
    world: &mut World,
    odds: &OutlanderOdds,
    computers: &[PlayerId],
    excluded: &[Retort],
    rng: &mut GameRng,
) -> Result<Vec<PlayerId>, MagicError> {
    let mut made = Vec::new();
    for &player in computers {
        let mut held = world
            .wizard(player)
            .ok_or(MagicError::UnknownPlayer)?
            .retorts();
        if made.is_empty() && computers.last() == Some(&player) {
            held.retain(|r| !excluded.contains(r));
            let room = odds.retorts_up_to.saturating_sub(held.len());
            let fills = odds.fills.iter().copied().filter(|r| !held.contains(r));
            let more: Vec<Retort> = fills.take(room).collect();
            world.make_outlander(player, excluded, &more, rng)?;
            made.push(player);
            continue;
        }
        if held.iter().any(|r| excluded.contains(r)) {
            continue;
        }
        let retorts = &world.content().rules.retorts;
        let sum: u32 = held.iter().map(|&r| retorts.get(r).outlander_odds).sum();
        if sum >= odds.least && sum >= rng.roll(odds.die) - 1 {
            world.make_outlander(player, &[], &[], rng)?;
            made.push(player);
        }
    }
    Ok(made)
}
