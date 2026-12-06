//! Class 14: the wizard's casts inside the battle (task 940): the spells the wizard knows and what
//! they cost come with the facts, a cast is checked and paid from the battle's own reserve, the
//! node and the enemy's Counter Magic can stop it, and a cast that changes the overland world comes
//! back pending for the game.

use f4x_battle::battle::{Battle, BattleError, BattleEvent};
use f4x_battle::battlemagic::caster::SpellAim;
use f4x_battle::battlemagic::error::SpellError;
use f4x_battle::battlemagic::spell_type::SpellType;
use f4x_battle::battlemagic::wizard_cast::KnownSpell;
use f4x_battle::testutil::{battle_of, battle_spells, content};
use f4x_battle::Side;
use f4x_def::rules::SpellId;

/// Two units face to face, the attacker's wizard knowing `spells` at their listed cost.
fn duel_knowing(spells: &[SpellId], cut: i32) -> Battle {
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (10, 10))],
        &[(104 /* high_men_spearmen */, (11, 10))],
        3,
    );
    let rules = &content().rules;
    b.magic[Side::Attacker.index()].spells = spells
        .iter()
        .map(|&spell| KnownSpell {
            spell,
            cost: rules.spells.get(spell).cost as i32,
            cut,
        })
        .collect();
    b
}

/// The first spell of the content that does damage to a unit.
fn bolt() -> SpellId {
    let rules = &content().rules;
    battle_spells()
        .into_iter()
        .find(|&s| {
            matches!(
                SpellType::of(s, rules.spells.get(s)),
                Some(SpellType::Damage { .. })
            )
        })
        .expect("a damage spell")
}

#[test]
fn a_spell_the_wizard_does_not_know_is_refused_and_one_it_knows_is_listed() {
    let spell = bolt();
    let mut b = duel_knowing(&[], 0);
    assert_eq!(
        b.cast(spell, SpellAim::Unit(1), 0).unwrap_err(),
        BattleError::Spell(SpellError::NotKnown)
    );
    assert!(b.legal_casts().is_empty());
    let b = duel_knowing(&[spell], 0);
    assert!(b
        .battle_spells(Side::Attacker)
        .iter()
        .any(|s| s.spell == spell && s.castable));
    let legal = b.legal_casts();
    let this = legal
        .iter()
        .find(|l| l.spell == spell)
        .expect("it is legal");
    assert!(this.aims.contains(&SpellAim::Unit(1)));
}

#[test]
fn a_cast_is_paid_from_the_battles_reserve_and_the_wizard_casts_once_a_turn() {
    let spell = bolt();
    let mut b = duel_knowing(&[spell], 0);
    let before = b.mana_of(Side::Attacker).expect("a wizard");
    let casting = b.cast(spell, SpellAim::Unit(1), 0).expect("a cast");
    let paid = match casting.events[0] {
        BattleEvent::SpellCast { side, mana, .. } => {
            assert_eq!(side, Side::Attacker);
            mana
        }
        ref other => panic!("the first event of a cast is its payment, not {other:?}"),
    };
    assert!(paid > f4x_def::half_int::HalfInt::ZERO);
    assert_eq!(b.mana_of(Side::Attacker), Some(before - paid));
    assert_eq!(
        b.cast(spell, SpellAim::Unit(1), 0).unwrap_err(),
        BattleError::Spell(SpellError::AlreadyCast)
    );
    assert!(b.legal_casts().is_empty(), "nothing more this turn");
}

#[test]
fn the_mana_put_in_beyond_the_cost_is_cut_by_the_wizards_reduction() {
    let rules = &content().rules;
    let spell = battle_spells()
        .into_iter()
        .find(|&s| SpellType::of(s, rules.spells.get(s)).is_some_and(|k| k.takes_extra_mana()))
        .expect("a spell that takes extra mana");
    let cost = rules.spells.get(spell).cost;
    let plain = duel_knowing(&[spell], 0);
    let cheap = duel_knowing(&[spell], 20);
    let (skill, pool) = plain.spell_price(Side::Attacker, spell, cost + 10).unwrap();
    assert_eq!((skill, pool), (cost as i32 + 10, cost as i32 + 10));
    let (skill, pool) = cheap.spell_price(Side::Attacker, spell, cost + 10).unwrap();
    assert_eq!((skill, pool), (cost as i32 + 8, cost as i32 + 10));
    assert_eq!(
        plain.spell_price(Side::Attacker, spell, cost - 1),
        Err(SpellError::TooLittle)
    );
}

