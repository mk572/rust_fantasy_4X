//! Class 13: behaviour, one rule and its outcome (`docs/f4x-battle-test-design.md`), from the old
//! suite's `src/attack/tests.rs` without the tests classes 1 to 12 replace (the table in the design), on `testutil`.

use f4x_battle::attack::*;
use f4x_battle::special::SpecialAttacks;
use f4x_def::rules::attack_nature::AttackNature;
use f4x_def::rules::damage_type::{DamageType, DamageTypes};
use f4x_def::rules::immunity::Immunities;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::SpellId;
use rand::SeedableRng;
use rand_pcg::Pcg64Mcg;

use f4x_battle::testutil::rules;

fn rng(seed: u64) -> Pcg64Mcg {
    Pcg64Mcg::seed_from_u64(seed)
}

fn def(figures: u32, hits: i32, defense: i32) -> DefenderState {
    DefenderState {
        hits,
        defense,
        to_block: 0,
        figures,
        front_damage: 0,
        ..DefenderState::default()
    }
}

fn combatant(strength: i32, to_hit: i32) -> Combatant {
    Combatant {
        strength,
        to_hit,
        ..Combatant::default()
    }
}

/// The attack as doom damage: every die hits and the target rolls no defence.
fn with_doom(mut attack: Combatant) -> Combatant {
    attack.nature.types.insert(DamageType::Doom);
    attack
}

fn doomed(strength: i32) -> Combatant {
    with_doom(Combatant {
        strength,
        ..Combatant::default()
    })
}

fn fighter(figures: u32, hits: i32, melee: Combatant) -> Fighter {
    Fighter {
        melee,
        thrown: None,
        first_strike: false,
        negate_first_strike: false,
        first_strike_most: 0,
        hasted: false,
        state: def(figures, hits, 0),
    }
}

#[test]
fn thrown_attacks_open_the_exchange() {
    let mut r = rng(7);
    let mut att = fighter(2, 1, doomed(0));
    att.thrown = Some(doomed(2));
    let mut def_ = fighter(4, 1, doomed(1));
    let ex = melee_exchange(&rules(), &mut att, &mut def_, &mut r);
    // Two figures throw two points each: all four defenders fall before they can answer.
    assert_eq!(ex.dealt.kills, 4);
    assert_eq!(att.state.figures, 2);
    assert_eq!(ex.taken, Damage::default());
}

#[test]
fn shooting_draws_no_reply() {
    let mut r = rng(8);
    let mut d = def(4, 2, 0);
    let shot = ranged_attack(&rules(), &doomed(3), 2, &mut d, &mut r);
    assert_eq!(shot.points, 6);
}

#[test]
fn a_defender_rolls_the_defense_its_immunities_give_it() {
    use f4x_def::rules::attack_nature::AttackNature;
    use f4x_def::rules::immunity::Immunities;
    let golem = Immunities::weapon_floor();
    let armoured = |immunities| DefenderState {
        immunities,
        ..def(100, 100, 0)
    };
    // Normal swords: strength 6, no defense of its own, but weapon immunity gives it ten.
    let sword = Combatant {
        strength: 6,
        mode: Mode::Melee,
        nature: AttackNature::plain(Mode::Melee, false),
        ..Combatant::default()
    };
    let magic_sword = Combatant {
        nature: AttackNature::plain(Mode::Melee, true),
        ..sword.clone()
    };
    let (mut plain, mut stone, mut stone_vs_magic) = (0, 0, 0);
    let mut r = rng(11);
    for _ in 0..1_000 {
        plain += process_attack(
            &rules(),
            &sword,
            4,
            &mut armoured(Immunities::default()),
            &mut r,
        )
        .points;
        stone += process_attack(&rules(), &sword, 4, &mut armoured(golem.clone()), &mut r).points;
        stone_vs_magic += process_attack(
            &rules(),
            &magic_sword,
            4,
            &mut armoured(golem.clone()),
            &mut r,
        )
        .points;
    }
    assert!(stone * 4 < plain, "{stone} vs {plain}");
    assert!((f64::from(stone_vs_magic) / f64::from(plain) - 1.0).abs() < 0.1);
    // Arrows against missile immunity do no damage at all.
    let arrows = Combatant {
        strength: 6,
        mode: Mode::Ranged,
        nature: AttackNature::ranged_of(DamageType::Missile),
        ..Combatant::default()
    };
    let archer_proof = Immunities::immune_to(DamageType::Missile);
    let mut through = 0;
    for _ in 0..1_000 {
        through += process_attack(
            &rules(),
            &arrows,
            4,
            &mut armoured(archer_proof.clone()),
            &mut r,
        )
        .points;
    }
    assert_eq!(through, 0);
    // Doom damage ignores the defence, not an immunity: a unit immune to what the attack is
    // made of takes nothing from it.
    let doom = with_doom(arrows);
    assert_eq!(
        process_attack(
            &rules(),
            &doom,
            1,
            &mut armoured(archer_proof.clone()),
            &mut r
        )
        .points,
        0
    );
}

/// A defender that nothing blocks (defense 0) with the given resistance.
fn soft(figures: u32, hits: i32, resistance: i32) -> DefenderState {
    DefenderState {
        resistance,
        figures_max: figures,
        ..def(figures, hits, 0)
    }
}

/// A weak attacker (one die) with the given special attacks.
fn special(special: SpecialAttacks, mode: Mode) -> Combatant {
    Combatant {
        strength: 1,
        mode,
        special,
        ..Combatant::default()
    }
}

/// Average kills over many attacks.
fn mean_kills(
    attacker: &Combatant,
    figures: u32,
    mut target: impl FnMut() -> DefenderState,
) -> f64 {
    let mut r = rng(21);
    let n = 3_000;
    let total: u32 = (0..n)
        .map(|_| process_attack(&rules(), attacker, figures, &mut target(), &mut r).kills)
        .sum();
    f64::from(total) / f64::from(n)
}

#[test]
fn a_touch_that_is_not_resisted_kills_a_figure_for_each_attacker() {
    let touch = |s: SpecialAttacks| special(s, Mode::Melee);
    let stoner = SpecialAttacks {
        stoning_touch: true,
        penalty: 3,
        ..SpecialAttacks::default()
    };
    // Resistance 4 at -3 fails on 2 to 10: nine times in ten; six attackers.
    let k = mean_kills(&touch(stoner), 6, || soft(40, 100, 4));
    assert!((k - 5.4).abs() < 0.3, "{k}");
    // Stoning immunity and magic immunity both stop it.
    let stone_proof = || DefenderState {
        immunities: Immunities::immune_to(DamageType::Stoning),
        ..soft(40, 100, 4)
    };
    let warded = || DefenderState {
        immunities: Immunities::immune_to(DamageType::Magic),
        ..soft(40, 100, 4)
    };
    assert!(mean_kills(&touch(stoner), 6, stone_proof) < 1.0);
    assert!(mean_kills(&touch(stoner), 6, warded) < 1.0);
    // A higher resistance resists more often.
    assert!(mean_kills(&touch(stoner), 6, || soft(40, 100, 12)) < k / 3.0);
    let death = SpecialAttacks {
        death_touch: true,
        penalty: 3,
        ..SpecialAttacks::default()
    };
    let d = mean_kills(&touch(death), 6, || soft(40, 100, 4));
    assert!((d - 5.4).abs() < 0.3, "{d}");
    // From an item or a spell the touches cost the target more (`touches` of the rules), so that a
    // resistance of 4 never holds.
    let by_item = SpecialAttacks {
        death_given: true,
        ..death
    };
    let g = mean_kills(&touch(by_item), 6, || soft(40, 100, 4));
    assert!(g > 5.95, "{g}");
    let stone_item = SpecialAttacks {
        stoning_given: true,
        ..stoner
    };
    let g = mean_kills(&touch(stone_item), 6, || soft(40, 100, 4));
    assert!(g > 5.95, "{g}");
    let destroyer = SpecialAttacks {
        destruction: true,
        ..SpecialAttacks::default()
    };
    // Destruction has no penalty: resistance 4 fails six times in ten.
    let x = mean_kills(&touch(destroyer), 6, || soft(40, 100, 4));
    assert!((x - 3.6).abs() < 0.3, "{x}");
}

