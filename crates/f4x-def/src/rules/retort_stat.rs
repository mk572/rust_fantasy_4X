//! What a wizard's retorts do to a stat of the wizard or of what it owns (the levels of its units,
//! its mana income), read from the `effects` of each retort's row in `retorts.ron`.
//!
//! Tests: in `f4x-core`'s wizard/retort.rs.

use super::effects::{Effect, Trigger};
use super::facts::{eval, Facts};
use super::stats::{compute, compute_half, Modifier, Source, Stat};
use super::{RetortDef, Rules, SpellDef};
use crate::half_int::HalfInt;
use crate::rules::Id;

/// A rule aimed at units (the wizard's own, or its enemies' in a battle) is read by the units' own
/// stats, not by the wizard's.
fn is_aimed_at_units(target: super::effects::TargetSel) -> bool {
    matches!(
        target,
        super::effects::TargetSel::AllOwnUnits | super::effects::TargetSel::AllEnemyUnits
    )
}

/// The changes the retorts make to wizard-wide stats, the rules whose condition holds for `facts`,
/// and those of the reforms among the spells the wizard `known` (`SpellDef::reform`).
pub fn stat_modifiers(
    rules: &Rules,
    retorts: impl IntoIterator<Item = Id<RetortDef>>,
    known: impl IntoIterator<Item = Id<SpellDef>>,
    facts: &Facts,
) -> Vec<Modifier> {
    let reforms = known
        .into_iter()
        .filter_map(|s| rules.spells.try_get(s).map(|d| (s, d)))
        .filter(|(_, d)| d.reform)
        .flat_map(|(s, d)| {
            d.effects
                .iter()
                .filter(|rule| rule.when == Trigger::Passive)
                .filter(|rule| !is_aimed_at_units(rule.target))
                .filter(|rule| eval(&rule.condition, facts))
                .filter_map(move |rule| match rule.effect {
                    Effect::Modify {
                        stat, op, value, ..
                    } => Some(Modifier::amount(stat, op, value, Source::Spell(s))),
                    _ => None,
                })
        });
    retorts
        .into_iter()
        .filter_map(|r| rules.retorts.try_get(r).map(|row| (r, row)))
        .flat_map(|(r, row)| {
            row.effects
                .iter()
                .filter(|rule| rule.when == Trigger::Passive)
                .filter(|rule| eval(&rule.condition, facts))
                .filter_map(move |rule| match rule.effect {
                    Effect::Modify {
                        stat, op, value, ..
                    } => Some(Modifier::amount(stat, op, value, Source::Retort(r))),
                    _ => None,
                })
        })
        .chain(reforms)
        .collect()
}

/// The changes the global enchantments a wizard keeps make to its own stats (Warlord's Domain of
/// Enchanter doubles the dispel resistance): the passive rules of `kept`, as for a reform.
pub fn kept_modifiers(
    rules: &Rules,
    kept: impl IntoIterator<Item = Id<SpellDef>>,
    facts: &Facts,
) -> Vec<Modifier> {
    kept.into_iter()
        .filter_map(|s| rules.spells.try_get(s).map(|d| (s, d)))
        .flat_map(|(s, d)| {
            d.effects
                .iter()
                .filter(|rule| rule.when == Trigger::Passive)
                .filter(|rule| !is_aimed_at_units(rule.target))
                .filter(|rule| eval(&rule.condition, facts))
                .filter_map(move |rule| match rule.effect {
                    Effect::Modify {
                        stat, op, value, ..
                    } => Some(Modifier::amount(stat, op, value, Source::Spell(s))),
                    _ => None,
                })
        })
        .collect()
}

/// `base` changed by the retorts' rules for `stat` (a wizard-wide stat such as `ManaIncome` or
/// `CastingSkill`, not one about a spell), the rules whose condition holds for `facts`.
pub fn stat_with(
    rules: &Rules,
    retorts: impl IntoIterator<Item = Id<RetortDef>>,
    known: impl IntoIterator<Item = Id<SpellDef>>,
    stat: Stat,
    base: i32,
    facts: &Facts,
) -> i32 {
    compute(stat, base, &stat_modifiers(rules, retorts, known, facts))
}

/// [`stat_with`] over an amount in halves (the mana income).
pub fn stat_half(
    rules: &Rules,
    retorts: impl IntoIterator<Item = Id<RetortDef>>,
    known: impl IntoIterator<Item = Id<SpellDef>>,
    stat: Stat,
    base: HalfInt,
) -> HalfInt {
    compute_half(
        stat,
        base,
        &stat_modifiers(rules, retorts, known, &Facts::default()),
    )
}
