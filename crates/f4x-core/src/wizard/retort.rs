//! What retorts do to one spell.

use std::collections::BTreeSet;

use crate::rules::effects::SpellTag;
use crate::rules::exec::Facts;
use crate::rules::stats::compute;
use crate::rules::{ModOp, Modifier, Rules, SpellDef, SpellId, Stat};
use crate::wizard::magic::{is_crafting, is_summoning, Retort};
use f4x_def::half_int::HalfInt;

fn facts(def: &SpellDef, in_battle: bool) -> Facts {
    let mut spell_tags = Vec::new();
    if is_summoning(def) {
        spell_tags.push(SpellTag::Summoning);
    }
    if is_crafting(def) {
        spell_tags.push(SpellTag::Crafting);
    }
    if def.duration == f4x_def::rules::Duration::Permanent {
        spell_tags.push(SpellTag::Enchantment);
    }
    Facts {
        realm: Some(def.realm),
        spell: Some(SpellId::new(def.num)),
        spell_tags,
        in_battle,
        ..Facts::default()
    }
}

fn modifiers(
    rules: &Rules,
    retorts: &BTreeSet<Retort>,
    known: &BTreeSet<SpellId>,
    def: &SpellDef,
    in_battle: bool,
) -> Vec<Modifier> {
    f4x_def::rules::retort_stat::stat_modifiers(
        rules,
        retorts.iter().copied(),
        known.iter().copied(),
        &facts(def, in_battle),
    )
}

pub fn stat_with(
    rules: &Rules,
    retorts: &BTreeSet<Retort>,
    known: &BTreeSet<SpellId>,
    stat: Stat,
    base: i32,
    facts: &Facts,
) -> i32 {
    f4x_def::rules::retort_stat::stat_with(
        rules,
        retorts.iter().copied(),
        known.iter().copied(),
        stat,
        base,
        facts,
    )
}

pub fn stat_half(
    rules: &Rules,
    retorts: &BTreeSet<Retort>,
    known: &BTreeSet<SpellId>,
    stat: Stat,
    base: HalfInt,
) -> HalfInt {
    f4x_def::rules::retort_stat::stat_half(
        rules,
        retorts.iter().copied(),
        known.iter().copied(),
        stat,
        base,
    )
}

pub fn stat(
    rules: &Rules,
    retorts: &BTreeSet<Retort>,
    known: &BTreeSet<SpellId>,
    stat: Stat,
    base: i32,
) -> i32 {
    stat_with(rules, retorts, known, stat, base, &Facts::default())
}

pub fn cost_cuts(
    rules: &Rules,
    retorts: &BTreeSet<Retort>,
    known: &BTreeSet<SpellId>,
    def: &SpellDef,
    in_battle: bool,
) -> Vec<i32> {
    modifiers(rules, retorts, known, def, in_battle)
        .iter()
        .filter(|m| m.stat == Stat::SpellCostPercent)
        .map(|m| -compute(Stat::SpellCostPercent, 0, std::slice::from_ref(m)))
        .collect()
}

pub fn research_bonus(
    rules: &Rules,
    retorts: &BTreeSet<Retort>,
    known: &BTreeSet<SpellId>,
    def: &SpellDef,
) -> i32 {
    let mods = modifiers(rules, retorts, known, def, false);
    debug_assert!(mods
        .iter()
        .all(|m| m.stat != Stat::ResearchIncome || m.op != ModOp::Set));
    compute(Stat::ResearchIncome, 100, &mods) - 100
}
