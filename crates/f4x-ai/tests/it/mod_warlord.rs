//! Warlord's unit abilities in battle.

use std::sync::Arc;

use f4x_battle::battle::content_ref::ContentRef;
use f4x_battle::battle::{Battle, BattleCommand, Side};
use f4x_battle::testutil::{battle_of, face_to_face, reseeded};
use f4x_core::rules::Ability;
use f4x_def::content::Content;
use f4x_def::modding::{ModList, Part, GAME_VERSION};
use f4x_def::rules::{Id, UnitId};
use f4x_def::testdir::{mods_dir, shipped_dir};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn warlord() -> Result<Content, Box<dyn std::error::Error>> {
    let list = ModList::load(&[mods_dir().join("warlord")], GAME_VERSION)?;
    let layers = list.layers(Part::Content);
    let shipped = shipped_dir();
    let dirs: Vec<&std::path::Path> = layers
        .iter()
        .map(|p| p.as_path())
        .chain([shipped.as_path()])
        .collect();
    Ok(f4x_ai::setting::load_game(
        &dirs,
        &f4x_ai::setting::layers(&list),
    )?)
}

fn playing(mut battle: Battle, content: &Arc<Content>) -> Battle {
    for unit in &mut battle.units {
        unit.bind(content);
    }
    battle.content = ContentRef::new(content.clone());
    battle
}

fn ability(content: &Content, id: &str) -> Result<Ability, String> {
    let found = content.rules.abilities.defs().iter().find(|a| a.id == id);
    found
        .map(|a| Ability::new(a.num))
        .ok_or_else(|| format!("no ability {id}"))
}

#[test]
fn a_bloodsuckers_blow_that_hurts_takes_more_and_gives_back() -> TestResult {
    let content = Arc::new(warlord()?);
    let sucker = ability(&content, "bloodsucker")?;
    let plain = playing(
        face_to_face(
            104, /* high_men_spearmen */
            104, /* high_men_spearmen */
            1,
        ),
        &content,
    );
    let mut with = plain.clone();
    with.units[0].grant(sucker);
    let (mut taken, mut taken_with) = (0, 0);
    for seed in 0..40 {
        for (battle, sum) in [(&plain, &mut taken), (&with, &mut taken_with)] {
            let mut b = reseeded(battle, seed);
            b.apply(BattleCommand::Attack { unit: 0, target: 1 })
                .map_err(|e| format!("{e:?}"))?;
            *sum += b.units[1].max_hit_points() - b.units[1].hit_points();
        }
    }
    assert!(taken_with > taken, "{taken_with} {taken}");
    Ok(())
}

#[test]
fn a_healing_aura_mends_the_normal_units_of_its_side_each_turn() -> TestResult {
    let content = Arc::new(warlord()?);
    let aura = ability(&content, "healing_aura")?;
    let points = content.rules.abilities.get(aura).side_healing;
    let mut battle = playing(
        battle_of(
            &[(104 /* high_men_spearmen */, (10, 10)), (104, (10, 12))],
            &[(104, (14, 10))],
            1,
        ),
        &content,
    );
    assert_eq!(battle.active, Side::Attacker);
    let hurt = 4;
    battle.units[1].set_front_damage(hurt);
    let before = battle.units[1].hit_points();
    battle.begin_side_turn();
    assert_eq!(battle.units[1].hit_points(), before, "no aura yet");
    battle.units[0].grant(aura);
    battle.begin_side_turn();
    assert_eq!(battle.units[1].hit_points(), before + hurt.min(points));
    Ok(())
}

#[test]
fn a_mechanical_expert_helps_the_machines_of_its_side_once() -> TestResult {
    let content = Arc::new(warlord()?);
    let mark = ability(&content, "mechanical")?;
    let expert = ability(&content, "mechanical_expert")?;
    let skill = content.rules.abilities.get(expert).side_skill;
    let skill = skill.ok_or("the expert gives no skill")?;
    let battle = playing(
        battle_of(
            &[
                (104 /* high_men_spearmen */, (10, 10)),
                (104, (10, 12)),
                (104, (12, 12)),
            ],
            &[(104, (14, 10))],
            1,
        ),
        &content,
    );
    let gain = |b: &Battle, unit: usize| {
        let bonus = b.field_bonus_for(&b.units[unit]);
        (bonus.to_hit, bonus.to_block)
    };
    let mut with = battle.clone();
    with.units[0].grant(mark);
    let none = gain(&with, 0);
    with.units[1].grant(expert);
    let one = (none.0 + skill.to_hit, none.1 + skill.to_block);
    assert_eq!(gain(&with, 0), one);
    with.units[2].grant(expert);
    assert_eq!(gain(&with, 0), one, "a second expert adds nothing");
    assert_eq!(gain(&with, 1), gain(&battle, 1));
    with.units[3].grant(mark);
    assert_eq!(gain(&with, 3), gain(&battle, 3));
    Ok(())
}

#[test]
fn an_elemental_master_gives_its_elementals_hits_that_leave_with_it() -> TestResult {
    use f4x_battle::HeroSheet;
    use f4x_def::hero::HeroAbilities;
    let content = Arc::new(warlord()?);
    let mark = ability(&content, "elemental")?;
    let master = ability(&content, "elemental_master")?;
    let mut battle = playing(
        battle_of(
            &[(104 /* high_men_spearmen */, (10, 10)), (104, (10, 12))],
            &[(104, (14, 10))],
            1,
        ),
        &content,
    );
    battle.units[1].grant(mark);
    let hits = |b: &Battle| b.field_bonus_for(&b.units[1]).hits;
    assert_eq!(hits(&battle), 0, "no master yet");
    let mut sheet = battle.units[0].sheet().clone();
    sheet.xp = 100_000;
    sheet.hero = Some(HeroSheet {
        abilities: HeroAbilities::default(),
        casting_skill: 0,
        mana_base: 0,
        item_spell_skill: 0,
    });
    sheet.abilities.push(master);
    battle.units[0].set_sheet(sheet);
    battle.units[0].bind(&content);
    let more = hits(&battle);
    assert!(more > 0, "the master gives hits");
    let body = battle.units[1].body_state(battle.field_bonus_for(&battle.units[1]));
    assert_eq!(body.hits, battle.units[1].per_figure() + more);
    let own = battle.units[1].max_hit_points();
    battle.units[1].set_front_damage(1);
    let lost = battle.units[1].lost();
    let body = battle.units[1].body_state(battle.field_bonus_for(&battle.units[1]));
    assert_eq!(
        body.figures as i32 * body.hits - body.front_damage,
        own + more * battle.units[1].figures_start as i32 - lost
    );
    battle.units[0].strip(master);
    assert_eq!(hits(&battle), 0);
    assert_eq!(battle.units[1].hit_points(), own - lost);
    Ok(())
}

