//! Class 3: the events do not tell what happened. The events of every command of the matrix's
//! random plays are held against the change of the battle by `step_problems` (run by `c2_invariant`);
//! here the orders and interactions that a random play reaches too seldom.

use f4x_battle::battle::{BattleCommand, BattleError, BattleEvent, SpellAim};
use f4x_battle::testutil::{act, battle_of, spell_id, step_problems, Case, StubWorld};
use f4x_battle::unit::Status;
use f4x_battle::Side;

/// Play `command`, and give what the checker finds of the step.
fn checked(b: &mut f4x_battle::battle::Battle, command: BattleCommand) -> Vec<BattleEvent> {
    let world = StubWorld::sourced(b);
    let before = b.clone();
    let result = act(b, &world, command.clone());
    let problems = step_problems(&before, &command, &result, b);
    assert!(problems.is_empty(), "{command:?}: {problems:?}");
    result.unwrap_or_else(|e| panic!("{command:?} refused: {e:?}"))
}

#[test]
fn the_start_of_the_first_turn_tells_what_it_did() {
    // A wounded regenerating unit of the attacker heals as its first turn begins.
    let mut case = Case::new(
        &[147 /* troll_spearmen */],
        &[104 /* high_men_spearmen */],
        0,
    );
    case.wounded = true;
    let (b, events) = case.build();
    let was = unwounded_less_one(&b);
    let healed = b
        .rules()
        .regeneration_heals
        .min(b.units[0].max_hit_points() - was);
    assert!(healed > 0);
    assert!(
        events.contains(&BattleEvent::SpellHealed { unit: 0, healed }),
        "{events:?}"
    );
    assert_eq!(b.units[0].hit_points(), was + healed);
}

/// What a wounded unit of the case has: a figure less and a hit point off the front.
fn unwounded_less_one(b: &f4x_battle::battle::Battle) -> i32 {
    let u = &b.units[0];
    (u.figures_start as i32 - 1) * u.hits - 1
}

#[test]
fn a_side_left_with_only_units_lent_to_the_enemy_loses_them_with_a_death_for_each() {
    // Confusion has lent the attacker's only unit to the defender: the attacker has lost, and the
    // unit is destroyed, which the events tell (finding 4).
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (5, 10))],
        &[(104 /* high_men_spearmen */, (15, 10))],
        0,
    );
    let before = b.clone();
    b.units[0].turned_from = Some(Side::Attacker);
    b.units[0].side = Side::Defender;
    let events = b.check_winner();
    assert_eq!(
        events,
        [
            BattleEvent::UnitDied { unit: 0 },
            BattleEvent::Ended {
                winner: Side::Defender
            }
        ]
    );
    assert_eq!(b.units[0].status, Status::Dead);
    let problems = step_problems(&before, &BattleCommand::EndTurn, &Ok(events), &b);
    assert!(problems.iter().all(|p| p.rule == "turn"), "{problems:?}");
}

#[test]
fn a_creature_still_bound_at_the_end_is_destroyed_with_a_death() {
    // The attacker binds the defender's second creature, then the defender flees: the bound one
    // dies at the end.
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (5, 10))],
        &[
            (155 /* the content's creature, bound below */, (15, 10)),
            (104 /* high_men_spearmen */, (15, 12)),
        ],
        0,
    );
    let mut world = StubWorld::sourced(&b);
    world.confirmed = true;
    let bind = BattleCommand::Cast {
        spell: spell_id(73 /* creature_binding */),
        aim: SpellAim::Unit(1),
        mana: 0,
    };
    // The unit may resist: try seeds until it is bound.
    for seed in 0..50 {
        let mut c = b.clone();
        c.rng = f4x_battle::rng::GameRng::new(seed);
        if act(&mut c, &world, bind.clone()).is_ok() && c.units[1].bound_from.is_some() {
            b = c;
            break;
        }
    }
    assert_eq!(b.units[1].bound_from, Some(Side::Defender), "never bound");
    checked(&mut b, BattleCommand::EndTurn);
    let events = checked(&mut b, BattleCommand::Flee);
    assert!(
        events.contains(&BattleEvent::UnitDied { unit: 1 }),
        "{events:?}"
    );
    assert_eq!(b.units[1].status, Status::Dead);
}

#[test]
fn after_the_end_every_command_is_refused_and_tells_nothing() {
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (5, 10))],
        &[(104 /* high_men_spearmen */, (15, 10))],
        0,
    );
    let events = checked(&mut b, BattleCommand::Flee);
    assert_eq!(
        events,
        [
            BattleEvent::Fled {
                side: Side::Attacker
            },
            BattleEvent::Ended {
                winner: Side::Defender
            }
        ]
    );
    let world = StubWorld::sourced(&b);
    for c in [
        BattleCommand::EndTurn,
        BattleCommand::Flee,
        BattleCommand::Done { unit: 1 },
        BattleCommand::SummonDemon { unit: 0 },
        BattleCommand::Cast {
            spell: spell_id(83 /* fire_bolt */),
            aim: SpellAim::Unit(0),
            mana: 0,
        },
    ] {
        assert_eq!(act(&mut b, &world, c), Err(BattleError::Over));
    }
}

#[test]
fn the_turn_limit_ends_the_fight_with_exhausted_right_before_the_end() {
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (2, 2))],
        &[(104 /* high_men_spearmen */, (21, 21))],
        0,
    );
    let limit = b.rules().turn_limit;
    let mut last = Vec::new();
    for _ in 0..2 * limit {
        if b.winner.is_some() {
            break;
        }
        last = checked(&mut b, BattleCommand::EndTurn);
    }
    assert_eq!(b.winner, Some(Side::Defender));
    assert_eq!(
        last,
        [
            BattleEvent::TurnStarted {
                side: Side::Attacker,
                turn: limit + 1
            },
            BattleEvent::Exhausted,
            BattleEvent::Ended {
                winner: Side::Defender
            }
        ]
    );
}
