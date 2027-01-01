//! Class 4 of `docs/f4x-client-test-design.md`: the client shows only what the player knows.

use crate::gfx::{headless, Draw};
use crate::input::Input;
use crate::view::App;

use super::support::{app, frame, take_another_seat, OPENERS};

fn secrets(app: &App) -> Vec<(String, String)> {
    let mut found = Vec::new();
    let rivals: Vec<_> = app
        .game
        .player_ids()
        .into_iter()
        .filter(|&p| p != app.me && app.game.is_wizard(p))
        .collect();
    for &rival in &rivals {
        if let Some(name) = app.player_name(rival) {
            found.push((format!("the wizard {name}"), name));
        }
    }
    let cities = app.game.economy().cities();
    for (city, c, _) in cities {
        if rivals.contains(&c.owner) {
            found.push(("a rival's city".to_string(), app.city_name(city)));
        }
    }
    found.retain(|(_, n)| n.chars().count() > 3);
    found
}

fn texts(draws: &[Draw]) -> Vec<String> {
    draws
        .iter()
        .filter_map(|d| match d {
            Draw::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn everything_shown(app: &mut App) -> Vec<(String, String)> {
    let mut shown = Vec::new();
    for t in texts(&frame(app, &Input::default())) {
        shown.push(("the map".to_string(), t));
    }
    for o in OPENERS {
        let mut fresh = fork(app);
        (o.open)(&mut fresh);
        for round in 0..2 {
            for t in texts(&frame(&mut fresh, &Input::default())) {
                shown.push((format!("{} (frame {round})", o.name), t));
            }
        }
    }
    shown
}

fn fork(from: &mut App) -> App {
    let dir = f4x_def::testdir::TestDir::new("client-know");
    let file = dir.join("fork.save");
    from.save_to(&file);
    let mut app = super::support::app();
    app.load_from(&file).expect("the fork loads");
    headless::take_draws();
    app
}

const FIXTURES: [&str; 7] = [
    "wizard pick",
    "astrologer",
    "diplomacy list",
    "fizzle",
    "enemy city",
    "unit list",
    "upkeep",
];

#[test]
fn a_game_with_no_contact_names_no_rival_and_no_rival_city_anywhere() {
    names_no_stranger(&mut app());
}

#[test]
fn a_player_in_another_seat_is_told_of_no_stranger_either() {
    let mut app = app();
    take_another_seat(&mut app);
    names_no_stranger(&mut app);
}

fn names_no_stranger(app: &mut App) {
    let rivals = secrets(app);
    assert!(
        rivals.len() >= 2,
        "a rival and a city of theirs: {rivals:?}"
    );
    let mut leaks = Vec::new();
    for (where_, text) in everything_shown(app) {
        let opener = where_.split(" (frame").next().unwrap_or_default();
        if FIXTURES.contains(&opener) {
            continue;
        }
        for (what, secret) in &rivals {
            if text.contains(secret.as_str()) {
                leaks.push(format!("{where_} shows {what} ({secret}): {text:?}"));
            }
        }
    }
    leaks.sort();
    leaks.dedup();
    assert!(
        leaks.is_empty(),
        "{} leaks:\n{}",
        leaks.len(),
        leaks.join("\n")
    );
}

#[test]
fn after_contact_the_same_scan_finds_the_rival_so_the_first_test_can_fail() {
    let mut app = app();
    let rival = app
        .game
        .player_ids()
        .into_iter()
        .find(|&p| p != app.me && app.game.is_wizard(p))
        .expect("a rival");
    app.game.make_contact(app.me, rival);
    let name = app.player_name(rival).expect("a name");
    let shown = everything_shown(&mut app);
    assert!(
        shown.iter().any(|(_, t)| t.contains(&name)),
        "no screen names {name} after contact: the scan sees nothing"
    );
}

#[test]
fn what_a_rival_does_before_contact_makes_no_line_and_no_box() {
    use f4x_core::city::production::ProductionItem;
    use f4x_core::world::Event;
    let app = app();
    let theirs = app
        .game
        .economy()
        .cities()
        .into_iter()
        .find(|(_, c, _)| c.owner != app.me)
        .map(|(e, ..)| e)
        .expect("a rival city");
    let lines = app.log.len();
    let events = vec![Event::ProductionCompleted {
        city: theirs,
        item: ProductionItem::Housing,
    }];
    let shown: Vec<Event> = events
        .into_iter()
        .filter(|e| app.concerns_human(e))
        .collect();
    assert!(shown.is_empty());
    assert_eq!(app.log.len(), lines);
}

#[test]
fn the_wizard_pick_names_only_the_rivals_the_player_has_met() {
    let mut app = super::support::app_with_rivals(3);
    let rivals: Vec<_> = app
        .game
        .player_ids()
        .into_iter()
        .filter(|&p| p != app.me && app.game.is_wizard(p))
        .collect();
    assert!(rivals.len() >= 3, "{} rivals", rivals.len());
    app.game.make_contact(app.me, rivals[0]);
    let spell = app
        .game
        .content()
        .rules
        .spells
        .defs()
        .iter()
        .find(|d| f4x_core::spell::wizard::WizardEffect::Subversion.is_in(d))
        .and_then(|d| app.game.content().rules.spells.id_numbered(d.num))
        .expect("a spell for a wizard");
    app.open_wizard_pick(spell, false);
    frame(&mut app, &Input::default());
    let shown = texts(&frame(&mut app, &Input::default()));
    let met = app.player_name(rivals[0]).expect("a name");
    assert!(
        shown.contains(&met),
        "the rival met is not named: {shown:?}"
    );
    for &unmet in &rivals[1..] {
        let name = app.player_name(unmet).expect("a name");
        assert!(
            !shown.iter().any(|t| t.contains(&name)),
            "the wizard pick names {name}, a rival the player has not met"
        );
    }
}
