//! The levers of the battle AI (`crates/f4x-def/content/ai_battle.ron`, whose comments say what
//! each steers). AI tuning, not rules of the game.
//!
//! Tests: at the end of this file; the shipped file's refusals in `tests/it/c1_content.rs`.

use serde::{Deserialize, Serialize};

use super::lever::{allows, levers, wanted};
pub use super::lever::{Lever, OverrideError};
use crate::issue::{ContentIssue, Issues};

const FILE: &str = "ai_battle.ron";

levers!(
    /// How the units move and strike.
    OrderLevers {
        flee_strength_ratio: f32,
        flee_least_saved: f32,
        sally_strength_ratio: f32,
        shooter_threat: f32,
        least_hit_share: f32,
        merge_reach: u32,
        merge_hurt_health: f32,
        merge_dying_health: f32,
        surface_far_health: f32,
    }
);

levers!(
    /// How the casts are ranked, and which are made.
    ChoiceLevers {
        worth_floor: f32,
        blow_share: f32,
        wound_enough: f32,
        mana_softening: f32,
        kill_odds: f32,
        kill_bonus: f32,
    }
);

levers!(
    /// The spells on the whole field.
    FieldSpellLevers {
        prayer_share: f32,
        high_prayer_share: f32,
        black_prayer_share: f32,
        metal_fires_share: f32,
        blazing_march_share: f32,
        mass_invisibility_share: f32,
        blur_share: f32,
        terror_share: f32,
        entangle_share: f32,
        wrack_share: f32,
        lightning_share: f32,
        light_share: f32,
        warp_reality_share: f32,
        mana_leak_share: f32,
    }
);

levers!(
    /// The spells on a unit, the summons, and the defences against magic.
    UnitSpellLevers {
        lasting_share: f32,
        hold_share: f32,
        steal_share: f32,
        slay_share: f32,
        arm_share: f32,
        warp_wood_share: f32,
        drain_share: f32,
        heal_health: f32,
        recall_health: f32,
        recall_share: f32,
        raise_share: f32,
        animate_share: f32,
        summon_share: f32,
        chaos_damage: f32,
        dispel_share: f32,
        dispel_most_spells: u32,
        wall_share: f32,
        counter_share: f32,
    }
);

levers!(
    /// The spells on a square of the ground, and the vortex.
    GroundSpellLevers {
        mud_share: f32,
        mud_reach: u32,
        wall_break_share: f32,
        breach_reach: u32,
        breach_far_part: f32,
        vortex_reach: u32,
        vortex_share: f32,
        vortex_landing_share: f32,
        trap_share: f32,
        trap_reach: u32,
        sap_share: f32,
    }
);

/// The levers that are a share of one thing or odds, so at most 1.
pub const AT_MOST_ONE: &[&str] = &[
    "least_hit_share",
    "merge_hurt_health",
    "merge_dying_health",
    "surface_far_health",
    "blow_share",
    "kill_odds",
    "heal_health",
    "recall_health",
    "breach_far_part",
];

/// The levers that must be more than 0, as the AI divides by them.
pub const ABOVE_ZERO: &[&str] = &["mana_softening"];

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct BattleAiRules {
    pub orders: OrderLevers,
    pub choice: ChoiceLevers,
    pub field_spells: FieldSpellLevers,
    pub unit_spells: UnitSpellLevers,
    pub ground_spells: GroundSpellLevers,
}

impl BattleAiRules {
    /// Every lever of every group, with the group's name.
    pub fn each(&mut self, f: &mut dyn FnMut(&'static str, &'static str, Lever<'_>)) {
        self.orders.each(&mut |n, l| f("orders", n, l));
        self.choice.each(&mut |n, l| f("choice", n, l));
        self.field_spells.each(&mut |n, l| f("field_spells", n, l));
        self.unit_spells.each(&mut |n, l| f("unit_spells", n, l));
        self.ground_spells
            .each(&mut |n, l| f("ground_spells", n, l));
    }

    /// Set the lever called `name` (in any case) to what `text` says. Nothing changes on an
    /// error.
    pub fn set(&mut self, name: &str, text: &str) -> Result<(), OverrideError> {
        let mut next = *self;
        let mut result = Err(OverrideError::UnknownLever);
        next.each(&mut |_, lever_name, lever| {
            if !lever_name.eq_ignore_ascii_case(name) {
                return;
            }
            result = lever.take(text, |v| ok(lever_name, v));
        });
        result?;
        *self = next;
        Ok(())
    }

    /// The problems of the numbers: one that is not finite or below zero, a share above 1, a
    /// divisor of zero.
    pub fn problems(&self) -> Vec<ContentIssue> {
        let mut p = Issues::new();
        let mut copy = *self;
        copy.each(&mut |group, name, lever| {
            let v = lever.value();
            if !ok(name, v) {
                p.out_of_range(FILE, group, name, v, wanted(name, AT_MOST_ONE, ABOVE_ZERO));
            }
        });
        p.into_vec()
    }
}

/// Whether the lever `name` may be `v`.
fn ok(name: &str, v: f64) -> bool {
    allows(name, v, false, AT_MOST_ONE, ABOVE_ZERO)
}
