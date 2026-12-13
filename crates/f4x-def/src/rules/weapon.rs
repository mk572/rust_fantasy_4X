//! What a unit's abilities make of its weapon and its casting, from the rules.
//!
//! Tests: `f4x-battle`'s `tests/it/c7_dice.rs` and `c13_attack.rs` through the blows of the shipped units;
//! `f4x-core`'s `c9_battle.rs`.

use crate::rules::damage_type::{AbilityAttack, DamageType, RangedKind};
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

/// The mana the abilities make a spell caster of: the most any of them gives, 0 for none.
pub fn caster_mana_of(abilities: &[Ability], rules: &Rules) -> i32 {
    abilities
        .iter()
        .map(|&a| rules.abilities.get(a).caster_mana)
        .max()
        .unwrap_or(0)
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
