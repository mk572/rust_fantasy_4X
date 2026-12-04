//! Items as entities: one entity for each item that exists, with its data ([`Item`]),
//! a creation number and who holds it ([`HeldBy`]). Moving an item changes its `HeldBy`; an item
//! that nobody holds is despawned. The holders are a hero's three slots, the fortress vault, the
//! award list, an item being crafted and an item on offer. The holders also name their items: a
//! serving hero's body carries [`ItemSlots`], a player [`PlayerItems`], so that what a hero or a
//! wizard holds is read off the holder and not found by a scan of every item.
//! [`World::spawn_item_with`], [`World::hold_item`] and [`World::despawn_item`] (and
//! [`forget`] for the one despawn outside `World`) keep the two sides equal;
//! `check::world_problems` compares them.
//!
//! Tests: in item/armory.rs and hero/world.rs.

use hecs::Entity;

use super::armory::Armory;
use super::{HeroItems, Item, ItemView};
use crate::player::PlayerId;
use crate::world::serial::Serial;
use crate::world::World;

/// The items in a hero's three slots: a part of the hero's body, put on when the hero serves
/// and taken off when it leaves. Each entry's item has `HeldBy::Hero(hero, slot)`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ItemSlots(pub [Option<Entity>; 3]);

impl ItemSlots {
    /// The items in slot order.
    pub fn items(self) -> impl Iterator<Item = (u8, Entity)> {
        (0u8..)
            .zip(self.0)
            .filter_map(|(slot, e)| e.map(|e| (slot, e)))
    }
}

/// The slots of a unit: empty for a unit that has none (only heroes carry items).
pub(crate) fn slots_of(ecs: &hecs::World, unit: Entity) -> ItemSlots {
    ecs.get::<&ItemSlots>(unit)
        .map_or_else(|_| ItemSlots::default(), |s| *s)
}

/// The items a player holds, each list in the order the game reads it: the vault by slot (no
/// empty slot at the end), the award list and the offers oldest first, the item being crafted.
/// Every entry's item has the matching `HeldBy`. Derived, not saved: a load rebuilds it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayerItems {
    pub vault: Vec<Option<Entity>>,
    pub awards: Vec<Entity>,
    pub crafting: Option<Entity>,
    pub offered: Vec<Entity>,
}

/// The items of a player: none for a player that has no list (it never held one).
fn player_items_of(ecs: &hecs::World, player: PlayerId) -> Option<hecs::Ref<'_, PlayerItems>> {
    let e = crate::player::find_entity(ecs, player)?;
    ecs.get::<&PlayerItems>(e).ok()
}

/// Oldest first: the order of the award list and the offers.
fn age(ecs: &hecs::World, item: Entity) -> (Option<Serial>, u32) {
    (ecs.get::<&Serial>(item).map(|s| *s).ok(), item.id())
}

/// The holder `by` names `item` among its items.
fn note(ecs: &mut hecs::World, item: Entity, by: HeldBy) {
    if let HeldBy::Hero(hero, slot) = by {
        let mut slots = slots_of(ecs, hero);
        if let Some(s) = slots.0.get_mut(slot as usize) {
            *s = Some(item);
            crate::world::put_in(ecs, hero, slots);
        }
        return;
    }
    let Some(player) = by.player().and_then(|p| crate::player::find_entity(ecs, p)) else {
        return;
    };
    let mut list = ecs
        .get::<&PlayerItems>(player)
        .map_or_else(|_| PlayerItems::default(), |l| (*l).clone());
    let by_age = |list: &mut Vec<Entity>| {
        let at = list.partition_point(|&e| age(ecs, e) < age(ecs, item));
        list.insert(at, item);
    };
    match by {
        HeldBy::Vault(_, slot) => {
            let slot = slot as usize;
            if list.vault.len() <= slot {
                list.vault.resize(slot + 1, None);
            }
            list.vault[slot] = Some(item);
        }
        HeldBy::Award(_) => by_age(&mut list.awards),
        HeldBy::Crafting(_) => list.crafting = Some(item),
        HeldBy::Offered(_) => by_age(&mut list.offered),
        HeldBy::Hero(..) => {}
    }
    crate::world::put_in(ecs, player, list);
}

