//! Undo gives back the game as it was, and only what may be taken back.

use f4x_core::map::Position;
use f4x_core::world::{Command, Event, Rejection};
use f4x_def::names::NameBundle;
use f4x_master::UndoError;

use crate::support::{a_change_that_can_be_taken_back, busy_round, content, games, text};

#[test]
fn undo_gives_back_the_game_as_it_was() {
    for (name, mut game) in games() {
        game.set_undo(true);
        let before = a_change_that_can_be_taken_back(&mut game).expect("a change");
        assert!(game.can_undo(), "{name}: nothing to take back");
        game.undo().expect("takes it back");
        assert_eq!(text(game.world()), before, "{name}");
    }
}

#[test]
fn the_name_lists_stay_after_an_undo() {
    let (_, mut game) = games().remove(0);
    let mut names = NameBundle::default();
    names.cities.insert(0, vec![String::from("Kept")]);
    game.world_mut().set_names(names.clone());
    game.set_undo(true);
    a_change_that_can_be_taken_back(&mut game).expect("a change");
    game.undo().expect("takes it back");
    assert_eq!(game.names(), &names);
}

#[test]
fn the_saved_map_locations_stay_after_an_undo() {
    let (_, mut game) = games().remove(0);
    let player = game.player_ids()[0];
    let units = game.units();
    let mine = units.player_units(player)[0];
    let at = units.unit_position(mine).expect("on the map");
    assert!(game.world_mut().save_location(player, 0, at));
    game.set_undo(true);
    a_change_that_can_be_taken_back(&mut game).expect("a change");
    assert!(game.world_mut().save_location(player, 1, at));
    let saved = game.locations(player);
    game.undo().expect("takes it back");
    assert_eq!(game.locations(player), saved);
}

#[test]
fn saving_a_map_location_is_no_step_to_take_back_and_stays_in_the_replay() {
    for (name, mut game) in games() {
        let player = game.player_ids()[0];
        let units = game.units();
        let mine = units.player_units(player)[0];
        let at = units.unit_position(mine).expect("on the map");
        game.start_recording();
        game.set_undo(true);
        let before = a_change_that_can_be_taken_back(&mut game).expect("a change");
        let slot = 1;
        assert!(game
            .command(Command::SaveLocation { player, slot, at })
            .is_empty());
        game.undo().expect("takes the change back");
        assert_ne!(text(game.world()), before, "{name}: the place went too");
        assert_eq!(game.locations(player), vec![(slot, at)], "{name}");
        assert!(!game.can_undo(), "{name}: saving a place was a step");
        let replay = game.replay_so_far().expect("a recording");
        let (again, _) = replay.play(content(), usize::MAX).expect("plays");
        assert_eq!(text(again.world()), text(game.world()), "{name}");
    }
}

#[test]
fn a_map_location_that_does_not_exist_is_refused() {
    let (_, mut game) = games().remove(0);
    let player = game.player_ids()[0];
    let unit = game.units().player_units(player)[0];
    let at = game.units().unit_position(unit).expect("on the map");
    let off = Position { x: u32::MAX, ..at };
    for (slot, at) in [(f4x_core::world::MAP_LOCATIONS, at), (0, off)] {
        assert_eq!(
            game.command(Command::SaveLocation { player, slot, at }),
            [Event::Rejected(Rejection::NoSuchLocation)]
        );
    }
    assert!(game.locations(player).is_empty());
}

#[test]
fn what_cannot_be_taken_back_clears_the_history() {
    for (name, mut game) in games() {
        game.set_undo(true);
        a_change_that_can_be_taken_back(&mut game).expect("a change");
        assert!(game.can_undo(), "{name}");
        busy_round(&mut game, 3); // ends the turn
        assert!(
            !game.can_undo(),
            "{name}: the turn ended and the history stayed"
        );
        assert_eq!(game.undo(), Err(UndoError::NothingToUndo), "{name}");
    }
}

#[test]
fn a_game_with_undo_off_keeps_no_history() {
    let (_, mut game) = games().remove(0);
    assert!(!game.undo_enabled());
    a_change_that_can_be_taken_back(&mut game).expect("a change");
    assert!(!game.can_undo());
    assert_eq!(game.undo(), Err(UndoError::NothingToUndo));
}

#[test]
fn a_recording_runs_from_its_start_to_its_stop_and_takes_back_what_undo_takes_back() {
    let (_, mut game) = games().remove(0);
    assert!(!game.is_recording());
    game.start_recording();
    assert!(game.is_recording());
    game.set_undo(true);
    assert!(game.undo_enabled());
    assert!(!game.can_undo());
    let recorded = |game: &f4x_master::Game| {
        let replay = game.replay_so_far().expect("recording");
        replay.entries.len()
    };
    let before = recorded(&game);
    a_change_that_can_be_taken_back(&mut game).expect("a change");
    assert_eq!(game.undo_label(), Some("SetTaxRate"));
    assert!(recorded(&game) > before, "the change was not recorded");
    assert_eq!(game.undo().as_deref(), Ok("SetTaxRate"));
    assert_eq!(
        recorded(&game),
        before,
        "what was taken back is still in the recording"
    );
    game.set_undo(false);
    assert!(!game.undo_enabled());
    assert!(!game.can_undo());
    let replay = game.stop_recording().expect("a recording");
    assert_eq!(replay.entries.len(), before);
    assert!(!game.is_recording());
    assert!(game.stop_recording().is_none());
}

#[test]
fn the_commands_of_one_step_are_taken_back_together() {
    let (_, mut game) = games().remove(0);
    game.start_recording();
    game.set_undo(true);
    let recorded = |game: &f4x_master::Game| {
        let replay = game.replay_so_far().expect("recording");
        replay.entries.len()
    };
    let (before, entries) = (text(game.world()), recorded(&game));
    game.as_one_step(|game| {
        a_change_that_can_be_taken_back(game).expect("a change");
        a_change_that_can_be_taken_back(game).expect("another change");
    });
    game.undo().expect("takes it back");
    assert_eq!(text(game.world()), before);
    assert_eq!(recorded(&game), entries, "the step is still recorded");
    assert!(!game.can_undo(), "more than one step");
}

#[test]
fn a_step_with_something_that_cannot_be_taken_back_keeps_no_history() {
    let (_, mut game) = games().remove(0);
    game.set_undo(true);
    a_change_that_can_be_taken_back(&mut game).expect("a change");
    game.as_one_step(|game| {
        busy_round(game, 3);
        a_change_that_can_be_taken_back(game).expect("a change after it");
    });
    assert!(!game.can_undo());
}