#[test]
fn dispel_evil_works_on_creatures_of_chaos_and_death_only() {
    let angel = special(
        SpecialAttacks {
            dispel_evil: true,
            ..SpecialAttacks::default()
        },
        Mode::Melee,
    );
    let creature = |realm, undead| {
        move || DefenderState {
            realm,
            undead,
            ..soft(40, 100, 8)
        }
    };
    // -4 on resistance 8 fails six times in ten, -9 always (the die cannot roll under 0).
    let evil = mean_kills(&angel, 6, creature(Some(Realm::Death), false));
    assert!((evil - 3.6).abs() < 0.3, "{evil}");
    let dead = mean_kills(&angel, 6, creature(Some(Realm::Chaos), true));
    assert!((dead - 6.0).abs() < 0.2, "{dead}");
    assert!(mean_kills(&angel, 6, creature(Some(Realm::Life), false)) < 1.0);
    assert!(mean_kills(&angel, 6, creature(None, false)) < 1.0);
}

#[test]
fn poison_makes_each_point_of_strength_resisted_or_hurt() {
    let spider = special(
        SpecialAttacks {
            poison: 6,
            ..SpecialAttacks::default()
        },
        Mode::Melee,
    );
    let armoured = |immunities| DefenderState {
        immunities,
        defense: 50,
        ..soft(200, 100, 4)
    };
    let mut r = rng(5);
    let n = 2_000;
    let hurt: i32 = (0..n)
        .map(|_| {
            process_attack(
                &rules(),
                &spider,
                1,
                &mut armoured(Immunities::default()),
                &mut r,
            )
            .points
        })
        .sum();
    // Six checks at resistance 4: six in ten fail, so 3.6 points a time.
    let mean = f64::from(hurt) / f64::from(n);
    assert!((mean - 3.6).abs() < 0.2, "{mean}");
    let proof = Immunities::immune_to(DamageType::Poison);
    let none: i32 = (0..200)
        .map(|_| process_attack(&rules(), &spider, 1, &mut armoured(proof.clone()), &mut r).points)
        .sum();
    assert_eq!(none, 0);
    // Magic immunity does not stop poison.
    let warded = Immunities::immune_to(DamageType::Magic);
    let still: i32 = (0..200)
        .map(|_| process_attack(&rules(), &spider, 1, &mut armoured(warded.clone()), &mut r).points)
        .sum();
    assert!(still > 400, "{still}");
}

#[test]
fn life_steal_hurts_past_armour_and_heals_the_thief() {
    let wraith = special(
        SpecialAttacks {
            life_steal: true,
            penalty: 3,
            ..SpecialAttacks::default()
        },
        Mode::Melee,
    );
    let target = || DefenderState {
        defense: 50,
        ..soft(200, 100, 4)
    };
    let mut r = rng(8);
    let n = 3_000;
    let (mut dealt, mut healed) = (0, 0);
    for _ in 0..n {
        let d = process_attack(&rules(), &wraith, 1, &mut target(), &mut r);
        dealt += d.points;
        healed += d.healed;
    }
    // Resistance 1: a die of 2 to 10 fails by 1 to 9, 5 on average: 4.5 a time.
    let mean = f64::from(healed) / f64::from(n);
    assert!((mean - 4.5).abs() < 0.3, "{mean}");
    assert_eq!(dealt, healed, "what it steals it takes from the target");
    // Death immunity protects against it.
    let proof = DefenderState {
        immunities: Immunities::immune_to(DamageType::Death),
        ..target()
    };
    let d = process_attack(&rules(), &wraith, 1, &mut proof.clone(), &mut r);
    assert_eq!((d.points, d.healed), (0, 0));
}

#[test]
fn damage_is_sorted_by_what_dealt_it_so_the_dead_know_how_they_fell() {
    let target = || DefenderState {
        defense: 0,
        ..soft(200, 100, 4)
    };
    let mut r = rng(11);
    // Life steal and the blows of a creator of undead drain; destruction destroys.
    let wraith = special(
        SpecialAttacks {
            life_steal: true,
            penalty: 3,
            ..SpecialAttacks::default()
        },
        Mode::Melee,
    );
    let d = process_attack(&rules(), &wraith, 3, &mut target(), &mut r);
    assert!(d.points > 0 && d.drained > 0 && d.drained <= d.points);
    let ghoul = Combatant {
        strength: 4,
        to_hit: 3,
        ..special(
            SpecialAttacks {
                create_undead: true,
                ..SpecialAttacks::default()
            },
            Mode::Melee,
        )
    };
    let d = process_attack(&rules(), &ghoul, 4, &mut target(), &mut r);
    assert!(d.points > 0, "{d:?}");
    assert_eq!((d.drained, d.gone), (d.points, 0));
    // Magic immunity keeps the victim from being raised.
    let warded = DefenderState {
        immunities: Immunities::immune_to(DamageType::Magic),
        ..target()
    };
    let d = process_attack(&rules(), &ghoul, 4, &mut warded.clone(), &mut r);
    assert_eq!(d.drained, 0);
    let destroyer = special(
        SpecialAttacks {
            destruction: true,
            ..SpecialAttacks::default()
        },
        Mode::Melee,
    );
    let d = process_attack(
        &rules(),
        &destroyer,
        4,
        &mut DefenderState {
            resistance: 0,
            ..target()
        },
        &mut r,
    );
    assert!(d.gone > 0 && d.drained == 0, "{d:?}");
}

#[test]
fn a_melee_exchange_heals_a_life_stealer() {
    let thief = Fighter {
        melee: special(
            SpecialAttacks {
                life_steal: true,
                penalty: 3,
                ..SpecialAttacks::default()
            },
            Mode::Melee,
        ),
        thrown: None,
        first_strike: false,
        negate_first_strike: false,
        first_strike_most: 0,
        hasted: false,
        state: DefenderState {
            front_damage: 3,
            ..soft(1, 8, 4)
        },
    };
    let victim = Fighter {
        melee: Combatant::default(),
        thrown: None,
        first_strike: false,
        negate_first_strike: false,
        first_strike_most: 0,
        hasted: false,
        state: soft(50, 100, 4),
    };
    let mut healed_any = false;
    for seed in 0..40 {
        let (mut a, mut b) = (thief.clone(), victim.clone());
        melee_exchange(&rules(), &mut a, &mut b, &mut rng(seed));
        assert!(a.state.front_damage <= 3);
        healed_any |= a.state.front_damage < 3;
    }
    assert!(healed_any);
}