#[test]
fn a_super_rampage_hero_that_is_hurt_breathes_lightning_where_it_threw() -> TestResult {
    use f4x_battle::HeroSheet;
    use f4x_def::hero::HeroAbilities;
    use f4x_def::rules::stats::Stat;
    let content = Arc::new(warlord()?);
    let rampage = ability(&content, "super_rampage")?;
    let thrown = ability(&content, "thrown")?;
    let breath = ability(&content, "lightning_breath")?;
    let mut battle = playing(
        battle_of(
            &[(104 /* high_men_spearmen */, (10, 10))],
            &[(104, (14, 10))],
            1,
        ),
        &content,
    );
    let mut sheet = battle.units[0].sheet().clone();
    sheet.xp = 100_000;
    sheet.hero = Some(HeroSheet {
        abilities: HeroAbilities::default(),
        casting_skill: 0,
        mana_base: 0,
        item_spell_skill: 0,
    });
    sheet.abilities.extend([rampage, thrown]);
    sheet
        .base
        .insert(Stat::Thrown, f4x_def::half_int::HalfInt::from_int(5));
    battle.units[0].set_sheet(sheet);
    battle.units[0].bind(&content);
    let rules = &content.rules;
    let nature = |b: &Battle| {
        let u = &b.units[0];
        u.thrown_combatant(rules, false, b.field_bonus_for(u))
            .map(|c| format!("{:?}", c.nature))
    };
    assert_eq!(battle.units[0].rampage_breath(rules), None);
    let thrown_nature = nature(&battle).ok_or("no thrown attack")?;
    let half = battle.units[0].max_hit_points() / 2;
    battle.units[0].set_lost(half);
    assert_eq!(
        battle.units[0].rampage_breath(rules),
        None,
        "half is not more than half"
    );
    battle.units[0].set_lost(half + 1);
    assert_eq!(
        battle.units[0].rampage_breath(rules),
        Some((thrown, breath))
    );
    assert_ne!(nature(&battle).ok_or("no attack")?, thrown_nature);
    Ok(())
}

#[test]
fn a_unit_that_lost_figures_attacks_harder_by_what_it_lost() -> TestResult {
    let content = Arc::new(warlord()?);
    let rage = ability(&content, "rage")?;
    let mut battle = playing(
        battle_of(
            &[(104 /* high_men_spearmen */, (10, 10))],
            &[(104, (14, 10))],
            1,
        ),
        &content,
    );
    battle.units[0].grant(rage);
    let start = battle.units[0].figures_start;
    assert!(start > 1);
    let melee = |b: &Battle| b.field_bonus_for(&b.units[0]).melee;
    assert_eq!(melee(&battle), 0, "nothing lost, nothing gained");
    battle.units[0].set_figures(start - 2);
    assert_eq!(melee(&battle), 2);
    Ok(())
}

fn unit_of_another_race(content: &Content, like: u16) -> Result<u16, String> {
    let race = content
        .rules
        .units
        .defs()
        .iter()
        .find(|u| u.num == like)
        .and_then(|u| u.race);
    content
        .rules
        .units
        .defs()
        .iter()
        .find(|u| u.num < 200 && u.race.is_some() && u.race != race && u.kind.is_normal())
        .map(|u| u.num)
        .ok_or_else(|| "no unit of another race".to_string())
}

#[test]
fn a_pox_host_weakens_every_unit_and_its_own_race_less() -> TestResult {
    let content = Arc::new(warlord()?);
    let host = ability(&content, "pox_host")?;
    let pox = content.rules.abilities.get(host).pox.ok_or("no pox")?;
    let kin = 104; // high_men_spearmen
    let other = unit_of_another_race(&content, kin)?;
    let mut battle = playing(
        battle_of(&[(kin, (10, 10)), (kin, (10, 12))], &[(other, (14, 10))], 1),
        &content,
    );
    battle.units[1].grant(host);
    let bonus = |b: &Battle, unit: usize| b.field_bonus_for(&b.units[unit]);
    let (own, foreign) = (bonus(&battle, 0), bonus(&battle, 2));
    assert_eq!(
        (own.melee, own.defense),
        (-pox.own.attack, -pox.own.defense)
    );
    assert_eq!(
        (foreign.melee, foreign.defense, foreign.resistance),
        (
            -pox.others.attack,
            -pox.others.defense,
            -pox.others.resistance
        )
    );
    battle.units[1].kill();
    battle.units[1].status = f4x_battle::unit::Status::Dead;
    assert_eq!((bonus(&battle, 0).melee, bonus(&battle, 2).melee), (0, 0));
    Ok(())
}

#[test]
fn a_warboss_gives_its_race_to_hit_and_to_defend_by_their_number() -> TestResult {
    let content = Arc::new(warlord()?);
    let boss = ability(&content, "goblin_horde")?;
    let horde = content.rules.abilities.get(boss).horde.ok_or("no horde")?;
    let kin = 104; // high_men_spearmen
    let mut battle = playing(
        battle_of(
            &[(kin, (10, 10)), (kin, (10, 12)), (kin, (12, 12))],
            &[(kin, (14, 10))],
            1,
        ),
        &content,
    );
    for (i, u) in battle.units.iter_mut().enumerate() {
        u.source = Some(i);
    }
    let bonus = |b: &Battle, unit: usize| {
        let x = b.field_bonus_for(&b.units[unit]);
        (x.to_hit, x.to_block)
    };
    assert_eq!(bonus(&battle, 0), (0, 0), "no boss yet");
    battle.units[2].grant(boss);
    let want = (3 * horde.percent_per_unit).min(horde.most_percent);
    assert_eq!(bonus(&battle, 0), (want, want));
    assert_eq!(bonus(&battle, 3), (0, 0), "the other side has no boss");
    Ok(())
}

