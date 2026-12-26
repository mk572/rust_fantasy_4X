//! Special attacks (`Battle_Unit_Process_Attack`). Magic immunity stops all but poison.

use f4x_def::rules::Wound;
use f4x_def::rules::{Ability, BattleRules};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpecialAttacks {
    pub poison: i32,
    pub life_steal: bool,
    pub stoning_touch: bool,
    pub death_touch: bool,
    pub destruction: bool,
    pub dispel_evil: bool,
    pub exorcise: bool,
    pub create_undead: bool,
    pub power_drain: bool,
    pub penalty: i32,
    /// The further penalty of its Dispel Evil.
    pub dispel_more: i32,
    /// The penalty of the save against its destruction.
    pub destroy_penalty: i32,
    pub stoning_given: bool,
    pub death_given: bool,
    pub steal_given: bool,
    pub stoning_gaze: bool,
    pub death_gaze: bool,
    pub wound: Option<Wound>,
}

impl SpecialAttacks {
    pub fn of_unit(
        abilities: &[Ability],
        granted: &[Ability],
        special_level: i32,
        poison: i32,
    ) -> SpecialAttacks {
        let has = |name: Ability| abilities.contains(&name);
        let level = special_level.abs();
        SpecialAttacks {
            poison: if has(Ability::new(52 /* poison_touch */)) {
                poison.max(0)
            } else {
                0
            },
            life_steal: has(Ability::new(34 /* life_steal */)),
            stoning_touch: has(Ability::new(65 /* stoning_touch */)),
            death_touch: has(Ability::new(98 /* death_touch */)),
            destruction: has(Ability::new(99 /* destruction */)),
            dispel_evil: has(Ability::new(16 /* dispel_evil */)),
            exorcise: has(Ability::new(120 /* exorcise */)),
            create_undead: has(Ability::new(12 /* create_undead */)),
            power_drain: has(Ability::new(101 /* power_drain */)),
            penalty: level,
            dispel_more: 0,
            destroy_penalty: 0,
            stoning_given: granted.contains(&Ability::new(65 /* stoning_touch */)),
            death_given: granted.contains(&Ability::new(98 /* death_touch */)),
            steal_given: granted.contains(&Ability::new(34 /* life_steal */)),
            stoning_gaze: has(Ability::new(63 /* stoning_gaze */)),
            death_gaze: has(Ability::new(14 /* death_gaze */)),
            wound: None,
        }
    }

    pub fn stoning_extra(&self, rules: &BattleRules) -> i32 {
        if self.stoning_given {
            rules.touches.given_stoning_touch_penalty
        } else {
            0
        }
    }

    pub fn death_extra(&self, rules: &BattleRules) -> i32 {
        if self.death_given {
            rules.touches.given_death_touch_penalty
        } else {
            0
        }
    }

    pub fn steal_penalty(&self, rules: &BattleRules) -> i32 {
        if self.steal_given {
            self.penalty.max(rules.touches.given_life_steal_penalty)
        } else {
            self.penalty
        }
    }

    pub fn has_gaze(&self) -> bool {
        self.stoning_gaze || self.death_gaze
    }
}
