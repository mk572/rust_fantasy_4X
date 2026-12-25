//! What Chaos Channels gives a unit.

use crate::rules::{Ability, MovementType};

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Mutation {
    Armor,
    Wings,
    Breath,
}

impl Mutation {
    /// Those a unit can still get: no wings for what flies or sails, no breath beside a shot or a
    /// strong throw.
    pub fn open_to(
        rules: &crate::rules::MutationRules,
        movement: Option<MovementType>,
        has: impl Fn(Ability) -> bool,
        ranged: i32,
        thrown: i32,
    ) -> Vec<Mutation> {
        let mut options = vec![Mutation::Armor];
        let moves_so = matches!(movement, Some(MovementType::Flying | MovementType::Sailing));
        if !moves_so && !has(rules.wings_ability) {
            options.push(Mutation::Wings);
        }
        let weak_throw = has(rules.thrown_ability) && thrown <= rules.thrown_most;
        if ranged <= 0 && (thrown <= 0 || weak_throw) {
            options.push(Mutation::Breath);
        }
        options
    }

    pub fn marker(self, rules: &crate::rules::MutationRules) -> Ability {
        match self {
            Mutation::Armor => rules.armor_marker,
            Mutation::Wings => rules.wings_marker,
            Mutation::Breath => rules.breath_marker,
        }
    }
}
