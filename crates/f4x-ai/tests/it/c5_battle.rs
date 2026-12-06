//! Class 5 (`docs/f4x-ai-test-design.md`): the battle AI on both sides of the battles of `f4x-battle`'s
//! matrix (its `testutil`), each command carried out the way the game does and checked by that
//! crate's independent checker. The AI's choices are no test here; what it must never do is give a
//! command the battle refuses, leave a battle the checker finds wrong, or play a battle that does
//! not end.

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

/// How many problems a test lists before it stops listing.
const LISTED: usize = 20;

/// Of the cases of the deep matrix, one in this many is played.
const DEEP_STRIDE: usize = 24;

/// What a played battle came to.
struct Fought {
    /// Whether the battle had a winner when the play stopped.
    ended: bool,
    /// Whether, at some moment, a unit was lent to the other side (Confusion).
    lent: bool,
    /// The mana each side's wizard paid from its reserve for its casts (not what a field drains).
    spent: [HalfInt; 2],
}

/// The unit a command orders, if it orders one.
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

/// The reserve of each side's wizard.
fn reserves(b: &Battle) -> [HalfInt; 2] {
    [Side::Attacker, Side::Defender].map(|s| b.caster(s).map_or_else(HalfInt::default, |c| c.mana))
}

/// Play the battle with the AI on both sides until it is over or past the commands an endless
/// battle gives (`play_limit`), carrying out each command as the game does and noting in `found`
/// every refusal and every rule the checker finds broken.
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

/// Every case of the matrix, built, with each wizard knowing every spell a battle can play at its
/// listed cost (the matrix's wizards know none, so that the battle's own tests do not cast by
/// accident; here the casting is what is tried).
fn cases() -> Vec<(String, Battle)> {
    every_nth(1)
}

/// Every `n`th case of the matrix in the normal run (a test that plays each case several times takes
/// a part), every `DEEP_STRIDE`th in the deep run: the deep matrix is some 39,000 battles, and the AI
/// searches every spell and aim at each command, so all of them would take hours.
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

/// The core of the class: every case of the matrix, played by the AI on both sides. Every command
/// is accepted (a cast passes the battle's own checks of its aim), the checker finds nothing after
/// any, and the battle ends, by the turn limit at the latest.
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

/// The wizard's spending stays within the budget the strategic AI gave it. A budget is made for each
/// case from what the same battle costs unlimited (half of it), so that it binds.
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

/// A side under Confusion: every unit of every case enchanted with it, so units wander, idle and
/// are lent to the enemy. Each command is for a unit of the side to move (a lent unit is one of
/// its own for that turn), the battle accepts it, and the battle ends, the side whose units are
/// all lent losing on the spot.
#[test]
fn a_side_under_confusion_is_ordered_as_its_rules_say() {
    let mut found = Vec::new();
    let mut lent = false;
    for (label, mut battle) in every_nth(2) {
        if found.len() >= LISTED {
            break;
        }
        for i in 0..battle.units.len() {
            battle.enchant_unit(i, spell_id(46 /* confusion */), A, &[], &[]);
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

/// A side with a unit taken by Possession (or Creature Binding): in every case with two or more
/// units on a side, the first unit of each side is taken by the other. The taken unit is ordered
/// by the side it fights for, and the battle ends with it back or destroyed.
#[test]
fn a_side_with_a_taken_unit_is_ordered_as_its_rules_say() {
    let mut found = Vec::new();
    let mut taken = 0;
    for (label, mut battle) in every_nth(2) {
        if found.len() >= LISTED {
            break;
        }
        // A battle that is over before it begins (land units on a water field) takes no unit.
        if battle.winner.is_some() {
            continue;
        }
        // Both are picked before either is taken.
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
