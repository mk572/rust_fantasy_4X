//! Standing orders (`GoTo`) are walked at the end of the owner's turn, group by group. A group whose next
//! square is full waits for the groups that can move, and goes in once they have: a column of big
//! stacks walking one way clears from its head, whatever the order of their creation. A save with
//! an order that is no more loads without it.

use crate::support::{around, WORLDS};
use f4x_core::rules::UnitId;
use f4x_core::world::save::Snapshot;
use f4x_core::world::testutil::fresh;
use f4x_core::world::{Command, Event};
use f4x_def::half_int::HalfInt;

#[test]
fn a_stack_that_finds_its_way_full_goes_in_once_the_stack_on_it_has_gone_on() {
    let (wizards, seed) = WORLDS[0];
    let base = fresh(wizards, seed).expect("a fresh game");
    let wizard = base
        .player_ids()
        .into_iter()
        .find(|&p| base.wizard(p).is_some())
        .expect("a wizard");
    let a = base
        .economy()
        .cities()
        .into_iter()
        .find(|c| c.1.owner == wizard)
        .expect("a city")
        .2;
    let moved = |events: &[Event]| events.iter().any(|e| matches!(e, Event::UnitsMoved { .. }));
    // A unit that walks, a square `b` next to the city and a square `c` beyond it, found by trying.
    let step = |w: &mut f4x_core::world::testutil::Table, unit: UnitId, from, to| {
        w.apply(Command::CreateUnit {
            owner: wizard,
            pos: from,
            unit,
        });
        let u = *w.units().all_units().last().expect("the new unit");
        moved(&w.apply(Command::MoveStack { units: vec![u], to }))
    };
    let mut found = None;
    'search: for def in base.content().rules.units.defs() {
        let unit = UnitId::new(def.num);
        for b in around(&base, a) {
            let mut probe = fresh(wizards, seed).expect("a fresh game");
            if !step(&mut probe, unit, a, b) {
                continue;
            }
            for c in around(&base, b).into_iter().filter(|&c| c != a) {
                let mut probe = fresh(wizards, seed).expect("a fresh game");
                if step(&mut probe, unit, b, c) {
                    found = Some((unit, b, c));
                    break 'search;
                }
            }
        }
    }
    let (unit, b, c) = found.expect("a unit walks from the city over a square to another");

    let mut w = fresh(wizards, seed).expect("a fresh game");
    let limit = w.settings().rules.max_battle_side;
    w.scenario_change_settings(|s| s.rules.max_tile = limit);
    let before = w.units().units_at(b).len();
    let make = |w: &mut f4x_core::world::testutil::Table, at, n: usize| -> Vec<_> {
        (0..n)
            .map(|_| {
                w.apply(Command::CreateUnit {
                    owner: wizard,
                    pos: at,
                    unit,
                });
                *w.units().all_units().last().expect("the new unit")
            })
            .collect()
    };
    // The rear stack is the older: it is followed first, and finds the square before it full.
    let rear = make(&mut w, a, 2);
    let head = make(&mut w, b, limit.saturating_sub(before));
    assert_eq!(w.units().units_at(b).len(), limit, "the square is full");
    // Orders given with no moves left stand until the end of the next turn.
    for &u in rear.iter().chain(&head) {
        w.scenario_set_moves_left(u, HalfInt::ZERO);
    }
    for (units, to) in [(rear.clone(), b), (head.clone(), c)] {
        let events = w.apply(Command::GoTo { units, to });
        assert!(
            !events.iter().any(|e| matches!(e, Event::Rejected(_))),
            "{events:?}"
        );
    }
    w.start_player_turn(wizard, 2);
    let events = w.end_player_turn(wizard);
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, Event::OrderFailed { .. })),
        "an order failed: the rear stack was not given another try"
    );
    for &u in &head {
        assert_eq!(w.units().unit_position(u), Some(c), "the head stack");
    }
    for &u in &rear {
        assert_eq!(w.units().unit_position(u), Some(b), "the rear stack");
    }
}

#[test]
fn a_stack_that_stays_blocked_is_told_why() {
    let (wizards, seed) = WORLDS[0];
    let mut w = fresh(wizards, seed).expect("a fresh game");
    let wizard = w
        .player_ids()
        .into_iter()
        .find(|&p| w.wizard(p).is_some())
        .expect("a wizard");
    let a = w
        .economy()
        .cities()
        .into_iter()
        .find(|c| c.1.owner == wizard)
        .expect("a city")
        .2;
    let unit = UnitId::new(w.content().rules.units.defs()[0].num);
    let limit = w.settings().rules.max_battle_side;
    w.scenario_change_settings(|s| s.rules.max_tile = limit);
    // A neighbour that takes the unit, filled by units that stay (no orders, no moves).
    let mut b = None;
    for to in around(&w, a) {
        let mut probe = fresh(wizards, seed).expect("a fresh game");
        probe.apply(Command::CreateUnit {
            owner: wizard,
            pos: a,
            unit,
        });
        let u = *probe.units().all_units().last().expect("a unit");
        if probe
            .apply(Command::MoveStack { units: vec![u], to })
            .iter()
            .any(|e| matches!(e, Event::UnitsMoved { .. }))
        {
            b = Some(to);
            break;
        }
    }
    let Some(b) = b else { return };
    let have = w.units().units_at(b).len();
    for _ in have..limit {
        w.apply(Command::CreateUnit {
            owner: wizard,
            pos: b,
            unit,
        });
    }
    w.apply(Command::CreateUnit {
        owner: wizard,
        pos: a,
        unit,
    });
    let walker = *w.units().all_units().last().expect("a unit");
    w.scenario_set_moves_left(walker, HalfInt::ZERO);
    w.apply(Command::GoTo {
        units: vec![walker],
        to: b,
    });
    w.start_player_turn(wizard, 2);
    let events = w.end_player_turn(wizard);
    assert!(
        events
            .iter()
            .any(|e| matches!(e, Event::OrderFailed { units, .. } if units.contains(&walker))),
        "the blocked stack was not told"
    );
    assert_eq!(w.units().unit_position(walker), Some(a));
}

