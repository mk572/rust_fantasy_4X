//! Class 9 (`docs/f4x-ai-test-design.md`): whole-game capabilities. The scripted AI plays real
//! content for dozens of rounds and must be able to do a thing at all: each test asserts only that
//! it happens within a bound read from the game, never how well. Slow, so ignored by default: run
//! them with `cargo test -p f4x-ai --test it c9_ -- --ignored` when the AI changes.

use f4x_ai::{computer_ais, play_round};
use f4x_core::player::PlayerId;
use f4x_core::world::endgame::EndKind;
use f4x_def::map::Position;
use f4x_def::testdir::shipped;
use f4x_master::Game;
use f4x_newgame::setup::{new_game, NewGame};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const P0: PlayerId = PlayerId(0);

fn game(seed: u64) -> Result<Game, Box<dyn std::error::Error>> {
    Ok(Game::from(new_game(
        shipped(),
        &NewGame {
            seed,
            all_ai: true,
            ..NewGame::default()
        },
    )?))
}

fn play(game: &mut Game, rounds: u32) {
    let mut ais = computer_ais(game);
    for _ in 0..rounds {
        if game.game_over().is_some() {
            break;
        }
        play_round(game, &mut ais);
    }
}

/// Where `player`'s first city stands.
fn capital(game: &Game, player: PlayerId) -> Option<Position> {
    game.economy()
        .cities()
        .iter()
        .find(|(_, c, _)| c.owner == player)
        .map(|&(_, _, at)| at)
}

#[test]
#[ignore = "plays whole games; run with --ignored when the AI changes"]
fn scouts_find_far_more_of_the_map_than_the_garrison_walks() -> TestResult {
    let mut w = game(1)?;
    let at_start = w.explored_squares(P0);
    play(&mut w, 60);
    let seen = w.explored_squares(P0);
    assert!(
        seen > 2 * at_start,
        "explored {seen} squares in 60 rounds, {at_start} at the start"
    );
    Ok(())
}

#[test]
#[ignore = "plays whole games; run with --ignored when the AI changes"]
fn a_wizard_that_knows_the_spell_of_mastery_casts_it_and_wins() -> TestResult {
    let mut w = game(1)?;
    let mastery = w
        .content()
        .rules
        .spells
        .id_numbered(213 /* spell_of_mastery */)
        .ok_or("spell_of_mastery is shipped")?;
    let mut wizard = w.wizard_mut(P0).ok_or("player 0 is a wizard")?;
    wizard
        .get_mut::<f4x_core::wizard::sheet::KnownSpells>()
        .known
        .insert(mastery);
    wizard.get_mut::<f4x_core::wizard::sheet::Skill>().points = 5000;
    w.treasury_mut(P0).ok_or("player 0 has a treasury")?.mana =
        f4x_def::half_int::HalfInt::from_int(20_000);
    play(&mut w, 80);
    let over = w.game_over().ok_or("the game ended")?;
    assert_eq!(over.winner, P0);
    assert_eq!(over.kind, EndKind::SpellOfMastery);
    Ok(())
}

#[test]
#[ignore = "plays whole games; run with --ignored when the AI changes"]
fn a_wizard_that_knows_earth_lore_casts_it_and_sees_far_more() -> TestResult {
    let explored_after = |lore: bool| -> Result<_, Box<dyn std::error::Error>> {
        let mut w = game(1)?;
        if lore {
            let spell = w
                .content()
                .rules
                .spells
                .id_numbered(10 /* earth_lore */)
                .ok_or("earth_lore is shipped")?;
            let mut wizard = w.wizard_mut(P0).ok_or("player 0 is a wizard")?;
            wizard
                .get_mut::<f4x_core::wizard::sheet::KnownSpells>()
                .known
                .insert(spell);
            wizard.get_mut::<f4x_core::wizard::sheet::Skill>().points = 400;
            w.treasury_mut(P0).ok_or("player 0 has a treasury")?.mana =
                f4x_def::half_int::HalfInt::from_int(2000);
        }
        play(&mut w, 6);
        Ok(w.explored_squares(P0))
    };
    let (with, without) = (explored_after(true)?, explored_after(false)?);
    let effects = &shipped().rules.config.spell_effects;
    let window = (effects.earth_lore_width * effects.earth_lore_height) as usize;
    assert!(
        with > without + window / 2,
        "Earth Lore showed {with} squares against {without} without it; its window is {window}"
    );
    Ok(())
}

#[test]
#[ignore = "plays whole games; run with --ignored when the AI changes"]
fn a_wizard_alone_on_an_island_builds_a_ship_and_finds_the_world() -> TestResult {
    // Of the first ten games, the one whose first wizard starts on the smallest land of its own
    // (no other wizard's city on it; a neutral town may be).
    let home_land = |w: &Game, home: Position| {
        let land = w.landmass_of(home);
        let alone = w.economy().cities().iter().all(|&(_, ref c, at)| {
            c.owner == P0
                || !w.is_wizard(c.owner)
                || at.plane != home.plane
                || w.landmass_of(at) != land
        });
        let size = w
            .landmasses(home.plane)
            .iter()
            .filter(|&&m| m == land)
            .count();
        alone.then_some(size)
    };
    let (_, mut w, home) = (1..=10)
        .filter_map(|seed| {
            let w = game(seed).ok()?;
            let home = capital(&w, P0)?;
            Some((home_land(&w, home)?, w, home))
        })
        .min_by_key(|(size, _, _)| *size)
        .ok_or("a game puts the first wizard on land of its own")?;
    let land = w.landmass_of(home);
    let marks = w.landmasses(home.plane);
    let width = w.map().ok_or("a map")?.plane(home.plane).width();
    // Has a unit of player 0 stood on land of another landmass of its plane?
    let landed = |w: &Game| {
        w.units_of(P0).iter().any(|u| {
            u.pos.plane == home.plane
                && marks
                    .get((u.pos.y * width + u.pos.x) as usize)
                    .is_some_and(|&mass| mass != 0 && mass != land)
        })
    };
    let mut ais = computer_ais(&w);
    let mut round = 0;
    while round < 110 && !landed(&w) && w.game_over().is_none() {
        play_round(&mut w, &mut ais);
        round += 1;
    }
    assert!(
        landed(&w),
        "no unit of player 0 left its island in {round} rounds"
    );
    Ok(())
}
