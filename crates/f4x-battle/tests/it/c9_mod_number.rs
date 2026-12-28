//! Class 9: battle rules only a mod's settings switch on, each against the number in its settings.

use std::sync::Arc;

use f4x_battle::battle::content_ref::ContentRef;
use f4x_battle::battle::Battle;
use f4x_battle::battlemagic::field::Field;
use f4x_battle::testutil::{battle_of, reseeded};
use f4x_battle::{BattleUnit, FieldBonus, Side, Status};
use f4x_def::content::Content;
use f4x_def::rules::damage_type::DamageType;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::weapon::{drawn_shot_of, only_throws, thrown_slot};
use f4x_def::rules::{Realm, Stat, UnitDef, UnitKind};

fn contents() -> Vec<(&'static str, Arc<Content>)> {
    ["caster_of_magic_2", "warlord"]
        .into_iter()
        .map(|name| (name, f4x_def::testdir::modded(name)))
        .collect()
}

fn unit(content: &Arc<Content>, def: &UnitDef, side: Side) -> BattleUnit {
    let id = content.rules.units.id_numbered(def.num).expect("a unit");
    let mut u = BattleUnit::from_def(&content.rules, id, side);
    u.bind(content);
    u
}

/// One unit of each side, by its row.
fn duel(content: &Arc<Content>, ours: &UnitDef, theirs: &UnitDef) -> Battle {
    let mut b = battle_of(
        &[(104 /* high_men_spearmen */, (5, 10))],
        &[(104, (12, 10))],
        1,
    );
    b.content = ContentRef::new(content.clone());
    for (i, (def, side)) in [(ours, Side::Attacker), (theirs, Side::Defender)]
        .into_iter()
        .enumerate()
    {
        let mut u = unit(content, def, side);
        u.id = i;
        u.cell = b.units[i].cell;
        u.source = Some(i);
        b.units[i] = u;
    }
    b
}

fn find(content: &Content, what: impl Fn(&UnitDef) -> bool) -> UnitDef {
    let found = content.rules.units.defs().iter().find(|d| what(d));
    found.expect("a unit of the kind").clone()
}

fn fighter(content: &Content) -> UnitDef {
    find(content, |d| {
        d.kind == UnitKind::Normal && d.stat(Stat::Melee) > 0.0
    })
}

#[test]
fn a_far_shot_loses_a_step_and_then_more_for_each_square_but_a_hero_nothing() {
    for (name, content) in contents() {
        let to_hit = content.rules.battle.to_hit;
        let Some(far) = to_hit.far else { continue };
        for beyond in 0..12 {
            let lost = to_hit.range_penalty(far.from + beyond, false);
            assert_eq!(lost, far.first + beyond as i32 * far.more, "{name}");
        }
        if far.from > 0 {
            assert_eq!(to_hit.range_penalty(far.from - 1, false), 0, "{name}");
        }
        if to_hit.heroes_ignore_distance {
            let hero = find(&content, |d| d.kind == UnitKind::Hero);
            let mut b = duel(&content, &fighter(&content), &fighter(&content));
            assert!(!b.units[0].shoots_without_range_penalty(&content.rules));
            let mut sheet = b.units[0].sheet().clone();
            sheet.hero = Some(f4x_battle::HeroSheet {
                abilities: f4x_def::hero::HeroAbilities::default(),
                casting_skill: 0,
                mana_base: 0,
                item_spell_skill: 0,
            });
            b.units[0].set_sheet(sheet);
            assert!(
                b.units[0].shoots_without_range_penalty(&content.rules),
                "{name}: {}",
                hero.id
            );
        }
    }
}

#[test]
fn a_reserve_lets_a_spell_through_by_its_cost_and_only_tires_when_it_stops_one() {
    for (name, content) in contents() {
        let rules = &content.rules.battle;
        let plain = fighter(&content);
        let mut b = duel(&content, &plain, &plain);
        b.node_site = Some(Realm::Chaos);
        let tries = 2000;
        let share = |strength: u32, cost: u32| {
            (f64::from(strength) - f64::from(cost)).max(0.0) / f64::from(strength)
        };
        if rules.changes.node_counters_as_reserve {
            let strength = rules.node_counter_strength;
            for cost in [strength / 4, strength / 2, strength, strength * 2] {
                let stopped = (0..tries)
                    .filter(|&s| reseeded(&b, s).node_stops(Some(Realm::Nature), cost))
                    .count() as f64
                    / tries as f64;
                let want = share(strength, cost);
                assert!((stopped - want).abs() < 0.07, "{name}: {stopped} {want}");
                assert!(!b.node_stops(Some(Realm::Chaos), cost), "{name}: its own");
            }
        }
        if let (true, Some(pool)) = (
            rules.changes.counter_magic_tires_on_stops,
            rules.counter_magic_pool,
        ) {
            let (mut stops, mut passes) = (0, 0);
            for seed in 0..200 {
                let mut x = reseeded(&b, seed);
                x.cast_counter_magic(Side::Defender, pool);
                let stopped = x.counter_magic_stops(Side::Attacker, pool / 2);
                let left = x.counter_magic[Side::Defender.index()];
                if stopped {
                    stops += 1;
                    assert_eq!(left, pool.saturating_sub(rules.counter_magic_drain));
                } else {
                    passes += 1;
                    assert_eq!(left, pool, "{name}: a spell that passes costs it nothing");
                }
            }
            assert!(stops > 0 && passes > 0, "{name}: {stops} {passes}");
        }
    }
}

