//! Class 9: the smaller rules of single units that Warlord's `UnitCalc.CAS` sets, read from its settings.

use f4x_battle::attack::Mode;
use f4x_battle::battle::facts::{BattleFacts, CityFacts};
use f4x_battle::battle::{Battle, BattleCommand};
use f4x_battle::battlemagic::caster::SpellAim;
use f4x_battle::battlemagic::field::Field;
use f4x_battle::testutil::drive::act;
use f4x_battle::testutil::stub::StubWorld;
use f4x_battle::{HeroSheet, Side, UnitCasting};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::effects::{Condition, Effect};
use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::{Ability, AbilityDef, SpellId, Stat, UnitCast};

use crate::c9_facts::city;
use crate::c9_land::{content, desert, end_turn, on, plain, units, warlord_facts};

fn plain_facts(attacker: u16, defender: u16) -> BattleFacts {
    let mut f = on(desert(), 5);
    let own = warlord_facts(&[attacker], &[defender]);
    f.attackers = own.attackers;
    f.defenders = own.defenders;
    f
}

fn plain_battle(attacker: u16, defender: u16) -> Battle {
    Battle::from_facts(&plain_facts(attacker, defender)).battle
}

fn ability(wanted: impl Fn(&AbilityDef) -> bool) -> Ability {
    let content = content();
    let found = content.rules.abilities.iter().find(|(_, d)| wanted(d));
    found.expect("an ability").0
}

fn field_spell(field: Field) -> SpellId {
    let content = content();
    let mut spells = content.rules.spells.iter();
    spells
        .find(|(_, d)| Field::of(d) == Some(field))
        .expect("a spell of the field")
        .0
}

#[test]
fn a_second_hurricane_adds_what_the_setting_says_and_an_eye_of_the_storm_knows_none() {
    let rules = content().rules.battle.fields.hurricane;
    let two = rules.both.expect("the second one counts");
    let storm = field_spell(Field::Hurricane);
    let mut b = plain_battle(plain(), plain());
    b.raise_field(Side::Attacker, Field::Hurricane, storm);
    let one = b.field_bonus_for(&b.units[0]);
    assert_eq!(one.shot_to_hit, rules.shot_to_hit);
    assert_eq!(one.breath_to_hit, rules.breath_to_hit);
    b.raise_field(Side::Defender, Field::Hurricane, storm);
    let both = b.field_bonus_for(&b.units[0]);
    assert_eq!(both.shot_to_hit, rules.shot_to_hit + two.shot_percent);
    assert_eq!(both.breath_to_hit, rules.breath_to_hit + two.breath_percent);

    let flier = units(|u| u.flag(UnitFlag::Flies))[0];
    let mut b = plain_battle(flier, flier);
    b.raise_field(Side::Defender, Field::Hurricane, storm);
    b.note_invisibility();
    assert!(!b.units[0].flag(UnitFlag::Flies));
    let mut f = plain_facts(flier, flier);
    let eye = ability(|d| d.weathers_hurricane);
    f.attackers.units[0].sheet.abilities.push(eye);
    let mut b = Battle::from_facts(&f).battle;
    b.raise_field(Side::Defender, Field::Hurricane, storm);
    b.note_invisibility();
    assert!(b.units[0].flag(UnitFlag::Flies));
    assert!(!b.units[1].flag(UnitFlag::Flies));
    assert_eq!(b.field_bonus_for(&b.units[0]).shot_to_hit, 0);
}

#[test]
fn a_cloud_of_shadow_makes_the_attackers_defend_worse_and_not_the_defenders() {
    let content = content();
    let percent = content.rules.battle.fields.gloom_block_percent;
    let fields = &content.rules.battle.changes.cloud_of_shadow_fields;
    assert!(fields.iter().any(|f| Field::named(f) == Some(Field::Gloom)));
    let mut f = plain_facts(plain(), plain());
    f.ground.city = Some(city());
    let mut b = Battle::from_facts(&f).battle;
    let before = [0, 1].map(|i| b.field_bonus_for(&b.units[i]).to_block);
    let cloud = content.rules.battle.ground.storms[0].spells[0].0;
    b.raise_field(Side::Defender, Field::Gloom, cloud);
    let after = [0, 1].map(|i| b.field_bonus_for(&b.units[i]).to_block);
    assert_eq!(after, [before[0] + percent, before[1]]);
}

