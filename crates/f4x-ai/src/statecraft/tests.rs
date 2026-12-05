use super::*;
use crate::testworld::levers;
use crate::testworld::{at, game, spawn, COAST_CITY, P0, P1};
use f4x_core::rules::Realm;
use f4x_core::wizard::magic::Retort;
use f4x_core::world::Event;
use f4x_def::half_int::HalfInt;
use f4x_master::Game;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Give a wizard its books, retorts and start spells.
fn wizard(
    w: &mut Game,
    p: PlayerId,
    books: &[(Realm, u8)],
    retorts: &[Retort],
    spells: Option<&[f4x_def::rules::SpellId]>,
) {
    w.init_wizard(p, books, retorts, spells)
        .expect("init_wizard succeeds");
}

fn found(w: &mut Game, owner: PlayerId, x: u32, y: u32) {
    let race = w.content().rules.races.id_numbered(8);
    let events = w.command(Command::FoundCity {
        owner,
        pos: at(x, y),
        name: format!("City{x}x{y}"),
        race,
        population: 5,
    });
    assert!(
        !events.iter().any(|e| matches!(e, Event::Rejected(_))),
        "{events:?}"
    );
}

/// The west wizard (P0) holds four cities and an army of ten on the west island; the east
/// wizard (P1) holds one city there and one on the east island and no army. They have met and
/// P0 has seen the nearer city of P1. It is turn 100.
fn lopsided() -> Result<Game, Box<dyn std::error::Error>> {
    lopsided_at(Some(WEST_RIVAL))
}

/// Where the east wizard has a city on the west island.
const WEST_RIVAL: (u32, u32) = (3, 8);

/// [`lopsided`], with the east wizard's city on the west island at `rival` or without one.
fn lopsided_at(rival: Option<(u32, u32)>) -> Result<Game, Box<dyn std::error::Error>> {
    let mut w = game(COAST_CITY, 8 /* high_men */);
    for (x, y) in [(6, 3), (10, 10)] {
        found(&mut w, P0, x, y);
    }
    if let Some((x, y)) = rival {
        found(&mut w, P1, x, y);
    }
    for p in [P0, P1] {
        wizard(&mut w, p, &[(Realm::Life, 3)], &[], None);
    }
    spawn(
        &mut w,
        P0,
        at(COAST_CITY.0, COAST_CITY.1),
        95, /* high_elf_spearmen */
        8,
    );
    w.make_contact(P0, P1);
    if let Some((x, y)) = rival {
        w.explore(P0, at(x, y), HalfInt::from_raw(3));
    }
    w.set_round(100);
    Ok(w)
}

#[test]
fn the_factors_ease_a_treaty_a_little_and_a_broken_one_is_remembered() -> TestResult {
    let mut w = lopsided()?;
    let mut ai = Ai::new(P0);
    let plain = affinity(&PlayerView::new(&w, P0), &ai.minds(), P0, P1);
    // The same race is a bonus (both are high men), a Charismatic retort another.
    wizard(
        &mut w,
        P1,
        &[(Realm::Life, 3)],
        &[Retort::new(16) /* charismatic */],
        None,
    );
    let charismatic = affinity(&PlayerView::new(&w, P0), &ai.minds(), P0, P1);
    assert_eq!(charismatic, plain + levers().diplomacy.charismatic);
    // Life against Death do not get on.
    wizard(&mut w, P1, &[(Realm::Death, 3)], &[], None);
    assert!(affinity(&PlayerView::new(&w, P0), &ai.minds(), P0, P1) < plain);
    wizard(&mut w, P1, &[(Realm::Life, 3)], &[], None);
    // A treaty the other broke with it counts against it.
    w.command(Command::Diplomacy(DiplomacyCommand::Propose {
        from: P0,
        to: P1,
        kind: ProposalKind::Pact,
    }));
    w.command(Command::Diplomacy(DiplomacyCommand::Answer {
        player: P1,
        from: P0,
        accept: true,
    }));
    assert_eq!(w.treaty(P0, P1), Treaty::Pact);
    let before = affinity(&PlayerView::new(&w, P0), &ai.minds(), P0, P1);
    let events = w.command(Command::Diplomacy(DiplomacyCommand::BreakTreaty {
        player: P1,
        with: P0,
    }));
    ai.notice(&PlayerView::new(&w, P0), w.round(), &events);
    assert_eq!(
        affinity(&PlayerView::new(&w, P0), &ai.minds(), P0, P1),
        before - levers().diplomacy.broken_memory
    );
    Ok(())
}

#[test]
fn no_trade_arms_an_enemy() -> TestResult {
    let mut w = lopsided()?;
    wizard(&mut w, P0, &[(Realm::Life, 5)], &[], None);
    // At war with it: nothing is traded.
    w.command(Command::Diplomacy(DiplomacyCommand::DeclareWar {
        player: P0,
        on: P1,
    }));
    assert!(crate::trade::offer(&PlayerView::new(&w, P0), &Ai::new(P0).minds(), P0, P1).is_none());
    assert!(arms_enemy(&PlayerView::new(&w, P0), P0, P1));
    Ok(())
}

