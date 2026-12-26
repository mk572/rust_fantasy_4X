//! Trades between wizards.

use serde::{Deserialize, Serialize};

use crate::item::entity::HeldBy;
use crate::item::Item;
use crate::map::Position;
use crate::player::view::PlayerView;
use crate::player::PlayerId;
use crate::rules::{SpellId, UnitId};
use crate::world::serial::Serial;
use crate::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Goods {
    #[serde(default)]
    pub gold: i32,
    #[serde(default)]
    pub spell: Option<SpellId>,
    #[serde(default)]
    pub item: Option<Serial>,
    #[serde(default)]
    pub lot: Option<UnitLot>,
    #[serde(default)]
    pub hero: Option<Serial>,
}

impl Goods {
    pub const NONE: Goods = Goods {
        gold: 0,
        spell: None,
        item: None,
        lot: None,
        hero: None,
    };

    pub fn gold(amount: i32) -> Goods {
        Goods {
            gold: amount,
            ..Goods::NONE
        }
    }

    pub fn spell(spell: SpellId) -> Goods {
        Goods {
            spell: Some(spell),
            ..Goods::NONE
        }
    }

    pub fn item(item: Serial) -> Goods {
        Goods {
            item: Some(item),
            ..Goods::NONE
        }
    }

    pub fn lot(lot: UnitLot) -> Goods {
        Goods {
            lot: Some(lot),
            ..Goods::NONE
        }
    }

    pub fn hero(hero: Serial) -> Goods {
        Goods {
            hero: Some(hero),
            ..Goods::NONE
        }
    }

