//! Class 13: behaviour, one rule and its outcome (`docs/f4x-battle-test-design.md`), from the old
//! suite's `tests/it/battle.rs` without the tests classes 1 to 12 replace (the table in the design), on `testutil`.
//!
//! The battle's own rules, fought on real units of the shipped content on an open field: moving,
//! attacking, turns, fleeing, merging, teleporting, deployment, nodes, gazes, life steal, webs,
//! binding and seizing, vortices, invisibility and the legal commands.
//!
//! Tests: this is the test file; the units come from `f4x_battle::testutil`.

use f4x_battle::battle::{Battle, BattleCommand, BattleError, BattleEvent};
use f4x_battle::battlemagic::caster::BattleCaster;
use f4x_battle::battlemagic::field::Field;
use f4x_battle::map::distance;
use f4x_battle::map::{Cell, Pos};
use f4x_battle::special::SpecialAttacks;
use f4x_battle::testutil::*;
use f4x_battle::{BattleUnit, Side, Status};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::attack_nature::{AttackNature, Mode};
use f4x_def::rules::damage_type::{DamageType, DamageTypes, RangedKind};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::{Ability, SpellId};
use f4x_def::testdir::{shipped, TestResult};

#[test]
fn a_new_battle_starts_with_the_attacker_and_full_moves() -> TestResult {
    let b = battle_of(
        &[(104 /* high_men_spearmen */, (3, 10))],
        &[(104 /* high_men_spearmen */, (17, 10))],
        1,
    );
    assert_eq!(b.active, Side::Attacker);
    assert_eq!(b.turn, 1);
    assert_eq!(b.winner, None);
    assert_eq!(b.unit(0).ok_or("unit is missing")?.id, 0);
    assert_eq!(b.unit(1).ok_or("unit is missing")?.id, 1);
    assert_eq!(
        b.unit(0).ok_or("unit is missing")?.moves_left,
        b.unit(0).ok_or("unit is missing")?.moves
    );
    assert_eq!(b.player_of(Side::Attacker), A);
    assert_eq!(b.player_of(Side::Defender), D);
    assert_eq!(b.active_units(Side::Attacker).count(), 1);
    assert_eq!(b.unit_at((17, 10)).ok_or("unit_at is missing")?.id, 1);
    assert!(b.unit_at((9, 9)).is_none());
    Ok(())
}

#[test]
fn a_melee_attack_hurts_both_sides_and_costs_half_the_allowance() -> TestResult {
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (9, 10))],
        &[(104 /* high_men_spearmen */, (10, 10))],
        3,
    );
    let (ours, theirs) = (b.units[0].hit_points(), b.units[1].hit_points());
    let events = b
        .apply(BattleCommand::Attack { unit: 0, target: 1 })
        .map_err(|e| format!("{e:?}"))?;
    let BattleEvent::Attacked { dealt, taken, .. } = events[0] else {
        return Err(format!("{events:?}").into());
    };
    assert_eq!(
        b.unit(1).ok_or("unit is missing")?.hit_points(),
        theirs - dealt
    );
    assert_eq!(
        b.unit(0).ok_or("unit is missing")?.hit_points(),
        ours - taken
    );
    // The blow costs half the allowance; what is left may strike again, and with none left
    // there is no attack (ReMoM `Battle_Unit_Attack`, wiki "Melee Attack").
    let me = b.unit(0).ok_or("unit is missing")?;
    assert!(!me.attacked);
    assert_eq!(me.moves_left, me.moves - me.moves.half());
    while b.unit(0).ok_or("unit is missing")?.moves_left > 0 {
        b.apply(BattleCommand::Attack { unit: 0, target: 1 })
            .map_err(|e| format!("{e:?}"))?;
        if !b.unit(1).ok_or("unit is missing")?.is_active() {
            return Ok(());
        }
    }
    assert_eq!(
        b.apply(BattleCommand::Attack { unit: 0, target: 1 }),
        Err(BattleError::NoMovesLeft)
    );
    Ok(())
}

#[test]
fn turns_alternate_and_moves_come_back() -> TestResult {
    let mut b = battle_of(
        &[(107 /* high_men_cavalry */, (3, 10))],
        &[(107 /* high_men_cavalry */, (17, 10))],
        1,
    );
    b.apply(BattleCommand::Move {
        unit: 0,
        to: (5, 10),
    })
    .map_err(|e| format!("{e:?}"))?;
    assert_eq!(b.unit(0).ok_or("unit is missing")?.moves_left, 0);
    let e = b
        .apply(BattleCommand::EndTurn)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        e,
        vec![BattleEvent::TurnStarted {
            side: Side::Defender,
            turn: 1
        }]
    );
    assert_eq!(b.active, Side::Defender);
    b.apply(BattleCommand::Move {
        unit: 1,
        to: (15, 10),
    })
    .map_err(|e| format!("{e:?}"))?;
    let e = b
        .apply(BattleCommand::EndTurn)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        e,
        vec![BattleEvent::TurnStarted {
            side: Side::Attacker,
            turn: 2
        }]
    );
    assert_eq!(b.turn, 2);
    assert_eq!(
        b.unit(0).ok_or("unit is missing")?.moves_left,
        b.unit(0).ok_or("unit is missing")?.moves,
        "refreshed"
    );
    Ok(())
}

#[test]
fn fleeing_hands_the_battle_to_the_other_side() -> TestResult {
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (3, 10))],
        &[(104 /* high_men_spearmen */, (17, 10))],
        1,
    );
    let e = b.apply(BattleCommand::Flee).map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        e[0],
        BattleEvent::Fled {
            side: Side::Attacker
        }
    );
    assert_eq!(
        e.last(),
        Some(&BattleEvent::Ended {
            winner: Side::Defender
        })
    );
    assert_eq!(b.unit(0).ok_or("unit is missing")?.status, Status::Fled);
    Ok(())
}

/// 1.50 note 747: a ranged attack uses up all the unit's movement, as a melee attack does.
#[test]
fn a_ranged_attack_uses_up_the_rest_of_the_movement() -> TestResult {
    let mut b = battle_of(
        &[(101 /* high_elf_longbowmen */, (3, 10))],
        &[(151 /* troll_settlers */, (8, 10))],
        1,
    );
    assert!(b.unit(0).ok_or("no unit")?.moves_left > 0);
    b.apply(BattleCommand::Shoot { unit: 0, target: 1 })
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(b.unit(0).ok_or("no unit")?.moves_left, 0);
    Ok(())
}

