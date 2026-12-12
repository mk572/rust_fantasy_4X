//! Class 3 of `docs/f4x-client-test-design.md`: the client asks for what the rules allow, and tells the
//! player what they refused. Every order the menu offers is given on a spread of squares: the click does
//! something or says something, never nothing; and a refusal that the core sends comes out as a line the player
//! can read.

use f4x_core::map::Position;
use f4x_core::world::{Command, Event, Rejection};
use f4x_def::testdir::{evenly, par_map, sample};

use crate::order_menu::Choice;
use crate::view::{App, HUMAN};

use super::support::app;

/// A game with the human's first stack selected and the moves spent (nothing walks, so nothing needs a window).
fn with_selection(whole_stack: bool) -> Option<App> {
    let mut app = app();
    let first = *app.game.units().player_units(HUMAN).first()?;
    let at = app.game.units().unit_position(first)?;
    app.select_at(at);
    if !whole_stack {
        app.selection = vec![first];
    }
    for u in app.game.units().player_units(HUMAN) {
        app.game
            .scenario_set_moves_left(u, f4x_def::half_int::HalfInt::ZERO);
    }
    Some(app)
}

fn squares(app: &App) -> Vec<Position> {
    let Some(map) = app.game.map() else {
        return Vec::new();
    };
    let plane = app.plane;
    (0..map.height())
        .flat_map(|y| (0..map.width()).map(move |x| Position { plane, x, y }))
        .collect()
}

/// What a click on `pos` did: whether the player is told anything or anything is ordered.
fn click_changes_something(whole_stack: bool, choice: Choice, pos: Position) -> Option<bool> {
    let mut app = with_selection(whole_stack)?;
    app.choose_order(choice);
    let (log, selection) = (app.log.len(), app.selection.clone());
    let told: Vec<bool> = selection.iter().map(|&u| app.unit_told(u)).collect();
    let asked = app.order_target.is_some();
    if !asked {
        // The order needed no square (patrol, cancel): the choice itself did the work.
        return None;
    }
    let consumed = app.order_target_click(pos);
    assert!(consumed, "{choice:?}: the square picked was not taken");
    let told_after: Vec<bool> = app.selection.iter().map(|&u| app.unit_told(u)).collect();
    Some(
        app.log.len() != log
            || !app.modals.is_empty()
            || app.selection != selection
            || told_after != told
            || app.order_target.is_some()
            || selection.iter().any(|&u| app.game.unit_has_order(u)),
    )
}

#[test]
fn an_order_given_on_a_square_is_carried_out_or_refused_aloud() {
    for whole in [false, true] {
        let Some(base) = with_selection(whole) else {
            panic!("the human has no stack");
        };
        let choices = base.order_choices();
        assert!(choices.contains(&Choice::GoTo) && choices.contains(&Choice::Patrol));
        let all = squares(&base);
        let picked = evenly(&all, sample(all.len(), 6));
        let cases: Vec<(Choice, Position)> = choices
            .iter()
            .flat_map(|&c| picked.iter().map(move |&p| (c, p)))
            .collect();
        let results = par_map(&cases, |&(c, p)| {
            (c, p, click_changes_something(whole, c, p))
        });
        let silent: Vec<String> = results
            .into_iter()
            .filter(|(_, _, r)| *r == Some(false))
            .map(|(c, p, _)| format!("{c:?} at {p:?} (whole stack: {whole})"))
            .collect();
        assert!(
            silent.is_empty(),
            "{} orders that did nothing and said nothing:\n{}",
            silent.len(),
            silent.join("\n")
        );
    }
}

#[test]
fn a_refusal_of_a_command_reaches_the_player_as_a_line_of_words() {
    let mut app = app();
    let rival = app
        .game
        .player_ids()
        .into_iter()
        .find(|&p| p != HUMAN && app.game.is_wizard(p))
        .expect("a rival");
    // The human orders the rival's farmers: the rules refuse, and say why.
    let events = app
        .game
        .apply(HUMAN, Command::BalanceFarmers { player: rival });
    let why = events
        .iter()
        .find_map(|e| match e {
            Event::Rejected(why) => Some(*why),
            _ => None,
        })
        .expect("the rules refused");
    assert_eq!(why, Rejection::NotYourCommand);
    let before = app.log.len();
    app.note(events);
    assert_eq!(app.log.len(), before + 1, "one line for one refusal");
    let line = app.log.last().cloned().unwrap_or_default();
    assert_eq!(line, app.texts.get(why.key(), &crate::text::Args::new()));
    assert!(
        !line.is_empty() && line != why.key() && !line.contains('{'),
        "{line:?}"
    );
}

#[test]
fn every_refusal_without_a_cause_to_name_reads_in_words() {
    let mut app = app();
    for why in [
        Rejection::GameOver,
        Rejection::NoSuchPlayer,
        Rejection::NotYourCommand,
        Rejection::SetupOnly,
        Rejection::NotYourTurn,
    ] {
        let before = app.log.len();
        app.note(vec![Event::Rejected(why)]);
        let line = app.log.last().cloned().unwrap_or_default();
        assert_eq!(app.log.len(), before + 1, "{why:?}");
        assert!(
            !line.is_empty() && line != why.key() && !line.contains('{'),
            "{why:?}: {line:?}"
        );
    }
}