/// The holder of `item` lets go of it (its place may hold another item already, in the middle
/// of a swap). Call it before an item leaves its holder or the game.
pub(crate) fn forget(ecs: &mut hecs::World, item: Entity) {
    let Ok(by) = ecs.get::<&HeldBy>(item).map(|h| *h) else {
        return;
    };
    if let HeldBy::Hero(hero, slot) = by {
        if let Ok(mut slots) = ecs.get::<&mut ItemSlots>(hero) {
            if let Some(s) = slots.0.get_mut(slot as usize).filter(|s| **s == Some(item)) {
                *s = None;
            }
        }
        return;
    }
    let Some(player) = by.player().and_then(|p| crate::player::find_entity(ecs, p)) else {
        return;
    };
    let Ok(mut list) = ecs.get::<&mut PlayerItems>(player) else {
        return;
    };
    match by {
        HeldBy::Vault(_, slot) => {
            if let Some(s) = list
                .vault
                .get_mut(slot as usize)
                .filter(|s| **s == Some(item))
            {
                *s = None;
            }
            while list.vault.last() == Some(&None) {
                list.vault.pop();
            }
        }
        HeldBy::Award(_) => list.awards.retain(|&e| e != item),
        HeldBy::Crafting(_) => {
            if list.crafting == Some(item) {
                list.crafting = None;
            }
        }
        HeldBy::Offered(_) => list.offered.retain(|&e| e != item),
        HeldBy::Hero(..) => {}
    }
}

/// Who holds an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldBy {
    /// A slot (0 to 2) of a hero unit.
    Hero(Entity, u8),
    /// A slot of the player's fortress vault.
    Vault(PlayerId, u16),
    /// The player's list of items waiting for a place; their order is the creation order.
    Award(PlayerId),
    /// The item the player's Enchant Item or Create Artifact is making.
    Crafting(PlayerId),
    /// An item offered to the player (a merchant, a wandering trader).
    Offered(PlayerId),
}

impl HeldBy {
    /// The player whose items these are, for the holders that belong to a player.
    pub fn player(self) -> Option<PlayerId> {
        match self {
            Self::Vault(p, _) | Self::Award(p) | Self::Crafting(p) | Self::Offered(p) => Some(p),
            Self::Hero(..) => None,
        }
    }
}

/// The item a player's crafting spell is making, with its entity.
pub(crate) fn crafting_of(ecs: &hecs::World, player: PlayerId) -> Option<(Entity, Item)> {
    let e = player_items_of(ecs, player)?.crafting?;
    let item = (*ecs.get::<&Item>(e).ok()?).clone();
    Some((e, item))
}

impl<'a> ItemView<'a> {
    /// The item the player's Enchant Item or Create Artifact is making.
    pub fn crafting(&self, player: PlayerId) -> Option<Item> {
        crafting_of(self.ecs, player).map(|(_, i)| i)
    }

    /// The item an entity is.
    pub fn item(&self, entity: Entity) -> Option<Item> {
        self.ecs.get::<&Item>(entity).ok().map(|i| (*i).clone())
    }

    /// Who holds the item.
    pub fn held_by(&self, entity: Entity) -> Option<HeldBy> {
        self.ecs.get::<&HeldBy>(entity).ok().map(|h| *h)
    }

    /// The items `by` selects, oldest first.
    pub fn held(&self, by: impl Fn(HeldBy) -> bool) -> Vec<(Entity, Item)> {
        let mut found: Vec<(Serial, Entity, Item)> = self
            .ecs
            .query::<(&Item, &HeldBy, &Serial)>()
            .iter()
            .filter(|(_, (_, h, _))| by(**h))
            .map(|(e, (i, _, s))| (*s, e, i.clone()))
            .collect();
        found.sort_by_key(|(s, e, _)| (*s, e.id()));
        found.into_iter().map(|(_, e, i)| (e, i)).collect()
    }

    /// The items in a hero's slots (none for a unit that has no slots).
    pub fn slots(&self, unit: Entity) -> ItemSlots {
        slots_of(self.ecs, unit)
    }

    /// The item in a slot of a hero.
    pub fn hero_item_entity(&self, unit: Entity, slot: usize) -> Option<Entity> {
        self.slots(unit).0.get(slot).copied().flatten()
    }

    /// The items a player holds (empty for a player that never held one).
    pub fn player_items(&self, player: PlayerId) -> PlayerItems {
        player_items_of(self.ecs, player).map_or_else(PlayerItems::default, |l| (*l).clone())
    }