#[test]
fn merging_needs_the_ability_and_half_a_move() -> TestResult {
    let mut b = merging_battle();
    assert_eq!(
        b.apply(BattleCommand::Merge { unit: 1 }),
        Err(BattleError::CannotMerge),
        "no Merging"
    );
    b.apply(BattleCommand::Done { unit: 0 })
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        b.apply(BattleCommand::Merge { unit: 0 }),
        Err(BattleError::CannotMerge),
        "no move left"
    );
    // Half a move is enough.
    let mut b = merging_battle();
    b.units[0].set_moves_left(HalfInt::from_raw(1));
    assert!(b.units[0].moves_left > 0);
    b.apply(BattleCommand::Merge { unit: 0 })
        .map_err(|e| format!("{e:?}"))?;
    Ok(())
}

#[test]
fn a_teleporter_cannot_go_into_rock_and_a_walker_cannot_teleport() {
    let mut b = battle_of(
        &[(175 /* unicorns */, (3, 10))],
        &[(104 /* high_men_spearmen */, (17, 10))],
        1,
    );
    b.map.set((10, 10), Cell::Blocked);
    assert_eq!(
        b.apply(BattleCommand::Move {
            unit: 0,
            to: (10, 10)
        }),
        Err(BattleError::Unreachable)
    );
    let mut w = battle_of(
        &[(104 /* high_men_spearmen */, (3, 10))],
        &[(104 /* high_men_spearmen */, (17, 10))],
        1,
    );
    assert_eq!(
        w.apply(BattleCommand::Move {
            unit: 0,
            to: (15, 3)
        }),
        Err(BattleError::Unreachable)
    );
}

#[test]
fn units_deploy_melee_first_and_shooters_behind_them() {
    use f4x_battle::map::deployment_order;
    // Spearmen and bowmen, alternately.
    let all = battle_of(
        &[
            (104 /* high_men_spearmen */, (3, 10)),
            (106 /* high_men_bowmen */, (3, 11)),
        ],
        &[(104 /* high_men_spearmen */, (17, 10))],
        1,
    );
    let (melee, shooter) = (
        unit_of(&all, 104 /* high_men_spearmen */),
        unit_of(&all, 106),
    );
    let units: Vec<BattleUnit> = (0..8)
        .map(|i| {
            if i % 2 == 0 {
                shooter.clone()
            } else {
                melee.clone()
            }
        })
        .collect();
    let rules = &content().rules.battle.deployment;
    assert_eq!(
        deployment_order(&units, rules),
        vec![1, 3, 5, 7, 0, 2, 4, 6]
    );
    // Six shooters and one melee unit: the two strongest in melee move up front. The shooters
    // are bowmen of growing strength in melee: 1, 2, 3, 4, 8 and 10.
    let shooters = [
        106, // high_men_bowmen
        49,  // beastmen_bowmen
        86,  // gnoll_bowmen
        123, // lizardman_javelineers
        65,  // dark_elf_nightmares
        126, // lizardman_dragon_turtle
    ];
    let mut army: Vec<(u16, Pos)> = vec![(104 /* high_men_spearmen */, (3, 9))];
    army.extend(
        shooters
            .iter()
            .enumerate()
            .map(|(i, &n)| (n, (3, 10 + i as i32))),
    );
    let all = battle_of(&army, &[(104 /* high_men_spearmen */, (17, 10))], 1);
    let mut units = vec![unit_of(&all, 104 /* high_men_spearmen */)];
    units.extend(shooters.iter().map(|&n| unit_of(&all, n)));
    let melee: Vec<i32> = units.iter().map(|u| u.own_melee).collect();
    assert!(melee[1..].windows(2).all(|w| w[0] < w[1]), "{melee:?}");
    assert_eq!(deployment_order(&units, rules), vec![0, 6, 5, 1, 2, 3, 4]);
}

#[test]
fn a_nodes_aura_helps_its_realms_creatures_on_both_sides() {
    // A chaos creature with a ranged attack against a nature creature.
    let mut b = battle_of(
        &[(159 /* chaos_spawn */, (3, 10))],
        &[(180 /* sprites */, (17, 10))],
        4,
    );
    let now = |b: &Battle, i: usize| {
        let u = b.now(i).unwrap();
        (
            u.melee(),
            u.ranged() + u.thrown(),
            u.defense(),
            u.resistance(),
        )
    };
    let (melee, ranged, defense, resist) = now(&b, 0);
    let theirs = now(&b, 1);
    b.node_aura = Some(Realm::Chaos);
    let plus = rules().node_aura_bonus;
    assert_eq!(
        now(&b, 0),
        (melee + plus, ranged + plus, defense + plus, resist + plus)
    );
    assert_eq!(now(&b, 1), theirs);
    // Gone with the aura, with nothing to take off.
    b.node_aura = None;
    assert_eq!(now(&b, 0), (melee, ranged, defense, resist));
}

#[test]
fn the_log_names_the_immunity_that_stopped_a_shot() {
    // Longbowmen against a necromancer: the arrow is stopped by missile immunity (a missile).
    let proof = battle_of(
        &[(101 /* high_elf_longbowmen */, (3, 10))],
        &[(32 /* necromancer */, (5, 10))],
        1,
    );
    let mut b = reseeded(&proof, 1);
    let events = b
        .apply(BattleCommand::Shoot { unit: 0, target: 1 })
        .expect("apply succeeds");
    assert!(
        events.iter().any(|e| matches!(
            e,
            BattleEvent::Unharmed {
                attacker: 0,
                defender: 1,
                by: DamageType::Missile
            }
        )),
        "{events:?}"
    );
    // Without the immunity nothing is reported as stopped.
    let open = without(&proof, 1, 43 /* missile_immunity */);
    let events = reseeded(&open, 1)
        .apply(BattleCommand::Shoot { unit: 0, target: 1 })
        .expect("apply succeeds");
    assert!(
        !events
            .iter()
            .any(|e| matches!(e, BattleEvent::Unharmed { .. })),
        "{events:?}"
    );
}

