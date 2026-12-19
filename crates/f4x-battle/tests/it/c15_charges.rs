//! Class 15: a spell cast by charges (task 1127, `docs/warlord.md`): what the unit can be shown of
//! it (charges left, turns until the next is back), and that the cast is legal again when a
//! charge has come back.

use f4x_battle::battle::Battle;
use f4x_battle::testutil::{open_map, rich_caster, A, D};
use f4x_battle::unit::AbilityCast;
use f4x_battle::{BattleUnit, Side};
use f4x_def::content::Content;
use f4x_def::rules::SpellId;
use std::sync::{Arc, OnceLock};

const ZEAL: u16 = 262; // zeal
const MOST: u32 = 2;
const RECHARGE: u32 = 3;

fn content() -> Arc<Content> {
    static CONTENT: OnceLock<Arc<Content>> = OnceLock::new();
    Arc::clone(CONTENT.get_or_init(|| Arc::new(f4x_def::testdir::shipped_base().clone())))
}

fn zeal() -> SpellId {
    content().rules.spells.id_numbered(ZEAL).expect("Zeal")
}

/// The attacker's units 0 and 1 (0 casts Zeal by charges), the defender's unit 2.
fn battle() -> Battle {
    let content = content();
    let first = content.rules.units.defs()[0].num;
    let mut units = Vec::new();
    for (side, cell) in [
        (Side::Attacker, (10, 10)),
        (Side::Attacker, (9, 10)),
        (Side::Defender, (16, 10)),
    ] {
        let id = content.rules.units.id_numbered(first).expect("a unit");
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
        spell: zeal(),
        max: MOST,
        left: MOST,
        recharge: RECHARGE,
        counter: RECHARGE,
    });
    b
}

fn can_cast(b: &Battle) -> bool {
    b.legal_unit_casts()
        .iter()
        .any(|(u, c)| *u == 0 && c.spell == zeal())
}

#[test]
fn the_charges_left_and_the_turns_until_the_next_are_told() {
    let mut b = battle();
    let full = b.unit_charges(0);
    assert_eq!(
        (full[0].left, full[0].max, full[0].back_in),
        (MOST, MOST, None)
    );
    b.units[0].casting.abilities[0].left = MOST - 1;
    let told = b.unit_charges(0)[0].back_in.expect("one is missing");
    // The turns told are the turns of the unit's side that pass before the charge is back.
    let mut turns = 0;
    while !b.units[0].casting.recharge() {
        turns += 1;
        assert!(turns < 100, "it never came back");
    }
    assert_eq!(told, turns + 1);
    assert_eq!(b.unit_charges(0)[0].left, MOST);
}

#[test]
fn a_spent_spell_is_not_cast_and_is_cast_again_when_its_charge_is_back() {
    let mut b = battle();
    assert!(can_cast(&b), "a charge is left");
    b.units[0].casting.abilities[0].left = 0;
    assert!(!can_cast(&b), "all are spent");
    let mut turns = 0;
    while !b.units[0].casting.recharge() {
        turns += 1;
        assert!(turns < 100);
    }
    assert!(can_cast(&b), "a charge is back");
}
