//! The Outlanders of a new game (`WizardSettings::outlanders`; Warlord's Wizard of Oz and Among
//! Us): wizards made over to have no book and no spell of a realm, with the retort the content
//! names (`WizardRules::outlander`).
//!
//! The human wizard is one when the setting says so, and keeps every retort it was made with.
//! Of the computer wizards, the setting's number are Outlanders: chosen at random among those that
//! hold none of the retorts the Outlander's retort `excludes` (a wizard whose power is its books);
//! if too few are left, the last wizards are made over and lose those retorts.
//!
//! Tests: below, and `tests/it/`.

use f4x_core::player::PlayerId;
use f4x_core::wizard::magic::Retort;
use f4x_core::world::rng::GameRng;
use f4x_core::world::World;

/// Make the wizards the settings name Outlanders. Nothing changes, and `rng` is not touched, when
/// the content has no Outlander or the settings ask for none.
pub fn make_outlanders(world: &mut World, human: Option<PlayerId>, rng: &mut GameRng) {
    let Some(retort) = world.content().rules.config.wizard.outlander else {
        return;
    };
    let ask = world.settings().wizards.outlanders;
    if ask.human > 0 {
        if let Some(h) = human {
            // The error cannot happen: the wizard exists, and the content named a retort.
            let _ = world.make_outlander(h, &[], rng);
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
    let mut eligible: Vec<PlayerId> = computers
        .iter()
        .copied()
        .filter(|&p| {
            world
                .wizard(p)
                .is_some_and(|w| !w.retorts().iter().any(|r| excluded.contains(r)))
        })
        .collect();
    let mut made = Vec::new();
    for _ in 0..ask.ai.min(computers.len() as u8) {
        if eligible.is_empty() {
            // The last computer wizard not yet made over, without what an Outlander cannot have.
            let Some(&last) = computers.iter().rev().find(|p| !made.contains(*p)) else {
                break;
            };
            let _ = world.make_outlander(last, &excluded, rng);
            made.push(last);
        } else {
            let i = rng.roll(eligible.len() as u32) as usize - 1;
            let chosen = eligible.remove(i);
            let _ = world.make_outlander(chosen, &[], rng);
            made.push(chosen);
        }
    }
}