#[test]
fn a_gaze_makes_each_figure_resist_in_the_thrown_step_only() {
    let gazer = |stoning_gaze, death_gaze, mode| {
        special(
            SpecialAttacks {
                stoning_gaze,
                death_gaze,
                penalty: 2,
                ..SpecialAttacks::default()
            },
            mode,
        )
    };
    // Resistance 4 at -2: fails on 3 to 10, eight in ten of ten figures.
    let k = mean_kills(&gazer(true, false, Mode::ThrownOrBreath), 1, || {
        soft(10, 100, 4)
    });
    assert!((k - 8.0).abs() < 0.4, "{k}");
    // The same unit's melee blows do not gaze.
    assert!(mean_kills(&gazer(true, false, Mode::Melee), 1, || soft(10, 100, 4)) < 1.0);
    // A unit with both gazes stones and kills: about 1 - 0.2 * 0.2 of the figures.
    let multi = mean_kills(&gazer(true, true, Mode::ThrownOrBreath), 1, || {
        soft(10, 100, 4)
    });
    assert!((multi - 9.6).abs() < 0.4, "{multi}");
    let death = mean_kills(&gazer(false, true, Mode::ThrownOrBreath), 1, || {
        DefenderState {
            immunities: Immunities::immune_to(DamageType::Death),
            ..soft(10, 100, 4)
        }
    });
    assert!(death < 1.0, "{death}");
}

#[test]
fn healing_mends_the_front_figure_then_brings_the_dead_back() {
    let mut d = DefenderState {
        front_damage: 3,
        figures_max: 4,
        ..def(2, 5, 0)
    };
    d.heal(2);
    assert_eq!((d.figures, d.front_damage), (2, 1));
    // Past the front figure's damage, a dead figure returns, the rest wounding it.
    d.heal(3);
    assert_eq!((d.figures, d.front_damage), (3, 3));
    d.heal(100);
    assert_eq!((d.figures, d.front_damage), (4, 0));
    // The dead cannot be healed, and nothing is healed for nothing.
    let mut gone = DefenderState {
        figures_max: 4,
        ..def(0, 5, 0)
    };
    gone.heal(10);
    assert_eq!(gone.figures, 0);
    d.heal(-4);
    assert_eq!((d.figures, d.front_damage), (4, 0));
}

#[test]
fn invulnerability_blocks_two_more_points_of_each_hit() {
    let mut r = rng(7);
    let (mut plain, mut invulnerable) = (0, 0);
    for _ in 0..2_000 {
        let mut a = def(100, 100, 0);
        let mut b = def(100, 100, 0);
        b.put_enchantment(SpellId::new(142));
        plain += process_attack(&rules(), &combatant(5, 0), 4, &mut a, &mut r).points;
        invulnerable += process_attack(&rules(), &combatant(5, 0), 4, &mut b, &mut r).points;
    }
    // Four figures hitting about 1.5 each: two off every volley leaves a seventh or so.
    assert!(plain > 5 * invulnerable.max(1), "{plain} vs {invulnerable}");
}

#[test]
fn a_sleeper_takes_every_blow_at_full_strength() {
    let mut r = rng(5);
    let mut d = def(1, 100, 100);
    d.put_enchantment(SpellId::new(164));
    d.figures = 1;
    d.figures_max = 1;
    let hit = process_attack(&rules(), &combatant(5, 0), 1, &mut d, &mut r);
    assert_eq!(hit.points, 5);
}

/// A rule of the shipped content that turns damage into doom damage (`BecomesDoom`) is applied
/// as the data says: the attack keeps the types the rule lists and gains Doom, and a blow made
/// of types the rule does not list lands with its full strength through the defence.
#[test]
fn a_rule_that_turns_damage_into_doom_is_applied_as_the_data_says() {
    use f4x_def::rules::damage_type::DefenceEffect;
    use strum::IntoEnumIterator;
    let content = f4x_def::testdir::shipped();
    let mut found = 0;
    for (id, spell) in content.rules.spells.iter() {
        for rule in &spell.defence {
            let DefenceEffect::BecomesDoom(keeps) = rule.effect else {
                continue;
            };
            found += 1;
            let mut d = def(1, 100, 10);
            d.put_enchantment(id);
            // An attack of every type the rule matches, as the rule's own `against` lists them.
            let all: DamageTypes = DamageTypes::of(&DamageType::iter().collect::<Vec<_>>());
            let converted = d.immunities.convert(all);
            assert!(converted.contains(DamageType::Doom));
            assert_eq!(converted.without(DamageType::Doom), all.both(keeps));
            // A blow of the types the rule drops meets no defence.
            let dropped = all.minus(keeps).without(DamageType::Doom);
            let blow = Combatant {
                strength: 6,
                mode: Mode::Ranged,
                nature: AttackNature {
                    types: dropped,
                    armor_piercing: false,
                },
                ..Combatant::default()
            };
            let hit = process_attack(&rules(), &blow, 1, &mut d, &mut rng(2));
            assert_eq!(hit.points, blow.strength, "{}", spell.id);
        }
    }
    assert!(found > 0, "the shipped content has such a rule");
}

#[test]
fn eldritch_weapon_takes_a_plus_off_the_defenders_blocks() {
    let mut r = rng(11);
    let (mut plain, mut eldritch) = (0, 0);
    for _ in 0..3_000 {
        let mut a = def(100, 100, 6);
        let mut b = def(100, 100, 6);
        a.to_block = 1;
        b.to_block = 1;
        let weapon = Combatant {
            eldritch: true,
            ..combatant(5, 0)
        };
        plain += process_attack(&rules(), &combatant(5, 0), 4, &mut a, &mut r).points;
        eldritch += process_attack(&rules(), &weapon, 4, &mut b, &mut r).points;
    }
    assert!(eldritch > plain + plain / 5, "{eldritch} vs {plain}");
}

#[test]
fn immolation_burns_the_defender_on_top_of_the_blows() {
    let mut r = rng(12);
    let burning = Combatant {
        immolation: true,
        ..combatant(0, 0)
    };
    let mut d = def(4, 10, 0);
    let dealt = process_attack(&rules(), &burning, 1, &mut d, &mut r);
    // No melee dice, so every point comes from the strength-four fire.
    assert!(dealt.points > 0, "the fire hurt");
    let mut immune = def(4, 10, 0);
    immune.immunities = Immunities::immune_to(DamageType::Fire);
    assert_eq!(
        process_attack(&rules(), &burning, 1, &mut immune, &mut r).points,
        0
    );
    let mut warded = def(4, 10, 0);
    warded.immunities = Immunities::immune_to(DamageType::Magic);
    assert_eq!(
        process_attack(&rules(), &burning, 1, &mut warded, &mut r).points,
        0
    );
}

