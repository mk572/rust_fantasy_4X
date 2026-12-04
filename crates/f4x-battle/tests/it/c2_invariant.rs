//! Class 2: an accepted command breaks what must always hold. The checker over the played battles
//! of the matrix, and its negative tests: a battle broken on purpose through its public fields is
//! found, rule by rule (and a step broken on purpose, for the checks of a command).

use f4x_battle::battle::{Battle, BattleCommand, BattleEvent};
use f4x_battle::battlemagic::field::Field;
use f4x_battle::battlemagic::vortex::Vortex;
use f4x_battle::testutil::drive::spell_for;
use f4x_battle::testutil::{
    battle_of, battle_problems, step_problems, Case, Ground, Problem, StubWorld,
};
use f4x_battle::unit::Status;
use f4x_battle::Side;
use f4x_def::rules::SpellId;

use crate::support::{cut, matrix, play_and_check};

#[test]
fn every_battle_of_the_matrix_keeps_the_rules_after_every_command() {
    let mut found = Vec::new();
    for case in cut(matrix()) {
        found.extend(play_and_check(&case, case.seed ^ 0x866));
    }
    assert!(
        found.is_empty(),
        "{} problems (rerun deep, F4X_DEEP=1, for more cases):\n{}",
        found.len(),
        found
            .iter()
            .take(60)
            .cloned()
            .collect::<Vec<_>>()
            .join("\n")
    );
}

/// A battle of two units a side on open ground, a few commands in: whole, with nothing wrong.
fn sound() -> Battle {
    let b = battle_of(
        &[
            (104 /* high_men_spearmen */, (5, 10)),
            (106 /* high_men_bowmen */, (5, 12)),
        ],
        &[
            (104 /* high_men_spearmen */, (15, 10)),
            (106 /* high_men_bowmen */, (15, 12)),
        ],
        1,
    );
    assert_eq!(battle_problems(&b), Vec::<Problem>::new());
    b
}

fn rules_of(problems: &[Problem]) -> Vec<&'static str> {
    problems.iter().map(|p| p.rule).collect()
}

/// Break the sound battle with `f` and say which rule the checker names.
fn broken(f: impl FnOnce(&mut Battle)) -> Vec<&'static str> {
    let mut b = sound();
    f(&mut b);
    rules_of(&battle_problems(&b))
}

#[test]
fn two_units_on_one_square_are_found() {
    let rules = broken(|b| b.units[1].cell = b.units[0].cell);
    assert!(rules.contains(&"one per square"), "{rules:?}");
}

#[test]
fn a_unit_on_a_square_it_may_not_enter_is_found() {
    // A tower of a walled city.
    let (mut b, _) = Case::new(&[104 /* high_men_spearmen */], &[104], 0)
        .on(Ground::City {
            walled: true,
            fortress: false,
            flying: false,
        })
        .build();
    assert_eq!(battle_problems(&b), Vec::<Problem>::new());
    let tower = b.map.towers()[0];
    b.units[0].cell = tower;
    assert!(rules_of(&battle_problems(&b)).contains(&"square"));
    // Off the field.
    let rules = broken(|b| b.units[0].cell = (-1, 0));
    assert!(rules.contains(&"square"), "{rules:?}");
}

#[test]
fn a_dead_unit_with_figures_and_an_active_one_without_are_found() {
    let rules = broken(|b| b.units[0].status = Status::Dead);
    assert!(rules.contains(&"figures"), "{rules:?}");
    let rules = broken(|b| {
        b.units[0].kill();
    });
    assert!(rules.contains(&"figures"), "{rules:?}");
}

#[test]
fn units_out_of_number_are_found() {
    let rules = broken(|b| b.units[1].id = 5);
    assert!(
        rules.contains(&"numbered") && rules.contains(&"shape"),
        "{rules:?}"
    );
}

#[test]
fn a_unit_lent_from_its_own_side_is_found() {
    let rules = broken(|b| b.units[0].turned_from = Some(b.units[0].side));
    assert!(rules.contains(&"lent"), "{rules:?}");
    let rules = broken(|b| b.units[0].bound_from = Some(b.units[0].side));
    assert!(rules.contains(&"lent"), "{rules:?}");
}

#[test]
fn a_winner_with_both_sides_standing_and_none_with_one_side_gone_are_found() {
    // A side wins with the other standing: found when it happens (after the end a possessed unit
    // goes back to its owner, so the state alone cannot tell).
    let before = sound();
    let mut after = before.clone();
    after.winner = Some(Side::Defender);
    let rules = step(
        &before,
        &after,
        BattleCommand::Done { unit: 0 },
        vec![BattleEvent::Ended {
            winner: Side::Defender,
        }],
    );
    assert!(rules.contains(&"winner"), "{rules:?}");
    let rules = broken(|b| {
        for u in b.units.iter_mut().filter(|u| u.side == Side::Defender) {
            u.kill();
            u.status = Status::Dead;
        }
    });
    assert!(rules.contains(&"winner"), "{rules:?}");
    let rules = broken(|b| {
        b.turn = b.rules().turn_limit + 1;
    });
    assert!(rules.contains(&"winner"), "{rules:?}");
}

#[test]
fn a_winner_with_no_one_standing_against_a_side_that_stands_is_found() {
    let rules = broken(|b| {
        for u in b.units.iter_mut().filter(|u| u.side == Side::Defender) {
            u.kill();
            u.status = Status::Dead;
        }
        b.winner = Some(Side::Defender);
    });
    assert!(rules.contains(&"winner"), "{rules:?}");
}