#[test]
fn neutral_races_take_part_too() -> TestResult {
    // A neutral race player far weaker than the wizard is a target like a wizard would be: it is in the
    // scene, and its enemy value reaches the mark for a war.
    let mut w = lopsided_at(None)?;
    let race = w.content().rules.races.id_numbered(3).ok_or("a race")?;
    let neutral = f4x_core::player::race_player::race_player_id(race);
    w.add_race_player(race);
    found(&mut w, neutral, WEST_RIVAL.0, WEST_RIVAL.1);
    w.make_contact(P0, neutral);
    w.explore(P0, at(WEST_RIVAL.0, WEST_RIVAL.1), HalfInt::from_raw(3));
    let ai = Ai::new(P0);
    let scene = crate::statecraft::Scene::new(&PlayerView::new(&w, P0));
    assert!(scene.others.contains(&neutral), "the race is not met");
    let reach = crate::statecraft::can_attack(&PlayerView::new(&w, P0), P0, &scene, neutral);
    assert!(reach, "no army can get there");
    let value = crate::diplo_b_stance::values(
        &PlayerView::new(&w, P0),
        P0,
        neutral,
        &scene,
        &ai.memory.get(),
        reach,
        w.round(),
    )
    .enemy;
    assert!(value >= levers().diplomacy_b.declare, "{value}");
    Ok(())
}

/// A wizard's military counts what its cities make, not their number, and is the same whatever
/// the observer has explored: one city of the east wizard weighs more when it is larger, seen or
/// not (tasks 873, 880). The strength is that of the round's start: a city founded since counts
/// from the next round.
#[test]
fn a_larger_city_adds_more_to_a_wizards_military_seen_or_not() {
    let power_with = |figures: u32, seen: bool| {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let race = w.content().rules.races.id_numbered(8 /* high_men */);
        let at_rival = at(WEST_RIVAL.0, WEST_RIVAL.1);
        // Met first: the Astrologer shows only the players met.
        w.make_contact(P0, P1);
        let before = Scene::new(&PlayerView::new(&w, P0)).power(P1);
        w.scenario_found_city(P1, at_rival, "Rival", race, figures);
        if seen {
            w.explore(P0, at_rival, HalfInt::from_raw(3));
        }
        assert_eq!(
            Scene::new(&PlayerView::new(&w, P0)).power(P1),
            before,
            "founded within the round"
        );
        let next = w.round() + 1;
        w.set_round(next);
        Scene::new(&PlayerView::new(&w, P0)).power(P1)
    };
    let (small, large) = (power_with(2, true), power_with(8, true));
    assert_eq!(small.cities, large.cities, "as many cities");
    assert_eq!(small.army, large.army, "the same army");
    assert!(large.military > small.military, "{small:?} {large:?}");
    assert!(large.score() > small.score(), "{small:?} {large:?}");
    assert_eq!(power_with(8, false), large, "unseen");
}

/// The strength of a player with this military and these turns to the Spell of Mastery.
fn power(military: i32, mastery_turns: Option<u32>) -> Power {
    Power {
        military,
        army: military,
        cities: 1,
        mastery_turns,
    }
}

/// The leader is far ahead on either measure: in military by `leader_margin`, or nearer the
/// Spell of Mastery by `mastery_margin` once within `mastery_near` turns of it (task 880).
#[test]
fn the_leader_is_far_ahead_in_military_or_near_the_spell_of_mastery() {
    let k = levers().diplomacy;
    let near = k.mastery_near;
    // Turns a next best needs to be far behind `near`, and to be close to it.
    let far = near * k.mastery_margin as u32 / 100 + 1;
    let close = near + 1;
    let strong = 10 * k.leader_margin;
    let level = [power(1000, None), power(1000, None)];
    let with = |a: Power, b: Power| [(a, P0), (b, P1)];
    assert_eq!(
        military_leader(&with(level[0], level[1]), &k),
        None,
        "level"
    );
    assert_eq!(
        military_leader(&with(power(strong, None), power(1000, None)), &k),
        Some(P0),
        "far ahead in military"
    );
    assert_eq!(
        mastery_leader(&with(power(1000, Some(near)), power(1000, Some(far))), &k),
        Some(P0),
        "far nearer Mastery"
    );
    assert_eq!(
        mastery_leader(&with(power(1000, Some(near)), power(1000, Some(close))), &k),
        None,
        "as near as the next"
    );
    assert_eq!(
        mastery_leader(&with(power(1000, Some(near + 1)), power(1000, None)), &k),
        None,
        "not near enough yet"
    );
    assert_eq!(
        mastery_leader(&with(power(1000, Some(near)), power(1000, None)), &k),
        Some(P0),
        "the only one on its way"
    );
}
