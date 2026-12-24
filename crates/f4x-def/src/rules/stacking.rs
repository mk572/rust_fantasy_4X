//! Lasting spells that cannot be combined, as the original refuses them (`OverSpel.c`, `SBookScr.c`).

use super::target_error::TargetError;
use super::unit_effect::UnitEffects;
use super::{AbilityId, SpellDef, SpellId, UnitKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stacking {
    AlreadyEnchanted,
    NotCumulative,
    AlreadyAble,
}

impl Stacking {
    pub fn is_pointless(self) -> bool {
        matches!(self, Self::AlreadyEnchanted | Self::AlreadyAble)
    }
}

pub struct Carrier<'a> {
    pub has_spell: &'a dyn Fn(SpellId) -> bool,
    pub has_ability: &'a dyn Fn(AbilityId) -> bool,
    pub effects: UnitEffects,
}

pub fn stacking_refusal(
    spell: SpellId,
    def: &SpellDef,
    unit: &Carrier<'_>,
    caster_has: &dyn Fn(SpellId) -> bool,
) -> Option<Stacking> {
    let gives = UnitEffects::of(def);
    if (unit.has_spell)(spell) || (!gives.is_empty() && unit.effects.covers(gives)) {
        return Some(Stacking::AlreadyEnchanted);
    }
    if def
        .not_with
        .iter()
        .copied()
        .any(|other| (unit.has_spell)(other) || caster_has(other))
    {
        return Some(Stacking::NotCumulative);
    }
    if def
        .already_able
        .iter()
        .copied()
        .any(|a| (unit.has_ability)(a))
    {
        return Some(Stacking::AlreadyAble);
    }
    None
}

pub fn unit_only_refusal(only: &[UnitKind], kind: UnitKind, undead: bool) -> Option<TargetError> {
    let counts_as = if undead { UnitKind::Undead } else { kind };
    if only.is_empty() || only.iter().any(|&k| counts_as.is(k)) {
        return None;
    }
    let has = |k| only.contains(&k);
    let others = only
        .iter()
        .any(|&k| !matches!(k, UnitKind::Normal | UnitKind::Hero));
    Some(match (has(UnitKind::Normal), has(UnitKind::Hero), others) {
        (true, false, false) => TargetError::NotNormalUnit,
        (false, true, false) => TargetError::NotHero,
        (true, true, false) => TargetError::NotNormalOrHero,
        _ => TargetError::WrongKind,
    })
}