#[test]
fn night_vision_helps_only_in_darkness() -> TestResult {
    use f4x_battle::battlemagic::field::Field;
    use f4x_battle::testutil::drive::spell_for;
    let content = Arc::new(warlord()?);
    let vision = ability(&content, "night_vision")?;
    let percent = content.rules.abilities.get(vision).night_vision;
    let mut battle = playing(
        battle_of(
            &[(104 /* high_men_spearmen */, (10, 10))],
            &[(104, (14, 10))],
            1,
        ),
        &content,
    );
    battle.units[0].grant(vision);
    let hit = |b: &Battle| b.field_bonus_for(&b.units[0]).to_hit;
    assert_eq!(hit(&battle), 0, "daylight");
    let field = spell_for(Field::Darkness);
    battle.raise_field(Side::Defender, Field::Darkness, field);
    assert_eq!(hit(&battle), percent);
    Ok(())
}

#[test]
fn junk_repair_mends_a_machine_that_lost_over_half_and_each_bearer_adds_a_repair() -> TestResult {
    let content = Arc::new(warlord()?);
    let repair_id = ability(&content, "junk_repair")?;
    let repair = content
        .rules
        .abilities
        .get(repair_id)
        .repair
        .ok_or("no repair")?;
    let mut battle = playing(
        battle_of(
            &[
                (104 /* high_men_spearmen */, (10, 10)),
                (104, (10, 12)),
                (104, (12, 12)),
            ],
            &[(104, (14, 10))],
            1,
        ),
        &content,
    );
    battle.units[0].grant(repair.mark);
    battle.units[1].grant(repair_id);
    let max = battle.units[0].max_hit_points();
    battle.units[0].set_front_damage(1);
    let light = battle.units[0].hit_points();
    battle.begin_side_turn();
    assert_eq!(battle.units[0].hit_points(), light);
    battle.units[0].set_figures(1);
    assert!(battle.units[0].lost() * 100 > max * repair.below_percent);
    let before = battle.units[0].hit_points();
    battle.begin_side_turn();
    assert_eq!(battle.units[0].hit_points() - before, repair.heals);
    battle.units[2].grant(repair_id);
    let before = battle.units[0].hit_points();
    battle.begin_side_turn();
    assert_eq!(battle.units[0].hit_points() - before, 2 * repair.heals);
    Ok(())
}

#[test]
fn a_unit_that_casts_by_charges_has_them_and_a_spent_one_returns_after_its_recharge() -> TestResult
{
    let content = Arc::new(warlord()?);
    let (charges, recharge) = (3, 2);
    let spell = content.rules.spells.defs()[0].num;
    let cast = f4x_def::rules::UnitCast {
        spell: f4x_def::rules::SpellId::new(spell),
        charges,
        recharge,
    };
    let mut casting =
        f4x_battle::UnitCasting::of_abilities(&[], &content.rules).with_cast(Some(cast));
    assert_eq!(casting.abilities[0].left, charges);
    casting.abilities[0].left -= 1;
    for turn in 1..=recharge {
        assert!(!casting.recharge(), "turn {turn}");
        assert_eq!(casting.abilities[0].left, charges - 1);
    }
    assert!(casting.recharge());
    assert_eq!(casting.abilities[0].left, charges);
    assert!(!casting.recharge());
    Ok(())
}

#[test]
fn every_spell_a_unit_casts_by_charges_is_one_the_battle_plays() -> TestResult {
    let content = Arc::new(warlord()?);
    let mut with = 0;
    for def in content.rules.units.defs() {
        let Some(cast) = def.cast else { continue };
        with += 1;
        assert!(cast.charges >= 1, "{}", def.id);
        assert!(
            content.rules.spells.id_numbered(cast.spell.num()).is_some(),
            "{} casts spell {}, which the mod has not",
            def.id,
            cast.spell.num()
        );
        let mut battle = playing(face_to_face(104 /* high_men_spearmen */, 104, 1), &content);
        battle.units[0].casting =
            f4x_battle::BattleUnit::from_def(&content.rules, UnitId::new(def.num), Side::Attacker)
                .casting;
        let listed = battle.unit_spells(0);
        assert!(
            listed.iter().any(|s| s.spell == cast.spell),
            "{} cannot cast spell {}",
            def.id,
            cast.spell.num()
        );
    }
    assert!(with > 0, "the mod gives units spells to cast");
    Ok(())
}

#[test]
fn an_amplifier_adds_one_to_the_spells_of_its_side_that_hurt_or_heal() -> TestResult {
    let content = Arc::new(warlord()?);
    let amplifier = ability(&content, "amplifier")?;
    let mut plain = playing(
        face_to_face(
            104, /* high_men_spearmen */
            104, /* high_men_spearmen */
            1,
        ),
        &content,
    );
    plain.units[0].set_front_damage(3);
    let mut with = plain.clone();
    with.units[0].grant(amplifier);
    let healed = |battle: &mut Battle| battle.spell_heal(0, 2);
    let (a, b) = (healed(&mut plain.clone()), healed(&mut with.clone()));
    assert_eq!(a, 2);
    assert_eq!(b, 3, "heals one more");
    assert_eq!(with.clone().spell_heal(1, 2), 0);
    let (_, types, traits) = content
        .rules
        .spells
        .defs()
        .iter()
        .find_map(|s| with.damage_of(Id::new(s.num)))
        .ok_or("no damage spell")?;
    let mut hurt = (0, 0);
    for seed in 0..20 {
        for (battle, sum) in [(&plain, &mut hurt.0), (&with, &mut hurt.1)] {
            let mut b = reseeded(battle, seed);
            b.strike(Side::Attacker, &[1], 3, types, &traits);
            *sum += b.units[1].max_hit_points() - b.units[1].hit_points();
        }
    }
    assert!(hurt.1 > hurt.0, "{hurt:?}");
    let mut theirs = plain.clone();
    theirs.units[1].grant(amplifier);
    let mut b = reseeded(&theirs, 1);
    let mut c = reseeded(&plain, 1);
    assert_eq!(
        b.strike(Side::Attacker, &[0], 3, types, &traits),
        c.strike(Side::Attacker, &[0], 3, types, &traits)
    );
    Ok(())
}

