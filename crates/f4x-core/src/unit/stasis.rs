//! Stasis.

use crate::world::rng::GameRng;
use crate::world::{Event, World};
use f4x_def::rules::realm::Realm;
use f4x_def::rules::resistance::resistance_failure;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Stasis {
    Fresh,
    Lingering,
    /// It never ends.
    Lasting,
}

impl World {
    pub fn unit_in_stasis(&self, unit: hecs::Entity) -> bool {
        self.ecs.get::<&Stasis>(unit).is_ok()
    }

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
        let keeps = self.content.rules.spells.get(spell).lasting_under;
        let lasts =
            keeps.is_some_and(|k| self.wizard(caster).is_some_and(|w| w.global().contains(&k)));
        let stasis = if lasts {
            Stasis::Lasting
        } else {
            Stasis::Fresh
        };
        self.put(unit, stasis);
        true
    }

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
                Stasis::Lasting => {}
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
