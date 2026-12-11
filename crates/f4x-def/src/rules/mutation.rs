//! What Chaos Channels gives a unit (task 945): the battle draws it (`f4x-battle`'s
//! `battlemagic/mutate.rs`), the world keeps it on the overland unit.
//!
//! Tests: `f4x-battle`'s `tests/it/c14_cast.rs`; `f4x-core`'s `c9_battle.rs`.

use crate::rules::Ability;

/// What Chaos Channels gave a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mutation {
    Armor,
    Wings,
    Breath,
}

impl Mutation {
    /// The ability that names this mutation on a unit, for the unit sheet.
    pub fn marker(self, rules: &crate::rules::MutationRules) -> Ability {
        Ability::new(match self {
            Mutation::Armor => rules.armor_marker,
            Mutation::Wings => rules.wings_marker,
            Mutation::Breath => rules.breath_marker,
        })
    }
}