#[test]
fn shadow_strike_in_a_battle_gives_the_thrown_attack_of_one_and_a_third_of_the_melee() -> TestResult
{
    use f4x_def::rules::stats::{ModOp, Stat};
    let content = Arc::new(warlord()?);
    let spell = content
        .rules
        .spells
        .iter()
        .find(|(_, d)| {
            d.hook_args("unit_effect")
                .is_some_and(|a| a.iter().any(|x| x == "shadow_strike"))
        })
        .map(|(s, _)| s)
        .ok_or("no spell")?;
    let battle = playing(face_to_face(104 /* high_men_spearmen */, 104, 1), &content);
    let melee = battle.units[0].own_melee;
    assert!(melee > 0);
    let thrown: Vec<i32> = battle
        .extra_mods(spell, 0)
        .iter()
        .filter(|m| m.stat == Stat::Thrown && m.op == ModOp::Add)
        .map(|m| m.value.floor())
        .collect();
    assert_eq!(thrown, vec![1 + melee / 3]);
    Ok(())
}

#[test]
fn animate_ammo_takes_the_ranged_and_thrown_attacks_of_the_unit_it_is_cast_on() -> TestResult {
    use f4x_battle::battlemagic::spell_type::SpellType;
    use f4x_def::rules::stats::Stat;
    let content = Arc::new(warlord()?);
    let spell = content
        .rules
        .spells
        .iter()
        .find(|(_, d)| d.id == "animate_ammo")
        .map(|(s, _)| s)
        .ok_or("no spell")?;
    let shooter = content
        .rules
        .units
        .iter()
        .find(|(_, d)| {
            d.kind == f4x_def::rules::UnitKind::Normal
                && d.stats.get(&Stat::Ranged).is_some_and(|v| v.floor() > 0)
                && d.stats.get(&Stat::Ammo).is_some_and(|v| v.floor() > 0)
        })
        .map(|(u, _)| u.num())
        .ok_or("no shooter")?;
    let mut battle = playing(face_to_face(shooter, shooter, 1), &content);
    assert!(battle.units[1].ammo > 0);
    let Some(SpellType::Enchant { mods, grants, .. }) =
        SpellType::of(spell, content.rules.spells.get(spell))
    else {
        return Err("not a lasting spell".into());
    };
    let caster = battle.player_of(Side::Attacker);
    battle.enchant_unit(1, spell, caster, &mods, &grants);
    assert!(battle.units[0].has_ranged_attack());
    assert!(!battle.units[1].has_ranged_attack());
    Ok(())
}

#[test]
fn a_lightning_storm_strikes_the_other_side_at_the_start_of_a_turn() -> TestResult {
    use f4x_battle::battlemagic::field::Field;
    let content = Arc::new(warlord()?);
    let (storm, _) = content
        .rules
        .spells
        .iter()
        .find(|(_, d)| Field::of(d) == Some(Field::LightningStorm))
        .ok_or("no storm spell")?;
    let mut battle = playing(face_to_face(104 /* high_men_spearmen */, 104, 1), &content);
    assert!(battle.raise_field(Side::Attacker, Field::LightningStorm, storm));
    let events = battle.turn_effects();
    let struck: Vec<usize> = events
        .iter()
        .filter_map(|e| match e {
            f4x_battle::battle::BattleEvent::LightningStruck { unit } => Some(*unit),
            _ => None,
        })
        .collect();
    assert!(!struck.is_empty());
    assert!(struck
        .iter()
        .all(|&u| battle.units[u].side == Side::Defender));
    Ok(())
}

#[test]
fn every_unit_a_spell_summons_or_casts_for_is_in_the_game() -> TestResult {
    use f4x_def::rules::effects::Effect;
    let content = Arc::new(warlord()?);
    let units = &content.rules.units;
    let mut summons = 0;
    for (_, spell) in content.rules.spells.iter() {
        for rule in &spell.effects {
            if let Effect::Summon { unit, .. } = rule.effect {
                summons += 1;
                assert!(
                    units.iter().any(|(_, d)| d.num == unit.num()),
                    "{} summons unit {}, which is off",
                    spell.id,
                    unit.num()
                );
            }
        }
    }
    assert!(summons > 0);
    Ok(())
}

#[test]
fn every_spell_cast_in_a_battle_is_one_the_battle_plays() -> TestResult {
    use f4x_battle::battlemagic::spell_type::SpellType;
    use f4x_def::rules::defs::CastContext;
    let content = Arc::new(warlord()?);
    let mut unplayed = Vec::new();
    for (spell, def) in content.rules.spells.iter() {
        if def.contexts.contains(&CastContext::Battle) && SpellType::of(spell, def).is_none() {
            unplayed.push(def.id.clone());
        }
    }
    assert!(unplayed.is_empty(), "{unplayed:?}");
    Ok(())
}

#[test]
fn a_spell_gives_a_fantastic_creature_what_it_gives_its_kind_alone() -> TestResult {
    use f4x_def::rules::effects::Condition;
    use f4x_def::rules::UnitKind;
    let content = Arc::new(warlord()?);
    let (spell, def) = content
        .rules
        .spells
        .iter()
        .find(|(_, d)| {
            d.effects
                .iter()
                .any(|r| matches!(r.condition, Condition::KindIs(UnitKind::Summoned)))
        })
        .ok_or("no such spell")?;
    assert!(!def
        .unit_modifiers(spell, 0, Some(UnitKind::Summoned))
        .is_empty());
    assert!(def
        .unit_modifiers(spell, 0, Some(UnitKind::Normal))
        .is_empty());
    Ok(())
}