#[test]
fn a_defender_with_a_gaze_stones_the_attackers_before_they_strike() -> TestResult {
    // Spearmen attack a basilisk.
    let start = battle_of(
        &[(104 /* high_men_spearmen */, (3, 10))],
        &[(182 /* basilisk */, (4, 10))],
        1,
    );
    let figures = start.units[0].figures;
    let plain = without(&start, 1, 63 /* stoning_gaze */);
    let (mut lost, mut gazeless_lost) = (0, 0);
    for seed in 0..100 {
        for (battle, total) in [(&start, &mut lost), (&plain, &mut gazeless_lost)] {
            let mut b = reseeded(battle, seed);
            b.apply(BattleCommand::Attack { unit: 0, target: 1 })
                .map_err(|e| format!("{e:?}"))?;
            *total += figures - b.unit(0).ok_or("unit is missing")?.figures;
        }
    }
    // The basilisk's blows kill figures too; the gaze adds to them.
    assert!(lost * 2 > gazeless_lost * 3, "{lost} vs {gazeless_lost}");
    Ok(())
}

#[test]
fn a_gaze_works_when_the_attack_strength_is_down_to_zero() -> TestResult {
    // A basilisk under Weakness or Mind Storm has no ranged strength left, but its gaze does
    // not need any (1.50 note 153).
    let mut start = battle_of(
        &[(104 /* high_men_spearmen */, (3, 10))],
        &[(182 /* basilisk */, (4, 10))],
        1,
    );
    start.units[1].force(f4x_def::rules::stats::Stat::Ranged, 0);
    let mut plain = without(&start, 1, 63 /* stoning_gaze */);
    plain.units[1].force(f4x_def::rules::stats::Stat::Ranged, 0);
    let figures = start.units[0].figures;
    let (mut lost, mut gazeless_lost) = (0, 0);
    for seed in 0..100 {
        for (battle, total) in [(&start, &mut lost), (&plain, &mut gazeless_lost)] {
            let mut b = reseeded(battle, seed);
            b.apply(BattleCommand::Attack { unit: 0, target: 1 })
                .map_err(|e| format!("{e:?}"))?;
            *total += figures - b.unit(0).ok_or("unit is missing")?.figures;
        }
    }
    assert!(lost * 2 > gazeless_lost * 3, "{lost} vs {gazeless_lost}");
    Ok(())
}

#[test]
fn a_life_stealing_shot_heals_the_shooter() -> TestResult {
    // A demon lord, hurt, shoots a spearman.
    let mut start = battle_of(
        &[(173 /* demon_lord */, (3, 10))],
        &[(104 /* high_men_spearmen */, (5, 10))],
        1,
    );
    start.units[0].set_front_damage(8);
    let mut healed = 0;
    for seed in 0..50 {
        let mut b = reseeded(&start, seed);
        b.apply(BattleCommand::Shoot { unit: 0, target: 1 })
            .map_err(|e| format!("{e:?}"))?;
        healed += 8 - b.unit(0).ok_or("unit is missing")?.front_damage;
    }
    assert!(healed > 0);
    Ok(())
}

#[test]
fn a_spell_save_makes_the_resistance_checks_of_the_cast_harder() {
    // War bears have a resistance of 6.
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (1, 1))],
        &[(179 /* war_bears */, (5, 5))],
        3,
    );
    let resisted = |b: &mut Battle| (0..200).filter(|_| !b.resist_fails(1, None, 0)).count();
    assert!(resisted(&mut b) > 50);
    b.save_penalty = 10;
    assert_eq!(resisted(&mut b), 0);
}

#[test]
fn a_spell_caster_shoots_with_its_mana_and_mana_leak_costs_a_shot() -> TestResult {
    // An efreet casts fireballs: twenty mana, three a shot.
    let mut b = battle_of(
        &[(162 /* efreet */, (3, 10))],
        &[(104 /* high_men_spearmen */, (4, 10))],
        1,
    );
    let (mana, ammo) = (b.units[0].mana, b.units[0].ammo);
    assert!(mana >= 20 && ammo > 2);
    b.apply(BattleCommand::Shoot { unit: 0, target: 1 })
        .map_err(|e| format!("{e:?}"))?;
    let u = b.unit(0).ok_or("unit is missing")?;
    let (shot, leak) = (rules().shot_mana, rules().mana_leak_drain);
    assert_eq!(
        (u.mana, u.ammo),
        (mana - shot, ammo - 1),
        "a shot costs mana"
    );
    // Mana leak takes mana, and the shots follow it.
    b.units[0].leak_mana(leak, &shipped().rules);
    let u = b.unit(0).ok_or("unit is missing")?;
    assert_eq!(u.mana, mana - shot - leak);
    assert_eq!(u.ammo, (ammo - 1).min((mana - shot - leak) / shot));
    // With no mana left it cannot shoot.
    b.units[0].leak_mana(1000, &shipped().rules);
    assert_eq!(
        (
            b.unit(0).ok_or("unit is missing")?.mana,
            b.unit(0).ok_or("unit is missing")?.ammo
        ),
        (0, 0)
    );
    // A unit with spell shots but no mana of its own (the magicians) simply loses one.
    let mut plain = unit_as(51 /* beastmen_magicians */, Side::Attacker);
    let shots = plain.ammo;
    assert_eq!(plain.mana, 0);
    plain.leak_mana(leak, &shipped().rules);
    assert_eq!((plain.mana, plain.ammo), (0, shots - 1));
    plain.put_ranged_kind(RangedKind::Missile);
    plain.leak_mana(leak, &shipped().rules);
    assert_eq!(plain.ammo, shots - 1, "arrows are not spell shots");
    Ok(())
}

#[test]
fn healing_cannot_bring_back_what_was_destroyed() {
    // Four troll figures.
    let mut u = unit_as(147 /* troll_spearmen */, Side::Attacker);
    let (figures, h) = (u.figures_start, u.hits);
    assert_eq!(u.figures, figures);
    // One figure lost to destruction, one to ordinary blows.
    u.set_figures(figures - 2);
    u.record(f4x_battle::attack::Damage {
        points: 2 * h,
        kills: 2,
        gone: h,
        ..Default::default()
    });
    assert_eq!(u.healable(), h);
    assert_eq!(
        u.heal_points(20 * h, false),
        h,
        "only the ordinary damage comes back"
    );
    assert_eq!(u.figures, figures - 1);
    assert_eq!(u.healable(), 0);
    assert_eq!(u.damage_kinds, [0, 0, h]);
    // Life steal can overheal, but not past the figures it has: the surplus becomes extra hits.
    let gained = u.heal_points(h + figures as i32, true);
    // One figure comes back, the rest is one more hit point for each of the figures.
    assert_eq!(
        (gained, u.figures, u.extra_hits()),
        (h + figures as i32, figures, 1)
    );
    assert_eq!(u.healable(), 0, "the destroyed damage is still there");
}

