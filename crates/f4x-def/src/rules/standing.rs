//! What a wizard's global enchantments and reforms do to a unit, on the map and in a battle.

use crate::rules::effects::{EffectRule, TargetSel, Trigger};
use crate::rules::facts::{eval, Facts};
use crate::rules::{Rules, SpellId, UnitKind};

/// The standing rules of one wizard's global enchantments and known reforms that aim at the units of
/// the wizard (`own`) or at those of the others.
pub fn aimed_at_units<'r>(
    rules: &'r Rules,
    own: bool,
    globals: &[SpellId],
    known: &[SpellId],
) -> Vec<(SpellId, &'r EffectRule)> {
    let is_reform = |s: &SpellId| rules.spells.try_get(*s).is_some_and(|d| d.reform);
    let reforms = known.iter().copied().filter(is_reform);
    let spells = globals.iter().map(|&s| (s, false));
    let mut aimed = Vec::new();
    for (spell, reform) in spells.chain(reforms.map(|s| (s, true))) {
        for rule in &rules.spells.get(spell).effects {
            let hits = match (own, reform) {
                (false, _) => rule.target == TargetSel::AllEnemyUnits,
                (true, true) => rule.target == TargetSel::AllOwnUnits,
                (true, false) => rule.target != TargetSel::AllEnemyUnits,
            };
            if hits && rule.when == Trigger::Passive {
                aimed.push((spell, rule));
            }
        }
    }
    aimed
}

/// Whether such a rule holds for the unit of the facts. A sentient unit is a creature for what its
/// wizard gives, and none for what others send against it.
pub fn holds(rule: &EffectRule, facts: &Facts, sentient: bool) -> bool {
    if !sentient {
        return eval(&rule.condition, facts);
    }
    let holds_as = |kind| {
        let facts = Facts {
            kind: Some(kind),
            ..facts.clone()
        };
        eval(&rule.condition, &facts)
    };
    if rule.target == TargetSel::AllEnemyUnits {
        holds_as(UnitKind::Normal)
    } else {
        holds_as(UnitKind::Summoned) || eval(&rule.condition, facts)
    }
}