#[test]
fn an_enchantment_cast_in_the_battle_adds_what_only_battle_gives() {
    let content = content();
    let mut checked = 0;
    for (spell, def) in content.rules.spells.iter() {
        let of_battle = |c: &Condition| c.holds_of_battle_cast(0);
        if !def.effects.iter().any(|r| of_battle(&r.condition)) {
            continue;
        }
        let shoots = |u: &f4x_battle::BattleUnit| u.has_ranged_attack();
        let number = units(|u| u.own_melee > 0 && !shoots(u) && !u.is_fantastic())[0];
        let mut overland = plain_facts(number, plain());
        overland.attackers.units[0].sheet.enchantments.push(spell);
        let overland = Battle::from_facts(&overland).battle;
        let mut b = plain_battle(number, plain());
        b.enchant_unit(0, spell, b.attacker, &[], &[]);
        for r in def.effects.iter().filter(|r| of_battle(&r.condition)) {
            match &r.effect {
                Effect::GrantAbility(a) => {
                    assert!(b.units[0].has(*a), "{}", def.id);
                    assert!(!overland.units[0].has(*a), "{}", def.id);
                }
                Effect::Modify { stat, value, .. } => {
                    assert_eq!(*stat, Stat::Thrown, "{} needs a check of its own", def.id);
                    assert_eq!(b.units[0].own_thrown, value.floor(), "{}", def.id);
                    assert_eq!(overland.units[0].own_thrown, 0, "{}", def.id);
                }
                other => panic!("{}: no check for {other:?}", def.id),
            }
        }
        // Who throws already breathes beside it, and throws no better for it.
        let breath = Ability::new(19 /* fire_breath */);
        let breathes = |r: &f4x_def::rules::effects::EffectRule| {
            of_battle(&r.condition) && r.effect == Effect::GrantAbility(breath)
        };
        if !def.effects.iter().any(breathes) {
            checked += 1;
            continue;
        }
        if let Some(&thrower) = units(|u| u.has(Ability::new(68 /* thrown */))).first() {
            let mut b = plain_battle(thrower, plain());
            let had = b.units[0].abilities.clone();
            let mut overland = plain_facts(thrower, plain());
            overland.attackers.units[0].sheet.enchantments.push(spell);
            let overland = Battle::from_facts(&overland).battle;
            b.enchant_unit(0, spell, b.attacker, &[], &[]);
            assert!(!had.contains(&breath), "{}", def.id);
            assert!(b.units[0].has(breath), "{}", def.id);
            assert!(b.units[0].own_thrown_second > 0, "{}", def.id);
            let thrown = |b: &Battle| b.units[0].own_thrown;
            assert_eq!(thrown(&b), thrown(&overland), "{}", def.id);
        }
        checked += 1;
    }
    assert!(checked > 0);
}

fn blow_to_hit(b: &Battle) -> i32 {
    let u = &b.units[0];
    u.melee_combatant(&b.content.rules, false, b.field_bonus_for(u))
        .to_hit
}

#[test]
fn a_better_aim_for_shots_helps_shots_alone() {
    let content = content();
    let aims = |d: &f4x_def::rules::SpellDef| {
        d.effects.iter().find_map(|r| match r.effect {
            Effect::Modify {
                stat: Stat::ShotToHit,
                value,
                ..
            } => Some(value.floor()),
            _ => None,
        })
    };
    let (spell, percent) = content
        .rules
        .spells
        .iter()
        .find_map(|(s, d)| Some((s, aims(d)?)))
        .expect("a spell for shots");
    let archer = units(|u| u.own_ranged > 0 && u.own_melee > 0)[0];
    let mut b = plain_battle(archer, plain());
    let hits = |b: &Battle| [blow_to_hit(b), b.shot_of(0, 1).0.to_hit];
    let before = hits(&b);
    let def = content.rules.spells.get(spell);
    let mods = f4x_def::rules::stats::passive_modifiers(
        &def.effects,
        f4x_def::rules::Source::Spell(spell),
    );
    b.enchant_unit(0, spell, b.attacker, &mods, &[]);
    let after = hits(&b);
    assert!(percent > 0);
    assert_eq!(after, [before[0], before[1] + percent]);
}

