//! Class 15: Budding (task 1121, `docs/warlord.md`): a goblin unit buds a copy of itself on a free
//! square. The bud keeps what the host has for good, not what it earned, has the host's share of
//! wounds, is a reinforcement and is not counted by a Warboss's horde.

use f4x_battle::battle::{Battle, BattleCommand, BattleError, BattleEvent};
use f4x_battle::battlemagic::caster::SpellAim;
use f4x_battle::testutil::{act, open_map, rich_caster, StubWorld, A, D};
use f4x_battle::unit::AbilityCast;
use f4x_battle::BattleUnit;
use f4x_battle::Side;
use f4x_def::content::Content;
use f4x_def::rules::SpellId;
use std::sync::{Arc, OnceLock};

const HOST: (u16, (i32, i32)) = (310 /* goblin_spearmen */, (10, 10));
const BUDDING: u16 = 257 /* budding_spearmen */;
const FREE: (i32, i32) = (9, 10);

/// The sandbox's content: Budding is a Warlord spell, which the original's version does not have.
fn content() -> Arc<Content> {
    static CONTENT: OnceLock<Arc<Content>> = OnceLock::new();
    Arc::clone(CONTENT.get_or_init(|| Arc::new(f4x_def::testdir::shipped_base().clone())))
}

fn spell() -> SpellId {
    content()
        .rules
        .spells
        .id_numbered(BUDDING)
        .expect("Budding")
}

