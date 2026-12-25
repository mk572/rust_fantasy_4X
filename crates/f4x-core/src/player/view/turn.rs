//! What a player's own turn shows beyond the map.

use super::PlayerView;
use crate::diplomacy::{Proposal, ProposalKind, Treaty};
use crate::item::Item;
use crate::map::Position;
use crate::player::shortfall::{ItemOverflow, TreasuryShortfall};
use crate::player::upkeep::Shortfall;
use crate::player::PlayerId;
use crate::rules::{SlotKind, SpellId};
use crate::unit::pathing::failure::NoPath;

impl PlayerView<'_> {
    pub(super) fn is_my_unit(&self, unit: hecs::Entity) -> bool {
        self.world.units().unit_owner(unit) == Some(self.me)
    }

    pub fn upkeep_shortfall(&self) -> Option<Shortfall> {
        self.world.upkeep_shortfall(self.me)
    }

    pub fn treasury_shortfall(&self) -> Option<TreasuryShortfall> {
        self.world.treasury_shortfall(self.me)
    }

    pub fn item_overflow(&self, released: &[hecs::Entity]) -> Option<ItemOverflow> {
        self.world.item_overflow(self.me, released)
    }

    pub fn trespass_choices(&self) -> Vec<PlayerId> {
        self.world.trespass_choices(self.me)
    }

    pub fn bound_by_treaty(&self, other: PlayerId) -> bool {
        matches!(self.treaty_with(other), Treaty::Pact | Treaty::Alliance)
    }

    pub fn is_call_to_arms(&self, proposal: Proposal) -> bool {
        (proposal.from == self.me || proposal.to == self.me)
            && matches!(proposal.kind, ProposalKind::WarOn(_))
            && self.world.is_call_to_arms(proposal)
    }

    pub fn my_proposals(&self) -> Vec<Proposal> {
        self.world
            .diplomacy
            .proposals()
            .iter()
            .filter(|p| p.from == self.me)
            .copied()
            .collect()
    }

    pub fn time_stopper(&self) -> Option<PlayerId> {
        self.world.time_stopper()
    }

    pub fn in_battle(&self) -> bool {
        self.world
            .battle_between
            .is_some_and(|(a, d)| a == self.me || d == self.me)
    }

    pub fn spell_has_hook(&self, spell: SpellId, hook: &str) -> bool {
        self.world.spell_has_hook(spell, hook)
    }

    pub fn spell_has_target(&self, spell: SpellId) -> bool {
        self.world.spell_has_target(self.me, spell)
    }

    /// Whether `why_no_path` says the way is cut off, without finding out where.
    pub fn is_cut_off(&self, units: &[hecs::Entity], to: Position) -> bool {
        self.planned(|k| self.world.no_path_but_cut_off(units, to, Some(k)))
            .is_none()
    }

    pub(crate) fn is_behind_full_squares(&self, units: &[hecs::Entity], to: Position) -> bool {
        self.planned(|k| self.world.no_path_but_cut_off(units, to, Some(k)))
            == Some(NoPath::OnlyThroughFullSquares)
    }

    pub fn why_no_path(&self, units: &[hecs::Entity], to: Position) -> NoPath {
        self.planned(|k| self.world.why_no_path_known(units, to, k))
    }

    pub fn blocker_at(
        &self,
        units: &[hecs::Entity],
        at: Position,
    ) -> Option<crate::unit::pathing::failure::Blocker> {
        if !units.iter().all(|&u| self.is_my_unit(u)) || !self.explored(at) {
            return None;
        }
        self.known(|k| self.world.blocker_at_known(units, at, k))
    }

    pub fn attackers_reaching(&self, units: &[hecs::Entity], site: Position) -> Vec<hecs::Entity> {
        let mine: Vec<hecs::Entity> = units
            .iter()
            .copied()
            .filter(|&u| self.is_my_unit(u))
            .collect();
        if !self.explored(site) {
            return Vec::new();
        }
        self.world.attackers_reaching(&mine, site)
    }

    pub fn can_attack_onto(&self, units: &[hecs::Entity], site: Position) -> bool {
        units.iter().all(|&u| self.is_my_unit(u))
            && self.explored(site)
            && self.world.can_attack_onto(units, site)
    }

    pub fn task_destination(&self, unit: hecs::Entity) -> Option<Position> {
        self.is_my_unit(unit)
            .then(|| self.world.task_destination(unit))
            .flatten()
    }

    pub fn room_at(&self, to: Position, count: usize) -> bool {
        self.known_army_at(to).len() + count <= self.world.max_tile()
    }

    pub fn ship_room(&self, ship: hecs::Entity) -> u32 {
        if !self.is_my_unit(ship) {
            return 0;
        }
        self.world.economy().ship_room(ship)
    }

    pub fn is_bridge(&self, ship: hecs::Entity) -> bool {
        self.is_my_unit(ship) && self.world.economy().is_bridge(ship)
    }

    pub fn hero_slots(&self, hero: hecs::Entity) -> Option<[SlotKind; 3]> {
        use crate::item::armory::ItemWorld;
        self.world.items().hero_slots(self.me, hero)
    }

    pub fn carried(&self, hero: hecs::Entity) -> Vec<(u8, Item)> {
        if !self.is_my_unit(hero) {
            return Vec::new();
        }
        self.world.items().carried(hero)
    }

    pub fn hero_mana(&self, hero: hecs::Entity) -> i32 {
        if !self.is_my_unit(hero) {
            return 0;
        }
        self.world.units().hero_mana(hero)
    }

    pub fn owner_of(&self, unit: hecs::Entity) -> Option<PlayerId> {
        let units = self.world.units();
        let owner = units.unit_owner(unit)?;
        let seen = owner == self.me
            || units.unit_position(unit).is_some_and(|at| {
                self.sees(at) && self.world.economy().unit_visible_to(unit, self.me)
            });
        seen.then_some(owner)
    }

    pub fn sold_this_turn(&self, city: hecs::Entity) -> bool {
        self.is_my_city(city) && self.world.economy().sold_this_turn(city)
    }

    pub fn sale_price(
        &self,
        city: hecs::Entity,
        building: crate::rules::BuildingId,
    ) -> Result<u32, crate::city::production::ProductionError> {
        if !self.is_my_city(city) {
            return Err(crate::city::production::ProductionError::NotACity);
        }
        self.world.economy().sale_price(city, building)
    }

    pub fn has_gate(&self, at: Position, gate: &str) -> bool {
        self.world.economy().has_gate(at, self.me, gate)
    }

    pub fn planar_seal_active(&self) -> bool {
        self.world.units().planar_seal_active()
    }

    pub fn known_army_at(&self, at: Position) -> Vec<hecs::Entity> {
        self.world
            .economy()
            .army_at(at)
            .into_iter()
            .filter(|&u| {
                self.is_my_unit(u)
                    || self.world.units().unit_position(u).is_some_and(|p| {
                        self.sees(p) && self.world.economy().unit_visible_to(u, self.me)
                    })
            })
            .collect()
    }

    pub fn item_worth(&self, item: &Item) -> i32 {
        crate::diplomacy::trade::item_worth(self.world, self.me, item)
    }
}
