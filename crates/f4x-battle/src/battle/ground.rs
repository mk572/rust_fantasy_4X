//! What the place of a fight does to the units in it, under the rule set's `battle.changes`.
//!
//! Tests: `f4x-ai`'s `mod_caster_of_magic.rs`.

use f4x_def::half_int::HalfInt;
use f4x_def::rules::stats::{ModOp, Modifier, Source, Stat};
use f4x_def::rules::unit_flag::UnitFlag;

use crate::battle::facts::GroundFacts;
use crate::battle::{Battle, Side};
use f4x_def::rules::damage_type::RangedKind;

impl Battle {
    pub fn bless_the_ground(&mut self, ground: &GroundFacts) {
        let changes = self.content.rules.battle.changes.clone();
        let city = ground.city.as_ref();
        let blessed = ground.guarded_node || city.is_some_and(|c| c.heavenly_light.is_some());
        for unit in &mut self.units {
            let defends = unit.side == Side::Defender;
            let mut add = Vec::new();
            if blessed && defends && changes.blessed_defenders != 0 {
                let amount = changes.blessed_defenders;
                add.extend([Stat::Melee, Stat::Defense, Stat::Resistance].map(|s| (s, amount)));
                if unit.ranged_kind != RangedKind::None {
                    add.push((Stat::Ranged, amount));
                }
                unit.put_flag(UnitFlag::MagicalWeapon);
            }
            let warded = city.is_some_and(|c| unit.realm.is_some_and(|r| c.wards.contains(&r)));
            if let (true, Some((to_hit, defense, resistance))) = (warded, changes.ward_weakens) {
                add.extend([
                    (Stat::ToHit, -to_hit),
                    (Stat::Defense, -defense),
                    (Stat::Resistance, -resistance),
                ]);
            }
            for (stat, amount) in add {
                unit.sheet_mut().modifiers.push(Modifier::amount(
                    stat,
                    ModOp::Add,
                    HalfInt::from_int(amount),
                    Source::Other,
                ));
            }
            if defends
                && changes.fortress_lifts_defenders
                && city.is_some_and(|c| c.flying_fortress)
            {
                unit.put_flag(UnitFlag::Flies);
            }
        }
    }
}
