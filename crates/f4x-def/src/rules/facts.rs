//! The facts a condition is evaluated against, on the map and in battle alike.

use super::effects::{CombatRole, Condition, SpellTag};
use super::{Ability, Realm, UnitKind};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Facts {
    pub abilities: Vec<Ability>,
    pub realm: Option<Realm>,
    pub kind: Option<UnitKind>,
    pub spell_tags: Vec<SpellTag>,
    pub spell: Option<crate::rules::SpellId>,
    pub in_battle: bool,
    pub role: Option<CombatRole>,
    pub of_home_race: bool,
    pub at_city_of_home_race: bool,
    pub at_city_of_held_race: bool,
    pub level: Option<usize>,
    pub sails: bool,
    pub swims: bool,
    pub works: bool,
    pub of_wizard: bool,
    pub sentient: bool,
    pub owner_keeps: Vec<crate::rules::SpellId>,
}

pub fn eval(cond: &Condition, facts: &Facts) -> bool {
    match cond {
        Condition::Always => true,
        Condition::RealmIs(r) => facts.realm == Some(*r),
        Condition::KindIs(k) => facts.kind.is_some_and(|kind| kind.is(*k)),
        Condition::SpellIs(t) => facts.spell_tags.contains(t),
        Condition::Spell(id) => facts.spell == Some(*id),
        Condition::InBattle => facts.in_battle,
        Condition::CastInBattle => false,
        Condition::Fights(role) => facts.role == Some(*role),
        Condition::OfHomeRace => facts.of_home_race,
        Condition::AtCityOfHomeRace => facts.at_city_of_home_race,
        Condition::AtCityOfHeldRace => facts.at_city_of_held_race,
        Condition::LevelAtLeast(n) => facts.level.is_some_and(|l| l >= *n),
        Condition::Has(a) => facts.abilities.contains(a),
        Condition::Sails => facts.sails,
        Condition::Swims => facts.swims,
        Condition::Works => facts.works,
        Condition::Sentient => facts.sentient,
        Condition::OfWizard => facts.of_wizard,
        Condition::OwnerKeeps(spell) => facts.owner_keeps.contains(spell),
        Condition::Any(any) => any.iter().any(|c| eval(c, facts)),
        Condition::Not(c) => !eval(c, facts),
        Condition::All(all) => all.iter().all(|c| eval(c, facts)),
    }
}