#[test]
fn a_blow_that_destroys_a_kind_of_unit_leaves_nothing_of_it() -> TestResult {
    use f4x_def::rules::damage_type::{DamageType, DamageTypes};
    use f4x_def::rules::effects::DamageTraits;
    let content = Arc::new(warlord()?);
    let machine = ability(&content, "mechanical")?;
    let mut battle = playing(face_to_face(104 /* high_men_spearmen */, 104, 1), &content);
    let traits = DamageTraits {
        destroys: Some(machine),
        ..Default::default()
    };
    let types = DamageTypes::of(&[DamageType::ChaosRealm]);
    battle.strike(Side::Attacker, &[1], 1, types, &traits);
    assert!(battle.units[1].is_active(), "not a machine");
    battle.units[1].grant(machine);
    battle.strike(Side::Attacker, &[1], 1, types, &traits);
    assert!(!battle.units[1].is_active());
    Ok(())
}

/// A battle of two spearmen under the warlord spell that raises `field` for the attacker.
fn under(
    field: f4x_battle::battlemagic::field::Field,
) -> Result<(Arc<Content>, Battle), Box<dyn std::error::Error>> {
    use f4x_battle::battlemagic::field::Field;
    let content = Arc::new(warlord()?);
    let (spell, _) = content
        .rules
        .spells
        .iter()
        .find(|(_, d)| Field::of(d) == Some(field))
        .ok_or("no spell raises the field")?;
    let mut battle = playing(face_to_face(104 /* high_men_spearmen */, 104, 1), &content);
    assert!(battle.raise_field(Side::Attacker, field, spell));
    Ok((content, battle))
}

#[test]
fn rally_and_breakthrough_help_their_own_side_alone() -> TestResult {
    use f4x_battle::battlemagic::field::Field;
    let (content, battle) = under(Field::Rally)?;
    let fields = &content.rules.battle.fields;
    let bonus = |b: &Battle, u: usize| b.field_bonus_for(&b.units[u]);
    assert_eq!(bonus(&battle, 0).resistance, fields.rally_resistance);
    assert_eq!(bonus(&battle, 1).resistance, 0);
    let (content, battle) = under(Field::Breakthrough)?;
    let melee = content.rules.battle.fields.breakthrough_melee;
    assert_eq!(bonus(&battle, 0).melee, melee);
    assert_eq!(bonus(&battle, 1).melee, 0);
    Ok(())
}

#[test]
fn a_hurricane_grounds_the_fliers_of_both_sides() -> TestResult {
    use f4x_battle::battlemagic::field::Field;
    use f4x_def::rules::unit_flag::UnitFlag;
    let content = Arc::new(warlord()?);
    let flight = ability(&content, "flying")?;
    let (storm, _) = content
        .rules
        .spells
        .iter()
        .find(|(_, d)| Field::of(d) == Some(Field::Hurricane))
        .ok_or("no spell")?;
    let mut battle = playing(face_to_face(104 /* high_men_spearmen */, 104, 1), &content);
    for unit in &mut battle.units {
        unit.grant(flight);
    }
    assert!(battle.units.iter().all(|u| u.flag(UnitFlag::Flies)));
    let calm = battle.shot_of(0, 1).0.to_hit;
    battle.raise_field(Side::Attacker, Field::Hurricane, storm);
    assert!(
        battle.shot_of(0, 1).0.to_hit < calm,
        "shots are blown about"
    );
    assert!(battle.units.iter().all(|u| !u.flag(UnitFlag::Flies)));
    battle.take_down_field(Side::Attacker, Field::Hurricane);
    assert!(battle.units.iter().all(|u| u.flag(UnitFlag::Flies)));
    Ok(())
}

#[test]
fn temporal_twist_and_beat_of_swiftness_change_the_moves_of_a_turn() -> TestResult {
    use f4x_battle::battlemagic::field::Field;
    let (content, mut battle) = under(Field::TemporalTwist)?;
    let twist = content.rules.battle.fields.temporal_twist;
    let before = battle.units[1].moves_left;
    battle.side_turn_effects(Side::Defender);
    assert_eq!(
        battle.units[1].moves_left,
        (before - twist.moves).max(twist.least_moves)
    );
    let (content, mut battle) = under(Field::BeatOfSwiftness)?;
    let swift = content.rules.battle.fields.swiftness;
    let before = battle.units[0].moves_left;
    battle.side_turn_effects(Side::Attacker);
    assert_eq!(battle.units[0].moves_left, before + swift.melee_moves);
    Ok(())
}

#[test]
fn freezing_rain_hurts_the_other_side_as_its_turn_begins() -> TestResult {
    use f4x_battle::battle::BattleEvent;
    use f4x_battle::battlemagic::field::Field;
    let (_, mut battle) = under(Field::FreezingRain)?;
    let struck = |events: &[BattleEvent], unit: usize| {
        events
            .iter()
            .any(|e| matches!(e, BattleEvent::SpellDamaged { unit: u, .. } if *u == unit))
    };
    assert!(struck(&battle.side_turn_effects(Side::Defender), 1));
    assert!(!struck(&battle.side_turn_effects(Side::Attacker), 0));
    Ok(())
}