#[test]
fn a_fissure_wounds_for_good_and_buries_by_the_defense() {
    let content = content();
    let burial = content.rules.battle.changes.burial.expect("it buries");
    let cracks = content
        .rules
        .spells
        .iter()
        .find(|(_, d)| d.id == "cracks_call")
        .expect("the spell")
        .0;
    let tries = 400;
    let (mut buried, mut dealt) = (0, 0);
    let mut defense = 0;
    for seed in 0..tries {
        let mut f = plain_facts(plain(), plain());
        f.seed = seed;
        let cast = UnitCast {
            spell: cracks,
            charges: 1,
            recharge: 0,
        };
        f.attackers.units[0].casting = UnitCasting::default().with_cast(Some(cast));
        let base = &mut f.defenders.units[0].sheet.base;
        base.insert(Stat::MaxHp, HalfInt::from_int(100));
        base.insert(Stat::Defense, HalfInt::from_int(8));
        let mut b = Battle::from_facts(&f).battle;
        defense = b.now(1).expect("it stands").defense();
        let whole = b.units[1].hit_points();
        let cell = b.units[1].cell;
        let world = StubWorld::sourced(&b);
        let command = BattleCommand::UnitCast {
            unit: 0,
            spell: cracks,
            aim: SpellAim::Tile(cell),
            mana: 0,
        };
        act(&mut b, &world, command).expect("a cast");
        dealt += whole - b.units[1].hit_points();
        if !b.units[1].buried {
            continue;
        }
        buried += 1;
        assert!(b.units[1].is_held(&content.rules));
        end_turn(&mut b);
        assert_eq!(b.units[1].moves_left, 0, "the buried do nothing");
        assert!(b.units[1].attacked);
    }
    let want = (defense as u32 * burial.percent_per_defense) as f32;
    let got = buried as f32 * 100.0 / tries as f32;
    assert!((got - want).abs() < 10.0, "{got} of {want} percent buried");
    let rolls = burial.rolls as f32 + burial.buried_rolls as f32 * want / 100.0;
    let mean = rolls * burial.roll_percent as f32 / 100.0 * burial.points as f32;
    let got = dealt as f32 / tries as f32;
    assert!((got - mean).abs() < mean / 4.0, "{got} dealt, {mean} meant");
}

#[test]
fn the_rooted_stay_where_they_are_and_the_ponderous_throw_instead_of_flying() {
    let content = content();
    let (rooted, heavy) = (ability(|d| d.rooted), ability(|d| d.lifted_throw > 0));
    let flight = ability(|d| d.flags.contains(&UnitFlag::Flies));
    let mut f = plain_facts(plain(), plain());
    f.attackers.units[0].sheet.abilities.push(rooted);
    let b = Battle::from_facts(&f).battle;
    assert!(b.units[0].is_held(&content.rules));
    f.attackers.units[0].sheet.abilities.push(flight);
    let b = Battle::from_facts(&f).battle;
    assert!(!b.units[0].is_held(&content.rules), "it flies away");

    let mut f = plain_facts(plain(), plain());
    f.attackers.units[0].sheet.abilities.push(heavy);
    let b = Battle::from_facts(&f).battle;
    assert_eq!(b.units[0].own_thrown.max(0), 0);
    f.attackers.units[0].sheet.abilities.push(flight);
    let b = Battle::from_facts(&f).battle;
    assert!(!b.units[0].flag(UnitFlag::Flies));
    let more = content.rules.abilities.get(heavy).lifted_throw;
    assert_eq!(b.units[0].own_thrown, more);
}

