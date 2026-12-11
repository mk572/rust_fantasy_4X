//! Stasis: every enemy unit on a map square is paralysed, but those immune to what the spell harms
//! with (Magic Immunity). The unit cannot move or, in a battle, act on any of its turns (it is
//! treated as asleep, as under Black Sleep) for at least the turn that follows the cast. After
//! that, each turn it rolls a resistance check at -5 and is freed if it resists (help topic 554
//! says -3). The differences from the original: `docs/divergences.md` section 18.
//!
//! Tests: `tests/it/c9_spell_unit.rs`.

use crate::world::rng::GameRng;
use crate::world::{Event, World};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::resistance::resistance_failure;

/// A unit held in stasis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Stasis {
    /// Just put there: held through the next turn whatever it rolls.
    Fresh,
    /// Rolls to be freed at each turn change.
    Lingering,
}

impl World {
    /// Whether the unit is held in stasis.
    pub fn unit_in_stasis(&self, unit: hecs::Entity) -> bool {
        self.ecs.get::<&Stasis>(unit).is_ok()
    }

    /// Stasis (`spell`) on one unit of the chosen square: enemy units only, and not those immune
    /// to what the spell harms with (its `harm_types`: Magic Immunity among them). Returns whether
    /// the unit is held now.
    pub(crate) fn put_in_stasis(
        &mut self,
        unit: hecs::Entity,
        caster: crate::player::PlayerId,
        spell: crate::rules::SpellId,
    ) -> bool {
        if self.units().unit_owner(unit) == Some(caster)
            || self.unit_in_stasis(unit)
            || self.spell_spares_unit(unit, spell)
        {
            return false;
        }
        self.put(unit, Stasis::Fresh);
        true
    }

    /// At a turn change: a lingering unit rolls to be freed, and a fresh one starts lingering.
    /// Call before the moves are refilled.
    pub(crate) fn process_stasis(
        &mut self,
        player: crate::player::PlayerId,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let mut held: Vec<(hecs::Entity, Stasis)> = self
            .ecs
            .query::<(hecs::Entity, &Stasis)>()
            .iter()
            .map(|(e, s)| (e, *s))
            .filter(|&(e, _)| self.units().unit_owner(e) == Some(player))
            .collect();
        held.sort_by_key(|&(e, _)| (self.units().serial_of(e), e.id()));
        let mut events = Vec::new();
        for (unit, state) in held {
            match state {
                Stasis::Fresh => {
                    self.put(unit, Stasis::Lingering);
                }
                Stasis::Lingering => {
                    let resistance = self
                        .units()
                        .unit_resistance_against(unit, Some(Realm::Sorcery));
                    if resistance_failure(
                        &self.content.rules.battle,
                        resistance,
                        self.content.rules.battle.freeing_modifier,
                        rng,
                    ) == 0
                    {
                        self.strip::<Stasis>(unit);
                        events.push(Event::StasisEnded { unit });
                    }
                }
            }
        }
        events
    }
}
