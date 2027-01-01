//! What a unit's abilities make of its weapon and casting.

use crate::rules::damage_type::{AbilityAttack, DamageType, Delivery, RangedKind};
use crate::rules::stats::{passive_modifiers, Modifier, Source, Stat};
use crate::rules::{Ability, Rules};

pub fn weapon_shot_of(abilities: &[Ability], rules: &Rules) -> Option<RangedKind> {
    weapon_attack_of(abilities, rules).map(|attack| attack.kind)
}

pub fn weapon_attack_of<'a>(abilities: &[Ability], rules: &'a Rules) -> Option<&'a AbilityAttack> {
    abilities
        .iter()
        .filter_map(|&a| rules.abilities.get(a).attack.as_ref())
        .find(|attack| attack.types.contains(&DamageType::MundaneWeapon))
}

pub fn drawn_shot_of(abilities: &[Ability], rules: &Rules) -> bool {
    weapon_attack_of(abilities, rules).is_some_and(|a| !a.bodily)
}

/// Has a thrown weapon and draws no bow.
pub fn only_throws(abilities: &[Ability], rules: &Rules) -> bool {
    thrown_is_weapon(abilities, rules) && !drawn_shot_of(abilities, rules)
}

pub fn focus_abilities(abilities: &mut Vec<Ability>, rules: &Rules) {
    let numbers = rules.config.spell_effects.focus_magic;
    if !has_magic_or_breath(abilities, rules) {
        abilities.retain(|&a| {
            let def = rules.abilities.get(a);
            def.attack.as_ref().is_none_or(|attack| {
                !(attack.delivery == Delivery::Ranged
                    && (attack.kind == RangedKind::Missile
                        || attack.types.contains(&DamageType::Missile)))
            }) && def
                .thrown_attack
                .as_ref()
                .is_none_or(|attack| !attack.types.contains(&DamageType::Missile))
        });
        abilities.extend(numbers.bolt);
    }
    if let Some(casting) = numbers.casting.filter(|a| !abilities.contains(a)) {
        abilities.push(casting);
    }
}

pub fn focus_turns_thrown(abilities: &[Ability], rules: &Rules) -> bool {
    !has_magic_or_breath(abilities, rules) && thrown_is_weapon(abilities, rules)
}

pub fn has_magic_or_breath(abilities: &[Ability], rules: &Rules) -> bool {
    abilities.iter().any(|&a| {
        let def = rules.abilities.get(a);
        def.attack
            .as_ref()
            .is_some_and(|attack| attack.kind == RangedKind::Magic)
            || def
                .thrown_attack
                .as_ref()
                .is_some_and(|attack| attack.types.contains(&DamageType::Breath))
    })
}

pub fn has_breath(abilities: &[Ability], rules: &Rules) -> bool {
    abilities.iter().any(|&a| {
        rules
            .abilities
            .get(a)
            .thrown_attack
            .as_ref()
            .is_some_and(|attack| attack.types.contains(&DamageType::Breath))
    })
}

fn has_strength(attack: &AbilityAttack) -> bool {
    attack.types.contains(&DamageType::Breath) || attack.types.contains(&DamageType::MundaneWeapon)
}

/// The attack slots beside melee and the shot: two thrown or breath attacks, and the gaze.
pub const GAZE_SLOT: usize = 2;

pub fn thrown_slot<'a>(
    abilities: &[Ability],
    rules: &'a Rules,
    slot: usize,
) -> Vec<(Ability, &'a AbilityAttack)> {
    let mut strong = 0;
    let mut out = Vec::new();
    for &a in abilities {
        let Some(attack) = rules
            .abilities
            .try_get(a)
            .and_then(|d| d.thrown_attack.as_ref())
        else {
            continue;
        };
        if attack.gaze {
            if slot == GAZE_SLOT {
                out.push((a, attack));
            }
            continue;
        }
        let nth = if has_strength(attack) {
            strong += 1;
            strong - 1
        } else {
            0
        };
        if nth.min(1) == slot && (nth < 2) {
            out.push((a, attack));
        }
    }
    out
}

pub fn thrown_attack_of<'a>(abilities: &[Ability], rules: &'a Rules) -> Option<&'a AbilityAttack> {
    thrown_slot(abilities, rules, 0).first().map(|(_, a)| *a)
}

pub fn thrown_second_of<'a>(abilities: &[Ability], rules: &'a Rules) -> Option<&'a AbilityAttack> {
    thrown_slot(abilities, rules, 1).first().map(|(_, a)| *a)
}

pub fn thrown_is_weapon(abilities: &[Ability], rules: &Rules) -> bool {
    thrown_attack_of(abilities, rules)
        .is_some_and(|attack| attack.types.contains(&DamageType::MundaneWeapon))
}

/// What an ability changes of the values of a unit that has the abilities `bearer`.
pub fn ability_modifiers(ability: Ability, bearer: &[Ability], rules: &Rules) -> Vec<Modifier> {
    let Some(def) = rules.abilities.try_get(ability) else {
        return Vec::new();
    };
    let mut mods = passive_modifiers(&def.effects, Source::Ability(ability));
    if def.throwers_only && !thrown_is_weapon(bearer, rules) {
        mods.retain(|m| m.stat != Stat::Thrown);
    }
    mods
}

pub fn caster_mana_of(abilities: &[Ability], rules: &Rules) -> i32 {
    caster_mana_with(abilities, 0, rules)
}

pub fn caster_mana_with(abilities: &[Ability], own: i32, rules: &Rules) -> i32 {
    let most = abilities
        .iter()
        .map(|&a| rules.abilities.get(a).caster_mana)
        .max()
        .unwrap_or(0);
    if most <= 0 {
        return most;
    }
    let base = if own > 0 { own } else { most };
    base + abilities
        .iter()
        .map(|&a| rules.abilities.get(a).caster_mana_bonus)
        .sum::<i32>()
}

pub fn shoots_own_ammo(abilities: &[Ability], rules: &Rules) -> bool {
    abilities
        .iter()
        .any(|&a| rules.abilities.try_get(a).is_some_and(|d| d.own_ammo))
}

pub fn ranged_kind_of(abilities: &[Ability], rules: &Rules) -> RangedKind {
    let kinds = abilities
        .iter()
        .filter_map(|&a| rules.abilities.get(a).attack.as_ref())
        .map(|attack| attack.kind);
    [RangedKind::Missile, RangedKind::Magic]
        .into_iter()
        .find(|k| kinds.clone().any(|have| have == *k))
        .unwrap_or(RangedKind::None)
}