#[test]
fn extra_hits_do_not_count_as_the_units_real_strength() {
    // War bears: two figures.
    let mut u = unit_as(179 /* war_bears */, Side::Attacker);
    let max = u.max_hit_points();
    assert_eq!(u.figures_start, 2);
    u.heal_points(4, true);
    assert_eq!(u.extra_hits(), 2);
    assert_eq!(u.hit_points(), max + 4);
    assert_eq!(u.max_hit_points(), max, "the real maximum stays");
}

#[test]
fn a_vortex_crushes_the_unit_it_lands_on_and_is_steered_once_a_turn_by_its_owner() -> TestResult {
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (3, 10))],
        &[(104 /* high_men_spearmen */, (11, 10))],
        5,
    );
    let before = b.unit(1).ok_or("unit is missing")?.hit_points();
    b.make_vortex(Side::Attacker, (10, 10));
    assert!(b.is_occupied((10, 10)));
    assert!(!b.can_make_vortex((10, 10)), "not on another vortex");
    assert!(!b.can_make_vortex((11, 10)), "not on a unit");
    // Only a square next to it, and only its owner.
    assert_eq!(
        b.apply(BattleCommand::MoveVortex {
            index: 0,
            to: (13, 10)
        }),
        Err(BattleError::Unreachable)
    );
    let events = b
        .apply(BattleCommand::MoveVortex {
            index: 0,
            to: (11, 10),
        })
        .map_err(|e| format!("{e:?}"))?;
    assert!(events
        .iter()
        .any(|e| matches!(e, BattleEvent::VortexMoved { to: (11, 10), .. })));
    let after = b.unit(1).map_or(0, |u| u.hit_points());
    assert!(
        after < before || !b.unit(1).ok_or("unit is missing")?.is_active(),
        "{before} -> {after}"
    );
    // Once a turn.
    assert_eq!(
        b.apply(BattleCommand::MoveVortex {
            index: 0,
            to: (11, 11)
        }),
        Err(BattleError::NotYours)
    );
    Ok(())
}

/// Task 711: the Magic Vortex does nothing to a magic-immune unit it lands on or passes.
#[test]
fn a_vortex_does_nothing_to_a_magic_immune_unit() -> TestResult {
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (3, 10))],
        &[(113 /* high_men_paladins */, (11, 10))],
        5,
    );
    let before = b.unit(1).ok_or("unit is missing")?.hit_points();
    b.make_vortex(Side::Attacker, (10, 10));
    b.apply(BattleCommand::MoveVortex {
        index: 0,
        to: (11, 10),
    })
    .map_err(|e| format!("{e:?}"))?;
    let after = b.unit(1).ok_or("unit is missing")?.hit_points();
    assert_eq!(after, before, "magic immunity turns the vortex away");
    Ok(())
}

#[test]
fn an_invisible_unit_shows_after_it_attacks_until_its_next_turn_and_to_those_who_see_through(
) -> TestResult {
    // Whatever the dice: a second spearman far off keeps the battle going if the strike kills the
    // first.
    for seed in 0..f4x_def::testdir::sample(64, 8) as u64 {
        let mut b = battle_of(
            &[
                (104 /* high_men_spearmen */, (3, 10)),
                (104 /* high_men_spearmen */, (0, 0)),
            ],
            &[(167 /* night_stalker */, (5, 10))],
            seed,
        );
        let stalker = 2;
        b.apply(BattleCommand::EndTurn)
            .map_err(|e| format!("{e:?}"))?;
        // The night stalker walks up to the spearman and strikes it.
        b.apply(BattleCommand::Move {
            unit: stalker,
            to: (4, 10),
        })
        .map_err(|e| format!("{e:?}"))?;
        b.apply(BattleCommand::Attack {
            unit: stalker,
            target: 0,
        })
        .map_err(|e| format!("{e:?}"))?;
        assert!(b.units[stalker].revealed, "seed {seed}");
        b.units[0].cell = (3, 3); // out of reach of its square, so only the strike shows it
        assert!(
            b.seen_by(Side::Attacker, stalker),
            "seed {seed}: seen after attacking"
        );
        b.apply(BattleCommand::EndTurn)
            .map_err(|e| format!("{e:?}"))?;
        assert!(
            b.seen_by(Side::Attacker, stalker),
            "seed {seed}: still seen on the enemy turn"
        );
        b.apply(BattleCommand::EndTurn)
            .map_err(|e| format!("{e:?}"))?;
        assert!(
            !b.units[stalker].revealed,
            "seed {seed}: hidden again when its own turn begins"
        );
        assert!(!b.seen_by(Side::Attacker, stalker), "seed {seed}");
    }
    // Skeletons are immune to illusions: they see it from the start.
    let b = battle_of(
        &[(165 /* skeletons */, (3, 10))],
        &[(167 /* night_stalker */, (17, 10))],
        1,
    );
    assert!(
        b.seen_by(Side::Attacker, 1),
        "a unit immune to illusions sees it"
    );
    Ok(())
}

#[test]
fn invisibility_that_begins_in_battle_hides_the_unit_at_once() {
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (3, 10))],
        &[(104 /* high_men_spearmen */, (17, 10))],
        1,
    );
    assert!(b.seen_by(Side::Attacker, 1));
    b.units[1].revealed = true;
    b.raise_field(
        Side::Defender,
        Field::MassInvisibility,
        SpellId::new(73 /* mass_invisibility */),
    );
    b.note_invisibility();
    assert!(!b.units[1].revealed);
    assert!(!b.seen_by(Side::Attacker, 1));
}

