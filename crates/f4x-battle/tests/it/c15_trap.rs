//! Class 15: Install Trap and the Trapped state (task 1120, `docs/warlord.md`): a unit sets a trap on its
//! own square that only its side sees, the first enemy that ends its turn on it is attacked and held,
//! and the units that cannot spring it are left alone.

use f4x_battle::battle::{Battle, BattleCommand, BattleError, BattleEvent};
use f4x_battle::battlemagic::caster::SpellAim;
use f4x_battle::battlemagic::error::SpellError;
use f4x_battle::testutil::{act, open_map, rich_caster, StubWorld, A, D};
use f4x_battle::unit::AbilityCast;
use f4x_battle::BattleUnit;
use f4x_battle::Side;
use f4x_def::content::Content;
use f4x_def::rules::stats::Stat;
use f4x_def::rules::target_error::TargetError;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::SpellId;
use std::sync::{Arc, OnceLock};

const TRAPPER: (u16, (i32, i32)) = (104 /* high_men_spearmen */, (10, 10));
const SPRUNG_ON: (i32, i32) = (10, 10);

/// The content of the sandbox: Install Trap is a Warlord spell, which the original's version (the
/// tests' usual content) does not have.
fn content() -> Arc<Content> {
    static CONTENT: OnceLock<Arc<Content>> = OnceLock::new();
    Arc::clone(CONTENT.get_or_init(|| Arc::new(f4x_def::testdir::shipped_base().clone())))
}

fn install_trap() -> SpellId {
    content()
        .rules
        .spells
        .id_numbered(256 /* install_trap */)
        .expect("Install Trap")
}

/// A battle of the sandbox's units on an open field, ours (the attacker's) first; the first turn has begun.
fn battle_of(ours: &[(u16, (i32, i32))], theirs: &[(u16, (i32, i32))], seed: u64) -> Battle {
    let content = content();
    let mut units = Vec::new();
    for (side, list) in [(Side::Attacker, ours), (Side::Defender, theirs)] {
        for &(number, cell) in list {
            let id = content.rules.units.id_numbered(number).expect("a unit");
            let mut unit = BattleUnit::from_def(&content.rules, id, side);
            unit.bind(&content);
            units.push(unit.at(cell));
        }
    }
    let mut battle = Battle::new(content, A, D, open_map(), units, seed);
    for side in [Side::Attacker, Side::Defender] {
        battle.set_caster(side, rich_caster());
    }
    let _ = battle.start();
    battle
}

/// The attacker's unit 0 has the spell as an ability with `charges`; the defender's unit 1 stands far away.
fn trapper(charges: u32) -> Battle {
    let mut b = battle_of(&[TRAPPER], &[(104 /* high_men_spearmen */, (16, 10))], 3);
    b.units[0].casting.abilities.push(AbilityCast {
        spell: install_trap(),
        max: charges,
        left: charges,
        recharge: 0,
        counter: 0,
    });
    b
}

fn set_trap(b: &mut Battle) -> Result<Vec<BattleEvent>, BattleError> {
    let world = StubWorld::sourced(b);
    act(
        b,
        &world,
        BattleCommand::UnitCast {
            unit: 0,
            spell: install_trap(),
            aim: SpellAim::None,
            mana: 0,
        },
    )
}

/// A victim the trap cannot fail to hurt and cannot kill: no defence, many moves (so many dice) and
/// more hit points than they can take.
fn soft_victim(b: &mut Battle) {
    b.units[1].force(Stat::Defense, 0);
    b.units[1].force(Stat::MaxHp, 10_000);
    b.units[1].force_moves(f4x_def::half_int::HalfInt::from_int(20));
}

/// Play the attacker's turn out and move the defender's unit 1 onto `SPRUNG_ON`, then end its turn.
fn defender_ends_on_the_trap(b: &mut Battle) -> Vec<BattleEvent> {
    b.apply(BattleCommand::EndTurn).expect("the attacker ends");
    b.units[0].cell = (5, 10);
    b.units[1].cell = SPRUNG_ON;
    b.apply(BattleCommand::EndTurn).expect("the defender ends")
}

fn sprung(events: &[BattleEvent]) -> Option<&BattleEvent> {
    events
        .iter()
        .find(|e| matches!(e, BattleEvent::TrapSprung { .. }))
}

#[test]
fn a_unit_sets_a_trap_under_itself_that_only_its_side_sees() {
    let mut b = trapper(1);
    let events = set_trap(&mut b).expect("it casts");
    assert!(events.iter().any(|e| matches!(
        e,
        BattleEvent::TrapSet { side: Side::Attacker, cell } if *cell == TRAPPER.1
    )));
    assert_eq!(b.traps_seen_by(Side::Attacker).count(), 1);
    assert_eq!(b.traps_seen_by(Side::Defender).count(), 0);
    assert!(b.has_trap(Side::Attacker, TRAPPER.1));
    assert_eq!(b.units[0].casting.abilities[0].left, 0, "a charge is used");
}