    pub fn with(self, other: Goods) -> Goods {
        Goods {
            gold: if self.gold > 0 { self.gold } else { other.gold },
            spell: self.spell.or(other.spell),
            item: self.item.or(other.item),
            lot: self.lot.or(other.lot),
            hero: self.hero.or(other.hero),
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Goods::NONE
    }

    pub fn is_only_gold(&self) -> bool {
        self.gold > 0
            && self.spell.is_none()
            && self.item.is_none()
            && self.lot.is_none()
            && self.hero.is_none()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct UnitLot {
    pub unit: UnitId,
    pub level: u8,
}

impl UnitLot {
    pub fn of(view: &World, unit: hecs::Entity) -> Option<UnitLot> {
        let units = view.units();
        Some(UnitLot {
            unit: units.unit_kind_id(unit)?,
            level: u8::try_from(units.unit_level(unit)).unwrap_or(u8::MAX),
        })
    }
}

pub fn lot_units(view: &World, owner: PlayerId, lot: UnitLot) -> Vec<hecs::Entity> {
    let units = view.units();
    let mut out: Vec<hecs::Entity> = units
        .player_units(owner)
        .into_iter()
        .filter(|&u| UnitLot::of(view, u) == Some(lot))
        .filter(|&u| giveable_unit(view, owner, units.serial_of(u)).is_some())
        .collect();
    out.sort_by_key(|&u| (units.unit_experience(u), units.serial_of(u)));
    out
}

pub fn giveable_lots(view: &World, owner: PlayerId) -> Vec<UnitLot> {
    let units = view.units();
    let mut out: Vec<UnitLot> = units
        .player_units(owner)
        .into_iter()
        .filter(|&u| giveable_unit(view, owner, units.serial_of(u)).is_some())
        .filter_map(|u| UnitLot::of(view, u))
        .collect();
    out.sort();
    out.dedup();
    out
}

pub fn lot_unit(
    view: &World,
    owner: PlayerId,
    lot: UnitLot,
    pick: Option<Serial>,
) -> Option<hecs::Entity> {
    pick.and_then(|s| giveable_unit(view, owner, s))
        .filter(|&u| UnitLot::of(view, u) == Some(lot))
        .or_else(|| lot_units(view, owner, lot).first().copied())
}

pub fn unit_delivery(view: &World, receiver: PlayerId) -> Option<Position> {
    view.summon_point(receiver).or_else(|| {
        PlayerView::new(view, receiver)
            .my_cities()
            .into_iter()
            .map(|(_, p)| p)
            .min_by_key(|p| (p.plane as u8, p.y, p.x))
    })
}

pub fn armory_item(view: &World, owner: PlayerId, serial: Serial) -> Option<(hecs::Entity, Item)> {
    view.items()
        .armory_items(owner)
        .into_iter()
        .find(|(e, _)| view.units().serial_of(*e) == serial)
}

pub fn giveable_unit(view: &World, owner: PlayerId, serial: Serial) -> Option<hecs::Entity> {
    let unit = view.units().entity_of_serial(serial)?;
    let mine = view.units().player_units(owner).contains(&unit);
    let hero = view.units().hero_units(owner).contains(&unit);
    let pos = view.units().unit_position(unit)?;
    let in_city = view
        .economy()
        .city_at(pos)
        .and_then(|c| view.economy().city_owner(c))
        == Some(owner);
    (mine && !hero && in_city).then_some(unit)
}

pub fn giveable_hero(view: &World, owner: PlayerId, serial: Serial) -> Option<hecs::Entity> {
    let hero = view.units().entity_of_serial(serial)?;
    let mine = view.units().hero_units(owner).contains(&hero);
    let pos = view.units().unit_position(hero)?;
    let in_city = view
        .economy()
        .city_at(pos)
        .and_then(|c| view.economy().city_owner(c))
        == Some(owner);
    (mine && in_city).then_some(hero)
}

pub fn delivery_square(view: &World, receiver: PlayerId, from: Position) -> Option<Position> {
    let map = view.map()?;
    PlayerView::new(view, receiver)
        .my_cities()
        .into_iter()
        .map(|(_, p)| p)
        .min_by_key(|p| {
            let near = (p.plane == from.plane)
                .then(|| map.plane(p.plane).chebyshev((p.x, p.y), (from.x, from.y)));
            (near.is_none(), near, p.plane as u8, p.y, p.x)
        })
}

pub fn can_hand_over(view: &World, owner: PlayerId, receiver: PlayerId, goods: Goods) -> bool {
    if goods.gold < 0 {
        return false;
    }
    if goods.gold > 0
        && view
            .player(owner)
            .is_none_or(|p| p.treasury().gold.floor() < goods.gold)
    {
        return false;
    }
    if let Some(spell) = goods.spell {
        let def = view.content().rules.spells.get(spell);
        let ok = view.wizard(owner).is_some_and(|m| m.knows(spell))
            && view
                .wizard(receiver)
                .is_some_and(|m| !m.knows(spell) && m.books_allow(def));
        if !ok {
            return false;
        }
    }
    if let Some(item) = goods.item {
        if view.player(receiver).is_none() || armory_item(view, owner, item).is_none() {
            return false;
        }
    }
    if let Some(lot) = goods.lot {
        if lot_units(view, owner, lot).is_empty() || unit_delivery(view, receiver).is_none() {
            return false;
        }
    }
    if let Some(hero) = goods.hero {
        if giveable_hero(view, owner, hero)
            .and_then(|u| view.units().unit_position(u))
            .and_then(|from| delivery_square(view, receiver, from))
            .is_none()
        {
            return false;
        }
    }
    true
}

pub fn worth(view: &World, holder: PlayerId, goods: Goods) -> i32 {
    let mut total = goods.gold.max(0);
    if let Some(spell) = goods.spell {
        total += spell_worth(view, holder, spell);
    }
    if let Some(item) = goods.item {
        total += armory_item_worth(view, holder, item);
    }
    if let Some(lot) = goods.lot {
        total += lot_worth(view, holder, lot);
    }
    if let Some(hero) = goods.hero {
        total += hero_worth(view, holder, hero);
    }
    total
}

pub fn spell_worth(view: &World, holder: PlayerId, spell: SpellId) -> i32 {
    let def = view.content().rules.spells.get(spell);
    let rules = &view.content().rules.config.trade;
    let books = view
        .wizard(holder)
        .map_or(0, |m| m.books_in(def.realm))
        .min(rules.spell_book_cap);
    def.research_cost as i32 * (100 + rules.spell_book_pct * books) / 100
}

fn armory_item_worth(view: &World, holder: PlayerId, serial: Serial) -> i32 {
    let found = view
        .items()
        .held(|h| matches!(h, HeldBy::Vault(..)))
        .into_iter()
        .find(|(e, _)| view.units().serial_of(*e) == serial);
    found.map_or(0, |(_, item)| item_worth(view, holder, &item))
}

pub fn item_worth(view: &World, holder: PlayerId, item: &Item) -> i32 {
    use crate::item::armory::ItemWorld;
    let items = view.items();
    let rules = &view.content().rules.config.trade;
    let mut pct = rules.item_no_user_pct;
    for hero in view.units().hero_units(holder) {
        let Some(slots) = items.hero_slots(holder, hero) else {
            continue;
        };
        if (item.teaches).is_some_and(|a| view.units().can_learn(hero, a)) {
            pct = pct.max(rules.item_free_slot_pct);
        }
        let used: Vec<u8> = items.carried(hero).iter().map(|(s, _)| *s).collect();
        for (i, kind) in slots.into_iter().enumerate() {
            if !kind.fits(item.kind) {
                continue;
            }
            let free = !used.contains(&(i as u8));
            pct = pct.max(if free {
                rules.item_free_slot_pct
            } else {
                rules.item_taken_slot_pct
            });
        }
    }
    item.cost as i32 * pct / 100
}

pub fn lot_worth(view: &World, holder: PlayerId, lot: UnitLot) -> i32 {
    let rules = &view.content().rules;
    let def = rules.units.get(lot.unit);
    let cost = def.cost as i32;
    let per_level = rules.config.trade.unit_level_percent;
    let made = cost + cost * i32::from(lot.level) * per_level / 100;
    unit_cost_worth(
        view,
        holder,
        made.max(rating_worth(view, def, lot.level.into())),
    )
}

fn combat_worth(view: &World, unit: hecs::Entity) -> i32 {
    let Some(def) = view.units().unit_def(unit) else {
        return 0;
    };
    rating_worth(view, def, view.units().unit_level(unit))
}

fn rating_worth(view: &World, def: &crate::rules::UnitDef, level: usize) -> i32 {
    let rules = &view.content().rules;
    rules.combat_rating(def, level).map_or(0, |r| {
        (r * rules.config.trade.gold_per_rating as f32).round() as i32
    })
}

fn hero_worth(view: &World, holder: PlayerId, serial: Serial) -> i32 {
    let Some(hero) = view.units().entity_of_serial(serial) else {
        return 0;
    };
    let hire = view
        .units()
        .unit_def(hero)
        .and_then(|d| d.hero.as_ref())
        .map_or(0, |h| h.hire_cost as i32);
    let items: i32 = view
        .items()
        .carried(hero)
        .iter()
        .map(|(_, i)| i.cost as i32)
        .sum();
    unit_cost_worth(
        view,
        holder,
        veteran_cost(view, hero, hire).max(combat_worth(view, hero)) + items,
    )
}

pub fn veteran_cost(view: &World, unit: hecs::Entity, base: i32) -> i32 {
    let per_level = view.content().rules.config.trade.unit_level_percent;
    let Some(path) = view.units().unit_level_path(unit) else {
        return base;
    };
    let xp = view.units().unit_experience(unit);
    let level = view
        .units()
        .unit_def(unit)
        .map_or(0, |def| view.content().rules.xp_level(def, xp));
    let part = path.levels.get(level + 1).map_or(0, |next| {
        let from = path.levels[level].xp;
        let span = next.xp.saturating_sub(from).max(1);
        (xp.saturating_sub(from).min(span) as i32) * (base * per_level / 100) / span as i32
    });
    base + base * level as i32 * per_level / 100 + part
}

pub fn unit_cost_worth(view: &World, holder: PlayerId, cost: i32) -> i32 {
    let at_war = view
        .player_ids()
        .into_iter()
        .any(|p| p != holder && view.treaty(holder, p) == crate::diplomacy::Treaty::War);
    if at_war {
        cost * view.content().rules.config.trade.unit_at_war_pct / 100
    } else {
        cost
    }
}