#[test]
fn fear_keeps_figures_from_striking_back() {
    let fighter = |fear: bool, melee: i32| Fighter {
        melee: Combatant {
            fear,
            ..combatant(melee, 0)
        },
        thrown: None,
        first_strike: false,
        negate_first_strike: false,
        first_strike_most: 0,
        hasted: false,
        state: def(6, 100, 0),
    };
    let mut r = rng(13);
    let (mut calm, mut frightened) = (0, 0);
    for _ in 0..2_000 {
        let (mut a, mut b) = (fighter(false, 0), fighter(false, 4));
        calm += melee_exchange(&rules(), &mut a, &mut b, &mut r)
            .taken
            .points;
        let (mut a, mut b) = (fighter(true, 0), fighter(false, 4));
        frightened += melee_exchange(&rules(), &mut a, &mut b, &mut r)
            .taken
            .points;
    }
    assert!(calm > 3 * frightened, "{calm} vs {frightened}");
    // A defender immune to death is not frightened.
    let mut r = rng(14);
    let mut steady = fighter(false, 4);
    steady.state.immunities = Immunities::immune_to(DamageType::Death);
    let scary = fighter(true, 0);
    let total: i32 = (0..500)
        .map(|_| {
            let mut s = steady.clone();
            let mut f = scary.clone();
            melee_exchange(&rules(), &mut f, &mut s, &mut r)
                .taken
                .points
        })
        .sum();
    assert!(total > 0);
}

#[test]
fn a_fearsome_defender_frightens_the_attackers_figures_too() {
    let fighter = |fear: bool, melee: i32| Fighter {
        melee: Combatant {
            fear,
            ..combatant(melee, 0)
        },
        thrown: None,
        first_strike: false,
        negate_first_strike: false,
        first_strike_most: 0,
        hasted: false,
        state: def(6, 100, 0),
    };
    let mut r = rng(15);
    let (mut calm, mut frightened) = (0, 0);
    for _ in 0..2_000 {
        let (mut a, mut b) = (fighter(false, 4), fighter(false, 0));
        calm += melee_exchange(&rules(), &mut a, &mut b, &mut r)
            .dealt
            .points;
        let (mut a, mut b) = (fighter(false, 4), fighter(true, 0));
        frightened += melee_exchange(&rules(), &mut a, &mut b, &mut r)
            .dealt
            .points;
    }
    assert!(calm > 3 * frightened, "{calm} vs {frightened}");
}

#[test]
fn overhealing_adds_a_hit_point_to_every_figure_for_each_figures_worth() {
    let mut whole = def(3, 5, 0);
    whole.figures_max = 3;
    let mut plain = whole.clone();
    plain.heal(9);
    assert_eq!(
        (plain.hits, plain.extra_hits),
        (5, 0),
        "ordinary healing stops at whole"
    );
    whole.heal_overflow(7);
    assert_eq!(
        (whole.hits, whole.extra_hits),
        (7, 2),
        "7 over 3 figures is 2 each"
    );
    // A wounded unit heals first: 4 on the front figure, the rest is surplus.
    let mut hurt = def(3, 5, 0);
    hurt.figures_max = 3;
    hurt.front_damage = 4;
    hurt.heal_overflow(6);
    assert_eq!((hurt.front_damage, hurt.hits, hurt.extra_hits), (0, 5, 0));
}

#[test]
fn stoning_and_dispel_evil_leave_nothing_to_heal() {
    let mut r = rng(31);
    let stoner = special(
        SpecialAttacks {
            stoning_touch: true,
            penalty: 9,
            ..SpecialAttacks::default()
        },
        Mode::Melee,
    );
    let d = process_attack(&rules(), &stoner, 6, &mut soft(40, 100, 1), &mut r);
    assert!(d.kills > 0);
    assert_eq!(d.gone, d.kills as i32 * 100, "each stoned figure is gone");
    let death = special(
        SpecialAttacks {
            death_touch: true,
            penalty: 9,
            ..SpecialAttacks::default()
        },
        Mode::Melee,
    );
    let d = process_attack(&rules(), &death, 6, &mut soft(40, 100, 1), &mut r);
    assert!(d.kills > 0);
    assert_eq!(d.gone, 0, "death can be healed back");
}

#[test]
fn fire_dice_do_nothing_to_a_defender_immune_to_fire() {
    use f4x_def::rules::immunity::Immunities;
    let fire = DamageTypes::of(&[DamageType::Fire]);
    let blade = Combatant {
        parts: vec![(2, fire)],
        ..combatant(5, 0)
    };
    assert_eq!(blade.strength_against(&Immunities::default()), 5);
    assert_eq!(
        blade.strength_against(&Immunities::immune_to(DamageType::Fire)),
        3
    );
    // Cold immunity does not stop them, and they never count for more than the blow has.
    assert_eq!(
        blade.strength_against(&Immunities::immune_to(DamageType::Cold)),
        5
    );
    let weak = Combatant {
        parts: vec![(2, fire)],
        ..combatant(1, 0)
    };
    assert_eq!(
        weak.strength_against(&Immunities::immune_to(DamageType::Fire)),
        0
    );
    // A part of two types is lost to an immunity to either.
    let both = Combatant {
        parts: vec![(2, DamageTypes::of(&[DamageType::Fire, DamageType::Cold]))],
        ..combatant(5, 0)
    };
    assert_eq!(
        both.strength_against(&Immunities::immune_to(DamageType::Cold)),
        3
    );
    assert_eq!(
        both.strength_against(&Immunities::immune_to(DamageType::Fire)),
        3
    );
}

#[test]
fn a_hasted_attacker_swings_twice_and_is_countered_once() {
    let total = |hasted: bool| {
        let (mut dealt, mut taken) = (0, 0);
        for seed in 0..200 {
            let mut att = fighter(4, 3, combatant(4, 0));
            let mut def_ = fighter(4, 3, combatant(4, 0));
            att.hasted = hasted;
            let ex = melee_exchange(&rules(), &mut att, &mut def_, &mut rng(seed));
            dealt += ex.dealt.points;
            taken += ex.taken.points;
        }
        (dealt, taken)
    };
    let (plain_dealt, plain_taken) = total(false);
    let (fast_dealt, fast_taken) = total(true);
    assert!(
        fast_dealt > plain_dealt,
        "{fast_dealt} against {plain_dealt}"
    );
    assert_eq!(
        fast_taken, plain_taken,
        "the counter-attack comes before the extra swing and is made once"
    );
}

#[test]
fn a_hasted_defender_strikes_back_twice() {
    let total = |hasted: bool| {
        (0..200)
            .map(|seed| {
                let mut att = fighter(4, 3, combatant(4, 0));
                let mut def_ = fighter(4, 3, combatant(4, 0));
                def_.hasted = hasted;
                melee_exchange(&rules(), &mut att, &mut def_, &mut rng(seed))
                    .taken
                    .points
            })
            .sum::<i32>()
    };
    assert!(total(true) > total(false));
}

