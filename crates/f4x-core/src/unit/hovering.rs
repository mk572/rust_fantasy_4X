//! Units that hover on when the enchantment that let them fly has ended (`SpellDef.hovers_after`).

use crate::player::PlayerId;
use crate::rules::SpellId;
use crate::spell::temp_effect::{TempEffect, TempEffects, TempKind};
use crate::world::World;

impl World {
    /// The global enchantment of the player has ended: their units over the sea do not fall into it.
    pub(crate) fn hover_after(&mut self, player: PlayerId, spell: SpellId) {
        let Some(ability) = self.content.rules.spells.get(spell).hovers_after else {
            return;
        };
        let over_sea: Vec<hecs::Entity> = {
            let (units, economy) = (self.units(), self.economy());
            let stranded = |&u: &hecs::Entity| {
                units.unit_position(u).is_some_and(|at| economy.is_sea(at))
                    && economy.needs_ship(u, false)
            };
            let all = units.player_units(player).into_iter();
            all.filter(stranded).collect()
        };
        for unit in over_sea {
            let mut effects = self.units().temp_effects(unit);
            effects.push(TempEffect {
                kind: TempKind::Hover(ability),
            });
            self.put(unit, TempEffects(effects));
        }
    }

    /// Who hovered and has reached land walks again.
    pub(crate) fn end_hovering(&mut self, units: &[hecs::Entity]) {
        for &unit in units {
            let effects = self.units().temp_effects(unit);
            let hovers = |t: &TempEffect| matches!(t.kind, TempKind::Hover(_));
            let at = self.units().unit_position(unit);
            if !effects.iter().any(hovers) || at.is_none_or(|at| self.economy().is_sea(at)) {
                continue;
            }
            let left: Vec<_> = effects.into_iter().filter(|t| !hovers(t)).collect();
            if left.is_empty() {
                self.strip::<TempEffects>(unit);
            } else {
                self.put(unit, TempEffects(left));
            }
        }
    }
}
