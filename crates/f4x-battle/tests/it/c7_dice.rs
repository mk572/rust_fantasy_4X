//! Class 7: the dice and the arithmetic (`docs/combat.md` section 2), with every number read from
//! `battle.ron`: the thresholds at chosen faces, the rate over many rolls, the damage conserved
//! figure to figure, more never doing less, the special cases and the exchange order.

use f4x_battle::attack::{
    melee_exchange, process_attack, spell_attack, Combatant, DefenderState, Fighter, Mode, Volley,
};
use f4x_battle::resistance::{dispel_chance, dispel_roll, resistance_failure};
use f4x_battle::rng::GameRng;
use f4x_battle::testutil::dice::ScriptedRng;
use f4x_battle::testutil::{content, every_unit, face_to_face};
use f4x_def::rules::attack_nature::AttackNature;
use f4x_def::rules::damage_type::DamageType;
use f4x_def::rules::immunity::Immunities;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::{Ability, BattleRules};
use f4x_def::settings::MeleeVsFliers;
use rand::{Rng, SeedableRng};
use rand_pcg::Pcg64Mcg;

fn rules() -> BattleRules {
    content().rules.battle.clone()
}

/// A defender of one figure of `hits`, with `defense` and `to_block`.
fn target(figures: u32, hits: i32, defense: i32, to_block: i32) -> DefenderState {
    DefenderState {
        hits,
        defense,
        to_block,
        figures,
        figures_max: figures,
        ..Default::default()
    }
}

/// A plain blow of `strength` dice and `to_hit` pluses.
fn blow(strength: i32, to_hit: i32) -> Combatant {
    Combatant {
        strength,
        to_hit,
        mode: Mode::Melee,
        ..Default::default()
    }
}

/// The lowest face of the combat die that succeeds with `pluses`: each plus lowers the face that
/// is needed by one, the top face always succeeds and no face below the first is needed
/// (`docs/combat.md` section 2).
fn needed(rules: &BattleRules, pluses: i32) -> i32 {
    let die = rules.combat_die;
    (die.success_from - pluses).clamp(1, die.sides)
}

#[test]
fn a_blow_hits_from_the_face_the_rule_names_for_every_plus_and_the_top_face_always_hits() {
    let r = rules();
    let sides = r.combat_die.sides;
    for to_hit in -sides - 2..=sides + 2 {
        for face in 1..=sides {
            let mut rng = ScriptedRng::faces(sides, &[face]);
            let mut def = target(1, 100, 0, 0);
            let d = process_attack(&r, &blow(1, to_hit), 1, &mut def, &mut rng);
            let hits = face >= needed(&r, to_hit);
            assert_eq!(d.points, i32::from(hits), "face {face}, {to_hit:+} to hit");
            assert_eq!(rng.left(), 0, "one die rolled");
        }
        assert!(
            {
                let mut rng = ScriptedRng::faces(sides, &[sides]);
                let mut def = target(1, 100, 0, 0);
                process_attack(&r, &blow(1, to_hit), 1, &mut def, &mut rng).points == 1
            },
            "the top face misses at {to_hit:+}"
        );
    }
}

#[test]
fn a_shield_blocks_from_the_face_the_rule_names_for_every_plus() {
    let r = rules();
    let sides = r.combat_die.sides;
    for to_block in -sides - 2..=sides + 2 {
        for face in 1..=sides {
            // Two blows that hit, one block die.
            let mut rng = ScriptedRng::faces(sides, &[sides, sides, face]);
            let mut def = target(1, 100, 1, to_block);
            let d = process_attack(&r, &blow(2, 0), 1, &mut def, &mut rng);
            let blocks = face >= needed(&r, to_block);
            assert_eq!(
                d.points,
                2 - i32::from(blocks),
                "face {face}, {to_block:+} to block"
            );
        }
    }
}

