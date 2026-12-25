//! What an attack is made of (`Battle_Unit_Attack_Immunities`).

use super::damage_type::{DamageType, DamageTypes, Delivery};
use super::realm::Realm;
use super::{Ability, Rules};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Mode {
    #[default]
    Melee,
    ThrownOrBreath,
    Ranged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AttackNature {
    pub types: DamageTypes,
    pub armor_piercing: bool,
}

#[cfg(any(test, feature = "testutil"))]
impl AttackNature {
    pub fn plain(mode: Mode, magical_weapon: bool) -> AttackNature {
        AttackNature::of_unit_attack(
            mode,
            &[],
            magical_weapon,
            false,
            &crate::testdir::shipped().rules,
        )
    }

    #[expect(clippy::panic, reason = "a helper for tests")]
    pub fn ranged_of(t: DamageType) -> AttackNature {
        let rules = &crate::testdir::shipped().rules;
        rules
            .abilities
            .iter()
            .map(|(id, _)| AttackNature::of_unit_attack(Mode::Ranged, &[id], false, false, rules))
            .find(|n| n.types.contains(t))
            .unwrap_or_else(|| panic!("the shipped content has no ranged attack of {t:?}"))
    }
}

impl AttackNature {
    pub fn realm(&self) -> Option<Realm> {
        self.types.realm_num().and_then(Realm::from_num)
    }

    pub fn magical(realm: Realm, elements: &[DamageType]) -> AttackNature {
        let mut types = DamageTypes::of(elements);
        types.insert(DamageType::Magic);
        types.insert(realm.damage_type());
        AttackNature {
            types,
            armor_piercing: false,
        }
    }

    pub fn of_unit_attack(
        mode: Mode,
        abilities: &[Ability],
        magical_weapon: bool,
        magic_exceptions: bool,
        rules: &Rules,
    ) -> AttackNature {
        let mut nature = AttackNature::default();
        let mut exception = false;
        if mode == Mode::Melee {
            nature.types.insert(DamageType::MundaneWeapon);
        }
        for attack in abilities
            .iter()
            .filter_map(|&a| rules.abilities.try_get(a))
            .filter_map(|def| {
                if mode == Mode::ThrownOrBreath {
                    def.thrown_attack.as_ref()
                } else {
                    def.attack.as_ref()
                }
            })
            .filter(|a| match a.delivery {
                Delivery::Any => true,
                Delivery::Ranged => mode != Mode::Melee,
                Delivery::Melee => mode == Mode::Melee,
            })
        {
            nature.types.union(DamageTypes::of(&attack.types));
            nature.armor_piercing |= attack.armor_piercing;
            exception |= attack.magic_immunity_exception;
        }
        if magic_exceptions && exception {
            nature.types = nature.types.without(DamageType::Magic);
        }
        if magical_weapon {
            nature.types = nature.types.without(DamageType::MundaneWeapon);
        }
        nature
    }
}

pub fn delivery(mode: Mode) -> DamageType {
    match mode {
        Mode::Melee => DamageType::Melee,
        Mode::ThrownOrBreath | Mode::Ranged => DamageType::Ranged,
    }
}