#[test]
fn a_hasted_attackers_thrown_attack_is_made_twice() {
    let total = |hasted: bool| {
        (0..200)
            .map(|seed| {
                let mut att = fighter(4, 3, combatant(0, 0));
                att.thrown = Some(combatant(4, 0));
                att.hasted = hasted;
                let mut def_ = fighter(4, 3, combatant(0, 0));
                melee_exchange(&rules(), &mut att, &mut def_, &mut rng(seed))
                    .dealt
                    .points
            })
            .sum::<i32>()
    };
    assert!(total(true) > total(false));
}

#[test]
fn a_hasted_first_striker_makes_its_second_blow_while_the_counter_kills_it() {
    let total = |hasted: bool| {
        (0..300)
            .map(|seed| {
                let mut att = fighter(1, 2, combatant(6, 0));
                att.first_strike = true;
                att.hasted = hasted;
                let mut def_ = fighter(6, 10, combatant(30, 0));
                melee_exchange(&rules(), &mut att, &mut def_, &mut rng(seed))
                    .dealt
                    .points
            })
            .sum::<i32>()
    };
    assert!(total(true) > total(false));
}

#[test]
fn damage_counted_all_gone_or_all_drained_is_one_kind_only() {
    let hurt = Damage {
        points: 7,
        kills: 2,
        healed: 1,
        drained: 3,
        gone: 4,
        mana_lost: 5,
    };
    let gone = hurt.all_gone();
    assert_eq!((gone.gone, gone.drained), (7, 0));
    let drained = hurt.all_drained();
    assert_eq!((drained.drained, drained.gone), (7, 0));
    for d in [gone, drained] {
        assert_eq!(
            (d.points, d.kills, d.healed, d.mana_lost),
            (7, 2, 1, 5),
            "only the kind of the damage changes"
        );
    }
}

#[test]
fn a_weapons_ability_counts_for_the_attacks_of_that_weapon_and_no_others() {
    use f4x_battle::unit::sheet::WeaponAbility;
    use f4x_battle::unit::FieldBonus;

    let content = f4x_battle::testutil::content();
    let life_steal = f4x_def::rules::Ability::new(34 /* life_steal */);
    let mut unit =
        f4x_battle::testutil::unit_as(104 /* high_men_spearmen */, f4x_battle::Side::Attacker);
    let mut sheet = unit.sheet().clone();
    sheet.abilities.push(life_steal);
    sheet.weapon_bound.push(WeaponAbility {
        ability: life_steal,
        melee: true,
        thrown: false,
        ranged: false,
    });
    unit.set_sheet(sheet);
    unit.bind(&content);
    let steals = |mode| {
        unit.combatant(mode, 3, 0, &content.rules, false, FieldBonus::default())
            .special
            .life_steal
    };
    assert!(steals(Mode::Melee));
    assert!(!steals(Mode::Ranged));
    assert!(!steals(Mode::ThrownOrBreath));
}

/// A unit of the content with one more ability, as a battle would make it.
fn with_ability(number: u16, ability: u16) -> f4x_battle::BattleUnit {
    let content = f4x_battle::testutil::content();
    let mut unit = f4x_battle::testutil::unit_as(number, f4x_battle::Side::Attacker);
    let mut sheet = unit.sheet().clone();
    sheet.abilities.push(f4x_def::rules::Ability::new(ability));
    unit.set_sheet(sheet);
    unit.bind(&content);
    unit
}

#[test]
fn a_supernatural_blow_of_many_hits_hurts_through_any_defence() {
    use f4x_battle::unit::FieldBonus;
    let rules = &f4x_battle::testutil::content().rules;
    let unit = with_ability(
        104, /* high_men_spearmen */
        105, /* supernatural */
    );
    let least = unit
        .combatant(Mode::Melee, 30, 7, rules, false, FieldBonus::default())
        .least_damage
        .expect("supernatural");
    let dealt = |least_damage, strength, seed| {
        let attacker = Combatant {
            strength,
            to_hit: 7,
            least_damage,
            ..Combatant::default()
        };
        let mut wall = f4x_battle::testutil::target(1, 100, 400);
        process_attack(
            &rules.battle,
            &attacker,
            1,
            &mut wall,
            &mut Pcg64Mcg::seed_from_u64(seed),
        )
        .points
    };
    for seed in 0..20 {
        assert_eq!(dealt(None, 30, seed), 0);
        assert!(dealt(Some(least), 30, seed) > 0);
        assert_eq!(
            dealt(Some(least), least.from - 1, seed),
            0,
            "too few dice for it"
        );
    }
}

#[test]
fn a_quick_casters_spell_leaves_it_moves_and_its_attack() {
    use f4x_battle::battlemagic::unit_cast::SpellSource;
    use f4x_def::half_int::HalfInt;
    let rules = &f4x_battle::testutil::content().rules;
    let cost = rules
        .abilities
        .get(f4x_def::rules::Ability::new(106 /* quick_casting */))
        .cast_moves;
    let mut battle = f4x_battle::testutil::face_to_face(104 /* high_men_spearmen */, 104, 1);
    battle.units[0] = with_ability(104, 106 /* quick_casting */);
    battle.units[0].refill_moves();
    let before = battle.units[0].moves_left;
    battle.pay_unit_cast(
        0,
        f4x_battle::testutil::spell_id(1),
        SpellSource::Ability,
        0,
    );
    let left = (before - HalfInt::from_int(cost)).max(HalfInt::ZERO);
    assert_eq!(battle.units[0].moves_left, left);
    assert!(!battle.units[0].attacked);
}

#[test]
fn a_sharpshooter_hurts_a_distant_target_more_than_others_do() {
    let dealt = |sharp: bool| -> i32 {
        (0..200)
            .map(|seed| {
                let mut battle = f4x_battle::testutil::battle_of(
                    &[(106 /* high_men_bowmen */, (2, 10))],
                    &[(106, (18, 10))],
                    seed,
                );
                if sharp {
                    let mut unit = with_ability(106, 107 /* sharpshooting */);
                    unit.cell = battle.units[0].cell;
                    battle.units[0] = unit;
                }
                battle
                    .shoot(0, 1)
                    .iter()
                    .map(|e| match e {
                        f4x_battle::battle::BattleEvent::Shot { dealt, .. } => *dealt,
                        _ => 0,
                    })
                    .sum::<i32>()
            })
            .sum()
    };
    assert!(dealt(true) > dealt(false));
}

/// The content's magician made a hero caster, with or without the arrows.
#[test]
fn magic_arrows_are_shot_without_mana() {
    use f4x_battle::HeroSheet;
    let content = f4x_battle::testutil::content();
    let shots_left = |arrows: bool| {
        let mut unit = if arrows {
            with_ability(13 /* magician */, 119 /* own_arrows */)
        } else {
            f4x_battle::testutil::unit_as(13, f4x_battle::Side::Attacker)
        };
        let mut sheet = unit.sheet().clone();
        sheet.hero = Some(HeroSheet {
            abilities: f4x_def::hero::HeroAbilities::default(),
            casting_skill: 5,
            mana_base: 0,
            item_spell_skill: 0,
        });
        unit.set_sheet(sheet);
        unit.bind(&content);
        unit.set_mana(0);
        unit.ammo
    };
    assert!(shots_left(true) > shots_left(false));
}

