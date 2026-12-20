//! What the rules need to know about a subject (a unit, a spell) to evaluate a condition, and the
//! evaluation: the same on the map and in a battle.
//!
//! Tests: in `f4x-core`'s rules/exec/tests.rs.

use super::effects::{CombatRole, Condition, SpellTag};
use super::{Ability, Realm, UnitKind};

/// What the rules need to know about a target to evaluate a [`Condition`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    /// The target's abilities, which the executor reads for the immunities of a damage effect.
    pub abilities: Vec<Ability>,
    pub realm: Option<Realm>,
    pub kind: Option<UnitKind>,
    /// The kinds the spell in question is (for a wizard's retorts).
    pub spell_tags: Vec<SpellTag>,
    /// The spell in question.
    pub spell: Option<crate::rules::SpellId>,
    /// The spell in question is being cast in a battle.
    pub in_battle: bool,
    /// In a battle: the side the wizard whose rule it is fights on.
    pub role: Option<CombatRole>,
    /// The subject is a unit of that wizard's home race.
    pub of_home_race: bool,
    /// The battle is at a city of that wizard's home race, and at a city of a race it holds a
    /// city of (the home race included).
    pub at_city_of_home_race: bool,
    pub at_city_of_held_race: bool,
    /// The subject's experience level, if it is a unit with one (`Condition::LevelAtLeast`).
    pub level: Option<usize>,
}

/// Evaluate a condition against the facts about the subject.
pub fn eval(cond: &Condition, facts: &Facts) -> bool {
    match cond {
        Condition::Always => true,
        Condition::RealmIs(r) => facts.realm == Some(*r),
        Condition::KindIs(k) => facts.kind.is_some_and(|kind| kind.is(*k)),
        Condition::SpellIs(t) => facts.spell_tags.contains(t),
        Condition::Spell(id) => facts.spell == Some(*id),
        Condition::InBattle => facts.in_battle,
        Condition::Fights(role) => facts.role == Some(*role),
        Condition::OfHomeRace => facts.of_home_race,
        Condition::AtCityOfHomeRace => facts.at_city_of_home_race,
        Condition::AtCityOfHeldRace => facts.at_city_of_held_race,
        Condition::LevelAtLeast(n) => facts.level.is_some_and(|l| l >= *n),
        Condition::Not(c) => !eval(c, facts),
        Condition::All(all) => all.iter().all(|c| eval(c, facts)),
    }
}