#[test]
fn the_strongest_of_blow_throw_and_fire_tears_a_web_and_immolation_helps() {
    for (name, content) in contents() {
        let rules = &content.rules;
        let Some(burn) = rules.battle.changes.web_burn else {
            continue;
        };
        let (mut threw, mut burnt) = (0, 0);
        for (_, def) in rules.units.iter() {
            let u = unit(&content, def, Side::Attacker);
            let mut want = u.own_melee.max(0);
            for (slot, own) in [(0, u.own_thrown), (1, u.own_thrown_second)] {
                let tears = thrown_slot(&u.abilities, rules, slot).iter().any(|(_, a)| {
                    a.types.contains(&DamageType::Fire)
                        || a.types.contains(&DamageType::MundaneWeapon)
                });
                if tears && own > want {
                    want = own;
                    threw += 1;
                }
            }
            if u.flag(UnitFlag::Immolates) {
                want += burn;
                burnt += 1;
            }
            let got = u.web_strength(rules, FieldBonus::default());
            assert_eq!(got, want, "{name}: {}", def.id);
        }
        assert!(burnt > 0 && threw > 0, "{name}: {burnt} {threw}");
    }
}

#[test]
fn breakthrough_helps_normal_units_and_twice_who_is_summoned_and_bodiless() {
    for (name, content) in contents() {
        let step = content.rules.battle.fields.breakthrough_melee;
        let spell = Field::Breakthrough;
        let bodiless =
            |d: &UnitDef| d.flags.contains(UnitFlag::NonCorporeal) && d.stat(Stat::Melee) > 0.0;
        let normal = fighter(&content);
        let ghost = find(&content, |d| d.kind == UnitKind::Summoned && bodiless(d));
        let beast = find(&content, |d| {
            d.kind == UnitKind::Summoned && !bodiless(d) && d.stat(Stat::Melee) > 0.0
        });
        for (def, conjured, times) in [
            (&normal, false, (1, 0)),
            (&beast, false, (0, 0)),
            (&beast, true, (1, 1)),
            (&ghost, false, (1, 1)),
            (&ghost, true, (2, 2)),
        ] {
            let mut b = duel(&content, def, &normal);
            if conjured {
                b.units[0].source = None;
            }
            let bonus = |b: &Battle| {
                let f = b.field_bonus_for(&b.units[0]);
                (f.melee, f.defense)
            };
            let before = bonus(&b);
            let number = f4x_def::rules::SpellId::new(636 /* breakthrough */);
            assert!(b.raise_field(Side::Attacker, spell, number), "{name}");
            let after = bonus(&b);
            assert_eq!(
                (after.0 - before.0, after.1 - before.1),
                (times.0 * step, times.1 * step),
                "{name}: {} conjured {conjured}",
                def.id
            );
        }
    }
}

#[test]
fn blazing_march_reaches_the_thrown_weapon_of_a_unit_without_a_bow() {
    for (name, content) in contents() {
        let rules = &content.rules;
        let gives = rules.battle.fields.blazing_march;
        let thrower = find(&content, |d| {
            d.stat(Stat::Thrown) > 0.0 && only_throws(&d.abilities, rules)
        });
        let breather = find(&content, |d| {
            d.stat(Stat::Thrown) > 0.0
                && !only_throws(&d.abilities, rules)
                && !drawn_shot_of(&d.abilities, rules)
        });
        for (def, want) in [(&thrower, gives.thrown), (&breather, 0)] {
            let mut b = duel(&content, def, &fighter(&content));
            let thrown = |b: &Battle| b.now_of(&b.units[0]).thrown();
            let before = thrown(&b);
            let number = f4x_def::rules::SpellId::new(230 /* blazing_march */);
            b.raise_field(Side::Attacker, Field::BlazingMarch, number);
            assert_eq!(thrown(&b) - before, want, "{name}: {}", def.id);
        }
    }
}