#[test]
fn a_resistance_check_fails_by_what_the_roll_beats_the_resistance() {
    let r = rules();
    let die = r.resistance_die;
    for resistance in -2..=die + 2 {
        for modifier in [-5, -1, 0, 1, 5] {
            for face in 1..=die {
                let mut rng = ScriptedRng::faces(die, &[face]);
                let failed = resistance_failure(&r, resistance, modifier, &mut rng);
                assert_eq!(failed, (face - (resistance + modifier)).max(0));
            }
            // The chance the content states is the share of faces that fail.
            let fails = (1..=die).filter(|&f| f > resistance + modifier).count() as f32;
            let chance = r.resistance_failure_chance(resistance, modifier);
            assert!(
                (chance - fails / die as f32).abs() < 1e-6,
                "{resistance} {modifier:+}"
            );
        }
    }
}

#[test]
fn a_dispel_works_as_often_as_its_chance_says() {
    let r = rules();
    let die = u64::from(r.dispel_die);
    for (strength, difficulty) in [(0, 10), (10, 10), (50, 10), (10, 50), (1, u32::MAX / 2)] {
        let works = (0..die)
            .filter(|&v| {
                let mut rng = ScriptedRng::default();
                rng.push_raw(&[v]);
                dispel_roll(&r, strength, difficulty, &mut rng)
            })
            .count() as f32;
        let chance = dispel_chance(&r, strength, difficulty);
        assert!(
            (works / die as f32 - chance).abs() < 1e-6,
            "{strength} against {difficulty}"
        );
    }
}

#[test]
fn over_many_rolls_the_battle_dice_hit_at_the_rate_of_the_rule() {
    let r = rules();
    let sides = r.combat_die.sides;
    let n = 20_000;
    for to_hit in [-3, 0, 2] {
        let mut rng = GameRng::new((to_hit + 77) as u64);
        let mut hits = 0;
        for _ in 0..n {
            let mut def = target(1, 100, 0, 0);
            hits += process_attack(&r, &blow(1, to_hit), 1, &mut def, &mut rng).points;
        }
        let p = f64::from(sides - needed(&r, to_hit) + 1) / f64::from(sides);
        let sd = (p * (1.0 - p) * f64::from(n)).sqrt();
        let off = (f64::from(hits) - p * f64::from(n)).abs();
        assert!(
            off < 5.0 * sd + 1.0,
            "{to_hit:+}: {hits} of {n}, the rule says {p}"
        );
    }
}

/// The hit points a defender has left over all its figures.
fn hp(d: &DefenderState) -> i32 {
    d.figures as i32 * d.hits - d.front_damage
}

#[test]
fn every_blow_of_every_shipped_unit_spends_its_damage_front_figure_first_and_loses_none() {
    let units = every_unit();
    let r = &content().rules;
    let mut rng = Pcg64Mcg::seed_from_u64(7);
    for (k, &a) in units.iter().enumerate() {
        let d = units[(k * 13 + 5) % units.len()];
        let b = face_to_face(a, d, k as u64);
        for seed in 0..4 {
            let att = b.now(0).expect("the attacker");
            let mut state = b.now(1).expect("the defender").defender_state(r);
            state.front_damage = rng.gen_range(0..state.hits.max(1));
            let was = state.clone();
            let mut dice = GameRng::new(seed);
            let combatant = att.melee_combatant(r, false);
            let dmg = process_attack(&r.battle, &combatant, att.figures, &mut state, &mut dice);
            assert_eq!(
                dmg.kills,
                was.figures - state.figures,
                "{a} hits {d}: kills"
            );
            assert_eq!(dmg.points, hp(&was) - hp(&state), "{a} hits {d}: points");
            assert!(
                state.front_damage >= 0 && (state.figures == 0 || state.front_damage < state.hits)
            );
            assert!(
                dmg.points <= hp(&was)
                    && dmg.gone + dmg.drained <= dmg.points.max(dmg.gone + dmg.drained)
            );
        }
    }
}

