//! Where items are: vault and hero slots (`ItemScrn.c`, `docs/magic.md`).

use serde::{Deserialize, Serialize};

use crate::item::entity::HeldBy;
use crate::item::{Item, ItemView};
use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::SlotKind;
use crate::world::World;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Armory {
    pub vault: Vec<Option<Item>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Placed {
    Vault(usize),
    Lost,
}

impl Armory {
    pub fn items(&self) -> impl Iterator<Item = &Item> {
        self.vault.iter().flatten()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Spot {
    Vault(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum ItemSpot {
    Vault(usize),
    Hero(
        #[serde(with = "crate::world::stable_ref::one")] hecs::Entity,
        usize,
    ),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemError {
    NoSuchPlace,
    Empty,
    WrongSlot,
    Transfer,
    NoMana,
    WouldDrown,
    CannotLearn,
}

impl ItemError {
    pub fn key(self) -> &'static str {
        match self {
            Self::NoSuchPlace => "refuse_wizard.item_error_no_such_place",
            Self::Empty => "refuse_wizard.item_error_empty",
            Self::WrongSlot => "refuse_wizard.item_error_wrong_slot",
            Self::Transfer => "refuse_wizard.item_error_transfer",
            Self::NoMana => "refuse_wizard.item_error_no_mana",
            Self::WouldDrown => "refuse_wizard.item_error_would_drown",
            Self::CannotLearn => "refuse_wizard.item_error_cannot_learn",
        }
    }
}

pub trait ItemWorld {
    fn hero_slots(&self, player: PlayerId, unit: hecs::Entity) -> Option<[SlotKind; 3]>;
    fn hero_item(&self, unit: hecs::Entity, slot: usize) -> Option<Item>;
    fn hero_position(&self, unit: hecs::Entity) -> Option<Position>;
    fn fortress(&self, player: PlayerId) -> Option<Position>;
    fn transfer_mana(&self) -> i32;
    fn can_learn(&self, unit: hecs::Entity, ability: crate::rules::Ability) -> bool;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MovePlan {
    pub moving: Item,
    pub other: Option<Item>,
    pub cost: i32,
    /// A vial is used up on the hero and changes places with nothing.
    pub taught: Option<(hecs::Entity, crate::rules::Ability)>,
}

fn item_at(
    world: &dyn ItemWorld,
    armory: &Armory,
    player: PlayerId,
    spot: ItemSpot,
) -> Result<Option<Item>, ItemError> {
    match spot {
        ItemSpot::Vault(i) => Ok(armory.vault.get(i).cloned().flatten()),
        ItemSpot::Hero(unit, i) => {
            world
                .hero_slots(player, unit)
                .ok_or(ItemError::NoSuchPlace)?;
            if i >= 3 {
                return Err(ItemError::NoSuchPlace);
            }
            Ok(world.hero_item(unit, i))
        }
    }
}

fn fits(world: &dyn ItemWorld, player: PlayerId, spot: ItemSpot, item: &Item) -> bool {
    match spot {
        ItemSpot::Vault(_) => true,
        ItemSpot::Hero(unit, i) => world
            .hero_slots(player, unit)
            .is_some_and(|kinds| kinds[i].fits(item.kind)),
    }
}

fn move_is_free(world: &dyn ItemWorld, player: PlayerId, from: ItemSpot, to: ItemSpot) -> bool {
    let place = |spot: ItemSpot| match spot {
        ItemSpot::Hero(unit, _) => world.hero_position(unit),
        _ => None,
    };
    match (from, to) {
        (_, ItemSpot::Vault(_)) => true,
        (ItemSpot::Vault(_), ItemSpot::Hero(..)) => {
            place(to).is_some() && place(to) == world.fortress(player)
        }
        (ItemSpot::Hero(..), ItemSpot::Hero(..)) => {
            place(from).is_some() && place(from) == place(to)
        }
    }
}

pub fn plan_move(
    world: &dyn ItemWorld,
    armory: &Armory,
    mana: i32,
    player: PlayerId,
    from: ItemSpot,
    to: ItemSpot,
    pay: bool,
) -> Result<MovePlan, ItemError> {
    let moving = item_at(world, armory, player, from)?.ok_or(ItemError::Empty)?;
    let other = item_at(world, armory, player, to)?;
    let taught = match (moving.teaches, to) {
        (Some(ability), ItemSpot::Hero(unit, _)) => Some((unit, ability)),
        _ => None,
    };
    if let Some((unit, ability)) = taught {
        if !world.can_learn(unit, ability) {
            return Err(ItemError::CannotLearn);
        }
    } else if !fits(world, player, to, &moving) {
        return Err(ItemError::WrongSlot);
    }
    if let Some(other) = other.as_ref().filter(|_| taught.is_none()) {
        if !fits(world, player, from, other) {
            return Err(ItemError::WrongSlot);
        }
    }
    let cost = if move_is_free(world, player, from, to) {
        0
    } else {
        if !pay {
            return Err(ItemError::Transfer);
        }
        let price = world.transfer_mana();
        if mana < price {
            return Err(ItemError::NoMana);
        }
        price
    };
    Ok(MovePlan {
        moving,
        other,
        cost,
        taught,
    })
}

impl ItemWorld for ItemView<'_> {
    fn hero_slots(&self, player: PlayerId, unit: hecs::Entity) -> Option<[SlotKind; 3]> {
        let units = self.units();
        if units.unit_owner(unit) != Some(player) {
            return None;
        }
        Some(units.unit_def(unit)?.hero.as_ref()?.slots())
    }

    fn hero_item(&self, unit: hecs::Entity, slot: usize) -> Option<Item> {
        self.hero_item_entity(unit, slot).and_then(|e| self.item(e))
    }

    fn hero_position(&self, unit: hecs::Entity) -> Option<Position> {
        self.units().unit_position(unit)
    }

    fn fortress(&self, player: PlayerId) -> Option<Position> {
        crate::wizard::entity::find(self.ecs, player)?.fortress()
    }

    fn transfer_mana(&self) -> i32 {
        self.content.rules.config.item.transfer_mana
    }

    fn can_learn(&self, unit: hecs::Entity, ability: crate::rules::Ability) -> bool {
        self.units().can_learn(unit, ability)
    }
}

impl World {
    fn holder_of(player: PlayerId, spot: ItemSpot) -> HeldBy {
        match spot {
            ItemSpot::Vault(i) => HeldBy::Vault(player, i as u16),
            ItemSpot::Hero(unit, i) => HeldBy::Hero(unit, i as u8),
        }
    }

    pub(crate) fn item_entity_at(&self, player: PlayerId, spot: ItemSpot) -> Option<hecs::Entity> {
        let items = self.items();
        match spot {
            ItemSpot::Vault(i) => items.vault_item_entity(player, i),
            ItemSpot::Hero(unit, i) => items.hero_item_entity(unit, i),
        }
    }

    pub(crate) fn remove_item_at(&mut self, player: PlayerId, spot: ItemSpot) -> Option<Item> {
        let entity = self.item_entity_at(player, spot)?;
        let item = self.items().item(entity);
        self.despawn_item(entity);
        item
    }

    pub fn move_item(
        &mut self,
        player: PlayerId,
        from: ItemSpot,
        to: ItemSpot,
        pay: bool,
    ) -> Result<(), ItemError> {
        if from == to {
            return Ok(());
        }
        let plan = {
            let armory = self.items().armory(player);
            let mana = self.player(player).map_or(0, |p| p.treasury().mana.floor());
            plan_move(&self.items(), &armory, mana, player, from, to, pay)?
        };
        if let Some((unit, ability)) = plan.taught {
            self.remove_item_at(player, from);
            self.teach_hero(unit, ability);
            if let Some(t) = self.treasury_mut(player) {
                t.mana -= plan.cost;
            }
            return Ok(());
        }
        let heroes: Vec<hecs::Entity> = [from, to]
            .iter()
            .filter_map(|s| match s {
                ItemSpot::Hero(unit, _) => Some(*unit),
                _ => None,
            })
            .collect();
        let stranded = |world: &World| -> Vec<hecs::Entity> {
            world
                .economy()
                .stranded(Some(player))
                .into_iter()
                .map(|(_, unit)| unit)
                .filter(|unit| heroes.contains(unit))
                .collect()
        };
        let before = stranded(self);
        let moving = self.item_entity_at(player, from).ok_or(ItemError::Empty)?;
        let other = self.item_entity_at(player, to);
        let (from_by, to_by) = (Self::holder_of(player, from), Self::holder_of(player, to));
        self.swap_holders(moving, other, from_by, to_by);
        if stranded(self).iter().any(|unit| !before.contains(unit)) {
            self.swap_holders(moving, other, to_by, from_by);
            return Err(ItemError::WouldDrown);
        }
        if let Some(t) = self.treasury_mut(player) {
            t.mana -= plan.cost;
        }
        Ok(())
    }

    fn swap_holders(
        &mut self,
        moving: hecs::Entity,
        other: Option<hecs::Entity>,
        from_by: HeldBy,
        to_by: HeldBy,
    ) {
        if let Some(other) = other {
            self.hold_item(other, from_by);
        }
        self.hold_item(moving, to_by);
    }

    pub fn give_item(&mut self, player: PlayerId, item: Item) -> Placed {
        if self.player_entity(player).is_none() {
            return Placed::Lost;
        }
        let slot = self.free_vault_slot(player);
        self.spawn_item(item, HeldBy::Vault(player, slot as u16));
        Placed::Vault(slot)
    }

    pub(crate) fn take_item_to_sell(
        &mut self,
        player: PlayerId,
        from: Spot,
    ) -> Result<Item, ItemError> {
        let Spot::Vault(i) = from;
        let spot = ItemSpot::Vault(i);
        if self.treasury_mut(player).is_none() {
            return Err(ItemError::NoSuchPlace);
        }
        self.remove_item_at(player, spot).ok_or(ItemError::Empty)
    }

    pub fn scrap_item(&mut self, player: PlayerId, from: Spot) -> Result<(Item, i32), ItemError> {
        let item = self.take_item_to_sell(player, from)?;
        let mana = item.anvil_mana(&self.content.rules.config.item);
        if let Some(treasury) = self.treasury_mut(player) {
            treasury.mana += mana;
        }
        Ok((item, mana))
    }
}