/// Patch 1.50, note 177: a unit that resists Call Chaos's Disintegrate is not destroyed. The spell
/// is Disintegrate's own effect (the whole unit goes when its resistance is under 10), and a Great
/// Drake (resistance 12) shrugs it off while spearmen do not.
#[test]
fn disintegrate_as_call_chaos_throws_it_spares_the_unit_that_resists() -> TestResult {
    let mut b = battle_of(
        &[(164, (0, 0))],
        &[(104 /* high_men_spearmen */, (20, 20))],
        1,
    );
    let drake = b
        .units
        .iter()
        .position(|u| u.side == Side::Attacker)
        .ok_or("no drake")?;
    let spearmen = b
        .units
        .iter()
        .position(|u| u.side == Side::Defender)
        .ok_or("no spearmen")?;
    let spared = b
        .spell_slay(drake, Realm::Chaos, 0, &[], Some(10))
        .ok_or("immune")?;
    assert_eq!(spared.points, 0, "the drake resists");
    assert!(b.units[drake].is_active());
    let slain = b
        .spell_slay(spearmen, Realm::Chaos, 0, &[], Some(10))
        .ok_or("immune")?;
    assert!(slain.points > 0 && !b.units[spearmen].is_active());
    Ok(())
}

/// 1.50 note 720: a reserve that holds exactly what a spell costs, halves included (x0.5, x1.5,
/// x2.5 make them), casts it, and one half point less does not.
#[test]
fn a_reserve_that_exactly_pays_a_spell_casts_it_at_any_distance() {
    let half = HalfInt::from_raw(1);
    for range in [5, 10, 15, 20, 25, 30] {
        for cost in 1..=20 {
            let paying = BattleCaster::new(100, 0, range).mana_for(cost);
            assert_eq!(
                paying.raw(),
                cost * range / 5,
                "x{range}: {cost} costs exactly"
            );
            let caster = BattleCaster::with_mana(100, paying, range);
            assert!(
                caster.affordable() >= cost,
                "x{range}: {paying} pays {cost}"
            );
            let short = BattleCaster::with_mana(100, paying - half, range);
            assert!(
                short.affordable() < cost,
                "x{range}: less than {paying} pays {cost}"
            );
        }
    }
}

