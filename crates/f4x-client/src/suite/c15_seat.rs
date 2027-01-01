//! Class 15 (`docs/f4x-client-test-design.md`): the client plays whichever player sits at it.

use super::support::{app, finite, frame, take_another_seat, OPENERS};
use crate::input::Input;
use macroquad::prelude::KeyCode;

#[test]
fn every_screen_opens_from_another_seat() {
    for opener in OPENERS {
        let mut app = app();
        take_another_seat(&mut app);
        (opener.open)(&mut app);
        for n in 0..2 {
            let draws = frame(&mut app, &Input::default());
            assert!(finite(&draws), "{}: frame {n}", opener.name);
        }
    }
}

#[test]
fn the_turn_of_another_seat_ends_and_comes_round_again() {
    let mut app = app();
    take_another_seat(&mut app);
    let (me, round) = (app.me, app.game.round());
    app.end_turns(2);
    assert!(app.game.round() > round, "the round did not move on");
    assert_eq!(app.me, me);
    assert_eq!(app.master.active_player(), Some(me), "it is our turn again");
}

#[test]
fn a_place_on_the_map_is_saved_for_the_player_at_the_screen() {
    let mut app = app();
    let first = app.me;
    take_another_seat(&mut app);
    let keys = [KeyCode::K, KeyCode::L, KeyCode::V, KeyCode::F];
    let save = keys
        .into_iter()
        .find(|&key| app.hotkeys.pressed("save_location", &Input::key(key)))
        .expect("a key saves a place");
    frame(&mut app, &Input::key(save));
    frame(&mut app, &Input::key(KeyCode::Key3));
    assert_eq!(app.game.locations(app.me).len(), 1);
    assert!(app.game.locations(first).is_empty());
}