#[test]
fn the_touches_of_a_focused_unit_go_with_its_blows_alone() {
    let content = content();
    let numbers = content.rules.config.spell_effects.focus_magic;
    let (focus, _) = content
        .rules
        .spells
        .iter()
        .find(|(_, d)| UnitEffect::FocusMagic.is_in(d))
        .expect("the spell");
    for touch in [65 /* stoning_touch */, 98 /* death_touch */] {
        let mut f = plain_facts(plain(), plain());
        let sheet = &mut f.attackers.units[0].sheet;
        sheet.abilities.push(Ability::new(touch));
        sheet.enchantments.push(focus);
        let b = Battle::from_facts(&f).battle;
        let touches = |mode| {
            let u = &b.units[0];
            let bonus = b.field_bonus_for(u);
            let c = u.combatant(mode, 5, 0, &content.rules, false, bonus);
            c.special.stoning_touch || c.special.death_touch
        };
        assert!(touches(Mode::Melee));
        assert_eq!(touches(Mode::Ranged), !numbers.touches_in_melee_only);
    }
}

#[test]
fn focus_magic_cast_in_a_battle_gives_the_shots_it_says() {
    let content = content();
    let numbers = content.rules.config.spell_effects.focus_magic;
    let (focus, _) = content
        .rules
        .spells
        .iter()
        .find(|(_, d)| UnitEffect::FocusMagic.is_in(d))
        .expect("the spell");
    let mut b = Battle::from_facts(&plain_facts(plain(), plain())).battle;
    assert!(b.units[0].own_ranged <= 0 && b.units[0].ammo == 0);
    let player = b.attacker;
    b.lay_enchantment(0, focus, player);
    assert_eq!(b.units[0].ammo, numbers.ammo);
    assert!(b.units[0].own_ranged > 0);
}

#[test]
fn the_shots_of_an_energy_cannon_destroy_the_better_they_hit() {
    let content = content();
    let cannon = ability(|d| d.shots_destroy_per.is_some());
    let per = content
        .rules
        .abilities
        .get(cannon)
        .shots_destroy_per
        .expect("so many percent");
    let mut f = plain_facts(units(|u| u.own_ranged > 0)[0], plain());
    f.attackers.units[0].sheet.abilities.push(cannon);
    let b = Battle::from_facts(&f).battle;
    let u = &b.units[0];
    let die = content.rules.battle.combat_die;
    for to_hit in [0, 20, 45] {
        let c = u.combatant(
            Mode::Ranged,
            5,
            to_hit,
            &content.rules,
            false,
            b.field_bonus_for(u),
        );
        let percent = (die.hit_odds(c.hit_percent(0)) * 100.0).round();
        assert!(c.special.destruction);
        assert_eq!(c.special.destroy_penalty, percent as i32 / per);
    }
    let blow = u.combatant(
        Mode::Melee,
        5,
        0,
        &content.rules,
        false,
        b.field_bonus_for(u),
    );
    assert!(!blow.special.destruction);
}

#[test]
fn a_city_lends_its_spell_to_the_defenders_that_have_none() {
    let content = content();
    let lent = content
        .rules
        .buildings
        .iter()
        .find_map(|(_, d)| d.defenders_cast)
        .expect("a building that lends a spell");
    let caster = units(|u| !u.casting.abilities.is_empty())[0];
    let mut f = warlord_facts(&[plain()], &[plain(), caster]);
    let own = UnitCasting::default().with_cast(
        content
            .rules
            .units
            .get(content.rules.units.id_numbered(caster).expect("a unit"))
            .cast,
    );
    f.defenders.units[1].casting = own.clone();
    f.ground.city = Some(CityFacts {
        defenders_cast: Some(lent),
        ..city()
    });
    let b = Battle::from_facts(&f).battle;
    let charges = |i: usize| {
        let all = b.unit_charges(i).into_iter();
        all.map(|c| (c.spell, c.left)).collect::<Vec<_>>()
    };
    assert_eq!(charges(0), []);
    assert_eq!(charges(1), [(lent.spell, lent.charges)]);
    if !own.abilities.is_empty() {
        assert!(!charges(2).contains(&(lent.spell, lent.charges)));
    }
}