#[test]
fn poison_is_resisted_at_the_modifier_of_the_settings() {
    use f4x_battle::attack::{process_attack, Combatant};
    use rand::SeedableRng;
    for (name, content) in contents() {
        let mut rules = content.rules.battle.clone();
        let dealt = |rules: &f4x_def::rules::BattleRules| -> i32 {
            (0..400)
                .map(|seed| {
                    let mut target = f4x_battle::testutil::target(1, 100, 0);
                    target.resistance = rules.resistance_die / 2;
                    let mut attacker = Combatant {
                        strength: 1,
                        ..Combatant::default()
                    };
                    attacker.special.poison = 5;
                    let mut rng = rand_pcg::Pcg64Mcg::seed_from_u64(seed);
                    process_attack(rules, &attacker, 1, &mut target, &mut rng).points
                })
                .sum()
        };
        let with = dealt(&rules);
        let modifier = std::mem::take(&mut rules.changes.poison_modifier);
        let without = dealt(&rules);
        assert_eq!(
            with.cmp(&without),
            0.cmp(&modifier),
            "{name}: {with} {without}"
        );
    }
}

#[test]
fn the_spoils_of_a_battle_go_by_what_the_fallen_cost() {
    use f4x_def::id::MONSTERS;
    for (name, content) in contents() {
        let Some(by_cost) = content.rules.config.renown.by_cost else {
            continue;
        };
        let dear = by_cost.dear_unit_cost;
        let cheap = find(&content, |d| {
            d.kind == UnitKind::Normal
                && d.cost > 0
                && by_cost.xp_each + d.cost / by_cost.cost_per_xp < by_cost.fame_from_xp
        });
        let costly = find(&content, |d| d.kind == UnitKind::Summoned && d.cost >= dear);
        for (fallen, neutral) in [
            (&cheap, false),
            (&cheap, true),
            (&costly, false),
            (&costly, true),
        ] {
            let mut b = duel(&content, &cheap, fallen);
            b.winner = Some(Side::Attacker);
            b.units[1].status = Status::Dead;
            if neutral {
                b.defender = MONSTERS;
            }
            let full = by_cost.xp_each + fallen.cost / by_cost.cost_per_xp;
            let xp = if neutral {
                (full / by_cost.neutral_divisor).max(1)
            } else {
                full
            };
            let fame = i32::from(xp >= by_cost.fame_from_xp) + i32::from(fallen.cost >= dear);
            let got = b.spoils(&content.rules);
            assert_eq!(
                (got.experience, got.winner_fame, got.loser_fame),
                (xp, fame, -fame),
                "{name}: {} neutral {neutral}",
                fallen.id
            );
        }
        // Who wins but loses such a unit pays for it.
        let mut b = duel(&content, &costly, &cheap);
        b.winner = Some(Side::Attacker);
        b.units[0].status = Status::Dead;
        let got = b.spoils(&content.rules);
        assert_eq!((got.winner_fame, got.loser_fame), (-1, 1), "{name}");
    }
}

#[test]
fn flame_blade_gives_a_thrower_a_breath_beside_its_thrown_weapon() {
    use f4x_battle::battlemagic::caster::SpellAim;
    use f4x_battle::battlemagic::wizard_cast::KnownSpell;
    use f4x_def::rules::effects::{Condition, Effect};
    let blade = f4x_def::rules::SpellId::new(93 /* flame_blade */);
    for (name, content) in contents() {
        let rules = &content.rules;
        let given = |in_battle: bool| -> i32 {
            (rules.spells.get(blade).effects.iter())
                .filter(|r| (r.condition == Condition::CastInBattle) == in_battle)
                .filter_map(|r| match &r.effect {
                    Effect::Modify {
                        stat: Stat::Thrown,
                        value,
                        ..
                    } => Some(value.floor()),
                    _ => None,
                })
                .sum()
        };
        let thrower = find(&content, |d| {
            d.kind == UnitKind::Normal
                && d.stat(Stat::Thrown) > 0.0
                && only_throws(&d.abilities, rules)
        });
        let mut b = duel(&content, &thrower, &thrower);
        f4x_battle::testutil::StubWorld::sourced(&b).install(&mut b);
        let cost = rules.spells.get(blade).cost as i32;
        b.magic[Side::Attacker.index()].spells = vec![KnownSpell {
            spell: blade,
            cost,
            cut: 0,
        }];
        let thrown = |b: &Battle| {
            let now = b.now_of(&b.units[0]);
            (now.thrown(), now.thrown_second())
        };
        let before = thrown(&b);
        b.cast(blade, SpellAim::Unit(0), 0)
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        assert_eq!(before.1, 0, "{name}: {}", thrower.id);
        let after = (before.0 + given(false), given(true));
        assert_eq!(thrown(&b), after, "{name}: {}", thrower.id);
        let second = b.units[0].thrown_second_combatant(rules, false, Default::default());
        assert_eq!(second.is_some(), given(true) > 0, "{name}: {}", thrower.id);
    }
}

