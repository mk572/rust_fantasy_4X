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
            rules.abilities.get(a).attack.as_ref().is_none_or(|attack| {
                !(attack.delivery == Delivery::Ranged
                    && (attack.kind == RangedKind::Missile
                        || attack.types.contains(&DamageType::Missile)))
            })
        });
        abilities.extend(numbers.bolt);
    }
    if let Some(casting) = numbers.casting.filter(|a| !abilities.contains(a)) {
        abilities.push(casting);
    }
}

/// Whether the unit shoots magic or breathes.
pub fn has_magic_or_breath(abilities: &[Ability], rules: &Rules) -> bool {
    abilities.iter().any(|&a| {
        rules
            .abilities
            .get(a)
            .attack
            .as_ref()
            .is_some_and(|attack| {
                attack.kind == RangedKind::Magic || attack.types.contains(&DamageType::Breath)
            })
    })
}

/// Whether the unit has a breath attack.
pub fn has_breath(abilities: &[Ability], rules: &Rules) -> bool {
    abilities.iter().any(|&a| {
        rules
            .abilities
            .get(a)
            .attack
            .as_ref()
            .is_some_and(|attack| attack.types.contains(&DamageType::Breath))
    })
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

/// The kind of ranged attack the abilities give: a missile weapon, a short-range one (breath, gaze)
/// or magic, in that order of what the unit has; `None` for no ranged attack.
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
    [RangedKind::Missile, RangedKind::Short, RangedKind::Magic]
        .into_iter()
        .find(|k| kinds.clone().any(|have| have == *k))
        .unwrap_or(RangedKind::None)
}
