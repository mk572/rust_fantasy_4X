//! Special attacks: what a unit's blows do besides damage.
//!
//! The rules follow the original's `Battle_Unit_Process_Attack` (see `attack::process_attack`
//! for where each one runs):
//!
//! - **Poison:** each attacking figure makes the target resist once per point of poison
//!   strength; each failure is one point of damage that no defence blocks.
//! - **Stoning touch, death touch, destruction, dispel evil:** each attacking figure makes the
//!   target resist (a stoning or death touch at a penalty, destruction at none, dispel evil at its
//!   modifier against creatures of chaos and death and a harder one against the undead, `touches` of
//!   `battle.ron`); a failure kills a whole figure.
//! - **Life steal:** each attacking figure makes the target resist at a penalty; every point by
//!   which it fails is a point of damage no defence blocks, and the attacker heals as much.
//! - **Gazes** (stoning or death; the Chaos Spawn has both, as two abilities): used in the thrown and breath
//!   step, once against each of the target's figures, each resisting at a penalty or dying.
//! - **Chaos** (`doom_damage`): no to-hit roll, no defence: the attack strength is the damage.
//! - **Armour piercing** leaves a part of the defence (`immunity::effective_defense`).
//!
//! Magic immunity protects against all of these but poison, and each of the others is stopped
//! by its own immunity (stoning, death, poison). The penalty is the size of the unit's special
//! level (`Stat::SpecialLevel`). Not here: power drain (it needs the mana of battle spells), and the extra penalty of
//! touches that come from an item or spell rather than the unit itself.
//!
//! Tests: `tests/it/c7_dice.rs`, `c13_attack.rs`.

use f4x_def::rules::Wound;
use f4x_def::rules::{Ability, BattleRules};

/// The special attacks a unit has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SpecialAttacks {
    /// Poison strength: resistance checks per attacking figure.
    pub poison: i32,
    pub life_steal: bool,
    pub stoning_touch: bool,
    pub death_touch: bool,
    pub destruction: bool,
    pub dispel_evil: bool,
    /// An item's Exorcise: banishes the figures of a fantastic unit.
    pub exorcise: bool,
    /// Its victims can be raised as undead (Ghouls); with life steal, which does so too, this
    /// is not an attack of its own.
    pub create_undead: bool,
    /// An item's Power Drain: the target that fails a resistance check loses 2 to 20 mana.
    pub power_drain: bool,
    /// The penalty to the target's resistance for gazes, stoning and death touches and life
    /// steal.
    pub penalty: i32,
    /// Whether an item or a spell gives the touch, which then costs the target more resistance
    /// (`touches` of `battle.ron`; the original's `noninnate` attributes). Life steal has no
    /// extra: a Vampiric weapon costs the target no more resistance than the unit's own level.
    pub stoning_given: bool,
    pub death_given: bool,
    /// Gazes: a ranged attack that makes each of the target's figures resist. A unit can have
    /// both (the Chaos Spawn).
    pub stoning_gaze: bool,
    pub death_gaze: bool,
    /// Bloodsucker; set by the unit, which has the rules' abilities.
    pub wound: Option<Wound>,
}

impl SpecialAttacks {
    /// The special attacks among a unit's abilities, with its special level.
    pub fn of_unit(
        abilities: &[Ability],
        granted: &[Ability],
        special_level: i32,
    ) -> SpecialAttacks {
        Self::of_unit_with(abilities, granted, special_level, 0)
    }

    /// [`Self::of_unit`], with `poison_bonus` more strength for the poison touch (`Stat::PoisonBonus`).
    pub fn of_unit_with(
        abilities: &[Ability],
        granted: &[Ability],
        special_level: i32,
        poison_bonus: i32,
    ) -> SpecialAttacks {
        let has = |name: Ability| abilities.contains(&name);
        let level = special_level.abs();
        SpecialAttacks {
            poison: if has(Ability::new(52 /* poison_touch */)) {
                level + poison_bonus.max(0)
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
            stoning_given: granted.contains(&Ability::new(65 /* stoning_touch */)),
            death_given: granted.contains(&Ability::new(98 /* death_touch */)),
            stoning_gaze: has(Ability::new(63 /* stoning_gaze */)),
            death_gaze: has(Ability::new(14 /* death_gaze */)),
            wound: None,
        }
    }

    /// What more a stoning touch costs the target's resistance for being given.
    pub fn stoning_extra(&self, rules: &BattleRules) -> i32 {
        if self.stoning_given {
            rules.touches.given_stoning_touch_penalty
        } else {
            0
        }
    }

    /// What more a death touch costs the target's resistance for being given.
    pub fn death_extra(&self, rules: &BattleRules) -> i32 {
        if self.death_given {
            rules.touches.given_death_touch_penalty
        } else {
            0
        }
    }

    pub fn has_gaze(&self) -> bool {
        self.stoning_gaze || self.death_gaze
    }
}