#[test]
fn a_second_trap_on_the_same_square_is_refused() {
    let mut b = trapper(2);
    set_trap(&mut b).expect("the first");
    b.units[0].refill_moves();
    b.units[0].attacked = false;
    assert_eq!(
        set_trap(&mut b).unwrap_err(),
        BattleError::Spell(SpellError::Target(TargetError::TrapThere))
    );
    assert_eq!(b.traps.len(), 1);
}

#[test]
fn a_wizard_does_not_cast_it() {
    let mut b = trapper(1);
    b.magic[Side::Attacker.index()].spells =
        vec![f4x_battle::battlemagic::wizard_cast::KnownSpell {
            spell: install_trap(),
            cost: 1,
            cut: 0,
        }];
    assert!(b.battle_spells(Side::Attacker).is_empty());
    let world = StubWorld::sourced(&b);
    let cast = BattleCommand::Cast {
        spell: install_trap(),
        aim: SpellAim::None,
        mana: 0,
    };
    assert!(matches!(
        act(&mut b, &world, cast),
        Err(BattleError::Spell(SpellError::Unsupported))
    ));
}

#[test]
fn the_first_enemy_that_ends_its_turn_on_a_trap_is_hurt_held_and_the_trap_is_gone() {
    let mut b = trapper(1);
    soft_victim(&mut b);
    set_trap(&mut b).expect("it casts");
    let hits = b.units[1].hit_points();
    let events = defender_ends_on_the_trap(&mut b);
    let Some(BattleEvent::TrapSprung {
        unit, dealt, held, ..
    }) = sprung(&events)
    else {
        panic!("the trap did not spring: {events:?}");
    };
    assert_eq!(*unit, 1);
    assert!(*dealt > 0 && *held);
    assert_eq!(b.units[1].hit_points(), hits - dealt);
    assert!(b.traps.is_empty(), "a trap springs once");
    assert_eq!(
        b.units[1].trapped,
        content().rules.battle.trap.trapped_turns
    );
}

#[test]
fn a_trapped_unit_cannot_move_or_act_for_the_turns_the_rules_say_and_then_is_free() {
    let turns = content().rules.battle.trap.trapped_turns;
    let mut b = trapper(1);
    soft_victim(&mut b);
    set_trap(&mut b).expect("it casts");
    defender_ends_on_the_trap(&mut b);
    for turn in 0..turns {
        // The attacker's turn, then the defender's begins.
        b.apply(BattleCommand::EndTurn).expect("the attacker ends");
        let u = &b.units[1];
        assert_eq!(b.active, Side::Defender);
        assert!(
            u.moves_left == 0 && u.attacked,
            "turn {turn}: the trapped unit has moves"
        );
        b.apply(BattleCommand::EndTurn).expect("the defender ends");
    }
    b.apply(BattleCommand::EndTurn).expect("the attacker ends");
    let u = &b.units[1];
    assert_eq!(u.trapped, 0);
    assert!(u.moves_left > 0 && !u.attacked, "the unit is free again");
}

#[test]
fn units_that_cannot_spring_a_trap_leave_it_standing() {
    let rules = &content().rules;
    let immune = rules
        .abilities
        .iter()
        .find(|(_, d)| d.trap_immune)
        .map(|(id, _)| id)
        .expect("an ability that gives trap immunity");
    for case in 0..3 {
        let mut b = trapper(1);
        soft_victim(&mut b);
        match case {
            0 => b.units[1].grant(immune),
            1 => b.units[1].put_flag(UnitFlag::Flies),
            _ => b.units[1].put_flag(UnitFlag::NonCorporeal),
        }
        set_trap(&mut b).expect("it casts");
        let events = defender_ends_on_the_trap(&mut b);
        assert!(sprung(&events).is_none(), "case {case}: the trap sprang");
        assert_eq!(b.traps.len(), 1, "case {case}");
        assert_eq!(b.units[1].trapped, 0, "case {case}");
    }
}

#[test]
fn a_trap_stays_while_no_enemy_ends_its_turn_on_it() {
    // The owner's own unit ends its turn on it.
    let mut b = trapper(1);
    set_trap(&mut b).expect("it casts");
    b.apply(BattleCommand::EndTurn).expect("the attacker ends");
    assert_eq!(b.traps.len(), 1);
    // The enemy does not end its turn there.
    b.apply(BattleCommand::EndTurn).expect("the defender ends");
    assert_eq!(b.traps.len(), 1);
}