/// A storm's blow without magic may fall on a unit once: it takes no more than its strength, however many figures stand.
#[test]
fn a_blow_that_falls_once_a_unit_takes_no_more_than_its_strength() {
    use f4x_battle::battlemagic::casting::damage_state_with_spell;
    use f4x_def::rules::attack_nature::AttackNature;
    use f4x_def::rules::effects::{DamageTraits, Effect};
    let mut found = 0;
    for (name, content) in contents() {
        let rules = &content.rules;
        for (_, def) in rules.spells.iter().filter(|(_, d)| d.echo_once_a_unit) {
            let (strength, traits) = def
                .effects
                .iter()
                .find_map(|e| match &e.effect {
                    Effect::Damage { amount, traits, .. } => Some((*amount, *traits)),
                    _ => None,
                })
                .expect("a storm");
            let most = |once_a_unit| {
                let traits = DamageTraits {
                    once_a_unit,
                    ..traits
                };
                let nature = AttackNature {
                    types: vec![DamageType::Cold].into(),
                    armor_piercing: false,
                };
                (0..200u64)
                    .map(|seed| {
                        let mut state = f4x_battle::testutil::target(8, 100, 0);
                        let before = state.hit_points();
                        let mut rng =
                            <rand_pcg::Pcg64Mcg as rand::SeedableRng>::seed_from_u64(seed);
                        damage_state_with_spell(
                            rules, &mut state, strength, &traits, nature, &mut rng,
                        );
                        before - state.hit_points()
                    })
                    .max()
                    .expect("throws")
            };
            assert!(most(true) <= strength, "{name}: {}", def.id);
            assert!(most(false) > strength, "{name}: {}", def.id);
            found += 1;
        }
    }
    assert!(found > 0);
}

/// The share of `tries` seeds in which Whispering Echo turned and in which it confused the only enemy.
fn echo(content: &Arc<Content>, set: impl Fn(&mut Battle)) -> (u32, u32) {
    use f4x_battle::battlemagic::caster::SpellAim;
    use f4x_battle::battlemagic::spell::Cast;
    use f4x_battle::battlemagic::spell_type::SpellType;
    let (spell, def) = (content.rules.spells.iter())
        .find(|(id, d)| matches!(SpellType::of(*id, d), Some(SpellType::WhisperingEcho)))
        .expect("Whispering Echo");
    let confusion = f4x_def::rules::unit_effect::UnitEffect::Confusion
        .spell_in(&content.rules)
        .expect("Confusion");
    let plain = fighter(content);
    let mut b = duel(content, &plain, &plain);
    set(&mut b);
    let (mut turned, mut confused) = (0, 0);
    for seed in 0..2000 {
        let mut one = reseeded(&b, seed);
        let player = one.attacker;
        one.apply_spell(&Cast {
            spell,
            def,
            kind: SpellType::WhisperingEcho,
            side: Side::Attacker,
            player,
            aim: SpellAim::None,
            pool: def.cost as i32,
        });
        let came_over = one.units[1].side == Side::Attacker;
        let muddled = one.units[1].enchantments.contains(&confusion);
        assert!(!(came_over && muddled), "a unit that came over is confused");
        turned += u32::from(came_over);
        confused += u32::from(muddled);
    }
    (turned, confused)
}

#[test]
fn whispering_echo_is_harder_to_resist_from_a_charismatic_and_magic_immunity_is_no_help() {
    use f4x_def::rules::Ability;
    let content = f4x_def::testdir::modded("warlord");
    let (retort, _) = (content.rules.retorts.iter())
        .find(|(_, r)| r.persuasion > 0)
        .expect("a persuasive retort");
    let (charm, _) = (content.rules.abilities.iter())
        .find(|(_, a)| a.persuasion > 0)
        .expect("a persuasive ability");
    let plain = echo(&content, |_| {});
    assert!(plain.0 > 0 && plain.1 > 0, "{plain:?}");
    let charismatic = echo(&content, |b| b.wizards[0].retorts.push(retort));
    assert!(charismatic.0 > plain.0, "{charismatic:?} {plain:?}");
    let with_hero = |abilities: Vec<Ability>| {
        echo(&content, |b| {
            b.wizards[0].retorts.push(retort);
            b.spell_caster = Some(0);
            let mut sheet = b.units[0].sheet().clone();
            sheet.abilities.extend(abilities.iter().copied());
            b.units[0].set_sheet(sheet);
        })
    };
    assert_eq!(
        with_hero(vec![]),
        plain,
        "the hero has not the wizard's charm"
    );
    assert_eq!(with_hero(vec![charm]), charismatic);
    let immune = echo(&content, |b| {
        let mut sheet = b.units[1].sheet().clone();
        sheet.abilities.push(Ability::new(39 /* magic_immunity */));
        b.units[1].set_sheet(sheet);
    });
    assert_eq!(immune, plain);
}