#[test]
fn an_enchantment_aimed_at_the_others_weakens_their_creatures_and_not_its_casters() -> TestResult {
    use f4x_def::rules::effects::TargetSel;
    let content = Arc::new(warlord()?);
    let (spell, _) = content
        .rules
        .spells
        .iter()
        .find(|(_, d)| {
            !d.reform
                && d.effects
                    .iter()
                    .any(|r| r.target == TargetSel::AllEnemyUnits)
                && d.duration == f4x_def::rules::Duration::Permanent
        })
        .ok_or("no spell")?;
    let creature = content
        .rules
        .units
        .iter()
        .find(|(_, d)| d.kind == f4x_def::rules::UnitKind::Summoned)
        .ok_or("no creature")?
        .0
        .num();
    let mut battle = playing(face_to_face(creature, creature, 1), &content);
    let resistance = |b: &Battle, i: usize| b.now_of(&b.units[i]).resistance();
    let before = (resistance(&battle, 0), resistance(&battle, 1));
    battle.wizards[Side::Attacker.index()].globals.push(spell);
    let wizards = battle.wizards.clone();
    for unit in &mut battle.units {
        unit.set_wizards(wizards.clone());
    }
    assert_eq!(resistance(&battle, 0), before.0, "its caster's creature");
    assert!(resistance(&battle, 1) < before.1, "the other's creature");
    Ok(())
}

/// The enchantment of the row, put on a unit as a cast that was not resisted puts it.
fn enchant(battle: &mut Battle, unit: usize, spell: f4x_def::rules::SpellId) {
    use f4x_battle::battlemagic::spell_type::SpellType;
    let def = battle.content.rules.spells.get(spell).clone();
    let Some(SpellType::Enchant { mods, grants, .. }) = SpellType::of(spell, &def) else {
        panic!("{} is no enchantment of a unit", def.id);
    };
    let caster = battle.player_of(Side::Attacker);
    battle.enchant_unit(unit, spell, caster, &mods, &grants);
}

fn with_effect(
    content: &Content,
    effect: f4x_def::rules::unit_effect::UnitEffect,
) -> Result<f4x_def::rules::SpellId, &'static str> {
    Ok(content
        .rules
        .spells
        .iter()
        .find(|(_, d)| f4x_def::rules::unit_effect::UnitEffect::of(d) == Some(effect))
        .ok_or("no spell")?
        .0)
}

#[test]
fn an_enchantment_that_takes_abilities_away_takes_them_while_it_is_on() -> TestResult {
    use f4x_def::rules::effects::Effect;
    let content = Arc::new(warlord()?);
    let (spell, lost) = content
        .rules
        .spells
        .iter()
        .find_map(|(s, d)| {
            let flight = ability(&content, "flying").ok()?;
            d.effects
                .iter()
                .any(|r| matches!(r.effect, Effect::RevokeAbility(a) if a == flight))
                .then_some((s, flight))
        })
        .ok_or("no spell")?;
    let mut battle = playing(face_to_face(104 /* high_men_spearmen */, 104, 1), &content);
    for unit in &mut battle.units {
        unit.grant(lost);
    }
    let armor = battle.now_of(&battle.units[1]).defense();
    enchant(&mut battle, 1, spell);
    assert!(!battle.units[1].abilities.contains(&lost));
    assert!(battle.units[0].abilities.contains(&lost));
    assert!(battle.now_of(&battle.units[1]).defense() < armor);
    Ok(())
}

#[test]
fn a_blaze_of_glory_turns_the_armor_into_the_attack() -> TestResult {
    use f4x_def::rules::unit_effect::UnitEffect;
    let content = Arc::new(warlord()?);
    let spell = with_effect(&content, UnitEffect::BlazeOfGlory)?;
    let mut battle = playing(face_to_face(104 /* high_men_spearmen */, 104, 1), &content);
    let (melee, armor) = {
        let u = battle.now_of(&battle.units[0]);
        (u.melee(), u.defense())
    };
    enchant(&mut battle, 0, spell);
    let u = battle.now_of(&battle.units[0]);
    assert_eq!((u.melee(), u.defense()), (melee + armor, 0));
    Ok(())
}

#[test]
fn a_lucky_star_and_a_jinx_reach_the_whole_side_once() -> TestResult {
    use f4x_def::rules::unit_effect::UnitEffect;
    let content = Arc::new(warlord()?);
    let fields = &content.rules.battle.fields;
    for (effect, bonus) in [
        (UnitEffect::LuckyStar, fields.lucky_star),
        (UnitEffect::Jinx, fields.jinx),
    ] {
        let spell = with_effect(&content, effect)?;
        let pair = [
            (104 /* high_men_spearmen */, (10, 10)),
            (104 /* high_men_spearmen */, (10, 11)),
        ];
        let foe = [(104 /* high_men_spearmen */, (11, 10))];
        let mut battle = playing(battle_of(&pair, &foe, 1), &content);
        let other = 1;
        let resistance = |b: &Battle, i: usize| b.now_of(&b.units[i]).resistance();
        let before = resistance(&battle, other);
        enchant(&mut battle, 0, spell);
        assert_eq!(resistance(&battle, other), before + bonus.resistance);
        enchant(&mut battle, other, spell);
        assert_eq!(resistance(&battle, other), before + bonus.resistance);
    }
    Ok(())
}

#[test]
fn every_spell_cast_together_with_others_is_one_a_battle_does_something_with() -> TestResult {
    use f4x_battle::battlemagic::spell_type::SpellType;
    let content = warlord()?;
    let mut combined = 0;
    for (spell, def) in content.rules.spells.iter() {
        if def.casts.is_empty() {
            continue;
        }
        combined += 1;
        assert_eq!(SpellType::of(spell, def), Some(SpellType::Composite));
        for &part in &def.casts {
            let part_def = content
                .rules
                .spells
                .try_get(part)
                .ok_or_else(|| format!("{}: no spell {}", def.id, part.num()))?;
            let enchants = part_def.target == f4x_def::rules::SpellTarget::OwnUnit
                && part_def.duration != f4x_def::rules::Duration::Instant;
            assert!(
                enchants || SpellType::of(part, part_def).is_some(),
                "{}: {}",
                def.id,
                part_def.id
            );
        }
    }
    assert!(combined > 0);
    Ok(())
}