#[test]
fn flame_blade_and_the_flaming_power_add_fire_dice() {
    use f4x_def::rules::effects::Effect;
    use f4x_def::rules::stats::{ModOp, Stat};
    let rules = &shipped().rules;
    // Flame Blade: the dice it adds to the blow and to the shot are fire.
    let spell = rules
        .spells
        .iter()
        .find(|(_, s)| s.id == "flame_blade")
        .map(|(_, s)| s)
        .expect("the Flame Blade spell");
    let fire = DamageTypes::of(&[DamageType::Fire]);
    let added = |stat| {
        spell
            .effects
            .iter()
            .filter_map(|e| match &e.effect {
                Effect::Modify {
                    stat: s,
                    op: ModOp::Add,
                    value,
                    types,
                } if *s == stat => Some((value.floor(), *types)),
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    for stat in [Stat::Melee, Stat::Ranged] {
        let dice = added(stat);
        assert!(!dice.is_empty() && dice.iter().all(|(n, t)| *n > 0 && *t == fire));
    }
    // Flaming: its whole bonus is fire.
    let flaming = rules
        .item_powers
        .iter()
        .find(|(_, p)| p.id == "flaming")
        .map(|(_, p)| p)
        .expect("the Flaming power");
    assert_eq!(flaming.bonus_types, vec![DamageType::Fire]);
    assert!(flaming.melee_bonus > 0);
}

/// A Vampiric weapon (life steal given by an item) costs the target no more resistance than the
/// unit's own level does, as in the original and on the wiki.
#[test]
fn an_item_gives_life_steal_no_extra_penalty() {
    let level = 3;
    let innate = SpecialAttacks::of_unit(&[Ability::new(34 /* life_steal */)], &[], level, 0);
    let given = SpecialAttacks::of_unit(
        &[Ability::new(34 /* life_steal */)],
        &[Ability::new(34 /* life_steal */)],
        level,
        0,
    );
    assert_eq!(given.penalty, innate.penalty, "the same penalty");
    assert_eq!(given.penalty, level, "the unit's own level, nothing more");
}

/// Hit points that unit 1 of the battle `start` lost over many one-round fights from different
/// seeds: unit 0 strikes (or shoots) at it.
fn damage_over_seeds(start: &Battle, shoot: bool) -> i32 {
    let mut total = 0;
    for seed in 0..300 {
        let mut b = reseeded(start, seed);
        let command = if shoot {
            BattleCommand::Shoot { unit: 0, target: 1 }
        } else {
            BattleCommand::Attack { unit: 0, target: 1 }
        };
        b.apply(command).expect("apply succeeds");
        total += b.unit(1).expect("unit succeeds").max_hit_points()
            - b.unit(1).expect("unit succeeds").hit_points();
    }
    total
}

#[test]
fn archers_shoot_with_ammunition_and_range_costs_accuracy() -> TestResult {
    // Longbowmen against a lone troll settler, who has the hit points to take every volley.
    let battle = |range: i32| {
        battle_of(
            &[(101 /* high_elf_longbowmen */, (3, 10))],
            &[(151 /* troll_settlers */, (3 + range, 10))],
            1,
        )
    };
    let (near, far) = (battle(1), battle(9));
    // Average damage at point blank against far away over many seeds.
    let mut near_total = 0;
    let mut far_total = 0;
    for seed in 0..200 {
        let (mut near, mut far) = (reseeded(&near, seed), reseeded(&far, seed));
        let BattleEvent::Shot { dealt: n, .. } = near
            .apply(BattleCommand::Shoot { unit: 0, target: 1 })
            .map_err(|e| format!("{e:?}"))?[0]
        else {
            return Err("no shot".into());
        };
        let BattleEvent::Shot { dealt: f, .. } = far
            .apply(BattleCommand::Shoot { unit: 0, target: 1 })
            .map_err(|e| format!("{e:?}"))?[0]
        else {
            return Err("no shot".into());
        };
        near_total += n;
        far_total += f;
    }
    assert!(near_total > far_total, "{near_total} vs {far_total}");
    // Ammunition runs out: one volley a turn, as many as the unit has shots.
    let mut b = battle(5);
    let shots = b.units[0].ammo;
    assert!(shots > 1);
    for fired in 1..=shots {
        b.apply(BattleCommand::Shoot { unit: 0, target: 1 })
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(b.unit(0).ok_or("unit is missing")?.ammo, shots - fired);
        assert_eq!(
            b.apply(BattleCommand::Shoot { unit: 0, target: 1 }),
            Err(BattleError::NoMovesLeft)
        );
        for _ in 0..2 {
            b.apply(BattleCommand::EndTurn)
                .map_err(|e| format!("{e:?}"))?;
        }
    }
    assert_eq!(
        b.apply(BattleCommand::Shoot { unit: 0, target: 1 }),
        Err(BattleError::OutOfAmmo)
    );
    Ok(())
}

#[test]
fn a_walkers_melee_against_a_flier_follows_the_setting_and_the_flier_hits_back() -> TestResult {
    use f4x_def::settings::MeleeVsFliers;
    let mut b = battle_of(
        &[(105 /* high_men_swordsmen */, (9, 10))],
        &[(103 /* high_elf_pegasai, a flier */, (10, 10))],
        8,
    );
    let full = b.fighter(0, false).melee.strength;
    assert!(full > 1);
    for (rule, strength) in [
        (MeleeVsFliers::Zero, 0),
        (MeleeVsFliers::Half, (full + 1) / 2),
        (MeleeVsFliers::Full, full),
    ] {
        b.melee_vs_fliers = rule;
        assert_eq!(b.fighter(0, true).melee.strength, strength, "{rule:?}");
    }
    // Setting `melee_vs_fliers` `zero`: the walker deals nothing, and the flier answers at full
    // strength.
    b.melee_vs_fliers = MeleeVsFliers::Zero;
    let e = b
        .apply(BattleCommand::Attack { unit: 0, target: 1 })
        .map_err(|e| format!("{e:?}"))?;
    let BattleEvent::Attacked { dealt, .. } = e[0] else {
        return Err(format!("{e:?}").into());
    };
    assert_eq!(dealt, 0);
    Ok(())
}

#[test]
fn ranged_abilities_map_to_battle_kinds() {
    use f4x_def::rules::weapon::ranged_kind_of;
    let rules = &shipped().rules;
    assert_eq!(
        ranged_kind_of(&[Ability::new(2 /* bow */)], rules),
        RangedKind::Missile
    );
    assert_eq!(
        ranged_kind_of(&[Ability::new(56 /* rock_throwing */)], rules),
        RangedKind::Missile
    );
    assert_eq!(
        ranged_kind_of(&[Ability::new(68 /* thrown */)], rules),
        RangedKind::None
    );
    assert_eq!(
        ranged_kind_of(
            &[
                Ability::new(19 /* fire_breath */),
                Ability::new(23 /* flying */)
            ],
            rules
        ),
        RangedKind::None
    );
    assert_eq!(
        ranged_kind_of(&[Ability::new(28 /* ice_bolt */)], rules),
        RangedKind::Magic
    );
    assert_eq!(
        ranged_kind_of(&[Ability::new(24 /* forester */)], rules),
        RangedKind::None
    );
}

#[test]
fn a_merged_unit_leaves_the_field_and_comes_up_on_the_next_turn_wherever_it_likes() -> TestResult {
    let mut b = merging_battle();
    b.apply(BattleCommand::Merge { unit: 0 })
        .map_err(|e| format!("{e:?}"))?;
    let gone = b.unit(0).ok_or("no unit")?;
    assert_eq!(gone.status, Status::Merged);
    assert!(b.unit_at((3, 10)).is_none(), "its square is free");
    assert!(b.active_units(Side::Attacker).all(|u| u.id != 0));
    // It cannot come up on the turn it went down, and a unit that is not merged cannot come up.
    assert_eq!(
        b.apply(BattleCommand::Surface {
            unit: 0,
            to: (9, 9)
        }),
        Err(BattleError::NotMerged)
    );
    assert_eq!(
        b.apply(BattleCommand::Surface {
            unit: 1,
            to: (9, 9)
        }),
        Err(BattleError::NotMerged)
    );
    b.apply(BattleCommand::EndTurn)
        .map_err(|e| format!("{e:?}"))?;
    // The enemy cannot touch it: nothing to attack, and it is not on the legal lists.
    assert!(b
        .legal_commands()
        .iter()
        .all(|c| !matches!(c, BattleCommand::Attack { target: 0, .. })));
    b.apply(BattleCommand::EndTurn)
        .map_err(|e| format!("{e:?}"))?;
    // Its own side's next turn: it comes up anywhere free, beside an enemy if it likes.
    assert!(b.legal_commands().contains(&BattleCommand::Surface {
        unit: 0,
        to: (16, 10)
    }));
    assert_eq!(
        b.apply(BattleCommand::Surface {
            unit: 0,
            to: (17, 10)
        }),
        Err(BattleError::Unreachable),
        "not onto a unit"
    );
    b.apply(BattleCommand::Surface {
        unit: 0,
        to: (16, 10),
    })
    .map_err(|e| format!("{e:?}"))?;
    let up = b.unit(0).ok_or("no unit")?;
    assert_eq!(up.status, Status::Active);
    assert_eq!(up.cell, (16, 10));
    assert_eq!(up.moves_left, up.moves, "coming up costs no moves");
    assert!(!up.attacked, "it can strike at once");
    b.apply(BattleCommand::Attack { unit: 0, target: 2 })
        .map_err(|e| format!("{e:?}"))?;
    // It cannot go down again on the turn it came up.
    assert_eq!(
        b.apply(BattleCommand::Merge { unit: 0 }),
        Err(BattleError::CannotMerge)
    );
    assert!(!b
        .legal_commands()
        .contains(&BattleCommand::Merge { unit: 0 }));
    // Next turn it can.
    b.apply(BattleCommand::EndTurn)
        .map_err(|e| format!("{e:?}"))?;
    b.apply(BattleCommand::EndTurn)
        .map_err(|e| format!("{e:?}"))?;
    assert!(b
        .legal_commands()
        .contains(&BattleCommand::Merge { unit: 0 }));
    Ok(())
}

#[test]
fn weapon_immunity_blunts_normal_blows_but_not_magical_ones() {
    // Swordsmen against werewolves, who are immune to weapons.
    let stone = battle_of(
        &[(105 /* high_men_swordsmen */, (3, 10))],
        &[(168 /* werewolves */, (4, 10))],
        1,
    );
    let open = without(&stone, 1, 71 /* weapon_immunity */);
    let mut magic = stone.clone();
    magic.units[0].put_flag(UnitFlag::MagicalWeapon);
    let (open, stone, stone_vs_magic) = (
        damage_over_seeds(&open, false),
        damage_over_seeds(&stone, false),
        damage_over_seeds(&magic, false),
    );
    assert!(stone * 3 < open, "{stone} vs {open}");
    let ratio = f64::from(stone_vs_magic) / f64::from(open);
    assert!((ratio - 1.0).abs() < 0.1, "{ratio}");
}

#[test]
fn missile_immunity_stops_arrows_completely() {
    // Longbowmen against a necromancer, who is immune to missiles.
    let proof = battle_of(
        &[(101 /* high_elf_longbowmen */, (3, 10))],
        &[(32 /* necromancer */, (5, 10))],
        1,
    );
    let open = without(&proof, 1, 43 /* missile_immunity */);
    let (open, proof) = (
        damage_over_seeds(&open, true),
        damage_over_seeds(&proof, true),
    );
    assert!(open > 20, "{open}");
    assert_eq!(proof, 0);
}

#[test]
fn magic_immunity_and_fire_immunity_each_stop_a_fireball() {
    // Magicians' fireballs against paladins (magic immunity) and a fire elemental (fire immunity).
    let warded = battle_of(
        &[(51 /* beastmen_magicians */, (3, 10))],
        &[(113 /* high_men_paladins */, (5, 10))],
        1,
    );
    let open = damage_over_seeds(&without(&warded, 1, 39 /* magic_immunity */), true);
    assert!(open > 20, "{open}");
    assert_eq!(damage_over_seeds(&warded, true), 0);
    let fireproof = battle_of(
        &[(51 /* beastmen_magicians */, (3, 10))],
        &[(158 /* fire_elemental */, (5, 10))],
        1,
    );
    // The fireball is fire as well as magic, so fire immunity stops it too.
    let open = damage_over_seeds(&without(&fireproof, 1, 20 /* fire_immunity */), true);
    assert!(open > 20, "{open}");
    assert_eq!(damage_over_seeds(&fireproof, true), 0);
}

#[test]
fn fire_breath_is_stopped_by_fire_immunity_and_magic_immunity() {
    // Doom drakes (fire breath, then melee) against a fire elemental and against paladins.
    for (foe, ability) in [
        (158 /* fire_elemental */, 20 /* fire_immunity */),
        (
            113, /* high_men_paladins */
            39,  /* magic_immunity */
        ),
    ] {
        let shielded = battle_of(
            &[(74 /* draconian_doom_drakes */, (3, 10))],
            &[(foe, (4, 10))],
            1,
        );
        let open = damage_over_seeds(&without(&shielded, 1, ability), false);
        let shielded = damage_over_seeds(&shielded, false);
        assert!(open > 0);
        // The melee blow that follows the breath still lands: only the breath's share is gone.
        assert!(shielded < open, "{ability}: {shielded} vs {open}");
    }
}

#[test]
fn an_illusion_ignores_armor_unless_the_defender_sees_through_it() {
    // Phantom warriors against skeletons, who see through illusions.
    let seen = battle_of(
        &[(192 /* phantom_warriors */, (3, 10))],
        &[(165 /* skeletons */, (4, 10))],
        1,
    );
    let plain = damage_over_seeds(&without(&seen, 1, 30 /* illusion_immunity */), false);
    let seen = damage_over_seeds(&seen, false);
    assert!(plain > seen * 2, "{plain} vs {seen}");
}

#[test]
fn vortices_wander_three_squares_each_turn_and_there_are_at_most_ten() {
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (3, 10))],
        &[(104 /* high_men_spearmen */, (17, 10))],
        8,
    );
    for i in 0..10 {
        assert!(b.can_make_vortex((6, 2 + i)));
        b.make_vortex(Side::Defender, (6, 2 + i));
    }
    assert!(!b.can_make_vortex((8, 8)), "only ten at once");
    let starts: Vec<_> = b.vortices.iter().map(|v| v.cell).collect();
    b.vortex_round();
    for (v, from) in b.vortices.iter().zip(starts) {
        assert!(distance(v.cell, from) <= 3, "{from:?} -> {:?}", v.cell);
        assert!(b.map.is_playable(v.cell));
    }
}