    /// The item in a slot of the player's vault.
    pub fn vault_item_entity(&self, player: PlayerId, slot: usize) -> Option<Entity> {
        player_items_of(self.ecs, player)?
            .vault
            .get(slot)
            .copied()
            .flatten()
    }

    /// The items waiting on the player's award list, oldest first.
    pub fn award_entities(&self, player: PlayerId) -> Vec<Entity> {
        player_items_of(self.ecs, player).map_or_else(Vec::new, |l| l.awards.clone())
    }

    /// The items offered to the player, oldest first.
    pub fn offered_entities(&self, player: PlayerId) -> Vec<Entity> {
        player_items_of(self.ecs, player).map_or_else(Vec::new, |l| l.offered.clone())
    }

    /// The items in the player's vault and on its award list, oldest first (what it can trade).
    pub fn armory_items(&self, player: PlayerId) -> Vec<(Entity, Item)> {
        let Some(list) = player_items_of(self.ecs, player) else {
            return Vec::new();
        };
        let mut all: Vec<Entity> = list
            .vault
            .iter()
            .flatten()
            .chain(&list.awards)
            .copied()
            .collect();
        all.sort_by_key(|&e| age(self.ecs, e));
        all.into_iter()
            .filter_map(|e| Some((e, self.item(e)?)))
            .collect()
    }

    /// The items of a hero by slot.
    pub fn hero_items(&self, unit: Entity) -> HeroItems {
        let mut out = HeroItems::default();
        for (slot, e) in self.slots(unit).items() {
            out.0[slot as usize] = self.item(e);
        }
        out
    }

    /// The vault and the award list of a player, as one value.
    pub fn armory(&self, player: PlayerId) -> Armory {
        let Some(list) = player_items_of(self.ecs, player) else {
            return Armory::default();
        };
        Armory {
            vault: list
                .vault
                .iter()
                .map(|e| e.and_then(|e| self.item(e)))
                .collect(),
            awards: list.awards.iter().filter_map(|&e| self.item(e)).collect(),
        }
    }

    /// How many items `by` selects.
    pub fn count_held(&self, by: impl Fn(HeldBy) -> bool) -> usize {
        self.ecs
            .query::<&HeldBy>()
            .iter()
            .filter(|(_, h)| by(**h))
            .count()
    }
}

impl World {
    /// Make an item held by `by`.
    pub(crate) fn spawn_item(&mut self, item: Item, by: HeldBy) -> Entity {
        let serial = self.take_serial();
        self.spawn_item_with(serial, item, by)
    }

    /// [`World::spawn_item`] with a creation number already taken (a load).
    pub(crate) fn spawn_item_with(&mut self, serial: Serial, item: Item, by: HeldBy) -> Entity {
        let e = self.ecs.spawn((item, by, serial));
        note(&mut self.ecs, e, by);
        e
    }

    /// Hand an item to another holder.
    ///
    /// An item that joins the award list gets a new creation number, so that the list keeps the
    /// order in which items were put on it.
    pub(crate) fn hold_item(&mut self, item: Entity, by: HeldBy) {
        if matches!(by, HeldBy::Award(_))
            && self.ecs.get::<&HeldBy>(item).map_or(true, |h| *h != by)
        {
            let serial = self.take_serial();
            self.put(item, serial);
        }
        forget(&mut self.ecs, item);
        self.put(item, by);
        note(&mut self.ecs, item, by);
    }

    /// The item is gone from the game.
    pub(crate) fn despawn_item(&mut self, item: Entity) {
        forget(&mut self.ecs, item);
        let _ = self.ecs.despawn(item);
    }

    /// Despawn every item a hero still holds (the hero is gone, or the items were lost).
    pub(crate) fn despawn_items_of(&mut self, unit: Entity) {
        for (_, e) in slots_of(&self.ecs, unit).items() {
            self.despawn_item(e);
        }
    }

    /// Put an item in the player's first free vault slot. The vault has no limit, so an item is
    /// lost only when the player does not exist.
    pub(crate) fn place_item(&mut self, player: PlayerId, item: Entity) -> super::armory::Placed {
        use super::armory::Placed;
        if self.player_entity(player).is_none() {
            self.despawn_item(item);
            return Placed::Lost;
        }
        let items = self.items();
        let slot = (0..)
            .find(|&s| items.vault_item_entity(player, s).is_none())
            .unwrap_or(0);
        self.hold_item(item, HeldBy::Vault(player, slot as u16));
        Placed::Vault(slot)
    }
}
