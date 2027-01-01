//! The levers of the battle AI (`content/ai_battle.ron`): tuning, not rules.

use serde::{Deserialize, Serialize};

use super::lever::{allows, levers};
pub use super::lever::{Lever, OverrideError};

levers!(OrderLevers {
    flee_strength_ratio: f32,
    flee_least_saved: f32,
    sally_strength_ratio: f32,
    shooter_threat: f32,
    least_hit_share: f32,
    own_loss_share: f32,
    merge_reach: u32,
    merge_hurt_health: f32,
    merge_dying_health: f32,
    surface_far_health: f32,
});

levers!(ChoiceLevers {
    worth_floor: f32,
    blow_share: f32,
    wound_enough: f32,
    mana_softening: f32,
    kill_odds: f32,
    kill_bonus: f32,
});

levers!(FieldSpellLevers {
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
});

levers!(UnitSpellLevers {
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
});

levers!(GroundSpellLevers {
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
    rock_share: f32,
    rock_reach: u32,
    sap_share: f32,
});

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
    pub fn each(&mut self, f: &mut dyn FnMut(&'static str, &'static str, Lever<'_>)) {
        self.orders.each(&mut |n, l| f("orders", n, l));
        self.choice.each(&mut |n, l| f("choice", n, l));
        self.field_spells.each(&mut |n, l| f("field_spells", n, l));
        self.unit_spells.each(&mut |n, l| f("unit_spells", n, l));
        self.ground_spells
            .each(&mut |n, l| f("ground_spells", n, l));
    }

    pub fn set(&mut self, name: &str, text: &str) -> Result<(), OverrideError> {
        let mut next = *self;
        let mut result = Err(OverrideError::UnknownLever);
        next.each(&mut |group, lever_name, lever| {
            if !lever_name.eq_ignore_ascii_case(name) {
                return;
            }
            result = lever.take(text, |v| allows(super::BATTLE, group, lever_name, v));
        });
        result?;
        *self = next;
        Ok(())
    }
}