#[test]
fn an_invisible_unit_is_unseen_and_cannot_be_aimed_at_until_it_gives_itself_away() {
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (3, 10))],
        &[(167 /* night_stalker */, (17, 10))],
        1,
    );
    assert!(!b.seen_by(Side::Attacker, 1), "hidden from the start");
    assert!(b.seen_by(Side::Defender, 1), "its own side sees it");
    assert_eq!(
        b.apply(BattleCommand::Attack { unit: 0, target: 1 }),
        Err(BattleError::Unseen)
    );
    assert!(!b.legal_commands().iter().any(|c| matches!(
        c,
        BattleCommand::Attack { target: 1, .. } | BattleCommand::Shoot { target: 1, .. }
    )));
    // An enemy unit next to it sees it, and any attacker may then aim at it.
    b.units[0].cell = (16, 10);
    assert!(b.seen_by(Side::Attacker, 1));
    assert!(b
        .legal_commands()
        .iter()
        .any(|c| matches!(c, BattleCommand::Attack { target: 1, .. })));
}

/// The same for attacks: the content marks the attacks of the magic type that get through magic
/// immunity, and the rule takes the magic type off exactly those.
#[test]
fn the_magic_type_of_the_marked_attacks_goes_when_the_exceptions_are_on() {
    let rules = &shipped().rules;
    let marked: Vec<u16> = rules
        .abilities
        .iter()
        .filter(|(_, d)| {
            d.attack
                .as_ref()
                .is_some_and(|a| a.magic_immunity_exception)
        })
        .map(|(_, d)| d.num)
        .collect();
    assert!(!marked.is_empty(), "the content marks some attacks");
    for num in marked {
        let nature = |exceptions: bool| {
            AttackNature::of_unit_attack(
                Mode::Ranged,
                &[Ability::new(num)],
                false,
                exceptions,
                rules,
            )
        };
        assert!(nature(false).types.contains(DamageType::Magic), "{num}");
        assert!(!nature(true).types.contains(DamageType::Magic), "{num}");
    }
}

/// A battle of one Merging unit and one spearman each side, and a second spearman for each
/// side so that one unit lost does not end it.
fn merging_battle() -> Battle {
    battle_of(
        &[
            (189 /* great_wyrm */, (3, 10)),
            (104 /* high_men_spearmen */, (3, 12)),
        ],
        &[
            (104 /* high_men_spearmen */, (17, 10)),
            (104 /* high_men_spearmen */, (17, 12)),
        ],
        1,
    )
}