#[test]
fn units_left_lent_or_under_the_ground_after_the_end_are_found() {
    let end = |b: &mut Battle| {
        for u in b.units.iter_mut().filter(|u| u.side == Side::Defender) {
            u.kill();
            u.status = Status::Dead;
        }
        b.winner = Some(Side::Attacker);
    };
    let rules = broken(|b| {
        end(b);
        b.units[0].turned_from = Some(Side::Defender);
    });
    assert!(rules.contains(&"lent"), "{rules:?}");
    let rules = broken(|b| {
        end(b);
        b.units[1].status = Status::Merged;
    });
    assert!(rules.contains(&"merged"), "{rules:?}");
}

#[test]
fn a_field_spell_up_twice_or_raised_by_another_spell_is_found() {
    let darkness = spell_for(Field::Darkness);
    let rules = broken(|b| {
        b.fields[0].push((Field::Darkness, darkness));
        b.fields[0].push((Field::Darkness, darkness));
    });
    assert!(rules.contains(&"field"), "{rules:?}");
    let rules = broken(|b| b.fields[1].push((Field::Darkness, spell_for(Field::TrueLight))));
    assert!(rules.contains(&"field"), "{rules:?}");
}

#[test]
fn a_spell_the_rules_lack_is_found() {
    let rules = broken(|b| b.fields[0].push((Field::Darkness, SpellId::new(u16::MAX))));
    assert!(rules.contains(&"spells"), "{rules:?}");
}

#[test]
fn a_vortex_off_the_field_is_found() {
    let rules = broken(|b| {
        b.vortices.push(Vortex {
            cell: (-3, 40),
            owner: Side::Attacker,
            steered: false,
        })
    });
    assert!(rules.contains(&"vortex"), "{rules:?}");
}

#[test]
fn spent_numbers_below_zero_are_found() {
    let rules = broken(|b| b.units[0].web_hits = -1);
    assert!(rules.contains(&"web"), "{rules:?}");
}

// The checks of one command.

fn step(
    before: &Battle,
    after: &Battle,
    command: BattleCommand,
    events: Vec<BattleEvent>,
) -> Vec<&'static str> {
    rules_of(&step_problems(before, &command, &Ok(events), after))
}

#[test]
fn a_refusal_that_changed_the_battle_is_found() {
    let before = sound();
    let mut after = before.clone();
    after.units[0].attacked = true;
    let command = BattleCommand::Move {
        unit: 0,
        to: (0, 0),
    };
    let refused = step_problems(
        &before,
        &command,
        &Err(f4x_battle::battle::BattleError::Unreachable),
        &after,
    );
    assert_eq!(rules_of(&refused), ["refused"]);
    let unchanged = step_problems(
        &before,
        &command,
        &Err(f4x_battle::battle::BattleError::Unreachable),
        &before,
    );
    assert!(unchanged.is_empty());
}

#[test]
fn a_battle_that_goes_back_is_found() {
    let mut before = sound();
    before.turn = 3;
    before.city_damage = 2;
    let mut after = before.clone();
    after.turn = 2;
    assert!(step(&before, &after, BattleCommand::Done { unit: 0 }, vec![]).contains(&"forward"));
    let mut after = before.clone();
    after.city_damage = 1;
    assert!(step(&before, &after, BattleCommand::Done { unit: 0 }, vec![]).contains(&"forward"));
}

#[test]
fn events_that_do_not_tell_what_happened_are_found() {
    let world = StubWorld::default();
    // A real end turn, then its event taken away.
    let before = sound();
    let mut after = before.clone();
    let events =
        f4x_battle::testutil::act(&mut after, &world, BattleCommand::EndTurn).expect("ends");
    assert!(step(&before, &after, BattleCommand::EndTurn, events.clone()).is_empty());
    assert!(step(&before, &after, BattleCommand::EndTurn, vec![]).contains(&"turn"));
    // A death untold.
    let mut after = before.clone();
    after.units[3].kill();
    after.units[3].status = Status::Dead;
    let rules = step(&before, &after, BattleCommand::Done { unit: 0 }, vec![]);
    assert!(
        rules.contains(&"died") && rules.contains(&"hit points"),
        "{rules:?}"
    );
    // A blow that says more than it did.
    let rules = step(
        &before,
        &before,
        BattleCommand::Attack { unit: 0, target: 2 },
        vec![BattleEvent::Attacked {
            attacker: 0,
            defender: 2,
            dealt: 3,
            dealt_kills: 0,
            taken: 0,
            taken_kills: 0,
        }],
    );
    assert!(rules.contains(&"hit points"), "{rules:?}");
    // A walk along squares that do not touch.
    let mut after = before.clone();
    after.units[0].cell = (8, 10);
    let rules = step(
        &before,
        &after,
        BattleCommand::Move {
            unit: 0,
            to: (8, 10),
        },
        vec![BattleEvent::Moved {
            unit: 0,
            path: vec![(8, 10)],
        }],
    );
    assert!(rules.contains(&"moved"), "{rules:?}");
    // An end that is not last, or not there.
    let mut after = before.clone();
    after.winner = Some(Side::Attacker);
    let rules = step(&before, &after, BattleCommand::Flee, vec![]);
    assert!(rules.contains(&"ended"), "{rules:?}");
    let rules = step(
        &before,
        &after,
        BattleCommand::Flee,
        vec![
            BattleEvent::Ended {
                winner: Side::Attacker,
            },
            BattleEvent::Fled {
                side: Side::Defender,
            },
        ],
    );
    assert!(rules.contains(&"ended"), "{rules:?}");
}