#[test]
fn an_enchantment_over_the_world_gives_and_takes_abilities_in_its_battles() -> TestResult {
    use f4x_def::rules::effects::{Effect, TargetSel};
    let content = Arc::new(warlord()?);
    let (mut gave, mut took) = (false, false);
    for (spell, def) in content.rules.spells.iter().filter(|(_, d)| !d.reform) {
        for rule in &def.effects {
            let (ability, gift, caster) = match (&rule.effect, rule.target) {
                (Effect::GrantAbility(a), TargetSel::AllOwnUnits) => (*a, true, Side::Attacker),
                (Effect::RevokeAbility(a), TargetSel::AllEnemyUnits) => (*a, false, Side::Defender),
                _ => continue,
            };
            let mut battle = playing(face_to_face(104 /* high_men_spearmen */, 104, 1), &content);
            if !gift {
                battle.units[0].grant(ability);
            }
            // The rule may be for other units than these swordsmen, who are of no realm.
            let swordsman = f4x_def::rules::facts::Facts {
                abilities: battle.units[0].abilities.clone(),
                kind: Some(f4x_core::rules::UnitKind::Normal),
                ..Default::default()
            };
            if !f4x_def::rules::facts::eval(&rule.condition, &swordsman) {
                continue;
            }
            battle.wizards[caster.index()].globals.push(spell);
            let wizards = battle.wizards.clone();
            for unit in &mut battle.units {
                unit.set_wizards(wizards.clone());
            }
            let has = battle.units[0].abilities.contains(&ability);
            assert_eq!(has, gift, "{}", def.id);
            gave |= gift;
            took |= !gift;
        }
    }
    assert!(gave && took, "{gave} {took}");
    Ok(())
}

#[test]
fn a_summoned_swimmer_comes_up_in_water_of_its_own_making() -> TestResult {
    use f4x_battle::battlemagic::spell_type::SpellType;
    use f4x_def::rules::MovementType;
    let content = Arc::new(warlord()?);
    let (spell, unit) = content
        .rules
        .spells
        .iter()
        .find_map(|(s, d)| match SpellType::of(s, d) {
            Some(SpellType::Summon(u))
                if content.rules.units.get(u).movement == MovementType::Sailing =>
            {
                Some((s, u))
            }
            _ => None,
        })
        .ok_or("no spell")?;
    let mut battle = playing(face_to_face(104 /* high_men_spearmen */, 104, 1), &content);
    let cell = (10, 12);
    assert!(!battle.map.is_flooded(cell), "land before the portal opens");
    let def = content.rules.spells.get(spell);
    let player = battle.player_of(Side::Attacker);
    battle.apply_spell(&f4x_battle::battlemagic::spell::Cast {
        spell,
        def,
        kind: SpellType::Summon(unit),
        side: Side::Attacker,
        player,
        aim: f4x_battle::battlemagic::caster::SpellAim::Tile(cell),
        pool: def.cost as i32,
    });
    assert!(battle.map.is_flooded(cell));
    let made = battle.units.last().ok_or("no unit")?;
    assert_eq!((made.unit_id, made.cell), (Some(unit), cell));
    Ok(())
}

/// Two spearmen facing each other, the first with the ability, set up as a battle begins.
fn readied(id: &str) -> Result<(Arc<Content>, Battle), Box<dyn std::error::Error>> {
    let content = Arc::new(warlord()?);
    let given = ability(&content, id)?;
    let mut battle = playing(face_to_face(104 /* high_men_spearmen */, 104, 1), &content);
    battle.units[0].grant(given);
    for side in [Side::Attacker, Side::Defender] {
        battle.ready_side(side);
    }
    Ok((content, battle))
}

#[test]
fn a_plague_lords_enemies_fight_weakened() -> TestResult {
    let (content, battle) = readied("plague_lord")?;
    let plague = ability(&content, "plagued")?;
    assert!(battle.units[1].abilities.contains(&plague));
    assert!(!battle.units[0].abilities.contains(&plague));
    let resistance = |u: usize| battle.now(u).map(|n| n.resistance());
    assert!(resistance(1) < resistance(0));
    Ok(())
}

#[test]
fn dark_force_wounds_its_bearer_and_no_one_heals_the_rot_bound() -> TestResult {
    let (content, mut battle) = readied("dark_force")?;
    let force = ability(&content, "dark_force")?;
    let wound = content.rules.abilities.get(force).turn_wound as i32;
    let before = battle.units[0].hit_points();
    battle.side_turn_effects(Side::Attacker);
    assert_eq!(battle.units[0].hit_points(), before - wound);

    let (_, mut battle) = readied("rot_bound")?;
    battle.units[0].set_front_damage(1);
    assert_eq!(battle.units[0].heal_points(1, false), 0);
    Ok(())
}

#[test]
fn a_warded_sides_enemies_fight_with_plain_weapons() -> TestResult {
    use f4x_def::rules::unit_flag::UnitFlag;
    let content = Arc::new(warlord()?);
    let ward = ability(&content, "underworld_ward")?;
    let mut battle = playing(face_to_face(104 /* high_men_spearmen */, 104, 1), &content);
    battle.units[1].grant(ability(&content, "magical_weapon")?);
    let armed = |b: &Battle| b.now(1).map(|u| u.flag(UnitFlag::MagicalWeapon));
    assert!(armed(&battle).unwrap_or_default());
    battle.units[0].grant(ward);
    for side in [Side::Attacker, Side::Defender] {
        battle.ready_side(side);
    }
    assert!(!armed(&battle).unwrap_or(true));
    Ok(())
}

