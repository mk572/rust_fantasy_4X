//! Class 15: Sapping Wall (task 1122, `docs/warlord.md`): a unit destroys a section of the city wall
//! and the units of the other side on it take a blow; the defenders of a walled city with no spell
//! charges of their own get the spell for the battle.

use f4x_battle::battle::{Battle, BattleCommand, BattleEvent};
use f4x_battle::battlemagic::caster::SpellAim;
use f4x_battle::map::BattleMap;
use f4x_battle::testutil::{act, open_map, rich_caster, StubWorld, A, D};
use f4x_battle::BattleUnit;
use f4x_battle::Side;
use f4x_def::content::Content;
use f4x_def::rules::stats::Stat;
use f4x_def::rules::SpellId;
use std::sync::{Arc, OnceLock};

const SPEARS: u16 = 104; // high_men_spearmen

/// The sandbox's content: Sapping Wall is a Warlord spell, which the original's version does not have.
fn content() -> Arc<Content> {
    static CONTENT: OnceLock<Arc<Content>> = OnceLock::new();
    Arc::clone(CONTENT.get_or_init(|| Arc::new(f4x_def::testdir::shipped_base().clone())))
}

fn sapping() -> SpellId {
    content()
        .rules
        .spells
        .id_numbered(261 /* sapping_wall */)
        .expect("Sapping Wall")
}

fn walled() -> BattleMap {
    let map = BattleMap::open(content().rules.battle.movement);
    map.with_city(true, content().rules.battle.city_wall)
}

/// Unit 0 is the attacker's, unit 1 the defender's, both spearmen; the first turn has begun.
fn battle(map: BattleMap) -> Battle {
    let content = content();
    let mut units = Vec::new();
    for (side, cell) in [(Side::Attacker, (3, 10)), (Side::Defender, (4, 10))] {
        let id = content.rules.units.id_numbered(SPEARS).expect("a unit");
        let mut u = BattleUnit::from_def(&content.rules, id, side);
        u.bind(&content);
        units.push(u.at(cell));
    }
    let mut b = Battle::new(content, A, D, map, units, 3);
    for side in [Side::Attacker, Side::Defender] {
        b.set_caster(side, rich_caster());
    }
    let _ = b.start();
    b
}

fn charges(b: &Battle, unit: usize) -> u32 {
    b.units[unit]
        .casting
        .abilities
        .iter()
        .filter(|a| a.spell == sapping())
        .map(|a| a.left)
        .sum()
}

#[test]
fn the_defenders_of_a_walled_city_get_one_charge_and_the_attackers_none() {
    let b = battle(walled());
    assert_eq!(charges(&b, 1), 1);
    assert_eq!(charges(&b, 0), 0);
}

#[test]
fn a_field_battle_gives_nobody_the_spell() {
    let b = battle(open_map());
    assert_eq!((charges(&b, 0), charges(&b, 1)), (0, 0));
}

#[test]
fn a_defender_with_charges_of_its_own_gets_none() {
    let content = content();
    let id = content.rules.units.id_numbered(SPEARS).expect("a unit");
    let mut own = BattleUnit::from_def(&content.rules, id, Side::Defender);
    own.bind(&content);
    own.casting.abilities.push(f4x_battle::unit::AbilityCast {
        spell: content
            .rules
            .spells
            .id_numbered(124 /* healing */)
            .expect("a spell"),
        max: 1,
        left: 1,
        recharge: 0,
        counter: 0,
    });
    let mut b = Battle::new(content.clone(), A, D, walled(), vec![own.at((4, 10))], 3);
    b.set_caster(Side::Defender, rich_caster());
    let _ = b.start();
    assert_eq!(charges(&b, 0), 0);
}

#[test]
fn sapping_wall_breaks_a_section_and_strikes_the_enemy_on_it() {
    let mut b = battle(walled());
    let section = b.map.standing_walls()[0];
    // The attacker stands on the section, whole and defenceless; the defender casts.
    b.units[0].cell = section;
    b.units[0].force(Stat::Defense, 0);
    b.units[0].force(Stat::MaxHp, 10_000);
    let before = b.units[0].hit_points();
    b.apply(BattleCommand::EndTurn).expect("the attacker ends");
    let world = StubWorld::sourced(&b);
    let events = act(
        &mut b,
        &world,
        BattleCommand::UnitCast {
            unit: 1,
            spell: sapping(),
            aim: SpellAim::Tile(section),
            mana: 0,
        },
    )
    .expect("it casts");
    assert!(!b.map.has_wall(section), "the section fell");
    assert!(events
        .iter()
        .any(|e| matches!(e, BattleEvent::WallDestroyed { cell } if *cell == section)));
    assert!(b.units[0].hit_points() < before, "the unit on it was hurt");
    assert_eq!(charges(&b, 1), 0);
}

#[test]
fn sapping_wall_leaves_the_casters_own_side_on_the_section_alone() {
    let mut b = battle(walled());
    let section = b.map.standing_walls()[0];
    b.units[0].force(Stat::MaxHp, 10_000);
    b.units[1].cell = section;
    b.units[1].force(Stat::Defense, 0);
    let before = b.units[1].hit_points();
    b.apply(BattleCommand::EndTurn).expect("the attacker ends");
    let world = StubWorld::sourced(&b);
    act(
        &mut b,
        &world,
        BattleCommand::UnitCast {
            unit: 1,
            spell: sapping(),
            aim: SpellAim::Tile(section),
            mana: 0,
        },
    )
    .expect("it casts");
    assert_eq!(b.units[1].hit_points(), before);
}

#[test]
fn a_wizard_cannot_cast_it() {
    let b = battle(walled());
    assert!(b
        .battle_spells(Side::Defender)
        .iter()
        .all(|s| s.spell != sapping()));
}
