//! Items as entities.

use hecs::Entity;

use super::armory::Armory;
use super::{HeroItems, Item, ItemView};
use crate::player::PlayerId;
use crate::world::serial::Serial;
use crate::world::World;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ItemSlots(pub [Option<Entity>; 3]);

impl ItemSlots {
    pub fn items(self) -> impl Iterator<Item = (u8, Entity)> {
        (0u8..)
            .zip(self.0)
            .filter_map(|(slot, e)| e.map(|e| (slot, e)))
    }
}

pub(crate) fn slots_of(ecs: &hecs::World, unit: Entity) -> ItemSlots {
    ecs.get::<&ItemSlots>(unit)
        .map_or_else(|_| ItemSlots::default(), |s| *s)
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PlayerItems {
    pub vault: Vec<Option<Entity>>,
    pub crafting: Option<Entity>,
    pub offered: Vec<Entity>,
}

fn player_items_of(ecs: &hecs::World, player: PlayerId) -> Option<hecs::Ref<'_, PlayerItems>> {
    let e = crate::player::find_entity(ecs, player)?;
    ecs.get::<&PlayerItems>(e).ok()
}

fn age(ecs: &hecs::World, item: Entity) -> (Option<Serial>, u32) {
    (ecs.get::<&Serial>(item).map(|s| *s).ok(), item.id())
}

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
        HeldBy::Crafting(_) => list.crafting = Some(item),
        HeldBy::Offered(_) => by_age(&mut list.offered),
        HeldBy::Hero(..) => {}
    }
    crate::world::put_in(ecs, player, list);
}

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
        HeldBy::Crafting(_) => {
            if list.crafting == Some(item) {
                list.crafting = None;
            }
        }
        HeldBy::Offered(_) => list.offered.retain(|&e| e != item),
        HeldBy::Hero(..) => {}
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldBy {
    Hero(Entity, u8),
    Vault(PlayerId, u16),
    Crafting(PlayerId),
    Offered(PlayerId),
}

impl HeldBy {
    pub fn player(self) -> Option<PlayerId> {
        match self {
            Self::Vault(p, _) | Self::Crafting(p) | Self::Offered(p) => Some(p),
            Self::Hero(..) => None,
        }
    }
}

pub(crate) fn crafting_of(ecs: &hecs::World, player: PlayerId) -> Option<(Entity, Item)> {
    let e = player_items_of(ecs, player)?.crafting?;
    let item = (*ecs.get::<&Item>(e).ok()?).clone();
    Some((e, item))
}

impl<'a> ItemView<'a> {
    pub fn crafting(&self, player: PlayerId) -> Option<Item> {
        crafting_of(self.ecs, player).map(|(_, i)| i)
    }

    pub fn item(&self, entity: Entity) -> Option<Item> {
        self.ecs.get::<&Item>(entity).ok().map(|i| (*i).clone())
    }

    pub fn held_by(&self, entity: Entity) -> Option<HeldBy> {
        self.ecs.get::<&HeldBy>(entity).ok().map(|h| *h)
    }

    pub fn held(&self, by: impl Fn(HeldBy) -> bool) -> Vec<(Entity, Item)> {
        let mut found: Vec<(Serial, Entity, Item)> = self
            .ecs
            .query::<(hecs::Entity, (&Item, &HeldBy, &Serial))>()
            .iter()
            .filter(|(_, (_, h, _))| by(**h))
            .map(|(e, (i, _, s))| (*s, e, i.clone()))
            .collect();
        found.sort_by_key(|(s, e, _)| (*s, e.id()));
        found.into_iter().map(|(_, e, i)| (e, i)).collect()
    }

    pub fn slots(&self, unit: Entity) -> ItemSlots {
        slots_of(self.ecs, unit)
    }

    pub fn hero_item_entity(&self, unit: Entity, slot: usize) -> Option<Entity> {
        self.slots(unit).0.get(slot).copied().flatten()
    }

    pub fn player_items(&self, player: PlayerId) -> PlayerItems {
        player_items_of(self.ecs, player).map_or_else(PlayerItems::default, |l| (*l).clone())
    }

    pub fn vault_item_entity(&self, player: PlayerId, slot: usize) -> Option<Entity> {
        player_items_of(self.ecs, player)?
            .vault
            .get(slot)
            .copied()
            .flatten()
    }

    pub fn offered_entities(&self, player: PlayerId) -> Vec<Entity> {
        player_items_of(self.ecs, player).map_or_else(Vec::new, |l| l.offered.clone())
    }

    pub fn armory_items(&self, player: PlayerId) -> Vec<(Entity, Item)> {
        let Some(list) = player_items_of(self.ecs, player) else {
            return Vec::new();
        };
        let mut all: Vec<Entity> = list.vault.iter().flatten().copied().collect();
        all.sort_by_key(|&e| age(self.ecs, e));
        all.into_iter()
            .filter_map(|e| Some((e, self.item(e)?)))
            .collect()
    }

    pub fn hero_items(&self, unit: Entity) -> HeroItems {
        let mut out = HeroItems::default();
        for (slot, e) in self.slots(unit).items() {
            out.0[slot as usize] = self.item(e);
        }
        out
    }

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
        }
    }

    pub fn count_held(&self, by: impl Fn(HeldBy) -> bool) -> usize {
        self.ecs
            .query::<(hecs::Entity, &HeldBy)>()
            .iter()
            .filter(|(_, h)| by(**h))
            .count()
    }
}

impl World {
    pub(crate) fn spawn_item(&mut self, item: Item, by: HeldBy) -> Entity {
        let serial = self.take_serial();
        self.spawn_item_with(serial, item, by)
    }

    pub(crate) fn spawn_item_with(&mut self, serial: Serial, item: Item, by: HeldBy) -> Entity {
        let e = self.ecs.spawn((item, by, serial));
        note(&mut self.ecs, e, by);
        e
    }

    pub(crate) fn hold_item(&mut self, item: Entity, by: HeldBy) {
        forget(&mut self.ecs, item);
        self.put(item, by);
        note(&mut self.ecs, item, by);
    }

    pub(crate) fn despawn_item(&mut self, item: Entity) {
        forget(&mut self.ecs, item);
        crate::world::despawn_in(&mut self.ecs, item);
    }

    pub(crate) fn despawn_items_of(&mut self, unit: Entity) {
        for (_, e) in slots_of(&self.ecs, unit).items() {
            self.despawn_item(e);
        }
    }

    pub(crate) fn place_item(&mut self, player: PlayerId, item: Entity) -> super::armory::Placed {
        use super::armory::Placed;
        if self.player_entity(player).is_none() {
            self.despawn_item(item);
            return Placed::Lost;
        }
        let slot = self.free_vault_slot(player);
        self.hold_item(item, HeldBy::Vault(player, slot as u16));
        Placed::Vault(slot)
    }

    pub(crate) fn free_vault_slot(&self, player: PlayerId) -> usize {
        let items = self.items();
        (0..)
            .find(|&s| items.vault_item_entity(player, s).is_none())
            .unwrap_or(0)
    }
}
