//! Class 5: the battle AI on the battle matrix.

use f4x_ai::battle::cast::next_command;
use f4x_battle::battle::{Battle, BattleCommand};
use f4x_battle::battlemagic::wizard_cast::KnownSpell;
use f4x_battle::testutil::matrix::{matrix, play_limit};
use f4x_battle::testutil::{
    act, battle_problems, battle_spells, spell_id, step_problems, Case, StubWorld, A,
};
use f4x_battle::Side;
use f4x_def::half_int::HalfInt;
use f4x_def::testdir::deep;

const LISTED: usize = 20;

const DEEP_STRIDE: usize = 24;

struct Fought {
    ended: bool,
    lent: bool,
    spent: [HalfInt; 2],
}

fn ordered(command: &BattleCommand) -> Option<usize> {
    use BattleCommand::*;
    match *command {
        Move { unit, .. }
        | Attack { unit, .. }
        | Shoot { unit, .. }
        | AttackWall { unit, .. }
        | ShootWall { unit, .. }
        | UnitCast { unit, .. }
        | SummonDemon { unit }
        | Merge { unit }
        | Surface { unit, .. }
        | Done { unit } => Some(unit),
        Cast { .. } | MoveVortex { .. } | EndTurn | Flee => None,
    }
}

fn reserves(b: &Battle) -> [HalfInt; 2] {
    [Side::Attacker, Side::Defender].map(|s| b.caster(s).map_or_else(HalfInt::default, |c| c.mana))
}

fn fight(mut b: Battle, label: &str, found: &mut Vec<String>) -> Fought {
    let world = StubWorld::sourced(&b);
    let mut spent = [HalfInt::default(); 2];
    let mut note = |when: &str, what: String| {
        if found.len() < LISTED {
            found.push(format!("{label} [{when}] {what}"));
        }
    };
    for p in battle_problems(&b) {
        note("start", p.to_string());
    }
    let limit = play_limit(&b);
    let mut lent = false;
    let mut given = 0;
    while b.winner.is_none() && given < limit {
        let Some(command) = next_command(&b) else {
            note(
                "no command",
                "the battle is on and the AI gives none".into(),
            );
            break;
        };
        let when = format!("command {given}, {command:?}");
        if let Some(unit) = ordered(&command) {
            if b.units.get(unit).map(|u| u.side) != Some(b.active) {
                note(
                    &when,
                    format!("orders unit {unit}, not a unit of {:?}", b.active),
                );
            }
        }
        let before = b.clone();
        let result = act(&mut b, &world, command.clone());
        if matches!(command, BattleCommand::Cast { .. }) {
            let (was, now) = (reserves(&before), reserves(&b));
            for (i, paid) in spent.iter_mut().enumerate() {
                *paid += was[i] - now[i];
            }
        }
        for p in step_problems(&before, &command, &result, &b) {
            note(&when, p.to_string());
        }
        for p in battle_problems(&b) {
            note(&when, p.to_string());
        }
        lent |= b.units.iter().any(|u| u.turned_from.is_some());
        given += 1;
        if let Err(e) = result {
            note(&when, format!("the battle refuses it: {e:?}"));
            break;
        }
    }
    Fought {
        ended: b.winner.is_some(),
        lent,
        spent,
    }
}

fn cases() -> Vec<(String, Battle)> {
    every_nth(1)
}

fn every_nth(n: usize) -> Vec<(String, Battle)> {
    let spells = battle_spells();
    let all = matrix();
    let step = if deep() { DEEP_STRIDE } else { n };
    all.iter()
        .step_by(step)
        .map(|case: &Case| {
            let mut battle = case.build().0;
            for magic in &mut battle.magic {
                magic.spells = spells
                    .iter()
                    .map(|&spell| KnownSpell {
                        spell,
                        cost: i32::try_from(battle.content.rules.spells.get(spell).cost)
                            .expect("a cost"),
                        cut: 0,
                    })
                    .collect();
            }
            (case.describe(), battle)
        })
        .collect()
}

fn assert_none(found: Vec<String>) {
    assert!(
        found.is_empty(),
        "the battle AI broke the battle ({} listed, rerun deep with F4X_DEEP=1 for more cases):\n{}",
        found.len(),
        found.join("\n")
    );
}

#[test]
fn the_battle_ai_plays_every_case_of_the_matrix_to_its_end() {
    let mut found = Vec::new();
    let mut endless = Vec::new();
    for (label, battle) in cases() {
        if found.len() >= LISTED {
            break;
        }
        if !fight(battle, &label, &mut found).ended {
            endless.push(label);
        }
    }
    assert_none(found);
    assert!(endless.is_empty(), "battles that did not end: {endless:?}");
}

#[test]
fn the_wizard_spends_no_more_than_its_budget_in_every_case() {
    let mut found = Vec::new();
    let mut bound = 0;
    for (label, battle) in every_nth(3) {
        if found.len() >= LISTED {
            break;
        }
        let free = fight(battle.clone(), &label, &mut Vec::new()).spent;
        for side in [Side::Attacker, Side::Defender] {
            let i = side.index();
            let budget = free[i].floor() / 2;
            if budget <= 0 {
                continue;
            }
            bound += 1;
            let mut limited = battle.clone();
            limited.set_mana_budget(side, Some(u32::try_from(budget).expect("a budget")));
            let spent = fight(limited, &label, &mut found).spent[i];
            if spent > HalfInt::from_int(budget) {
                found.push(format!(
                    "{label}: {side:?} spent {} of a budget of {budget}",
                    spent.floor()
                ));
            }
        }
    }
    assert_none(found);
    assert!(bound > 0, "no case has a wizard that spends");
}

#[test]
fn a_side_under_confusion_is_ordered_as_its_rules_say() {
    let mut found = Vec::new();
    let mut lent = false;
    for (label, mut battle) in every_nth(2) {
        if found.len() >= LISTED {
            break;
        }
        for i in 0..battle.units.len() {
            battle.enchant_unit(i, spell_id(45 /* confusion */), A, &[], &[]);
        }
        let fought = fight(battle, &format!("{label} under confusion"), &mut found);
        lent |= fought.lent;
        assert!(
            fought.ended,
            "{label}: the battle under confusion did not end"
        );
    }
    assert_none(found);
    assert!(lent, "no unit was lent to the enemy in any case");
}

#[test]
fn a_side_with_a_taken_unit_is_ordered_as_its_rules_say() {
    let mut found = Vec::new();
    let mut taken = 0;
    for (label, mut battle) in every_nth(2) {
        if found.len() >= LISTED {
            break;
        }
        if battle.winner.is_some() {
            continue;
        }
        let picks: Vec<(usize, Side)> = [Side::Attacker, Side::Defender]
            .into_iter()
            .filter(|&side| battle.units.iter().filter(|u| u.side == side).count() >= 2)
            .filter_map(|side| {
                let i = battle.units.iter().position(|u| u.side == side)?;
                Some((i, side.other()))
            })
            .collect();
        for (i, to) in picks {
            battle.change_sides(i, to);
            taken += 1;
        }
        let fought = fight(battle, &format!("{label} with a taken unit"), &mut found);
        assert!(
            fought.ended,
            "{label}: the battle with a taken unit did not end"
        );
    }
    assert_none(found);
    assert!(taken > 0, "no case had a unit to take");
}
