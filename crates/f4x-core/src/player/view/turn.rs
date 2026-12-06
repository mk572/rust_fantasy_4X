//! What a player's own turn shows it beyond the map: the shortfalls the game asks it to settle,
//! the trespassers it must answer, its own units' ways, ships and items, and the battle it fights.
//! The client's dialogs and the computer player read them here alike (task 906,
//! `docs/f4x-ai-test-design.md`, "The boundary comes first").
//!
//! Tests: in tests/it/c9_knowledge.rs.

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
    /// Whether `unit` is one of the player's own.
    pub(super) fn is_my_unit(&self, unit: hecs::Entity) -> bool {
        self.world.units().unit_owner(unit) == Some(self.me)
    }

    /// The upkeep the player cannot pay at the next turn change (the game asks what to let go).
    pub fn upkeep_shortfall(&self) -> Option<Shortfall> {
        self.world.upkeep_shortfall(self.me)
    }

    /// The gold or food the player cannot pay at the next turn change.
    pub fn treasury_shortfall(&self) -> Option<TreasuryShortfall> {
        self.world.treasury_shortfall(self.me)
    }

    /// The items that will not fit in the vault if the player's `released` units go.
    pub fn item_overflow(&self, released: &[hecs::Entity]) -> Option<ItemOverflow> {
        self.world.item_overflow(self.me, released)
    }

    /// The treaty partners the player has warned for the last time: it chooses what to do about
    /// each (`World::trespass_choices`).
    pub fn trespass_choices(&self) -> Vec<PlayerId> {
        self.world.trespass_choices(self.me)
    }

    /// Whether the player is bound to `other` by a pact or an alliance.
    pub fn bound_by_treaty(&self, other: PlayerId) -> bool {
        matches!(self.treaty_with(other), Treaty::Pact | Treaty::Alliance)
    }

    /// Whether a proposal made to the player or by it calls an ally to a war (the proposal says
    /// so); no for one between others.
    pub fn is_call_to_arms(&self, proposal: Proposal) -> bool {
        (proposal.from == self.me || proposal.to == self.me)
            && matches!(proposal.kind, ProposalKind::WarOn(_))
            && self.world.is_call_to_arms(proposal)
    }

    /// The proposals the player has made and the others have not answered yet.
    pub fn my_proposals(&self) -> Vec<Proposal> {
        self.world
            .diplomacy
            .proposals()
            .iter()
            .filter(|p| p.from == self.me)
            .copied()
            .collect()
    }

    /// The wizard whose Time Stop holds everyone else (a global enchantment, announced).
    pub fn time_stopper(&self) -> Option<PlayerId> {
        self.world.time_stopper()
    }

    /// Whether the player fights a battle now.
    pub fn in_battle(&self) -> bool {
        self.world
            .battle_between
            .is_some_and(|(a, d)| a == self.me || d == self.me)
    }

    /// Whether the spell runs the named hook (the content is public).
    pub fn spell_has_hook(&self, spell: SpellId, hook: &str) -> bool {
        self.world.spell_has_hook(spell, hook)
    }

    /// Whether the player has anything to aim `spell` at now (the game asks whether to stop a
    /// spell that has not).
    pub fn spell_has_target(&self, spell: SpellId) -> bool {
        self.world.spell_has_target(self.me, spell)
    }

    /// Why the stack finds no way to `to` (what the game tells a refused order).
    pub fn why_no_path(&self, units: &[hecs::Entity], to: Position) -> NoPath {
        self.world.why_no_path(units, to)
    }

    /// What keeps the player's stack out of `at` (what the game tells a refused step), or `None`
    /// when it can step in.
    pub fn blocker_at(
        &self,
        units: &[hecs::Entity],
        at: Position,
    ) -> Option<crate::unit::pathing::failure::Blocker> {
        if !units.iter().all(|&u| self.is_my_unit(u)) || !self.explored(at) {
            return None;
        }
        // A unit on a square out of sight is not known of.
        match self.world.blocker_at(units, at) {
            Some(crate::unit::pathing::failure::Blocker::Hostile)
                if !self.sees(at) && self.world.economy().city_at(at).is_none() =>
            {
                None
            }
            blocker => blocker,
        }
    }

    /// The player's units of `units` that can attack `site` (`World::attackers_reaching`).
    pub fn attackers_reaching(&self, units: &[hecs::Entity], site: Position) -> Vec<hecs::Entity> {
        let mine: Vec<hecs::Entity> = units
            .iter()
            .copied()
            .filter(|&u| self.is_my_unit(u))
            .collect();
        // What the sea is like at a square it has not explored the player does not know.
        if !self.explored(site) {
            return Vec::new();
        }
        self.world.attackers_reaching(&mine, site)
    }

    /// Whether the player's `units` could go where they attack (`World::can_attack_onto`).
    pub fn can_attack_onto(&self, units: &[hecs::Entity], site: Position) -> bool {
        units.iter().all(|&u| self.is_my_unit(u))
            && self.explored(site)
            && self.world.can_attack_onto(units, site)
    }

    /// Where the task of one of the player's units sends it now.
    pub fn task_destination(&self, unit: hecs::Entity) -> Option<Position> {
        self.is_my_unit(unit)
            .then(|| self.world.task_destination(unit))
            .flatten()
    }

    /// Whether `count` more of the player's units fit on the square: the units it knows of there
    /// count, its own and those it sees, on both sides of a tower.
    pub fn room_at(&self, to: Position, count: usize) -> bool {
        self.known_army_at(to).len() + count <= self.world.max_tile()
    }

    /// How many more units one of the player's ships can take aboard.
    pub fn ship_room(&self, ship: hecs::Entity) -> u32 {
        if !self.is_my_unit(ship) {
            return 0;
        }
        self.world.economy().ship_room(ship)
    }

    /// Whether one of the player's ships is a bridge.
    pub fn is_bridge(&self, ship: hecs::Entity) -> bool {
        self.is_my_unit(ship) && self.world.economy().is_bridge(ship)
    }

    /// The slots of one of the player's heroes and what each takes.
    pub fn hero_slots(&self, hero: hecs::Entity) -> Option<[SlotKind; 3]> {
        use crate::item::armory::ItemWorld;
        self.world.items().hero_slots(self.me, hero)
    }

    /// The items one of the player's heroes carries, by slot.
    pub fn carried(&self, hero: hecs::Entity) -> Vec<(u8, Item)> {
        if !self.is_my_unit(hero) {
            return Vec::new();
        }
        self.world.items().carried(hero)
    }

    /// The mana of one of the player's heroes (a caster has some).
    pub fn hero_mana(&self, hero: hecs::Entity) -> i32 {
        if !self.is_my_unit(hero) {
            return 0;
        }
        self.world.units().hero_mana(hero)
    }

    /// The owner of a unit the player knows of: one of its own, or another's in sight that it can
    /// make out.
    pub fn owner_of(&self, unit: hecs::Entity) -> Option<PlayerId> {
        let units = self.world.units();
        let owner = units.unit_owner(unit)?;
        let seen = owner == self.me
            || units.unit_position(unit).is_some_and(|at| {
                self.sees(at) && self.world.economy().unit_visible_to(unit, self.me)
            });
        seen.then_some(owner)
    }

    /// Whether one of the player's cities has sold a building this turn (one a turn).
    pub fn sold_this_turn(&self, city: hecs::Entity) -> bool {
        self.is_my_city(city) && self.world.economy().sold_this_turn(city)
    }

    /// What selling a building of one of the player's cities would bring, or why it cannot be
    /// sold (the city screen's sale).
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

    /// Whether the player's city on `at` has the gate enchantment `gate` of its own.
    pub fn has_gate(&self, at: Position, gate: &str) -> bool {
        self.world.economy().has_gate(at, self.me, gate)
    }

    /// Whether a Planar Seal holds (a global enchantment, announced).
    pub fn planar_seal_active(&self) -> bool {
        self.world.units().planar_seal_active()
    }

    /// The units the player knows of on the square, both sides of a tower: its own, and others'
    /// in sight that it can make out.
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

    /// What an item is worth to the player (`trade::item_worth`).
    pub fn item_worth(&self, item: &Item) -> i32 {
        crate::diplomacy::trade::item_worth(self.world, self.me, item)
    }
}