#[test]
fn heroes_get_the_mana_of_their_wizard_and_their_items() {
    let content = content();
    let mut f = plain_facts(plain(), plain());
    let given = 40;
    let sheet = &mut f.attackers.units[0].sheet;
    sheet.hero = Some(HeroSheet {
        abilities: Default::default(),
        casting_skill: 3,
        mana_base: 0,
        item_spell_skill: 0,
    });
    let mana = |f: &BattleFacts| Battle::from_facts(f).battle.units[0].mana;
    let before = mana(&f);
    let modifier = f4x_def::rules::Modifier::new(
        Stat::CasterMana,
        f4x_def::rules::ModOp::Add,
        given,
        f4x_def::rules::Source::Other,
    );
    f.attackers.units[0].sheet.modifiers.push(modifier);
    assert_eq!(mana(&f), before + given);

    // One without skill of its own casts with an ability: its items count too.
    let casts = ability(|d| d.caster_mana > 0);
    let sheet = &mut f.attackers.units[0].sheet;
    sheet.modifiers.clear();
    sheet.abilities.push(casts);
    if let Some(hero) = &mut sheet.hero {
        hero.casting_skill = 0;
    }
    assert_eq!(mana(&f), content.rules.abilities.get(casts).caster_mana);
    if let Some(hero) = &mut f.attackers.units[0].sheet.hero {
        hero.item_spell_skill = 15;
    }
    assert_eq!(
        mana(&f),
        content.rules.abilities.get(casts).caster_mana + 15
    );
}

/// What the first unit's side lays on it in the battle.
fn laid_on(b: &mut Battle, spell: SpellId) {
    let content = content();
    let def = content.rules.spells.get(spell);
    let source = f4x_def::rules::Source::Spell(spell);
    let mods = f4x_def::rules::stats::passive_modifiers(&def.effects, source);
    b.enchant_unit(0, spell, b.attacker, &mods, &[]);
}

fn given(def: &f4x_def::rules::SpellDef, wanted: Stat) -> Option<i32> {
    def.effects.iter().find_map(|r| match r.effect {
        Effect::Modify { stat, value, .. } if stat == wanted => Some(value.floor()),
        _ => None,
    })
}

#[test]
fn hit_points_given_to_a_unit_are_shared_out_among_its_figures() {
    let content = content();
    let spells = (content.rules.spells.iter())
        .filter_map(|(s, d)| Some((s, given(d, Stat::UnitHits)?)))
        .collect::<Vec<_>>();
    assert!(!spells.is_empty());
    let mut sizes = std::collections::BTreeMap::new();
    for number in units(|_| true) {
        let figures = plain_battle(number, plain()).units[0].figures_start as i32;
        sizes.entry(figures).or_insert(number);
    }
    assert!(sizes.len() > 1);
    for &(spell, hits) in &spells {
        for (&figures, &number) in &sizes {
            let mut b = plain_battle(number, plain());
            let before = b.units[0].hits;
            laid_on(&mut b, spell);
            let each = b.units[0].hits - before;
            assert_eq!(each, (hits / figures).max(1), "{figures} figures");
        }
    }
}

#[test]
fn a_better_aim_for_every_attack_helps_every_attack_alike() {
    let content = content();
    let (spell, percent) = (content.rules.spells.iter())
        .find_map(|(s, d)| Some((s, given(d, Stat::ToHit).filter(|&n| n > 0)?)))
        .expect("a spell for every attack");
    let archer = units(|u| u.own_ranged > 0 && u.own_melee > 0)[0];
    let mut b = plain_battle(archer, plain());
    let hits = |b: &Battle| [blow_to_hit(b), b.shot_of(0, 1).0.to_hit];
    let before = hits(&b);
    laid_on(&mut b, spell);
    assert!(percent > 0);
    assert_eq!(hits(&b), before.map(|n| n + percent));
}