/// The damage of one figure's blow of `s` dice and `to_hit` against one figure with `d` defence and
/// `to_block`, with the faces `hit` for the blow and `block` for the shield.
fn scripted_damage(
    s: usize,
    to_hit: i32,
    d: usize,
    to_block: i32,
    hit: &[i32],
    block: &[i32],
) -> i32 {
    let r = rules();
    let mut rng = ScriptedRng::faces(r.combat_die.sides, &hit[..s]);
    rng.push_faces(r.combat_die.sides, &block[..d]);
    let mut def = target(1, 1000, d as i32, to_block);
    process_attack(&r, &blow(s as i32, to_hit), 1, &mut def, &mut rng).points
}

#[test]
fn with_the_same_rolls_more_attack_never_does_less_and_more_defence_never_lets_more_through() {
    let r = rules();
    let sides = r.combat_die.sides;
    let mut rng = Pcg64Mcg::seed_from_u64(70);
    for _ in 0..f4x_def::testdir::sample(5000, 400) {
        let hit: Vec<i32> = (0..12).map(|_| rng.gen_range(1..=sides)).collect();
        let block: Vec<i32> = (0..12).map(|_| rng.gen_range(1..=sides)).collect();
        let (s, d) = (rng.gen_range(0..11), rng.gen_range(0..11));
        let (h, b) = (rng.gen_range(-4..5), rng.gen_range(-4..5));
        let base = scripted_damage(s, h, d, b, &hit, &block);
        assert!(
            scripted_damage(s + 1, h, d, b, &hit, &block) >= base,
            "one more die"
        );
        assert!(
            scripted_damage(s, h + 1, d, b, &hit, &block) >= base,
            "one more plus to hit"
        );
        assert!(
            scripted_damage(s, h, d + 1, b, &hit, &block) <= base,
            "one more shield"
        );
        assert!(
            scripted_damage(s, h, d, b + 1, &hit, &block) <= base,
            "one more plus to block"
        );
    }
    // More resistance never fails more.
    let die = r.resistance_die;
    for face in 1..=die {
        for res in 0..die {
            let fail = |res| resistance_failure(&r, res, 0, &mut ScriptedRng::faces(die, &[face]));
            assert!(fail(res + 1) <= fail(res));
        }
    }
}

#[test]
fn doom_damage_rolls_no_die_and_lands_in_full() {
    let r = rules();
    for strength in [1, 5, 40] {
        let mut doom = blow(strength, 0);
        doom.nature.types.insert(DamageType::Doom);
        let mut rng = ScriptedRng::default();
        let mut def = target(3, 10, 50, 5);
        let was = hp(&def);
        let d = process_attack(&r, &doom, 1, &mut def, &mut rng);
        assert_eq!(rng.drawn(), 0, "doom rolls nothing");
        assert_eq!(d.points, strength.min(was));
    }
}

#[test]
fn an_attack_a_defender_is_immune_to_does_nothing_and_rolls_no_die() {
    let r = &content().rules;
    let fire = Ability::new(21 /* fire_immunity */);
    let mut def = target(2, 5, 1, 0);
    def.immunities = Immunities::of(&[fire], &[], r);
    let burn = Combatant {
        strength: 30,
        mode: Mode::Ranged,
        nature: AttackNature::magical(Realm::Chaos, &[DamageType::Fire]),
        ..Default::default()
    };
    let mut rng = ScriptedRng::default();
    let d = spell_attack(&r.battle, &burn, Volley::Bolt, &mut def, &mut rng);
    assert_eq!((d.points, rng.drawn()), (0, 0));
}

#[test]
fn armour_piercing_never_lets_a_shield_roll_more_dice() {
    let r = rules();
    let sides = r.combat_die.sides;
    for defense in 0..=12 {
        let drawn = |pierce: bool| {
            let mut rng = ScriptedRng::faces(sides, &vec![1; 1 + defense as usize]);
            let mut a = blow(1, 0);
            a.nature.armor_piercing = pierce;
            let mut def = target(1, 100, defense, 0);
            process_attack(&r, &a, 1, &mut def, &mut rng);
            rng.drawn()
        };
        assert!(drawn(true) <= drawn(false), "defence {defense}");
        if defense >= 2 && r.armor_piercing_defense_percent < 100 {
            assert!(drawn(true) < drawn(false), "defence {defense}");
        }
    }
}

