//! Class 15: a percent more to block (`Stat::BlockPercent`, task 1126, `docs/warlord.md`): what a
//! unit was trained with (Survival Instinct's ores) adds that many percent to its block chance.

use f4x_battle::battle::Battle;
use f4x_battle::testutil::{open_map, A, D};
use f4x_battle::{BattleUnit, Side};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::{ModOp, Modifier, Source, Stat};
use std::sync::Arc;

const PERCENT: i32 = 20;

fn block_chance(percent: i32) -> f32 {
    let content = Arc::new(f4x_def::testdir::shipped_base().clone());
    let id = content.rules.units.defs()[0].num;
    let id = content.rules.units.id_numbered(id).expect("a unit");
    let mut unit = BattleUnit::from_def(&content.rules, id, Side::Attacker);
    if percent != 0 {
        unit.sheet_mut().modifiers.push(Modifier::amount(
            Stat::BlockPercent,
            ModOp::Add,
            HalfInt::from_int(percent),
            Source::Other,
        ));
    }
    unit.bind(&content);
    let units = vec![unit.at((10, 10))];
    let b = Battle::new(content.clone(), A, D, open_map(), units, 3);
    let die = b.rules().combat_die;
    f4x_battle::unit::field_bonus::UnitNow::new(&b.units[0], b.field_bonus_for(&b.units[0]))
        .block_chance(die)
}

#[test]
fn a_percent_more_to_block_is_that_many_percent_more_chance() {
    let (base, more) = (block_chance(0), block_chance(PERCENT));
    let gain = more - base;
    assert!(
        (gain - PERCENT as f32 / 100.0).abs() < 0.03,
        "{base} {more}"
    );
}
