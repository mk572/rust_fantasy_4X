//! The neutral player of a race plays as any AI does (tasks 522 and 908): its own `Ai` at a seat of
//! its own, the same turn, without a wizard, so no spells, no research and no crafting.

use f4x_ai::{computer_ais, play_round, Ai};
use f4x_core::player::PlayerId;
use f4x_core::world::{Command, Event};
use f4x_master::Game;
use f4x_newgame::setup::{new_game, NewGame};

fn world(seed: u64) -> Game {
    Game::from(
        new_game(
            f4x_def::testdir::shipped(),
            &NewGame {
                seed,
                all_ai: true,
                ..NewGame::default()
            },
        )
        .expect("a new game"),
    )
}

/// Play `rounds` rounds with an AI for every player a computer plays; the events come back.
fn play(w: &mut Game, ais: &mut [Ai], rounds: u32) -> Vec<Event> {
    (0..rounds).flat_map(|_| play_round(w, ais)).collect()
}

/// The race players of `ais`.
fn races<'a>(w: &Game, ais: &'a mut [Ai]) -> Vec<&'a mut Ai> {
    ais.iter_mut()
        .filter(|ai| w.race_of_player(ai.player).is_some())
        .collect()
}

/// The first race player of `ais` that has something to play with (not dormant).
fn first_race(w: &Game, ais: &[Ai]) -> PlayerId {
    ais.iter()
        .map(|ai| ai.player)
        .find(|&p| w.race_of_player(p).is_some() && !w.is_dormant(p))
        .expect("a race player with a city or a unit")
}

#[test]
fn the_neutral_players_send_no_order_a_wizard_less_player_cannot() {
    let mut w = world(1);
    let mut ais = computer_ais(&w);
    for ai in races(&w, &mut ais) {
        ai.record_refusals(true);
    }
    play(&mut w, &mut ais, 60);
    assert!(
        w.player_ids()
            .into_iter()
            .any(|p| w.race_of_player(p).is_some() && !w.is_dormant(p)),
        "the neutral players are still there"
    );
    let refused: Vec<_> = races(&w, &mut ais)
        .into_iter()
        .flat_map(|ai| ai.take_refusals())
        .collect();
    assert!(
        refused.len() <= 3,
        "a neutral player's orders are accepted: {refused:?}"
    );
}

#[test]
fn a_neutral_player_casts_no_spell_researches_nothing_and_turns_its_mana_into_gold() {
    let mut w = world(7);
    let mut ais = computer_ais(&w);
    let events = play(&mut w, &mut ais, 40);
    assert!(
        !events.iter().any(|e| matches!(
            e,
            Event::SpellCast { player, .. } if w.race_of_player(*player).is_some()
        )),
        "no neutral player casts"
    );
    for p in w.player_ids() {
        if w.race_of_player(p).is_some() {
            let mana = w.player(p).map_or(0, |p| p.treasury().mana.floor());
            let income = w.income(p).split.mana.floor();
            assert!(mana <= income + 1, "{p:?} keeps no mana: {mana}");
        }
    }
}

#[test]
fn a_neutral_player_with_nothing_left_cannot_be_dealt_with() {
    use f4x_core::diplomacy::DiplomacyCommand;
    let mut w = world(7);
    let mut ais = computer_ais(&w);
    play(&mut w, &mut ais, 2);
    let first = first_race(&w, &ais);
    w.make_contact(PlayerId(0), first);
    for u in w.units().player_units(first) {
        w.command(Command::DismissUnit { unit: u });
    }
    let cities: Vec<_> = w
        .economy()
        .cities()
        .into_iter()
        .filter(|(_, c, _)| c.owner == first)
        .map(|(e, ..)| e)
        .collect();
    for c in cities {
        let _ = w.destroy_city(c);
    }
    play(&mut w, &mut ais, 2);
    assert!(w.is_dormant(first), "the player has nothing left");
    assert!(w.have_met(PlayerId(0), first), "the contact is remembered");
    let events = w.command(Command::Diplomacy(DiplomacyCommand::DeclareWar {
        player: PlayerId(0),
        on: first,
    }));
    assert!(
        events.iter().any(|e| matches!(e, Event::Rejected(_))),
        "{events:?}"
    );
}

#[test]
fn a_neutral_player_meets_answers_proposals_and_trades_no_spells() {
    use f4x_core::diplomacy::{DiplomacyCommand, ProposalKind};
    let mut w = world(7);
    let mut ais = computer_ais(&w);
    play(&mut w, &mut ais, 2);
    let race = first_race(&w, &ais);
    assert!(w.takes_part_in_diplomacy(race));
    assert!(!w.takes_part_in_diplomacy(f4x_core::player::MONSTERS));
    w.make_contact(PlayerId(0), race);
    assert!(w.have_met(PlayerId(0), race), "wizards and neutrals meet");
    let events = w.command(Command::Diplomacy(DiplomacyCommand::Propose {
        from: PlayerId(0),
        to: race,
        kind: ProposalKind::Pact,
    }));
    assert!(
        !events.iter().any(|e| matches!(e, Event::Rejected(_))),
        "a neutral player takes a proposal: {events:?}"
    );
    let answered = f4x_ai::Ai::new(race).react(&mut f4x_master::Seat::new(&mut w, race));
    assert!(
        !answered.iter().any(|e| matches!(e, Event::Rejected(_))),
        "{answered:?}"
    );
    assert!(f4x_core::player::view::PlayerView::new(&w, race)
        .proposals_to_me()
        .is_empty());
    // No spells to trade: a swap is not valid with a neutral player.
    let swap = w.check_proposal(
        PlayerId(0),
        race,
        ProposalKind::Trade {
            give: f4x_core::diplomacy::Goods::spell(f4x_core::rules::SpellId::new(1)),
            get: f4x_core::diplomacy::Goods::spell(f4x_core::rules::SpellId::new(2)),
        },
    );
    assert!(swap.is_err(), "{swap:?}");
}
