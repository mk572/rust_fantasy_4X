//! Sapping Wall (Warlord): a unit destroys one section of the city wall, and each unit of the other side
//! standing on it takes a blow of `sapping.strength` dice at twice the usual chance to hit, rolled
//! against its defence as a blow that is not magical (`COSpell.CAS`, the Disrupt branch). A defender
//! of a walled city with no spell charges of its own gets the spell for the battle, to get out through
//! its own wall (`EnterCombat.CAS`): `Battle::grant_sapping_wall`.
//!
//! Tests: `tests/it/c15_sapping.rs`.

use rand::Rng;

use crate::attack::{process_attack, Combatant};
use crate::battle::{Battle, BattleEvent};
use crate::map::Pos;
use crate::side::Side;
use crate::unit::AbilityCast;

use super::spell_type::BattleEffect;

impl Battle {
    /// The wall section at `cell` falls, and the units of the side that did not cast it on it are struck.
    pub(crate) fn sap_wall(&mut self, caster: Side, cell: Pos) -> Vec<BattleEvent> {
        self.map.break_wall(cell);
        let mut events = vec![BattleEvent::WallDestroyed { cell }];
        let on_it: Vec<usize> = self
            .units
            .iter()
            .filter(|u| u.is_active() && u.cell == cell && u.side != caster)
            .map(|u| u.id)
            .collect();
        for id in on_it {
            let rules = &self.content.rules.battle;
            let attacker = Combatant {
                strength: rules.sapping.strength,
                hit_sides: rules
                    .combat_die
                    .sides_of_percent(rules.sapping.hit_percent_more),
                ..Combatant::default()
            };
            let bonus = self.field_bonus_for(&self.units[id]);
            let mut state = self.units[id].defender_state(&self.content.rules, bonus);
            let rng: &mut dyn Rng = &mut self.rng;
            let dmg = process_attack(&self.content.rules.battle, &attacker, 1, &mut state, rng);
            let u = &mut self.units[id];
            u.set_from(&state);
            u.record(dmg);
            events.push(BattleEvent::SpellDamaged {
                unit: id,
                dealt: dmg.points,
                kills: dmg.kills,
            });
            if !self.units[id].is_active() {
                events.push(BattleEvent::UnitDied { unit: id });
            }
        }
        events
    }

    /// The defenders of a city with walls that have no spell charges get one of Sapping Wall, for
    /// this battle only, if the rules have the spell.
    pub(crate) fn grant_sapping_wall(&mut self) {
        if !self.map.has_city_walls() {
            return;
        }
        let Some(spell) = BattleEffect::SappingWall.spell_in(&self.content.rules) else {
            return;
        };
        for u in self.units.iter_mut().filter(|u| u.side == Side::Defender) {
            if u.casting.abilities.is_empty() {
                u.casting.abilities.push(AbilityCast {
                    spell,
                    max: 1,
                    left: 1,
                    recharge: 0,
                    counter: 0,
                });
            }
        }
    }
}