#[test]
fn a_heros_army_abilities_help_its_side() {
    use f4x_battle::HeroSheet;
    use f4x_def::hero::{HeroAbilities, Tier};
    let content = f4x_battle::testutil::content();
    // Two bowmen of one side, the first made a hero of high level.
    let mut battle = f4x_battle::testutil::battle_of(
        &[
            (106 /* high_men_bowmen */, (2, 5)),
            (179 /* war_bears */, (2, 6)),
        ],
        &[(106, (12, 5))],
        1,
    );
    let plain = (
        battle.field_bonus_for(&battle.units[0]),
        battle.field_bonus_for(&battle.units[1]),
        battle.units[0].moves,
        battle.units[0].ammo,
    );
    let unit = &mut battle.units[0];
    let mut sheet = unit.sheet().clone();
    sheet.xp = 100_000;
    sheet.hero = Some(HeroSheet {
        abilities: HeroAbilities {
            guiding_beacon: Tier::Normal,
            divine_barrier: Tier::Normal,
            soul_linker: Tier::Super,
            logistics: Tier::Normal,
            capacity: Tier::Super,
            battlemage: Tier::Normal,
            ..HeroAbilities::default()
        },
        casting_skill: 5,
        mana_base: 0,
        item_spell_skill: 0,
    });
    sheet.abilities.push(f4x_def::rules::Ability::new(
        114, /* supply_commander */
    ));
    unit.set_sheet(sheet);
    unit.bind(&content);
    battle.start();

    let hero = battle.field_bonus_for(&battle.units[0]);
    let beast = battle.field_bonus_for(&battle.units[1]);
    assert!(hero.ranged > plain.0.ranged);
    assert!(hero.defense > plain.0.defense);
    assert_eq!(hero.to_hit, plain.0.to_hit, "not a fantastic creature");
    assert!(beast.to_hit > plain.1.to_hit);
    assert!(battle.units[0].moves > plain.2);
    assert!(battle.units[0].ammo > plain.3, "Capacity");
    let first_turn = battle.units[0].ammo;
    for _ in 0..2 {
        battle
            .apply(f4x_battle::battle::BattleCommand::EndTurn)
            .expect("end of turn");
    }
    assert!(battle.units[0].ammo > first_turn, "the supplies");
    let full = battle.units[0].mana;
    assert!(full > 0);
    battle.units[0].set_mana(0);
    battle.melee(0, 2);
    assert!(
        battle.units[0].mana > 0 && battle.units[0].mana <= full,
        "Battlemage"
    );
}

#[test]
fn exorcise_banishes_figures_of_a_fantastic_unit_and_leaves_others() {
    use f4x_battle::unit::FieldBonus;
    let rules = &f4x_battle::testutil::content().rules;
    let attacker = with_ability(104, 120 /* exorcise */).combatant(
        Mode::Melee,
        1,
        0,
        rules,
        false,
        FieldBonus::default(),
    );
    let banished = |realm| -> u32 {
        (0..50)
            .map(|seed| {
                let mut target = f4x_battle::testutil::target(9, 100, 100);
                target.realm = realm;
                process_attack(
                    &rules.battle,
                    &attacker,
                    8,
                    &mut target,
                    &mut Pcg64Mcg::seed_from_u64(seed),
                )
                .kills
            })
            .sum()
    };
    assert_eq!(banished(None), 0);
    assert!(banished(Some(Realm::Chaos)) > 0);
}

#[test]
fn a_shadow_strike_gives_a_melee_unit_a_throw() {
    use f4x_battle::unit::FieldBonus;
    let rules = &f4x_battle::testutil::content().rules;
    let plain = f4x_battle::testutil::unit_as(105, f4x_battle::Side::Attacker);
    assert!(plain
        .thrown_combatant(rules, false, FieldBonus::default())
        .is_none());
    let shadow = with_ability(
        105, /* high_men_swordsmen */
        121, /* shadow_strike */
    );
    let thrown = shadow
        .thrown_combatant(rules, false, FieldBonus::default())
        .expect("a throw");
    assert!(thrown.strength > 0 && thrown.strength < shadow.own_melee);
}

#[test]
fn necromancy_raises_the_winners_fallen() {
    use f4x_battle::battle::outcome::Raised;
    let content = f4x_battle::testutil::content();
    let mut battle =
        f4x_battle::testutil::battle_of(&[(104, (2, 5)), (104, (2, 6))], &[(104, (12, 5))], 1);
    battle.winner = Some(f4x_battle::Side::Attacker);
    battle.units[1].status = f4x_battle::Status::Dead;
    battle.units[1].source = Some(1);
    let raised = |battle: &f4x_battle::battle::Battle| {
        battle
            .outcome(&content.rules)
            .unit(1)
            .map(|u| u.raised)
            .expect("the fallen")
    };
    assert!(raised(&battle) == Raised::No);
    // A carrier experienced enough to pay for it.
    let mut carrier = with_ability(104, 122 /* necromancy */);
    carrier.cell = battle.units[0].cell;
    battle.units[0] = carrier;
    assert!(raised(&battle) == Raised::Undead);
}

#[test]
fn a_box_calls_creatures_up_to_what_its_carriers_level_pays() {
    let content = f4x_battle::testutil::content();
    let mut battle = f4x_battle::testutil::battle_of(&[(104, (2, 5))], &[(104, (12, 5))], 1);
    let mut carrier = {
        let mut u = with_ability(104, 123 /* pandoras_box */);
        let mut sheet = u.sheet().clone();
        sheet.xp = 100_000;
        u.set_sheet(sheet);
        u.bind(&content);
        u
    };
    carrier.cell = battle.units[0].cell;
    battle.units[0] = carrier;
    let budgets = &content
        .rules
        .abilities
        .get(f4x_def::rules::Ability::new(123 /* pandoras_box */))
        .summon_budgets;
    let level = battle.units[0].level().min(budgets.len() - 1);
    // A call may overdraw the budget by its surcharge only.
    let most = budgets[level]
        + content
            .rules
            .abilities
            .get(f4x_def::rules::Ability::new(123 /* pandoras_box */))
            .summon_surcharge;
    battle.start();
    for _ in 0..10 {
        battle
            .apply(f4x_battle::battle::BattleCommand::EndTurn)
            .expect("end of turn");
    }
    assert!(battle.units.len() > 2, "nothing came out of the box");
    let spent = battle.units[0].summon_spent;
    assert!(spent > 0 && spent <= most);
}

/// Lucky adds what the rules say once, however many things grant it (the hero's ability, an item's
/// power, the unit's own).
#[test]
fn lucky_counts_once_however_it_is_granted() {
    let rule = f4x_def::testdir::shipped().rules.battle.lucky;
    let numbers = |grants: usize| {
        let mut b = f4x_battle::testutil::face_to_face(104 /* high_men_spearmen */, 104, 1);
        let mut sheet = b.units[0].sheet().clone();
        for _ in 0..grants {
            sheet
                .abilities
                .push(f4x_def::rules::Ability::new(38 /* lucky */));
        }
        b.units[0].set_sheet(sheet);
        let content = b.content.arc();
        b.units[0].bind(&content);
        let now = b.now_of(&b.units[0]);
        (now.to_hit(), now.to_block(), now.resistance())
    };
    let (none, once, twice) = (numbers(0), numbers(1), numbers(2));
    assert_eq!(
        (once.0 - none.0, once.1 - none.1, once.2 - none.2),
        (rule.to_hit, rule.to_block, rule.resistance)
    );
    assert_eq!(once, twice);
}

