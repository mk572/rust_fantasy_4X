//! Trespass (`docs/diplomacy.md` 6).

use std::collections::BTreeSet;

use super::{Diplomacy, DiplomacyError, DiplomacyEvent, Treaty};
use crate::player::view::PlayerView;
use crate::player::PlayerId;
use crate::rules::Stat;
use crate::world::World;

impl Diplomacy {
    pub(super) fn overlook(
        &mut self,
        view: &World,
        player: PlayerId,
        with: PlayerId,
    ) -> Result<(), DiplomacyError> {
        let last = view.content().rules.config.diplomacy.trespass_warnings;
        if self.stance(player, with).is_none_or(|s| s.trespass < last) {
            return Err(DiplomacyError::NothingPending);
        }
        self.stance_mut(player, with).trespass = 0;
        Ok(())
    }
}

impl World {
    pub fn unit_can_trespass(&self, unit: hecs::Entity) -> bool {
        !self.units().unit_is_settler(unit)
            && self.units().unit_stat(unit, Stat::Construction) == 0
            && !self.units().unit_ignores_pact(unit)
            && !self.units().unit_is_stealthy(unit)
    }

    pub fn trespassers(&self, owner: PlayerId) -> Vec<PlayerId> {
        let diplomacy = &self.content().rules.config.diplomacy;
        let (reach, spares_towers) = (
            diplomacy.trespass_distance,
            diplomacy.trespass_spares_towers,
        );
        let view = PlayerView::new(self, owner);
        let mut found = BTreeSet::new();
        for (_, city) in view.my_cities() {
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    let units = view
                        .shift(city, dx, dy)
                        .filter(|&square| !(spares_towers && self.economy().is_tower(square)))
                        .and_then(|square| view.hostile_at(square));
                    for unit in units.into_iter().flatten() {
                        if self.unit_can_trespass(unit) {
                            found.extend(self.units().unit_owner(unit));
                        }
                    }
                }
            }
        }
        found
            .into_iter()
            .filter(|&p| p != owner && self.treaty(owner, p) != Treaty::War)
            .collect()
    }

    pub fn trespass_choices(&self, owner: PlayerId) -> Vec<PlayerId> {
        let last = self.content().rules.config.diplomacy.trespass_warnings;
        self.player_ids()
            .into_iter()
            .filter(|&p| !self.out_of_diplomacy(p))
            .filter(|&p| {
                self.diplomacy
                    .stance(owner, p)
                    .is_some_and(|s| s.trespass >= last)
            })
            .collect()
    }

    fn minds_trespass(&self, owner: PlayerId, intruder: PlayerId) -> bool {
        match self.treaty(owner, intruder) {
            Treaty::Pact => true,
            Treaty::Alliance => self.settings.rules.allied_trespass_penalty,
            Treaty::None | Treaty::War => false,
        }
    }

    pub(crate) fn warn_trespassers(&mut self, owner: PlayerId) {
        let partners: Vec<PlayerId> = self
            .player_ids()
            .into_iter()
            .filter(|&p| self.minds_trespass(owner, p))
            .collect();
        if partners.is_empty() {
            return;
        }
        let there = self.trespassers(owner);
        for intruder in partners {
            let stance = self.diplomacy.stance_mut(owner, intruder);
            if !there.contains(&intruder) {
                stance.trespass = 0;
                continue;
            }
            stance.trespass = stance.trespass.saturating_add(1);
            let warning = stance.trespass;
            self.report_diplomacy(DiplomacyEvent::Trespassing {
                owner,
                intruder,
                warning,
            });
        }
    }

    pub(crate) fn lapse_trespass(&mut self, owner: PlayerId) {
        for intruder in self.trespass_choices(owner) {
            self.diplomacy.stance_mut(owner, intruder).trespass = 0;
        }
    }
}
