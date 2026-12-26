//! What a wizard's global enchantments and reforms do to a unit, on the map and in a battle.

use crate::rules::effects::{EffectRule, TargetSel, Trigger};
use crate::rules::facts::{eval, Facts};
use crate::rules::{Rules, SpellDef, SpellId, UnitKind};

/// Whose units they are, seen from the wizard of the spells.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whose {
    Own,
    /// Anyone else's; in a battle, those that fight the wizard.
    Enemy,
    /// Those in a battle the wizard has no part in.
    Bystander,
}

/// The standing rules of one wizard's global enchantments and known reforms that aim at such units.
pub fn aimed_at_units<'r>(
    rules: &'r Rules,
    whose: Whose,
    globals: &[SpellId],
    known: &[SpellId],
) -> Vec<(SpellId, &'r EffectRule)> {
    let known = if rules.unit_reforms.is_empty() {
        &[]
    } else {
        known
    };
    let reforms = known.iter().copied().filter(|s| rules.is_unit_reform(*s));
    let spells = globals.iter().map(|&s| (s, false));
    let mut aimed = Vec::new();
    for (spell, reform) in spells.chain(reforms.map(|s| (s, true))) {
        for rule in &rules.spells.get(spell).effects {
            let hits = match (whose, reform) {
                (Whose::Enemy, _) => is_against_others(rule),
                (Whose::Bystander, _) => rule.target == TargetSel::AllOtherUnits,
                (Whose::Own, true) => rule.target == TargetSel::AllOwnUnits,
                (Whose::Own, false) => !is_against_others(rule),
            };
            if hits && rule.when == Trigger::Passive {
                aimed.push((spell, rule));
            }
        }
    }
    aimed
}

/// Whether the spell has a standing rule for units, whoever's they are.
pub fn is_aimed_at_units(spell: &SpellDef) -> bool {
    spell.effects.iter().any(|rule| {
        rule.when == Trigger::Passive
            && (rule.target == TargetSel::AllOwnUnits || is_against_others(rule))
    })
}

fn is_against_others(rule: &EffectRule) -> bool {
    matches!(
        rule.target,
        TargetSel::AllEnemyUnits | TargetSel::AllOtherUnits
    )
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
            sentient,
            ..facts.clone()
        };
        eval(&rule.condition, &facts)
    };
    if is_against_others(rule) {
        holds_as(UnitKind::Normal)
    } else {
        holds_as(UnitKind::Summoned) || eval(&rule.condition, facts)
    }
}
