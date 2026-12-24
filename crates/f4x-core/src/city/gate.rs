//! City gates.

use crate::city::economy::Economy;
use crate::map::Position;
use crate::player::PlayerId;
use crate::unit::movement::MoveError;
use crate::unit::MovesLeft;
use crate::world::{Event, World};
use f4x_def::half_int::HalfInt;

pub const GATE: &str = "gate";
pub const EARTH_GATE: &str = "earth";
pub const ASTRAL_GATE: &str = "astral";

const FULL_MOVE: HalfInt = HalfInt::from_int(1);

impl World {
    pub fn can_use_earth_gate(
        &self,
        units: &[hecs::Entity],
        to: Position,
    ) -> Result<(), MoveError> {
        let (from, owner) = self.economy().check_stack(units)?;
        if self.economy().city_at(to).is_some_and(|c| {
            units
                .iter()
                .any(|&u| self.economy().ward_bars_creature(c, u))
        }) {
            return Err(MoveError::Warded);
        }
        if from == to
            || from.plane != to.plane
            || !self.economy().has_gate(from, owner, EARTH_GATE)
            || !self.economy().has_gate(to, owner, EARTH_GATE)
        {
            return Err(MoveError::NoGate);
        }
        if units.iter().any(|&u| self.units().unit_moves_left(u) == 0) {
            return Err(MoveError::NoMovesLeft);
        }
        if self.units().units_at(to).len() + units.len() > self.tile_limit(to) {
            return Err(MoveError::StackFull);
        }
        Ok(())
    }

    pub fn use_earth_gate(
        &mut self,
        units: &[hecs::Entity],
        to: Position,
    ) -> Result<Vec<Event>, MoveError> {
        self.can_use_earth_gate(units, to)?;
        let (from, owner) = self.economy().check_stack(units)?;
        for &u in units {
            let left = self.units().unit_moves_left(u).saturating_sub(FULL_MOVE);
            self.put(u, MovesLeft(left));
            self.put(u, to);
        }
        self.end_orders_of_moved(units);
        self.explore(owner, to, crate::map::fog::sight_for(2));
        Ok(vec![Event::UnitsMoved {
            units: units.to_vec(),
            from,
            to,
        }])
    }
}

impl Economy<'_> {
    pub fn has_gate(&self, pos: Position, owner: PlayerId, gate: &str) -> bool {
        let Some(city) = self.city_at(pos) else {
            return false;
        };
        crate::spell::instance::Spells::new(self.ecs)
            .city_enchantments(city)
            .iter()
            .any(|&(spell, o)| {
                o == owner
                    && self
                        .content
                        .rules
                        .spells
                        .get(spell)
                        .hook_args(GATE)
                        .is_some_and(|a| a == [gate])
            })
            && self.city_owner(city) == Some(owner)
    }
}
