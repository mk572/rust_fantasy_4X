//! What a unit's abilities make of its weapon and its casting, from the rules.
//!
//! Tests: `f4x-battle`'s `tests/it/c7_dice.rs` and `c13_attack.rs` through the blows of the shipped units;
//! `f4x-core`'s `c9_battle.rs`.

use crate::rules::damage_type::{AbilityAttack, DamageType, Delivery, RangedKind};
use crate::rules::{Ability, Rules};

/// The kind of the weapon shot the abilities give (a bow, sling, boulder or thrown weapon: a ranged
/// attack of the mundane weapon type), `None` for no such shot. A breath, gaze or bolt is not one.
pub fn weapon_shot_of(abilities: &[Ability], rules: &Rules) -> Option<RangedKind> {
    weapon_attack_of(abilities, rules).map(|attack| attack.kind)
}

/// The attack of that weapon shot.
pub fn weapon_attack_of<'a>(abilities: &[Ability], rules: &'a Rules) -> Option<&'a AbilityAttack> {
    abilities
        .iter()
        .filter_map(|&a| rules.abilities.get(a).attack.as_ref())
        .find(|attack| attack.types.contains(&DamageType::MundaneWeapon))
}

/// Whether the unit has a weapon shot that is drawn or thrown (arrows, sling stones, thrown
/// weapons) and not a boulder, whose strength is the thrower's own.
pub fn drawn_shot_of(abilities: &[Ability], rules: &Rules) -> bool {
    weapon_attack_of(abilities, rules).is_some_and(|a| !a.bodily)
}

/// The abilities after Focus Magic: a unit with no magical ranged or breath attack has its
/// ranged weapon turned into the bolt of the rules, and a caster casts with more.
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

/// Whether Focus Magic turns the unit's thrown weapon into a bolt: it has one and neither shoots magic
/// nor breathes (the weapon of a unit that does stays).
pub fn focus_turns_thrown(abilities: &[Ability], rules: &Rules) -> bool {
    !has_magic_or_breath(abilities, rules) && thrown_is_weapon(abilities, rules)
}

/// Whether the unit shoots magic or breathes.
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

/// Whether the unit has a breath attack.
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

/// Whether an attack is a thrown weapon or a breath, which has a strength of its own, and not a gaze.
fn has_strength(attack: &AbilityAttack) -> bool {
    attack.types.contains(&DamageType::Breath) || attack.types.contains(&DamageType::MundaneWeapon)
}

/// The abilities that make one of a unit's two thrown attacks, in the order of its list (`slot` 0 or 1).
/// The first attack is made of the first thrown weapon or breath (`Stat::Thrown`) and of every gaze;
/// the second is the second thrown weapon or breath (`Stat::ThrownSecond`).
pub fn thrown_slot<'a>(
    abilities: &[Ability],
    rules: &'a Rules,
    slot: usize,
) -> Vec<(Ability, &'a AbilityAttack)> {
    let mut strong = 0;
    let mut out = Vec::new();
    for &a in abilities {
        let Some(attack) = rules.abilities.get(a).thrown_attack.as_ref() else {
            continue;
        };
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

/// The unit's thrown, breath or gaze attack: the first ability that gives one.
pub fn thrown_attack_of<'a>(abilities: &[Ability], rules: &'a Rules) -> Option<&'a AbilityAttack> {
    thrown_slot(abilities, rules, 0).first().map(|(_, a)| *a)
}

/// The unit's second thrown or breath attack, if it has two.
pub fn thrown_second_of<'a>(abilities: &[Ability], rules: &'a Rules) -> Option<&'a AbilityAttack> {
    thrown_slot(abilities, rules, 1).first().map(|(_, a)| *a)
}

/// Whether the unit's thrown attack is a weapon (a thrown spear, not a breath or a gaze).
pub fn thrown_is_weapon(abilities: &[Ability], rules: &Rules) -> bool {
    thrown_attack_of(abilities, rules)
        .is_some_and(|attack| attack.types.contains(&DamageType::MundaneWeapon))
}

/// The mana the abilities make a spell caster of: the most any of them gives, 0 for none.
pub fn caster_mana_of(abilities: &[Ability], rules: &Rules) -> i32 {
    caster_mana_with(abilities, 0, rules)
}

/// The mana of a spell caster whose own record says how much it has (`Stat::CasterMana`, 0 for
/// none): that number instead of the abilities', but only for a unit the abilities make a caster.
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

/// The kind of ranged attack the abilities give: a missile weapon or magic, in that order of what
/// the unit has; `None` for no ranged attack. A thrown, breath or gaze attack is not one: it is the
/// unit's other attack (`AbilityDef::thrown_attack`).
pub fn shoots_own_ammo(abilities: &[Ability], rules: &Rules) -> bool {
    abilities
        .iter()
        .any(|&a| rules.abilities.try_get(a).is_some_and(|d| d.own_ammo))
}

/// The kind of the ranged attack the abilities give.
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
