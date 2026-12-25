//! Defence rules of units (`Battle_Unit_Defense_Special`, `Combat_Effective_Resistance`).

use super::damage_type::{DamageType, DamageTypes, DefenceEffect, DefenceRule};
use super::realm::Realm;
use super::{Ability, BattleRules, Rules, SpellId};

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Immunities {
    rules: Vec<DefenceRule>,
}

impl Immunities {
    pub fn of(abilities: &[Ability], spells: &[SpellId], rules: &Rules) -> Immunities {
        let from_abilities = abilities
            .iter()
            .enumerate()
            .filter(|&(i, a)| !abilities[..i].contains(a))
            .filter_map(|(_, &a)| rules.abilities.try_get(a))
            .flat_map(|def| def.defence.iter().copied());
        let from_spells = spells
            .iter()
            .filter_map(|&s| rules.spells.try_get(s))
            .flat_map(|def| def.defence.iter().copied());
        Immunities {
            rules: from_abilities.chain(from_spells).collect(),
        }
    }

    pub fn add_abilities(&mut self, abilities: &[Ability], rules: &Rules) {
        self.rules.extend(
            abilities
                .iter()
                .filter_map(|&a| rules.abilities.try_get(a))
                .flat_map(|def| def.defence.iter().copied()),
        );
    }

    #[cfg(any(test, feature = "testutil"))]
    pub fn add_spell(&mut self, spell: SpellId, rules: &Rules) {
        self.rules
            .extend(rules.spells.get(spell).defence.iter().copied());
    }

    fn matching(&self, attack: DamageTypes) -> impl Iterator<Item = &DefenceRule> {
        self.rules.iter().filter(move |r| r.matches(attack))
    }

    pub fn has(&self, t: DamageType) -> bool {
        self.rules.iter().any(|r| {
            r.against.contains(t)
                && matches!(
                    r.effect,
                    DefenceEffect::Immune
                        | DefenceEffect::SeeThrough
                        | DefenceEffect::DefenceFloor(_)
                )
        })
    }

    pub fn stops(&self, attack: DamageTypes) -> bool {
        self.matching(attack)
            .any(|r| r.effect == DefenceEffect::Immune)
    }

    pub fn stopped_by(&self, attack: DamageTypes) -> Option<DamageType> {
        self.matching(attack)
            .filter(|r| r.effect == DefenceEffect::Immune)
            .find_map(|r| r.against.iter().find(|t| attack.contains(*t)))
    }

    pub fn met_by(&self, attack: DamageTypes) -> Option<DamageType> {
        self.matching(attack)
            .filter(|r| {
                matches!(
                    r.effect,
                    DefenceEffect::Immune
                        | DefenceEffect::SeeThrough
                        | DefenceEffect::DefenceFloor(_)
                )
            })
            .find_map(|r| r.against.iter().find(|t| attack.contains(*t)))
    }

    pub fn sees_through(&self, attack: DamageTypes) -> bool {
        self.matching(attack)
            .any(|r| r.effect == DefenceEffect::SeeThrough)
    }

    pub fn meets(&self, attack: DamageTypes) -> bool {
        self.matching(attack).any(|r| {
            matches!(
                r.effect,
                DefenceEffect::Immune | DefenceEffect::SeeThrough | DefenceEffect::DefenceFloor(_)
            )
        })
    }

    pub fn convert(&self, attack: DamageTypes) -> DamageTypes {
        self.matching(attack)
            .find_map(|r| match r.effect {
                DefenceEffect::BecomesDoom(keeps) => Some(keeps),
                _ => None,
            })
            .map_or(attack, |keeps| attack.both(keeps).with(DamageType::Doom))
    }

    pub fn floor_against(&self, attack: DamageTypes) -> Option<i32> {
        self.matching(attack)
            .filter_map(|r| match r.effect {
                DefenceEffect::DefenceFloor(n) => Some(n),
                _ => None,
            })
            .max()
    }

    pub fn defence_bonus(&self, attack: DamageTypes) -> i32 {
        self.matching(attack)
            .filter_map(|r| match r.effect {
                DefenceEffect::DefenceBonus(n) => Some(n),
                _ => None,
            })
            .sum()
    }

    pub fn unpierced(&self, attack: DamageTypes) -> bool {
        self.matching(attack)
            .any(|r| r.effect == DefenceEffect::Unpierced)
    }

    pub fn resistance_bonus(&self, attack: DamageTypes) -> i32 {
        self.matching(attack)
            .filter_map(|r| match r.effect {
                DefenceEffect::ResistanceBonus(n) => Some(n),
                _ => None,
            })
            .sum()
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }
}

#[cfg(any(test, feature = "testutil"))]
impl Immunities {
    pub fn immune_to(t: DamageType) -> Immunities {
        Immunities::shipped_ability_where(
            |i| i.stops(DamageTypes::of(&[t])),
            &format!("an ability that makes a unit immune to {t:?}"),
        )
    }

    pub fn weapon_floor() -> Immunities {
        Immunities::shipped_ability_where(
            |i| {
                i.floor_against(DamageTypes::of(&[DamageType::MundaneWeapon]))
                    .is_some()
            },
            "an ability that sets a floor under the defence against an ordinary weapon",
        )
    }

    #[expect(clippy::panic, reason = "a helper for tests")]
    fn shipped_ability_where(wanted: impl Fn(&Immunities) -> bool, what: &str) -> Immunities {
        let rules = &crate::testdir::shipped().rules;
        rules
            .abilities
            .iter()
            .map(|(id, _)| Immunities::of(&[id], &[], rules))
            .filter(|i| wanted(i))
            .min_by_key(|i| i.rules.len())
            .unwrap_or_else(|| panic!("the shipped content has no {what}"))
    }
}

pub fn effective_defense(
    defense: i32,
    unit: &Immunities,
    types: DamageTypes,
    armor_piercing: bool,
    rules: &BattleRules,
) -> Option<i32> {
    if unit.stops(types) {
        return None;
    }
    if types.contains(DamageType::Illusion) && !unit.sees_through(types) {
        return Some(0);
    }
    let defense = if armor_piercing && !unit.unpierced(types) {
        rules.pierced(defense)
    } else {
        defense
    };
    Some(
        unit.floor_against(types)
            .map_or(defense, |f| defense.max(f)),
    )
}

pub fn effective_resistance(resistance: i32, unit: &Immunities, realm: Option<Realm>) -> i32 {
    let Some(realm) = realm else {
        return resistance;
    };
    resistance + unit.resistance_bonus(DamageTypes::of(&[realm.damage_type()]))
}
