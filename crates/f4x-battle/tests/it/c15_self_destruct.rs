//! Class 15: Big Red Button and Zeal (task 1123, `docs/warlord.md`): a unit at half its hit points or
//! fewer blows itself up and hurts every unit next to it; Zeal gives a unit First Strike and Negate
//! First Strike.

use f4x_battle::battle::{Battle, BattleCommand, BattleError, BattleEvent};
use f4x_battle::battlemagic::caster::SpellAim;
use f4x_battle::battlemagic::error::SpellError;
use f4x_battle::testutil::{act, open_map, rich_caster, StubWorld, A, D};
use f4x_battle::unit::AbilityCast;
use f4x_battle::BattleUnit;
use f4x_battle::Side;
use f4x_def::content::Content;
use f4x_def::rules::target_error::TargetError;
use f4x_def::rules::{Ability, SpellId};
use std::sync::{Arc, OnceLock};

const SPEARS: u16 = 104; // high_men_spearmen
const HOST: (i32, i32) = (10, 10);

/// The sandbox's content: both are Warlord spells, which the original's version does not have.
fn content() -> Arc<Content> {
    static CONTENT: OnceLock<Arc<Content>> = OnceLock::new();
    Arc::clone(CONTENT.get_or_init(|| Arc::new(f4x_def::testdir::shipped_base().clone())))
}

fn spell(number: u16) -> SpellId {
    content().rules.spells.id_numbered(number).expect("a spell")
}

/// Units: 0 the attacker's caster at `HOST`, 1 its friend next to it, 2 an enemy next to it, 3 an enemy two squares off.
fn battle(spell_number: u16) -> Battle {
    let content = content();
    let mut units = Vec::new();
    for (side, cell) in [
        (Side::Attacker, HOST),
        (Side::Attacker, (9, 10)),
        (Side::Defender, (11, 11)),
        (Side::Defender, (12, 10)),
    ] {
        let id = content.rules.units.id_numbered(SPEARS).expect("a unit");
        let mut u = BattleUnit::from_def(&content.rules, id, side);
        u.bind(&content);
        units.push(u.at(cell));
    }
    let mut b = Battle::new(content, A, D, open_map(), units, 3);
    for side in [Side::Attacker, Side::Defender] {
        b.set_caster(side, rich_caster());
    }
    let _ = b.start();
    b.units[0].casting.abilities.push(AbilityCast {
        spell: spell(spell_number),
        max: 1,
        left: 1,
        recharge: 0,
        counter: 0,
    });
    b
}

fn cast(b: &mut Battle, spell_number: u16, aim: SpellAim) -> Result<Vec<BattleEvent>, BattleError> {
    let world = StubWorld::sourced(b);
    act(
        b,
        &world,
        BattleCommand::UnitCast {
            unit: 0,
            spell: spell(spell_number),
            aim,
            mana: 0,
        },
    )
}

const BUTTON: u16 = 263;
const ZEAL: u16 = 262;

#[test]
fn a_healthy_unit_cannot_set_it_off() {
    let mut b = battle(BUTTON);
    assert_eq!(
        cast(&mut b, BUTTON, SpellAim::None).unwrap_err(),
        BattleError::Spell(SpellError::Target(TargetError::TooHealthy))
    );
}

#[test]
fn a_hurt_unit_blows_up_and_hurts_every_unit_next_to_it() {
    let mut b = battle(BUTTON);
    let rule = content().rules.battle.self_destruct;
    let half = b.units[0].max_hit_points() * rule.at_most_percent / 100;
    let whole = b.units[0].max_hit_points();
    b.units[0].set_lost(whole - half);
    let figures = |b: &Battle, i: usize| b.units[i].hit_points();
    let (friend, enemy, far) = (figures(&b, 1), figures(&b, 2), figures(&b, 3));
    let (friend_figs, enemy_figs) = (
        b.units[1].figures_start as i32,
        b.units[2].figures_start as i32,
    );
    cast(&mut b, BUTTON, SpellAim::None).expect("it casts");
    assert!(!b.units[0].is_active(), "the unit is gone");
    assert_eq!(
        friend - figures(&b, 1),
        friend.min(rule.damage_per_figure * friend_figs)
    );
    assert_eq!(
        enemy - figures(&b, 2),
        enemy.min(rule.damage_per_figure * enemy_figs)
    );
    assert_eq!(figures(&b, 3), far, "two squares away is out of reach");
}

#[test]
fn zeal_gives_first_strike_and_negate_first_strike() {
    let mut b = battle(ZEAL);
    // A unit that has neither ability yet (a spearman has First Strike).
    let (first, negate) = (
        Ability::new(22 /* first_strike */),
        Ability::new(47 /* negate_first_strike */),
    );
    let plain = content()
        .rules
        .units
        .defs()
        .iter()
        .find(|d| {
            !d.abilities.contains(&first)
                && !d.abilities.contains(&negate)
                && d.movement == f4x_def::rules::MovementType::Walking
        })
        .expect("a plain unit")
        .num;
    let mut u = BattleUnit::from_def(
        &content().rules,
        content().rules.units.id_numbered(plain).unwrap(),
        Side::Attacker,
    );
    u.bind(&content());
    b.units[1] = u.at((9, 10));
    let ids: Vec<Ability> = content()
        .rules
        .spells
        .get(spell(ZEAL))
        .effects
        .iter()
        .filter_map(|e| match e.effect {
            f4x_def::rules::effects::Effect::GrantAbility(a) => Some(a),
            _ => None,
        })
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(ids.iter().all(|&a| !b.units[1].abilities.contains(&a)));
    cast(&mut b, ZEAL, SpellAim::Unit(1)).expect("it casts");
    assert!(ids.iter().all(|&a| b.units[1].abilities.contains(&a)));
}

#[test]
fn a_wizard_cannot_cast_either() {
    let b = battle(BUTTON);
    let listed: Vec<SpellId> = b
        .battle_spells(Side::Attacker)
        .iter()
        .map(|s| s.spell)
        .collect();
    assert!(!listed.contains(&spell(BUTTON)));
}
