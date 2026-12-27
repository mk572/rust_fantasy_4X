//! Class 9: what the score options of a mod change in the battles (`docs/game-settings.md` section 5.4).

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use f4x_battle::battle::facts::BattleFacts;
use f4x_battle::battle::Battle;
use f4x_battle::battlemagic::field::Field;
use f4x_battle::battlemagic::spell_type::SpellType;
use f4x_battle::Side;
use f4x_def::rules::battle_ground::{BattleOptions, UnseenHelp};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::UnitKind;

use crate::c9_land::{content, plain, units, warlord_facts};

const SEEDS: std::ops::Range<u64> = 0..60;

/// The battle rules of every option of the mod that has some of the wanted kind.
fn options(wanted: impl Fn(&BattleOptions) -> bool) -> Vec<BattleOptions> {
    let content = content();
    let all = content.settings.score_options.iter();
    let found: Vec<_> = all
        .map(|o| o.rules.battle.clone())
        .filter(|b| wanted(b))
        .collect();
    assert!(!found.is_empty(), "no option has the rule");
    found
}

fn with(mut facts: BattleFacts, options: &BattleOptions, seed: u64) -> Battle {
    let mut content = facts.content.copy_to_change();
    content.rules.battle.options = options.clone();
    facts.content = Arc::new(content);
    facts.seed = seed;
    Battle::from_facts(&facts).battle
}

fn creature_of(realm: Realm) -> u16 {
    let content = content();
    let fantastic = |n: &u16| {
        let id = content.rules.units.id_numbered(*n).expect("a unit");
        content.rules.units.get(id).kind == UnitKind::Summoned
    };
    let found = units(|u| u.realm == Some(realm) && u.own_melee > 0);
    let creature = found.into_iter().find(fantastic);
    creature.expect("a creature of the realm")
}

/// How often each gift was given, and each spell worked for the defenders.
fn seen(facts: &BattleFacts, options: &BattleOptions, help: &UnseenHelp) -> HashSet<Field> {
    let content = content();
    let mut fields = HashSet::new();
    let mut gifts = BTreeSet::new();
    for seed in SEEDS {
        let b = with(facts.clone(), options, seed);
        for u in b.units.iter() {
            let given: Vec<_> = (help.gifts.iter())
                .filter(|g| u.enchantments.contains(g))
                .collect();
            let wanted = usize::from(u.side == Side::Defender);
            assert_eq!(given.len(), wanted, "seed {seed}: {given:?}");
            gifts.extend(given.into_iter().copied());
        }
        for &(_, spell) in &help.fields {
            let field = Field::of(content.rules.spells.get(spell));
            if let Some(field) = field.filter(|&f| b.has_field(Side::Defender, f)) {
                fields.insert(field);
            }
        }
    }
    assert_eq!(gifts.len(), help.gifts.len(), "{:?}", help.realm);
    fields
}

#[test]
fn each_guard_of_a_node_has_a_gift_and_the_node_works_one_and_the_same_spell() {
    for options in options(|b| !b.node_help.is_empty()) {
        for help in &options.node_help {
            let mut facts = warlord_facts(&[plain()], &[plain(), plain()]);
            facts.ground.node_site = Some(help.realm);
            let mut fields = HashSet::new();
            for x in 0..help.fields.len() as u32 {
                facts.site.x = x;
                let here = seen(&facts, &options, help);
                assert!(here.len() <= 1, "{:?} {here:?}", help.realm);
                fields.extend(here);
            }
            let spells = &content().rules.spells;
            let lasting = help.fields.iter();
            let lasting: HashSet<_> = lasting
                .filter_map(|&(_, s)| Field::of(spells.get(s)))
                .collect();
            assert_eq!(fields, lasting, "{:?}", help.realm);
        }
    }
}

#[test]
fn a_wizard_who_holds_a_node_gets_no_help_there() {
    for options in options(|b| !b.node_help.is_empty()) {
        for help in &options.node_help {
            let mut facts = warlord_facts(&[plain()], &[plain()]);
            facts.ground.node_site = Some(help.realm);
            facts.defenders.wizard.is_wizard = true;
            let b = with(facts, &options, 1);
            assert!(b.units.iter().all(|u| u.enchantments.is_empty()));
            assert!(b.fields.iter().all(Vec::is_empty));
        }
    }
}

#[test]
fn the_creatures_of_a_realm_have_gifts_and_now_and_then_a_spell_for_their_side() {
    for options in options(|b| !b.creature_help.is_empty()) {
        for help in &options.creature_help {
            let facts = warlord_facts(&[plain()], &[creature_of(help.realm)]);
            let fields = seen(&facts, &options, help);
            assert!(!fields.is_empty(), "{:?}", help.realm);
        }
    }
}

#[test]
fn every_spell_of_the_unseen_helpers_can_work_for_a_side() {
    let content = content();
    for options in options(|b| !b.node_help.is_empty() || !b.creature_help.is_empty()) {
        for help in options.node_help.iter().chain(&options.creature_help) {
            for &(_, spell) in &help.fields {
                let def = content.rules.spells.get(spell);
                let works = Field::of(def).is_some() || SpellType::of(spell, def).is_some();
                assert!(works, "{}", def.id);
            }
        }
    }
}

#[test]
fn the_dice_change_a_units_resistance_for_the_battle_by_one_of_their_numbers() {
    for options in options(|b| !b.resistance_dice.is_empty()) {
        let facts = warlord_facts(&[plain()], &[plain()]);
        let before = with(facts.clone(), &BattleOptions::default(), 0);
        let mut changes = BTreeSet::new();
        for seed in SEEDS {
            let b = with(facts.clone(), &options, seed);
            for (u, was) in b.units.iter().zip(&before.units) {
                changes.insert(u.own_resistance - was.own_resistance);
            }
        }
        let mut wanted: BTreeSet<i32> = options.resistance_dice.iter().map(|d| d.1).collect();
        if options.resistance_dice.iter().map(|d| d.0).sum::<u32>() < 100 {
            wanted.insert(0);
        }
        assert_eq!(changes, wanted);
    }
}

#[test]
fn only_those_who_meet_the_human_are_the_better_for_it() {
    for options in options(|b| b.against_human.is_some()) {
        for human in [None, Some(Side::Attacker), Some(Side::Defender)] {
            let mut facts = warlord_facts(&[plain()], &[plain()]);
            facts.attackers.wizard.is_human = human == Some(Side::Attacker);
            facts.defenders.wizard.is_human = human == Some(Side::Defender);
            let plain = with(facts.clone(), &BattleOptions::default(), 1);
            let b = with(facts, &options, 1);
            for (u, was) in b.units.iter().zip(&plain.units) {
                let better = human.is_some_and(|h| h != u.side);
                let more = options.against_human.expect("asked for");
                let gain =
                    |of: fn(&f4x_battle::UnitNow) -> i32| of(&b.now_of(u)) - of(&plain.now_of(was));
                let wanted = |more: i32| if better { more } else { 0 };
                assert_eq!(gain(|n| n.to_hit()), wanted(more.to_hit), "{human:?}");
                assert_eq!(gain(|n| n.to_block()), wanted(more.to_block), "{human:?}");
                assert_eq!(
                    gain(|n| n.resistance()),
                    wanted(more.resistance),
                    "{human:?}"
                );
            }
        }
    }
}
