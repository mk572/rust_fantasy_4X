//! A wizard's personality and objective, after the original's
//! `Init_Magic_Personalities_Objectives` (`INITGAME.c`). The weights are in `realms.ron` and `retorts.ron`.

use f4x_core::rules::{Id, Realm, Rules};
use f4x_core::wizard::magic::Retort;
use f4x_core::wizard::objective::{Objective, Personality};
use f4x_core::world::rng::GameRng;
use f4x_core::world::World;
use f4x_def::rules::temperament::Temperament;

/// The first of the realms with the most books.
fn primary_realm(books: impl Fn(Realm) -> i32) -> Realm {
    let mut primary = Realm::Nature;
    for &realm in f4x_core::rules::BOOK_REALMS {
        if books(realm) > books(primary) {
            primary = realm;
        }
    }
    primary
}

fn influences(
    rules: &Rules,
    books: impl Fn(Realm) -> i32,
    retorts: impl IntoIterator<Item = Retort>,
) -> Vec<&Temperament> {
    let primary = primary_realm(books);
    let realm = rules.realms.try_get(Id::from(primary));
    let retorts = retorts.into_iter().filter_map(|r| rules.retorts.try_get(r));
    realm
        .map(|r| &r.temperament)
        .into_iter()
        .chain(retorts.map(|r| &r.temperament))
        .collect()
}

pub fn personality_weights(
    rules: &Rules,
    books: impl Fn(Realm) -> i32,
    retorts: impl IntoIterator<Item = Retort>,
) -> Vec<(Personality, i32)> {
    let from = influences(rules, books, retorts);
    Personality::all()
        .map(|kind| {
            let drawn = from.iter().flat_map(|t| &t.personality);
            let weight = drawn.filter(|(k, _)| *k == kind).map(|(_, w)| w).sum();
            let never = from.iter().any(|t| t.never.contains(&kind));
            (kind, if never { 0 } else { weight })
        })
        .collect()
}

pub fn objective_weights(
    rules: &Rules,
    books: impl Fn(Realm) -> i32,
    retorts: impl IntoIterator<Item = Retort>,
) -> Vec<(Objective, i32)> {
    let from = influences(rules, books, retorts);
    Objective::all()
        .map(|kind| {
            let drawn = from.iter().flat_map(|t| &t.objective);
            (
                kind,
                drawn.filter(|(k, _)| *k == kind).map(|(_, w)| w).sum(),
            )
        })
        .collect()
}

/// The kind a roll of 1 to the sum of the weights lands on; the first for less, the last for more.
pub fn pick<T: Copy>(weights: &[(T, i32)], roll: i32) -> Option<T> {
    let mut left = roll;
    for &(kind, weight) in weights {
        left -= weight;
        if left <= 0 {
            return Some(kind);
        }
    }
    weights.last().map(|&(kind, _)| kind)
}

fn roll<T: Copy>(weights: &[(T, i32)], rng: &mut GameRng) -> Option<T> {
    let total: i32 = weights.iter().map(|(_, w)| w).sum();
    let roll = if total > 0 {
        rng.roll(total as u32) as i32
    } else {
        0
    };
    pick(weights, roll)
}

pub fn assign_temperaments(world: &mut World, rng: &mut GameRng) {
    for id in world.player_ids() {
        if world.human() == Some(id) {
            continue;
        }
        let Some(sheet) = world.wizard(id) else {
            continue;
        };
        let rules = &world.content().rules;
        let personality = personality_weights(
            rules,
            |r| sheet.books_in(r),
            sheet.retorts().iter().copied(),
        );
        let objective = objective_weights(
            rules,
            |r| sheet.books_in(r),
            sheet.retorts().iter().copied(),
        );
        let personality = roll(&personality, rng);
        let objective = roll(&objective, rng);
        if let Some(mut w) = world.wizard_mut(id) {
            w.put(personality);
            w.put(objective);
        }
    }
}
