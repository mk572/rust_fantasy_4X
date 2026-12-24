//! Preview and choice when gold or food runs short.

use crate::item::armory::{ItemError, ItemSpot};
use crate::item::Item;
use crate::player::finance::{gold_after_income, settle};
use crate::player::{PlayerId, MONSTERS};
use crate::unit::movement::MoveError;
use crate::unit::transport::{Aboard, Marooned};
use f4x_def::half_int::HalfInt;

use crate::world::{Event, LossCause, Rejection, Shortage, World};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TroopLine {
    pub unit: hecs::Entity,
    pub gold: HalfInt,
    pub food: HalfInt,
    pub hero: bool,
    pub cost: u32,
    pub ship: bool,
    pub aboard: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreasuryShortfall {
    pub food_upkeep: HalfInt,
    pub food_surplus: HalfInt,
    pub gold: HalfInt,
    pub fame: i32,
    pub troops: Vec<TroopLine>,
    pub default_release: Vec<hecs::Entity>,
}

impl TreasuryShortfall {
    pub fn missing(&self, released: &[hecs::Entity]) -> (HalfInt, HalfInt) {
        let gone = |l: &&TroopLine| released.contains(&l.unit);
        let freed_food: HalfInt = self
            .troops
            .iter()
            .filter(|l| released.contains(&l.unit))
            .map(|l| l.food)
            .sum();
        let food = (self.food_upkeep - freed_food - self.food_surplus).max(HalfInt::ZERO);
        let gold_upkeep: HalfInt = self
            .troops
            .iter()
            .filter(|l| !gone(l))
            .map(|l| l.gold)
            .sum();
        let gold = ((gold_upkeep - HalfInt::from_int(self.fame)).max(HalfInt::ZERO) - self.gold)
            .max(HalfInt::ZERO);
        (food, gold)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemLine {
    pub spot: ItemSpot,
    pub item: Item,
    pub mana: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemOverflow {
    pub excess: usize,
    pub lines: Vec<ItemLine>,
    pub default_scrap: Vec<ItemSpot>,
}

impl World {
    pub fn treasury_shortfall(&self, player: PlayerId) -> Option<TreasuryShortfall> {
        if self.time_stopper() == Some(player) {
            return None;
        }
        let t = self.budget(player);
        let troops = self.troops(player);
        let fame = self.fame(player);
        let gold = self.player(player)?.treasury().gold;
        let lines = troops
            .iter()
            .map(|tr| {
                let units = self.units();
                let eco = self.economy();
                TroopLine {
                    unit: tr.id,
                    gold: tr.gold,
                    food: tr.food,
                    hero: units.hero_kind(tr.id).is_some(),
                    cost: units.unit_def(tr.id).map_or(0, |d| d.cost),
                    ship: eco.is_ship(tr.id),
                    aboard: eco.passengers_of(tr.id).len() as u32,
                }
            })
            .collect();
        let short = TreasuryShortfall {
            food_upkeep: t.food_upkeep,
            food_surplus: t.food_surplus,
            gold: gold_after_income(&t, gold),
            fame,
            troops: lines,
            default_release: settle(&t, gold, fame, &troops).disbanded,
        };
        (short.missing(&[]) != (HalfInt::ZERO, HalfInt::ZERO)).then_some(short)
    }

    fn hero_slot_items(&self, hero: hecs::Entity) -> Vec<(usize, Item)> {
        self.items()
            .carried(hero)
            .into_iter()
            .map(|(slot, item)| (slot as usize, item))
            .collect()
    }

    pub fn item_overflow(
        &self,
        player: PlayerId,
        released: &[hecs::Entity],
    ) -> Option<ItemOverflow> {
        let armory = self.items().armory(player);
        let mut lines = Vec::new();
        let rules = &self.content.rules.config.item;
        let line = |lines: &mut Vec<ItemLine>, spot: ItemSpot, item: &Item| {
            lines.push(ItemLine {
                spot,
                item: item.clone(),
                mana: item.anvil_mana(rules),
            })
        };
        for (i, item) in armory.vault.iter().enumerate() {
            if let Some(item) = item {
                line(&mut lines, ItemSpot::Vault(i), item);
            }
        }
        for &hero in released {
            for (slot, item) in self.hero_slot_items(hero) {
                line(&mut lines, ItemSpot::Hero(hero, slot), &item);
            }
        }
        let room = usize::MAX;
        let excess = lines.len().saturating_sub(room);
        if excess == 0 {
            return None;
        }
        let mut cheapest: Vec<usize> = (0..lines.len()).collect();
        cheapest.sort_by_key(|&i| (lines[i].mana, i));
        let default_scrap = cheapest[..excess].iter().map(|&i| lines[i].spot).collect();
        Some(ItemOverflow {
            excess,
            lines,
            default_scrap,
        })
    }

    pub fn release_troops(
        &mut self,
        player: PlayerId,
        units: &[hecs::Entity],
        scrap: &[ItemSpot],
    ) -> Result<Vec<Event>, Rejection> {
        let mut chosen: Vec<hecs::Entity> = Vec::new();
        for &u in units {
            if self.units().unit_owner(u) != Some(player) {
                return Err(Rejection::Move(MoveError::BadSelection));
            }
            if !chosen.contains(&u) {
                chosen.push(u);
            }
        }
        let mut spots: Vec<ItemSpot> = Vec::new();
        for &spot in scrap {
            let present = match spot {
                ItemSpot::Vault(_) => self.item_entity_at(player, spot).is_some(),
                ItemSpot::Hero(h, slot) => {
                    self.units().unit_owner(h) == Some(player)
                        && self.hero_slot_items(h).iter().any(|(s, _)| *s == slot)
                }
            };
            if !present {
                return Err(Rejection::Item(ItemError::Empty));
            }
            if !spots.contains(&spot) {
                spots.push(spot);
            }
        }
        let before = self.treasury_shortfall(player).map(|s| s.missing(&[]));
        let (food_short, gold_short) =
            before.map_or((false, false), |(f, g)| (f > HalfInt::ZERO, g > 0));
        let mut events = Vec::new();
        if food_short {
            events.push(Event::Shortage {
                player,
                what: Shortage::Food,
            });
        }
        if gold_short {
            events.push(Event::Shortage {
                player,
                what: Shortage::Gold,
            });
        }
        spots.sort_by_key(|s| match s {
            ItemSpot::Vault(i) => (0, *i),
            ItemSpot::Hero(..) => (1, 0),
        });
        for spot in spots {
            if let Some(item) = self.remove_item_at(player, spot) {
                let mana = item.anvil_mana(&self.content.rules.config.item);
                if let Some(t) = self.treasury_mut(player) {
                    t.mana += mana;
                }
            }
        }
        for &u in &chosen {
            let food = self.units().unit_food(u) > HalfInt::ZERO;
            let cause = if food_short && food {
                LossCause::Food
            } else {
                LossCause::Gold
            };
            events.extend(self.release_one(player, u, cause));
        }
        if !chosen.is_empty() {
            events.push(Event::UnitsDisbanded {
                player,
                units: chosen.len() as u32,
            });
        }
        Ok(events)
    }

    pub(crate) fn release_one(
        &mut self,
        player: PlayerId,
        unit: hecs::Entity,
        cause: LossCause,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let Some(kind) = self.units().unit_kind_id(unit) else {
            return events;
        };
        events.push(Event::UnitLost {
            player,
            unit: kind,
            cause,
        });
        if self.units().hero_kind(unit).is_some() {
            events.push(Event::HeroLeft { player, hero: kind });
            let items = self.hero_slot_items(unit);
            self.remove_unit(unit, crate::hero::Fate::Released);
            for (_, item) in items {
                let mana = item.anvil_mana(&self.content.rules.config.item);
                if self.give_item(player, item) == crate::item::armory::Placed::Lost {
                    if let Some(t) = self.treasury_mut(player) {
                        t.mana += mana;
                    }
                }
            }
            return events;
        }
        if self.economy().is_ship(unit) {
            let aboard = self.economy().passengers_of(unit);
            let at_sea = self
                .units()
                .unit_position(unit)
                .is_some_and(|at| self.economy().is_sea(at));
            if !aboard.is_empty() && at_sea {
                self.set_owner(unit, MONSTERS);
                self.put(unit, Marooned);
                return events;
            }
            for p in aboard {
                self.strip::<Aboard>(p);
            }
        }
        self.remove_unit(unit, crate::hero::Fate::Released);
        events
    }
}