/// A spell caster that states its own mana (`Stat::CasterMana`) fights with that mana, one that
/// does not with what its caster ability gives.
#[test]
fn a_casters_own_mana_is_its_battle_mana() {
    use f4x_def::rules::weapon::caster_mana_of;
    use f4x_def::rules::Stat;
    // The base holds every version's units, among them the ones that state a mana.
    let content = std::sync::Arc::new(f4x_def::testdir::shipped_base().clone());
    let (mut own, mut by_ability) = (0, 0);
    for def in content.rules.units.defs() {
        let stated = def.stats.get(&Stat::CasterMana).map_or(0, |v| v.floor());
        let ability = caster_mana_of(&def.abilities, &content.rules);
        if ability <= 0 {
            continue;
        }
        let id = content.rules.units.id_numbered(def.num).expect("a unit");
        let mut unit =
            f4x_battle::unit::BattleUnit::from_def(&content.rules, id, f4x_battle::Side::Attacker);
        unit.bind(&content);
        if stated > 0 {
            own += 1;
            assert_eq!(unit.mana, stated, "{}", def.id);
        } else {
            by_ability += 1;
            assert_eq!(unit.mana, ability, "{}", def.id);
        }
    }
    assert!(own > 0 && by_ability > 0);
}

/// A unit's own to-block stat (Caster of Magic's Zombies have one less) is the block it fights
/// with, and a unit that has none fights with the rule's base.
#[test]
fn a_units_own_to_block_stat_is_the_block_it_fights_with() {
    use f4x_def::rules::stats::Stat;
    let dirs = [f4x_def::testdir::mods_dir().join("caster_of_magic")];
    let list = f4x_def::modding::ModList::load(&dirs, f4x_def::modding::GAME_VERSION)
        .unwrap_or_else(|e| panic!("{e}"));
    let layers = list.layers(f4x_def::modding::Part::Content);
    let shipped = f4x_def::testdir::shipped_dir();
    let mut all: Vec<&std::path::Path> = layers.iter().map(std::path::PathBuf::as_path).collect();
    all.push(&shipped);
    let content = std::sync::Arc::new(
        f4x_def::load::load_content_layers(&all).unwrap_or_else(|e| panic!("{e}")),
    );
    let with_stat: Vec<_> = content
        .rules
        .units
        .defs()
        .iter()
        .filter(|d| d.stats.get(&Stat::ToBlock).copied().unwrap_or_default() != 0)
        .map(|d| d.num)
        .collect();
    assert!(
        !with_stat.is_empty(),
        "the mod gives a unit a to-block stat"
    );
    for num in with_stat {
        let mut b = f4x_battle::testutil::face_to_face(104, 104, 1);
        b.content = f4x_battle::battle::content_ref::ContentRef::new(content.clone());
        let arc = b.content.arc();
        let id = content.rules.units.id_numbered(num).expect("the unit");
        let side = b.units[0].side;
        let mut unit = f4x_battle::unit::BattleUnit::from_def(&content.rules, id, side);
        unit.bind(&arc);
        b.units[0] = unit;
        b.units[1].bind(&arc);
        let own = content.rules.units.get(id).stats[&Stat::ToBlock];
        assert_eq!(
            b.now_of(&b.units[0]).to_block() - b.now_of(&b.units[1]).to_block(),
            own.floor(),
            "unit {num}"
        );
    }
}

/// Caster of Magic's Animate Dead (task 1104): it raises the other side's dead as well, a creature
/// of Death too, but not a unit already undead and not a Magic Immune one of the other side; what
/// the shipped rules refuse stays refused without the mod.
#[test]
fn animate_dead_in_the_mod_takes_the_other_sides_dead() {
    use f4x_battle::battle::content_ref::ContentRef;
    use f4x_battle::unit::{BattleUnit, Status};
    use f4x_battle::Side;
    let dirs = [f4x_def::testdir::mods_dir().join("caster_of_magic")];
    let list = f4x_def::modding::ModList::load(&dirs, f4x_def::modding::GAME_VERSION)
        .unwrap_or_else(|e| panic!("{e}"));
    let layers = list.layers(f4x_def::modding::Part::Content);
    let shipped = f4x_def::testdir::shipped_dir();
    let mut all: Vec<&std::path::Path> = layers.iter().map(std::path::PathBuf::as_path).collect();
    all.push(&shipped);
    let modded = std::sync::Arc::new(
        f4x_def::load::load_content_layers(&all).unwrap_or_else(|e| panic!("{e}")),
    );
    let with_ability = |num: u16| {
        modded
            .rules
            .units
            .iter()
            .find(|(_, d)| {
                d.kind != f4x_def::rules::UnitKind::Hero
                    && d.abilities.iter().any(|a| a.num() == num)
            })
            .map(|(id, _)| id.num())
            .unwrap_or_else(|| panic!("a unit with ability {num}"))
    };
    let death_immune = with_ability(15 /* death_immunity */);
    let magic_immune = with_ability(39 /* magic_immunity */);
    let fallen_foe = |foe: u16, modded_content: bool| {
        let mut b = f4x_battle::testutil::face_to_face(104, foe, 1);
        if modded_content {
            b.content = ContentRef::new(modded.clone());
        }
        let arc = b.content.arc();
        let id = b.content.rules.units.id_numbered(foe).expect("the unit");
        let side = b.units[1].side;
        let mut unit = BattleUnit::from_def(&b.content.rules, id, side);
        unit.bind(&arc);
        unit.id = 1;
        b.units[1] = unit;
        b.units[1].kill();
        b.units[1].status = Status::Dead;
        f4x_battle::testutil::StubWorld::sourced(&b).install(&mut b);
        b
    };
    let caster = Side::Attacker;
    let plain = f4x_battle::testutil::face_to_face(104, 104, 1);
    let ordinary = plain.units[1].unit_id.expect("a unit").num();
    assert!(
        !fallen_foe(ordinary, false).can_animate(caster, 1),
        "the shipped rules take only the caster's own dead"
    );
    assert!(
        fallen_foe(ordinary, true).can_animate(caster, 1),
        "the mod takes the other side's dead"
    );
    assert!(
        fallen_foe(death_immune, true).can_animate(caster, 1),
        "the mod does not refuse a creature of Death"
    );
    assert!(
        !fallen_foe(magic_immune, true).can_animate(caster, 1),
        "a foe immune to magic is refused"
    );
    let mut undead = fallen_foe(ordinary, true);
    undead.units[1].undead = true;
    assert!(
        !undead.can_animate(caster, 1),
        "a unit already undead is refused"
    );
    // Cast: it comes back on the caster's side and returns to the dead when the battle ends.
    let mut b = fallen_foe(ordinary, true);
    let world = f4x_battle::testutil::StubWorld::sourced(&b);
    let cast = f4x_battle::battle::BattleCommand::Cast {
        spell: f4x_battle::testutil::spell_id(194 /* animate_dead */),
        aim: f4x_battle::battle::SpellAim::Unit(1),
        mana: 0,
    };
    let got = f4x_battle::testutil::act(&mut b, &world, cast);
    assert!(got.is_ok(), "the cast: {got:?}");
    assert_eq!(b.units[1].side, caster, "it fights for the caster");
    assert!(b.units[1].animated_enemy, "it was the other side's");
}