/// Saves of 27 to 29 November 2026 may hold the orders to explore, meld, settle, reinforce and
/// escort (unit tasks now). The texts below are as the game wrote them.
#[test]
fn a_save_with_an_order_that_is_no_more_loads_without_it() {
    let (wizards, seed) = WORLDS[0];
    let mut w = fresh(wizards, seed).expect("a fresh game");
    let wizard = w
        .player_ids()
        .into_iter()
        .find(|&p| w.wizard(p).is_some())
        .expect("a wizard");
    let unit = w.units().player_units(wizard)[0];
    let from = w.units().unit_position(unit).expect("a position");
    w.scenario_set_moves_left(unit, HalfInt::ZERO);
    let to = around(&w, from)
        .into_iter()
        .find(|&to| w.find_path(&[unit], to).is_some())
        .expect("a square to walk to");
    w.apply(Command::GoTo {
        units: vec![unit],
        to,
    });
    assert!(w.unit_has_order(unit));
    let text = w.snapshot().to_text().expect("a save");
    let start = text.find("order: Some(GoTo(").expect("the walk is saved");
    let open = start + "order: Some".len();
    let mut depth = 0;
    let end = open
        + text[open..]
            .find(|c| {
                depth += i32::from(c == '(') - i32::from(c == ')');
                depth == 0
            })
            .expect("the end of the order")
        + 1;
    let square = format!("(plane: {:?}, x: {}, y: {})", to.plane, to.x, to.y);
    let trip = format!("(to: {square}, path: [{square}])");
    for old in [
        format!("Scout((trip: Some({trip}), avoid: [{square}], favour: []))"),
        "Scout((trip: None, avoid: [], favour: []))".to_string(),
        format!("Meld({trip})"),
        format!("Settle(trip: {trip}, name: Some(\"Newtown\"))"),
        format!("Reinforce({trip})"),
        "Escort((1))".to_string(),
    ] {
        let saved = format!("{}order: Some({old}){}", &text[..start], &text[end..]);
        let world = Snapshot::from_text(&saved)
            .expect("the save is read")
            .restore(w.shared_content())
            .expect("the save is restored");
        let unit = world.units().player_units(wizard)[0];
        assert!(!world.unit_has_order(unit), "{old}");
    }
    let world = Snapshot::from_text(&text)
        .expect("the save is read")
        .restore(w.shared_content())
        .expect("the save is restored");
    let unit = world.units().player_units(wizard)[0];
    assert!(world.unit_has_order(unit), "a walk is kept");
}

#[test]
fn every_reason_an_order_ends_names_a_sentence_of_its_own_under_order() {
    use f4x_core::unit::OrderEnd;
    // The sentences are the language crate's (`order.ron`); here the key must name one of the order group.
    let keys = [OrderEnd::EnemySeen].map(OrderEnd::key);
    for (i, key) in keys.iter().enumerate() {
        assert!(key.starts_with("order.end_"), "{key}");
        assert!(!keys[..i].contains(key), "{key} is named twice");
    }
}

#[test]
fn a_unit_under_an_order_is_not_idle_though_it_has_moves_left() {
    let (wizards, seed) = WORLDS[0];
    let mut w = fresh(wizards, seed).expect("a fresh game");
    let wizard = w
        .player_ids()
        .into_iter()
        .find(|&p| w.wizard(p).is_some())
        .expect("a wizard");
    let unit = w.units().player_units(wizard)[0];
    let from = w.units().unit_position(unit).expect("a position");
    let moves = w.units().unit_moves_left(unit);
    assert!(moves > HalfInt::ZERO, "a fresh unit has moves");
    w.scenario_set_moves_left(unit, HalfInt::ZERO);
    let to = around(&w, from)
        .into_iter()
        .find(|&to| w.find_path(&[unit], to).is_some())
        .expect("a square to walk to");
    w.apply(Command::GoTo {
        units: vec![unit],
        to,
    });
    assert!(w.unit_has_order(unit), "the order is given");
    // The moves come back with the turn; the order stays until it is walked.
    w.scenario_set_moves_left(unit, moves);
    assert!(w.unit_has_order(unit));
    assert!(
        !w.unit_is_idle(unit),
        "a unit with an order waits for no one"
    );
}
