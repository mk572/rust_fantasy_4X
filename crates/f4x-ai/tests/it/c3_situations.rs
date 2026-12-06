//! Class 3 (`docs/f4x-ai-test-design.md`), the situations made on purpose: worlds that the games of the
//! cut do not reach (a land crowded with cities, a stack at the enemy's door, no gold or no mana, a
//! rival across the planes, a strait). Both wizards are computer players; every round is played
//! through the master as a host plays it, and after each one core's checker finds nothing wrong.
//! A panic fails the test.

use crate::testworld::{at, game, spawn, COAST_CITY, ENEMY_CITY, INLAND_CITY, P0, P1};
use f4x_ai::{computer_ais, play_round};
use f4x_core::check::world_problems;
use f4x_core::world::World;
use f4x_def::testdir::sample;
use f4x_master::Game;

/// The units the situations spawn: by their number in the content (the paladins of the high men,
/// the first of a race's units spawned in `testworld`'s own tests).
const PALADINS: u16 = 113;

/// Play the rounds of `game` and look at the world after each: no panic, no problem.
fn play_and_check(name: &str, mut game: Game) {
    let mut ais = computer_ais(&game);
    assert!(!ais.is_empty(), "{name}: no computer player");
    let first = game.round();
    for _ in 0..sample(40, 12) {
        if game.game_over().is_some() {
            break;
        }
        play_round(&mut game, &mut ais);
        let problems = world_problems(&game);
        assert!(
            problems.is_empty(),
            "{name}: after round {}: {problems:?}",
            game.round()
        );
    }
    assert!(
        game.round() > first || game.game_over().is_some(),
        "{name}: no round was played"
    );
}

/// A game on the two islands, then `set_up` on its world.
fn made(city0: (u32, u32), set_up: impl FnOnce(&mut World)) -> Game {
    let mut g = game(city0, 8 /* high_men */);
    set_up(g.world_mut());
    g
}

#[test]
fn the_plain_two_island_world() {
    play_and_check("plain", made(COAST_CITY, |_| {}));
    play_and_check("inland", made(INLAND_CITY, |_| {}));
}

#[test]
fn a_rival_on_the_other_plane() {
    play_and_check("across", crate::testworld::game_rival_across(COAST_CITY, 8));
}

#[test]
fn a_strait_of_one_square() {
    play_and_check("strait", crate::testworld::game_with_strait(COAST_CITY, 8));
}

#[test]
fn a_land_crowded_with_cities() {
    let mut g = game(COAST_CITY, 8);
    crate::testworld::fill_west(&mut g);
    play_and_check("crowded", g);
}

#[test]
fn a_stack_at_the_enemy_door() {
    play_and_check(
        "door",
        made(COAST_CITY, |w| {
            spawn(w, P0, at(ENEMY_CITY.0 - 1, ENEMY_CITY.1), PALADINS, 9);
            spawn(w, P1, at(ENEMY_CITY.0, ENEMY_CITY.1), PALADINS, 9);
            spawn(w, P1, at(COAST_CITY.0 + 1, COAST_CITY.1), PALADINS, 9);
        }),
    );
}

#[test]
fn no_mana_and_no_gold() {
    play_and_check(
        "poor",
        made(COAST_CITY, |w| {
            crate::testworld::set_mana(w, 0).expect("a treasury");
            for p in [P0, P1] {
                w.treasury_mut(p).expect("a treasury").gold =
                    f4x_def::half_int::HalfInt::from_int(0);
            }
        }),
    );
}

#[test]
fn an_army_and_nothing_else() {
    play_and_check(
        "army",
        made(INLAND_CITY, |w| {
            spawn(w, P0, at(INLAND_CITY.0 + 1, INLAND_CITY.1), PALADINS, 30);
        }),
    );
}