#[test]
fn a_unit_brought_in_stasis_neither_moves_nor_acts_on_any_turn_of_the_battle() {
    // Ours far from theirs; theirs held in Stasis.
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (3, 5))],
        &[(104 /* high_men_spearmen */, (17, 5))],
        3,
    );
    b.units[1].in_stasis = true;
    let to = (16, 5);
    for turn in 0..4 {
        // The attacker's turn ends; the held unit's side begins.
        b.apply(BattleCommand::EndTurn).expect("the turn ends");
        assert_eq!(b.active, Side::Defender);
        let held = &b.units[1];
        assert_eq!(held.moves_left, HalfInt::ZERO, "turn {turn}");
        assert!(!held.can_attack(), "turn {turn}");
        assert_eq!(
            b.apply(BattleCommand::Move { unit: 1, to }),
            Err(BattleError::NoMovesLeft),
            "turn {turn}"
        );
        b.apply(BattleCommand::EndTurn).expect("the turn ends");
    }
    // The same unit not held moves on its side's turn.
    b.units[1].in_stasis = false;
    b.apply(BattleCommand::EndTurn).expect("the turn ends");
    assert!(b.apply(BattleCommand::Move { unit: 1, to }).is_ok());
}

/// The preview of a melee attack is what the attack does on average (it is worked out by the
/// same steps with odds for dice), for every unit pairing tried.
#[test]
fn the_preview_of_a_melee_attack_is_what_the_attack_does_on_average() -> TestResult {
    let pairs = [
        (104 /* high_men_spearmen */, 104),
        (113 /* high_men_paladins */, 104),
        (104, 113),
    ];
    for (att, def) in pairs {
        let start = battle_of(&[(att, (9, 10))], &[(def, (10, 10))], 1);
        let want = start.attack_preview(&start.units[0], &start.units[1], false);
        let runs = 600;
        let mut total = 0;
        for seed in 0..runs {
            let mut b = reseeded(&start, seed);
            let events = b
                .apply(BattleCommand::Attack { unit: 0, target: 1 })
                .map_err(|e| format!("{e:?}"))?;
            let BattleEvent::Attacked { dealt, .. } = events[0] else {
                return Err(format!("{events:?}").into());
            };
            total += dealt;
        }
        let mean = total as f32 / runs as f32;
        // The preview leaves out the damage a figure that dies passes on, and the hits that a
        // kill leaves unused: it is the roll's mean, within a fifth.
        let expected = want.damage;
        assert!(
            (mean - expected).abs() <= 0.2 * expected.max(1.0) + 0.3,
            "{att} on {def}: the attack did {mean} on average, the preview said {expected}"
        );
    }
    Ok(())
}

/// The same for the special attacks: a touch of death or stone, a gaze, poison, a life steal, a
/// dispelling of evil and immolation, and the figures the attack kills. The attack is `process_attack`
/// itself, with the figures and the defender the preview reads (no counter-attack comes between).
#[test]
fn the_preview_counts_the_special_attacks_and_the_figures_they_kill() -> TestResult {
    use rand::SeedableRng;
    let pairs = [
        (181 /* cockatrices */, 104 /* high_men_spearmen */),
        (186 /* gorgons */, 104),
        (167 /* night_stalker */, 104),
        (14 /* assassin */, 104),
        (170 /* wraiths */, 104),
        (177 /* angel */, 155 /* hell_hounds */),
        (161 /* doom_bat */, 104),
        (181, 113 /* high_men_paladins */),
        (170, 113),
        (14, 113),
        (161, 113),
        (186, 113),
        (104, 104),
    ];
    let rules = &f4x_battle::testutil::content().rules.battle;
    for (att, def) in pairs {
        let start = battle_of(&[(att, (9, 10))], &[(def, (10, 10))], 1);
        let want = start.attack_preview(&start.units[0], &start.units[1], false);
        let (a, d) = start.melee_fighters(0, 1);
        let runs = 1500;
        let (mut points, mut kills) = (0, 0);
        for seed in 0..runs {
            let mut rng = rand_pcg::Pcg64Mcg::seed_from_u64(seed);
            // The thrown or breath attack first, then the blows, on the one defender.
            let mut state = d.state.clone();
            let mut total = f4x_battle::attack::Damage::default();
            if let Some(thrown) = &a.thrown {
                total += f4x_battle::attack::process_attack(
                    rules,
                    thrown,
                    a.state.figures,
                    &mut state,
                    &mut rng,
                );
            }
            total += f4x_battle::attack::process_attack(
                rules,
                &a.melee,
                a.state.figures,
                &mut state,
                &mut rng,
            );
            points += total.points;
            kills += total.kills;
        }
        let (mean, killed) = (points as f32 / runs as f32, kills as f32 / runs as f32);
        assert!(
            (mean - want.damage).abs() <= 0.2 * want.damage.max(1.0) + 0.3,
            "{att} on {def}: the attack did {mean} on average, the preview said {}",
            want.damage
        );
        assert!(
            (killed - want.kills).abs() <= 0.2 * want.kills.max(1.0) + 0.2,
            "{att} on {def}: the attack killed {killed} figures on average, the preview said {}",
            want.kills
        );
    }
    Ok(())
}

/// The same for a shot: a near one and a far one (the distance takes from the chance to hit).
#[test]
fn the_preview_of_a_shot_is_what_the_shot_does_on_average_and_falls_with_distance() -> TestResult {
    let mut previews = Vec::new();
    for gap in [2, 8] {
        let start = battle_of(
            &[(106 /* high_men_bowmen */, (4, 10))],
            &[(104 /* high_men_spearmen */, (4 + gap, 10))],
            1,
        );
        let want = start.attack_preview(&start.units[0], &start.units[1], true);
        let runs = 600;
        let mut total = 0;
        for seed in 0..runs {
            let mut b = reseeded(&start, seed);
            let events = b
                .apply(BattleCommand::Shoot { unit: 0, target: 1 })
                .map_err(|e| format!("{e:?}"))?;
            let BattleEvent::Shot { dealt, .. } = events[0] else {
                return Err(format!("{events:?}").into());
            };
            total += dealt;
        }
        let mean = total as f32 / runs as f32;
        assert!(
            (mean - want.damage).abs() <= 0.2 * want.damage.max(1.0) + 0.3,
            "gap {gap}: the shot did {mean} on average, the preview said {}",
            want.damage
        );
        previews.push(want.damage);
    }
    assert!(previews[1] < previews[0], "{previews:?}");
    Ok(())
}
