//! Magic Vortex (`Vortex_Combat_Round`, `Vortex_Move_And_Attack`). Divergence: the computer
//! steers its vortices like a human (the original's never get the controlled move).

use f4x_def::rules::attack_nature::AttackNature;
use f4x_def::rules::damage_type::{DamageType, DamageTypes};
use f4x_def::rules::effects::DamageTraits;
use f4x_def::rules::realm::Realm;

use crate::attack::unblockable;
use crate::battle::{Battle, BattleError, BattleEvent};
use crate::map::{self, Pos};
use crate::side::Side;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Vortex {
    pub cell: Pos,
    pub owner: Side,
    pub steered: bool,
}

impl Battle {
    pub fn is_occupied(&self, cell: Pos) -> bool {
        self.unit_at(cell).is_some() || self.vortex_at(cell).is_some()
    }

    pub fn vortex_at(&self, cell: Pos) -> Option<usize> {
        self.vortices.iter().position(|v| v.cell == cell)
    }

    pub fn can_make_vortex(&self, cell: Pos) -> bool {
        self.vortices.len() < self.rules().vortex_most
            && self.map.is_playable(cell)
            && !self.is_occupied(cell)
    }

    pub fn make_vortex(&mut self, side: Side, cell: Pos) -> BattleEvent {
        self.vortices.push(Vortex {
            cell,
            owner: side,
            steered: false,
        });
        BattleEvent::VortexMade { cell }
    }

    pub fn vortex_round(&mut self) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        for index in 0..self.vortices.len() {
            for _ in 0..self.rules().vortex_random_moves {
                let from = self.vortices[index].cell;
                let mut to = from;
                for _ in 0..50 {
                    let dx = self.roll(3) as i32 - 2;
                    let dy = self.roll(3) as i32 - 2;
                    let next = (from.0 + dx, from.1 + dy);
                    if next != from && self.map.is_playable(next) && self.vortex_at(next).is_none()
                    {
                        to = next;
                        break;
                    }
                }
                if to != from {
                    events.extend(self.vortex_move(index, to));
                }
            }
        }
        events
    }

    pub fn vortex_new_turn(&mut self, side: Side) {
        for v in self.vortices.iter_mut().filter(|v| v.owner == side) {
            v.steered = false;
        }
    }

    pub fn steer_vortex(&mut self, index: usize, to: Pos) -> Result<Vec<BattleEvent>, BattleError> {
        let v = *self.vortices.get(index).ok_or(BattleError::NoSuchUnit)?;
        if v.owner != self.active || v.steered {
            return Err(BattleError::NotYours);
        }
        if map::distance(v.cell, to) != 1 || !self.map.is_playable(to) {
            return Err(BattleError::Unreachable);
        }
        if self.vortex_at(to).is_some() {
            return Err(BattleError::Unreachable);
        }
        self.vortices[index].steered = true;
        Ok(self.vortex_move(index, to))
    }

    pub fn vortex_move(&mut self, index: usize, to: Pos) -> Vec<BattleEvent> {
        self.vortices[index].cell = to;
        let mut events = vec![BattleEvent::VortexMoved { index, to }];
        if self.map.is_city() && self.map.in_city_area(to) {
            self.city_damage += self.rules().vortex_city_damage;
        }
        let bolt = DamageTraits {
            armor_piercing: true,
            ..Default::default()
        };
        let bolt_nature = AttackNature::magical(Realm::Chaos, &[]);
        let crush = self.rules().vortex_crush_damage;
        for id in 0..self.units.len() {
            if !self.units[id].is_active() {
                continue;
            }
            let cell = self.units[id].cell;
            if cell == to {
                let u = &self.units[id];
                let types = DamageTypes::of(&[DamageType::Magic, DamageType::ChaosRealm]);
                if !u
                    .defender_state(&self.content.rules, self.field_bonus_for(u))
                    .immunities
                    .stops(types)
                {
                    let mut state = u.defender_state(&self.content.rules, self.field_bonus_for(u));
                    let lost = unblockable(&mut state, crush);
                    if lost.points > 0 {
                        self.units[id].set_from(&state);
                        self.units[id].record(lost);
                        events.push(BattleEvent::FieldStruck {
                            unit: id,
                            dealt: lost.points,
                            kills: lost.kills,
                        });
                        if !self.units[id].is_active() {
                            events.push(BattleEvent::UnitDied { unit: id });
                            continue;
                        }
                    }
                }
            }
            if cell != to
                && map::distance(cell, to) == 1
                && self.roll(self.rules().vortex_bolt_one_in) == 1
            {
                let dmg =
                    self.spell_damage(id, self.rules().vortex_bolt_strength, &bolt, bolt_nature);
                events.extend(self.spell_events_for_damage(id, dmg, bolt_nature.types));
            }
        }
        events
    }
}