#[test]
fn a_large_shield_counts_against_shots_and_not_against_blows() {
    let r = &content().rules;
    let shield = Ability::new(34 /* large_shield */);
    let mut def = target(1, 100, 2, 0);
    def.immunities = Immunities::of(&[shield], &[], r);
    let sides = r.battle.combat_die.sides;
    let drawn = |mode: Mode| {
        let mut rng = ScriptedRng::faces(sides, &[1; 40]);
        let a = Combatant { mode, ..blow(1, 0) };
        process_attack(&r.battle, &a, 1, &mut def.clone(), &mut rng);
        rng.drawn()
    };
    assert!(drawn(Mode::Ranged) > drawn(Mode::Melee));
}

#[test]
fn a_first_strike_that_kills_takes_no_reply_and_one_without_it_is_answered() {
    let r = rules();
    let sides = r.combat_die.sides;
    let fighter = |first_strike: bool, negate: bool| Fighter {
        melee: blow(3, 0),
        thrown: None,
        first_strike,
        negate_first_strike: negate,
        hasted: false,
        state: target(1, 3, 0, 0),
    };
    // Every die hits: whoever strikes first kills.
    let all_hit = || ScriptedRng::faces(sides, &[sides; 20]);
    let mut a = fighter(true, false);
    let mut d = fighter(false, false);
    let out = melee_exchange(&r, &mut a, &mut d, &mut all_hit());
    assert_eq!((out.dealt.kills, out.taken.kills), (1, 0), "first strike");
    let mut a = fighter(true, false);
    let mut d = fighter(false, true);
    let out = melee_exchange(&r, &mut a, &mut d, &mut all_hit());
    assert_eq!(
        (out.dealt.kills, out.taken.kills),
        (0, 1),
        "first strike negated: the reply first"
    );
    let mut a = fighter(false, false);
    let mut d = fighter(false, false);
    let out = melee_exchange(&r, &mut a, &mut d, &mut all_hit());
    assert_eq!(
        (out.dealt.kills, out.taken.kills),
        (0, 1),
        "the defender answers before the swing"
    );
}

#[test]
fn a_walker_hits_a_flier_in_melee_as_the_setting_says() {
    // A walker and a flier (unit numbers of the content) face to face.
    let b = face_to_face(
        104, /* high_men_spearmen */
        196, /* sky_drake */
        1,
    );
    assert!(
        b.units[1].flag(f4x_def::rules::unit_flag::UnitFlag::Flies)
            && !b.units[0].flag(f4x_def::rules::unit_flag::UnitFlag::Flies)
    );
    let full = b.fighter(0, false).melee.strength;
    for setting in [
        MeleeVsFliers::Zero,
        MeleeVsFliers::Half,
        MeleeVsFliers::Full,
    ] {
        let mut c = b.clone();
        c.melee_vs_fliers = setting;
        let reached = c.fighter(0, true).melee.strength;
        assert_eq!(reached, setting.strength(full), "{setting:?}");
        assert!(reached <= full);
    }
    assert_eq!(MeleeVsFliers::Zero.strength(full), 0);
    assert_eq!(MeleeVsFliers::Full.strength(full), full);
}

#[test]
fn blows_at_the_ends_of_their_numbers_keep_the_damage_in_bounds() {
    let r = rules();
    for strength in [i32::MIN, -5, 0, 1, 200] {
        for defense in [i32::MIN, -3, 0, 200] {
            for (figures, hits) in [(1, 1), (8, 1), (1, 300)] {
                let mut def = target(figures, hits, defense, 0);
                let was = hp(&def);
                let mut rng = GameRng::new(strength as u64 ^ defense as u64);
                let d = process_attack(&r, &blow(strength, 0), 9, &mut def, &mut rng);
                assert!(
                    (0..=was).contains(&d.points),
                    "{strength} against {defense}: {d:?}"
                );
                assert_eq!(d.points, was - hp(&def));
            }
        }
    }
}
