//! What Chaos Channels gives a unit.

use crate::rules::Ability;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mutation {
    Armor,
    Wings,
    Breath,
}

impl Mutation {
    pub fn marker(self, rules: &crate::rules::MutationRules) -> Ability {
        match self {
            Mutation::Armor => rules.armor_marker,
            Mutation::Wings => rules.wings_marker,
            Mutation::Breath => rules.breath_marker,
        }
    }
}
