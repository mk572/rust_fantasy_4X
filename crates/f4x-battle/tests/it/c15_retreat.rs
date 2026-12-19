//! Class 15: Tactical Retreat (task 1124, `docs/warlord.md`): a badly hurt unit that is not the last of
//! its side leaves the field; its side's victory brings it back, a defeat loses it.

use f4x_battle::battle::{Battle, BattleCommand, BattleError, BattleEvent};
use f4x_battle::battlemagic::caster::SpellAim;
use f4x_battle::battlemagic::error::SpellError;
use f4x_battle::testutil::{act, open_map, rich_caster, StubWorld, A, D};
use f4x_battle::unit::{AbilityCast, Status};
use f4x_battle::BattleUnit;
use f4x_battle::Side;
use f4x_def::content::Content;
use f4x_def::rules::target_error::TargetError;
use f4x_def::rules::SpellId;
use std::sync::{Arc, OnceLock};

const SPEARS: u16 = 104; // high_men_spearmen
const RETREAT: u16 = 264; // tactical_retreat

fn content() -> Arc<Content> {
    static CONTENT: OnceLock<Arc<Content>> = OnceLock::new();
    Arc::clone(CONTENT.get_or_init(|| Arc::new(f4x_def::testdir::shipped_base().clone())))
}

fn spell() -> SpellId {
    content()
        .rules
        .spells
        .id_numbered(RETREAT)
        .expect("Tactical Retreat")
}

/// The attacker's units 0 and 1 (0 has the spell), the defender's unit 2, all with an overland unit behind them.
fn battle() -> Battle {
    let content = content();
    let mut units = Vec::new();
    for (side, cell) in [
        (Side::Attacker, (10, 10)),
        (Side::Attacker, (9, 10)),
        (Side::Defender, (16, 10)),
    ] {
        let id = content.rules.units.id_numbered(SPEARS).expect("a unit");
        let mut u = BattleUnit::from_def(&content.rules, id, side);
        u.bind(&content);
        units.push(u.at(cell));
    }
    for (i, u) in units.iter_mut().enumerate() {
        u.source = Some(i);
    }
    let mut b = Battle::new(content, A, D, open_map(), units, 3);
    for side in [Side::Attacker, Side::Defender] {
        b.set_caster(side, rich_caster());
    }
    let _ = b.start();
    b.units[0].casting.abilities.push(AbilityCast {
        spell: spell(),
        max: 1,
        left: 1,
        recharge: 0,
        counter: 0,
    });
    b
}

/// Wound unit 0 until it has lost `percent` of its hit points.
fn wound(b: &mut Battle, percent: i32) {
    let whole = b.units[0].max_hit_points();
    b.units[0].set_lost(whole * percent / 100);
}

fn retreat(b: &mut Battle) -> Result<Vec<BattleEvent>, BattleError> {
    let world = StubWorld::sourced(b);
    act(
        b,
        &world,
        BattleCommand::UnitCast {
            unit: 0,
            spell: spell(),
            aim: SpellAim::None,
            mana: 0,
        },
    )
}

#[test]
fn a_healthy_unit_cannot_retreat() {
    let mut b = battle();
    wound(&mut b, 10);
    assert_eq!(
        retreat(&mut b).unwrap_err(),
        BattleError::Spell(SpellError::Target(TargetError::TooHealthy))
    );
}

#[test]
fn the_last_unit_of_a_side_cannot_retreat() {
    let mut b = battle();
    wound(&mut b, 90);
    b.units[1].kill();
    b.units[1].status = Status::Dead;
    assert_eq!(
        retreat(&mut b).unwrap_err(),
        BattleError::Spell(SpellError::Target(TargetError::LastStanding))
    );
}

#[test]
fn a_hurt_unit_with_company_leaves_the_field() {
    let mut b = battle();
    let least = content().rules.battle.retreat.at_least_lost_percent;
    wound(&mut b, least + 5);
    let events = retreat(&mut b).expect("it retreats");
    assert!(events
        .iter()
        .any(|e| matches!(e, BattleEvent::Retreated { unit: 0 })));
    assert_eq!(b.units[0].status, Status::Retreated);
    assert!(!b.units[0].is_active());
}

#[test]
fn its_sides_victory_brings_it_back_and_a_defeat_loses_it() {
    for (winner, back) in [(Side::Attacker, true), (Side::Defender, false)] {
        let mut b = battle();
        let least = content().rules.battle.retreat.at_least_lost_percent;
        wound(&mut b, least + 5);
        retreat(&mut b).expect("it retreats");
        b.winner = Some(winner);
        let outcome = b.outcome(&content().rules);
        let status = outcome.unit(0).expect("its outcome").status;
        assert_eq!(status == Status::Active, back, "{winner:?} won: {status:?}");
        if !back {
            assert_eq!(status, Status::Dead);
        }
    }
}