#[test]
fn creatures_leave_the_units_of_a_friend_of_the_wild_alone() -> TestResult {
    use crate::testworld::{at, game, spawn, COAST_CITY, P0};
    use f4x_core::player::MONSTERS;
    let content = Arc::new(warlord()?);
    let (friendship, _) = (content.rules.spells.iter())
        .find(|(_, d)| d.wild.is_some())
        .ok_or("no such spell")?;
    let fought = |creature: u16, friend: bool| {
        let mut g = game(COAST_CITY, 8 /* high_men */);
        g.world_mut().set_content(content.clone());
        // All around, so that the band cannot walk off before it chooses whom to strike.
        for (x, y) in (3..=5).flat_map(|x| (3..=5).map(move |y| (x, y))) {
            if (x, y) != (4, 4) {
                spawn(&mut g, P0, at(x, y), 104 /* high_men_spearmen */, 1);
            }
        }
        spawn(&mut g, MONSTERS, at(4, 4), creature, 4);
        if friend {
            g.scenario_add_global(P0, friendship);
        }
        g.reveal_map(MONSTERS);
        g.set_human(None);
        let events =
            f4x_ai::Ai::new(MONSTERS).play_turn(&mut f4x_master::Seat::new(&mut g, MONSTERS));
        (events.iter()).any(|e| matches!(e, f4x_core::world::Event::BattleStarted { .. }))
    };
    let (drakes, soldiers) = (164 /* great_drake */, 113 /* high_men_paladins */);
    assert!(fought(drakes, false), "creatures attack others");
    assert!(!fought(drakes, true), "but not a friend");
    assert!(fought(soldiers, true), "and brigands know no friend");
    Ok(())
}

#[test]
fn a_wizard_gives_its_vials_to_heroes_that_can_learn() -> TestResult {
    use f4x_newgame::setup::{new_game, NewGame};
    let content = Arc::new(warlord()?);
    let vials = (content.rules.config.item.vials.as_ref()).ok_or("no vials")?;
    let spec = NewGame {
        all_ai: true,
        ..NewGame::with_wizards(2)
    };
    let mut g = f4x_master::Game::from(new_game(&content, &spec)?);
    let owner = g.wizards()[0];
    let hero = (0..content.rules.hero_templates.len())
        .find_map(|k| g.cheat_hire_hero(owner, k, None).ok())
        .ok_or("no hero")?;
    let ability = (vials.teach.iter())
        .map(|r| r.ability)
        .find(|&a| g.units().can_learn(hero, a) && !g.units().unit_has_ability(hero, a))
        .ok_or("nothing to learn")?;
    let vial = f4x_core::item::Item {
        name: String::new(),
        kind: f4x_def::rules::ItemKind::Vial,
        cost: vials.cost,
        icon: vials.icon,
        bonus: Default::default(),
        powers: Vec::new(),
        charges: None,
        prefab: None,
        made: None,
        teaches: Some(ability),
    };
    g.world_mut().give_item(owner, vial);
    let mut ai = f4x_ai::Ai::new(owner);
    ai.play_turn(&mut f4x_master::Seat::new(&mut g, owner));
    assert!(g.units().unit_has_ability(hero, ability), "it learned");
    assert_eq!(
        g.items().armory(owner).items().count(),
        0,
        "the vial is gone"
    );
    Ok(())
}

/// Computer wizards who are all Outlanders, after so many rounds.
fn outlanders_after(
    rounds: u32,
    seed: u64,
) -> Result<f4x_master::Game, Box<dyn std::error::Error>> {
    use f4x_newgame::setup::{new_game, NewGame};
    let content = Arc::new(warlord()?);
    let mut spec = NewGame::with_wizards(3);
    spec.seed = seed;
    spec.all_ai = true;
    spec.settings.basic.opponents = 2;
    spec.settings.wizards.outlanders.ai = 3;
    let mut game = f4x_master::Game::from(new_game(&content, &spec).map_err(|e| e.to_string())?);
    let mut ais = f4x_ai::computer_ais(&game);
    for _ in 0..rounds {
        f4x_ai::play_round(&mut game, &mut ais);
    }
    Ok(game)
}

#[test]
fn a_computer_outlander_casts_its_free_spell_and_puts_its_power_into_technologies() -> TestResult {
    use f4x_core::spell::global_enchantment::GlobalEffect;
    for seed in 1..4 {
        let game = outlanders_after(30, seed)?;
        let rules = &game.content().rules;
        let outlander = rules.config.wizard.outlander.ok_or("no Outlander")?;
        let technology = |s: f4x_core::rules::SpellId| {
            let def = rules.spells.get(s);
            def.reform && def.retorts.contains(&outlander)
        };
        for p in game.wizards() {
            let wizard = game.wizard(p).ok_or("a wizard")?;
            if wizard.trains_skill(rules) || wizard.is_banished() {
                continue;
            }
            let of = format!("seed {seed}, {p:?}");
            assert!(
                game.has_global_effect(p, GlobalEffect::BuildingTree),
                "{of}"
            );
            assert_eq!(wizard.power_split().skill, 0, "{of}");
            let mut studied = wizard.known().into_iter().chain(wizard.researching());
            assert!(studied.any(technology), "{of}: no technology");
        }
    }
    Ok(())
}

#[test]
fn a_blow_of_frost_freezes_as_often_as_its_spell_says_and_only_what_can_freeze() -> TestResult {
    use f4x_battle::battlemagic::spell_type::SpellType;
    let content = Arc::new(warlord()?);
    let (types, traits) = (content.rules.spells.iter())
        .find_map(|(s, d)| match SpellType::of(s, d) {
            Some(SpellType::Damage { types, traits, .. }) if traits.freeze_percent > 0 => {
                Some((types, traits))
            }
            _ => None,
        })
        .ok_or("no spell freezes")?;
    let ghostly = (content.rules.abilities.defs().iter())
        .find(|a| a.id == "non_corporeal")
        .map(|a| Ability::new(a.num))
        .ok_or("no such ability")?;
    let battle = playing(face_to_face(104 /* high_men_spearmen */, 104, 1), &content);
    let frozen = |ghost: bool| {
        (0..1000)
            .filter(|&seed| {
                let mut fight = reseeded(&battle, seed);
                if ghost {
                    fight.units[1].grant(ghostly);
                }
                fight.strike(Side::Attacker, &[1], 0, types, &traits);
                fight.units[1].frozen > 0
            })
            .count()
    };
    let expected = traits.freeze_percent as usize * 10;
    assert!(frozen(false).abs_diff(expected) < 60, "{}", frozen(false));
    assert_eq!(frozen(true), 0);
    Ok(())
}