/// Caster of Magic's Raise Dead (task 1103): a raised unit keeps its share of the hit points
/// rounded up, whatever the figures and the hit points of each.
#[test]
fn a_raised_unit_keeps_its_share_of_hit_points_rounded_up() {
    use f4x_battle::battle::content_ref::ContentRef;
    use f4x_battle::unit::{BattleUnit, Status};
    let dirs = [f4x_def::testdir::mods_dir().join("caster_of_magic")];
    let list = f4x_def::modding::ModList::load(&dirs, f4x_def::modding::GAME_VERSION)
        .unwrap_or_else(|e| panic!("{e}"));
    let layers = list.layers(f4x_def::modding::Part::Content);
    let shipped = f4x_def::testdir::shipped_dir();
    let mut all: Vec<&std::path::Path> = layers.iter().map(std::path::PathBuf::as_path).collect();
    all.push(&shipped);
    let modded = std::sync::Arc::new(
        f4x_def::load::load_content_layers(&all).unwrap_or_else(|e| panic!("{e}")),
    );
    let percent = modded
        .rules
        .battle
        .changes
        .raise_dead_health_percent
        .expect("the mod keeps a share of the health") as i32;
    let mut odd = 0;
    for (id, def) in modded.rules.units.iter() {
        if def.kind != f4x_def::rules::UnitKind::Normal {
            continue;
        }
        let mut b = f4x_battle::testutil::face_to_face(104, 104, 1);
        b.content = ContentRef::new(modded.clone());
        let arc = b.content.arc();
        let mut unit = BattleUnit::from_def(&b.content.rules, id, b.units[0].side);
        unit.bind(&arc);
        unit.id = 1;
        b.units[1] = unit;
        b.units[1].side = b.units[0].side;
        let whole = b.units[1].hit_points();
        b.units[1].kill();
        b.units[1].status = Status::Dead;
        let world = f4x_battle::testutil::StubWorld::sourced(&b);
        let cast = f4x_battle::battle::BattleCommand::Cast {
            spell: f4x_battle::testutil::spell_id(136 /* raise_dead */),
            aim: f4x_battle::battle::SpellAim::Unit(1),
            mana: 0,
        };
        if f4x_battle::testutil::act(&mut b, &world, cast).is_err() {
            continue;
        }
        let kept = (whole * percent + 99) / 100;
        assert_eq!(b.units[1].hit_points(), kept.max(1), "unit {}", id.num());
        odd += i32::from(whole * percent % 100 != 0);
    }
    assert!(odd > 0, "some unit has a share that does not divide");
}

/// Caster of Magic: only the first dice of a defence roll get the unit's to-block bonus, the rest
/// roll at the base chance (`block_bonus_dice`, task 1107). Within the limit the two rule sets
/// roll the same dice; past it the mod's defender blocks less, and the shipped rules cap nothing.
#[test]
fn the_to_block_bonus_only_counts_for_the_first_dice_of_a_defence_roll() {
    let dirs = [f4x_def::testdir::mods_dir().join("caster_of_magic")];
    let list = f4x_def::modding::ModList::load(&dirs, f4x_def::modding::GAME_VERSION)
        .unwrap_or_else(|e| panic!("{e}"));
    let layers = list.layers(f4x_def::modding::Part::Content);
    let shipped = f4x_def::testdir::shipped_dir();
    let mut all: Vec<&std::path::Path> = layers.iter().map(std::path::PathBuf::as_path).collect();
    all.push(&shipped);
    let content = f4x_def::load::load_content_layers(&all).unwrap_or_else(|e| panic!("{e}"));
    let modded = &content.rules.battle;
    let cap = modded.changes.block_bonus_dice.expect("the mod sets it");
    assert!(
        rules().changes.block_bonus_dice.is_none(),
        "the shipped rules do not"
    );
    let total = |rules: &f4x_def::rules::BattleRules, defense: i32| {
        let mut r = rng(31);
        (0..2_000)
            .map(|_| {
                let mut d = def(100, 100, defense);
                d.to_block = 2;
                process_attack(rules, &combatant(60, 0), 4, &mut d, &mut r).points
            })
            .sum::<i32>()
    };
    assert_eq!(total(modded, cap), total(&rules(), cap), "within the limit");
    let (capped, free) = (total(modded, cap * 3), total(&rules(), cap * 3));
    assert!(capped > free, "{capped} vs {free}");
}

/// Caster of Magic: Vertigo takes to-hit and to-block off a unit, not defence; the shipped Vertigo
/// takes to-hit and defence (the program's `Battle_Unit_Special_Stats`, task 1109).
#[test]
fn vertigo_in_the_mod_takes_to_block_where_the_shipped_spell_takes_defence() {
    let dirs = [f4x_def::testdir::mods_dir().join("caster_of_magic")];
    let list = f4x_def::modding::ModList::load(&dirs, f4x_def::modding::GAME_VERSION)
        .unwrap_or_else(|e| panic!("{e}"));
    let layers = list.layers(f4x_def::modding::Part::Content);
    let shipped = f4x_def::testdir::shipped_dir();
    let mut all: Vec<&std::path::Path> = layers.iter().map(std::path::PathBuf::as_path).collect();
    all.push(&shipped);
    let modded = std::sync::Arc::new(
        f4x_def::load::load_content_layers(&all).unwrap_or_else(|e| panic!("{e}")),
    );
    let numbers = |modded_content: bool| {
        use f4x_battle::battlemagic::wizard_cast::KnownSpell;
        let mut b = f4x_battle::testutil::face_to_face(104, 104, 1);
        if modded_content {
            b.content = f4x_battle::battle::content_ref::ContentRef::new(modded.clone());
        }
        f4x_battle::testutil::StubWorld::sourced(&b).install(&mut b);
        let vertigo = SpellId::new(52);
        let cost = b.content.rules.spells.get(vertigo).cost as i32;
        b.magic[f4x_battle::Side::Attacker.index()].spells = vec![KnownSpell {
            spell: vertigo,
            cost,
            cut: 0,
        }];
        // No resistance, so the unit fails every save.
        b.units[1].force(f4x_def::rules::stats::Stat::Resistance, -100);
        let read = |b: &f4x_battle::battle::Battle| {
            let now = b.now_of(&b.units[1]);
            (now.to_hit(), now.to_block(), now.defense())
        };
        let before = read(&b);
        b.cast(
            vertigo,
            f4x_battle::battlemagic::caster::SpellAim::Unit(1),
            0,
        )
        .expect("the cast");
        let after = read(&b);
        (after.0 - before.0, after.1 - before.1, after.2 - before.2)
    };
    let (shipped_change, modded_change) = (numbers(false), numbers(true));
    assert!(shipped_change.0 < 0 && shipped_change.1 == 0 && shipped_change.2 < 0);
    assert!(modded_change.0 < 0 && modded_change.1 < 0 && modded_change.2 == 0);
}