/// The attacker's goblin spearmen, with a charge of the spell, against a far-off enemy.
fn budder() -> Battle {
    let content = content();
    let mut units = Vec::new();
    for (side, number, cell) in [
        (Side::Attacker, HOST.0, HOST.1),
        (Side::Defender, 104 /* high_men_spearmen */, (16, 10)),
    ] {
        let id = content.rules.units.id_numbered(number).expect("a unit");
        let mut unit = BattleUnit::from_def(&content.rules, id, side);
        unit.bind(&content);
        units.push(unit.at(cell));
    }
    // Units that come from the map have an overland unit behind them; only a bud has none.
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

fn bud(b: &mut Battle, cell: (i32, i32)) -> Result<Vec<BattleEvent>, BattleError> {
    let world = StubWorld::sourced(b);
    act(
        b,
        &world,
        BattleCommand::UnitCast {
            unit: 0,
            spell: spell(),
            aim: SpellAim::Tile(cell),
            mana: 0,
        },
    )
}

fn budded(events: &[BattleEvent]) -> usize {
    events
        .iter()
        .find_map(|e| match e {
            BattleEvent::Summoned { unit } => Some(*unit),
            _ => None,
        })
        .expect("a unit was summoned")
}

#[test]
fn a_unit_buds_a_copy_of_itself_on_a_free_square() {
    let mut b = budder();
    let events = bud(&mut b, FREE).expect("it casts");
    let id = budded(&events);
    let (host, copy) = (&b.units[0], &b.units[id]);
    assert_eq!(copy.unit_id, host.unit_id);
    assert_eq!((copy.cell, copy.side), (FREE, Side::Attacker));
    assert_eq!(copy.figures_start, host.figures_start);
    assert_eq!(host.casting.abilities[0].left, 0, "the charge is used");
}

#[test]
fn a_bud_is_a_reinforcement_a_warboss_does_not_count() {
    let mut b = budder();
    let id = budded(&bud(&mut b, FREE).expect("it casts"));
    assert!(b.units[id].is_reinforcement());
    assert!(!b.units[0].is_reinforcement());
}

#[test]
fn a_bud_keeps_the_hosts_enchantments_and_none_of_its_experience() {
    let mut b = budder();
    let ward = content()
        .rules
        .spells
        .id_numbered(124 /* healing */)
        .expect("a spell");
    b.units[0].sheet_mut().enchantments.push(ward);
    b.units[0].sheet_mut().xp = 5000;
    let id = budded(&bud(&mut b, FREE).expect("it casts"));
    assert_eq!(b.units[id].sheet().enchantments, vec![ward]);
    assert_eq!(b.units[id].sheet().xp, 0);
}

#[test]
fn a_bud_keeps_what_the_hosts_city_buildings_gave_it_and_nothing_else_of_a_building() {
    use f4x_def::rules::{ModOp, Modifier, Source, UnitGift};
    let mut b = budder();
    let rules = &content().rules;
    let (gifted, plain) = (
        rules.buildings.iter().find(|(_, d)| !d.trained.is_empty()),
        rules.buildings.iter().find(|(_, d)| d.trained.is_empty()),
    );
    let (gifted, gifts) = gifted.map(|(b, d)| (b, d.trained.clone())).expect("a gift");
    let plain = plain.map(|(b, _)| b).expect("a building without gifts");
    for g in &gifts {
        if let UnitGift::Modify {
            stat, op, value, ..
        } = *g
        {
            let m = Modifier::amount(stat, op, value, Source::Building(gifted));
            b.units[0].sheet_mut().modifiers.push(m);
        }
    }
    let other = Modifier::amount(
        f4x_def::rules::Stat::Melee,
        ModOp::Add,
        f4x_def::half_int::HalfInt::from_int(1),
        Source::Building(plain),
    );
    b.units[0].sheet_mut().modifiers.push(other);
    let id = budded(&bud(&mut b, FREE).expect("it casts"));
    let from = |u: usize, building| {
        b.units[u]
            .sheet()
            .modifiers
            .iter()
            .filter(|m| m.source == Source::Building(building))
            .count()
    };
    assert!(from(0, gifted) > 0);
    assert_eq!(from(id, gifted), from(0, gifted));
    assert_eq!(from(id, plain), 0);
}

#[test]
fn a_bud_has_the_hosts_share_of_wounds_and_never_more_hit_points() {
    let mut b = budder();
    let whole = b.units[0].max_hit_points();
    b.units[0].set_lost(whole / 2);
    let host_left = b.units[0].hit_points();
    let id = budded(&bud(&mut b, FREE).expect("it casts"));
    let left = b.units[id].hit_points();
    assert!(left >= 1, "a bud lives");
    assert!(
        left <= host_left,
        "{left} hit points against the host's {host_left}"
    );
    assert!(left < b.units[id].max_hit_points(), "it is wounded too");
}

#[test]
fn a_bud_is_refused_on_an_occupied_square() {
    let mut b = budder();
    assert!(bud(&mut b, HOST.1).is_err());
    assert_eq!(b.units.len(), 2);
}

#[test]
fn a_wizard_cannot_cast_it() {
    let b = budder();
    assert!(b
        .battle_spells(Side::Attacker)
        .iter()
        .all(|s| s.spell != spell()));
}

#[test]
fn a_warboss_does_not_count_the_buds_of_its_side() {
    let mut b = budder();
    let content = content();
    let (boss, _) = content
        .rules
        .abilities
        .iter()
        .find(|(_, a)| a.horde.is_some())
        .expect("an ability with a horde");
    b.units[0].grant(boss);
    let hit = |b: &Battle| b.field_bonus_for(&b.units[0]).hit_sides;
    let alone = hit(&b);
    assert!(alone > 0, "the boss's own race gets the horde");
    budded(&bud(&mut b, FREE).expect("it casts"));
    assert_eq!(hit(&b), alone, "a bud adds nothing to the horde");
}

#[test]
fn a_poison_bonus_strengthens_the_poison_touch_and_not_the_gaze() {
    use f4x_battle::special::SpecialAttacks;
    use f4x_def::rules::Ability;
    let touch = Ability::new(52 /* poison_touch */);
    let gaze = Ability::new(14 /* death_gaze */);
    let plain = SpecialAttacks::of_unit_with(&[touch, gaze], &[], 2, 0);
    let more = SpecialAttacks::of_unit_with(&[touch, gaze], &[], 2, 1);
    assert_eq!(more.poison, plain.poison + 1);
    assert_eq!(more.penalty, plain.penalty);
    // A unit with no poison of its own has the bonus as its strength once it has the touch.
    assert_eq!(SpecialAttacks::of_unit_with(&[touch], &[], 0, 1).poison, 1);
    // Without the touch the bonus is nothing.
    assert_eq!(SpecialAttacks::of_unit_with(&[gaze], &[], 2, 1).poison, 0);
}