#[test]
fn the_enemys_counter_magic_stops_a_cast_that_still_costs_what_it_cost() {
    let spell = bolt();
    let mut b = duel_knowing(&[spell], 0);
    b.counter_magic[Side::Defender.index()] = 100_000;
    let before = b.mana_of(Side::Attacker).expect("a wizard");
    let casting = b.cast(spell, SpellAim::Unit(1), 0).expect("a cast");
    assert!(casting
        .events
        .iter()
        .any(|e| matches!(e, BattleEvent::SpellCountered { .. })));
    assert!(b.mana_of(Side::Attacker) < Some(before), "the mana is gone");
    assert!(b.units[1].lost() == 0, "and the spell did nothing");
}

#[test]
fn a_dispel_takes_off_the_overland_spells_the_facts_name_and_the_outcome_says_which() {
    use f4x_battle::battle::facts::{Overland, OverlandSpell};
    use f4x_battle::testutil::StubWorld;
    let rules = &content().rules;
    let dispel = battle_spells()
        .into_iter()
        .find(|&s| {
            matches!(
                SpellType::of(s, rules.spells.get(s)),
                Some(SpellType::Dispel(_))
            )
        })
        .expect("a dispel");
    let held = bolt();
    let mut taken = 0;
    for seed in 0..20 {
        let mut b = duel_knowing(&[dispel], 0);
        b.rng = f4x_battle::rng::GameRng::new(seed);
        StubWorld::sourced(&b).install(&mut b);
        let caster = b.player_of(Side::Defender);
        let mut without = std::collections::BTreeMap::new();
        without.insert(1, b.units[1].sheet().clone());
        b.overland.insert(
            1,
            Overland {
                spells: vec![OverlandSpell {
                    spell: held,
                    caster,
                    difficulty: 1,
                    lock_difficulty: 0,
                }],
                without,
            },
        );
        let before = b.mana_of(Side::Attacker).expect("a wizard");
        let casting = b.cast(dispel, SpellAim::Unit(1), 50).expect("a cast");
        assert!(b.mana_of(Side::Attacker) < Some(before), "it is paid");
        let gone = b.units[1].dispelled.clone();
        let said = casting.events.iter().any(
            |e| matches!(e, BattleEvent::SpellDispelled { unit: 1, spells, .. } if *spells == gone),
        );
        assert!(said, "the event names what went: {:?}", casting.events);
        assert_eq!(b.outcome(rules).unit(1).expect("a source").dispelled, gone);
        taken += gone.len();
        // What is gone is not met again.
        if !gone.is_empty() {
            let again = b.dispel_unit(1, 1000, b.player_of(Side::Attacker));
            assert!(
                matches!(&again[0], BattleEvent::SpellDispelled { removed: 0, .. }),
                "{again:?}"
            );
        }
    }
    assert!(taken > 0, "a strong dispel takes an easy spell off");
}

#[test]
fn chaos_channels_mutates_a_unit_by_the_battles_dice_and_names_it_for_the_outcome() {
    use f4x_battle::testutil::StubWorld;
    let rules = &content().rules;
    let spell = battle_spells()
        .into_iter()
        .find(|&s| {
            matches!(
                SpellType::of(s, rules.spells.get(s)),
                Some(SpellType::Channel)
            )
        })
        .expect("chaos channels");
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..40 {
        let mut b = duel_knowing(&[spell], 0);
        b.rng = f4x_battle::rng::GameRng::new(seed);
        StubWorld::sourced(&b).install(&mut b);
        b.cast(spell, SpellAim::Unit(0), 0).expect("a cast");
        let u = &b.units[0];
        let m = u.mutation.expect("a normal unit is mutated");
        seen.insert(format!("{m:?}"));
        assert_eq!(u.realm, Some(f4x_def::rules::realm::Realm::Chaos));
        assert!(u.has(f4x_def::rules::Ability::new(
            rules.config.abilities.mutation.mutated
        )));
        assert_eq!(
            b.outcome(rules).unit(0).expect("a source").mutation,
            Some(m)
        );
        // It cannot be channelled again.
        assert_eq!(
            b.mutation_refusal(&b.units[0]),
            Some(f4x_def::rules::target_error::TargetError::AlreadyMutated)
        );
    }
    assert!(
        seen.len() > 1,
        "the dice choose among the mutations: {seen:?}"
    );
}
