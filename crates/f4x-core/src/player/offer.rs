//! Merchant, mercenary and hero offers (`Determine_Offer`, `Generate_Mercenaries`).

use crate::world::rng::GameRng;
use f4x_def::half_int::HalfInt;
use serde::{Deserialize, Serialize};

use crate::hero::kind::Class;
use crate::hero::HeroError;
use crate::item::armory::Placed;
use crate::item::make::{make_item, Grade};
use crate::item::Item;
use crate::map::Position;
use crate::player::{Offers, PlayerId};
use crate::rules::{MovementType, Rules, Stat, UnitDef, UnitId};
use crate::unit::Experience;
use crate::world::{Event, World};

use f4x_def::rules::{OfferChance, OfferRules};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Offer {
    Hero {
        kind: usize,
        price: i32,
    },
    Mercenaries {
        unit: UnitId,
        count: u32,
        level: u8,
        price: i32,
    },
    Summoned {
        kind: usize,
        champion: bool,
        #[serde(default)]
        at: Option<Position>,
    },
    Item {
        item: Item,
        price: i32,
    },
    Resale {
        item: Item,
        price: i32,
        seller: PlayerId,
        rest: Vec<PlayerId>,
    },
}

impl Offer {
    pub fn price(&self) -> i32 {
        match self {
            Offer::Hero { price, .. }
            | Offer::Mercenaries { price, .. }
            | Offer::Item { price, .. }
            | Offer::Resale { price, .. } => *price,
            Offer::Summoned { .. } => 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferKind {
    Hero,
    Mercenaries,
    Item,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferError {
    NoOffer,
    NoGold,
    NoRoom,
    Circle,
    Hero(HeroError),
}

impl OfferError {
    pub fn key(self) -> &'static str {
        match self {
            Self::NoOffer => "refuse_wizard.offer_error_no_offer",
            Self::NoGold => "refuse_wizard.offer_error_no_gold",
            Self::NoRoom => "refuse_wizard.offer_error_no_room",
            Self::Circle => "refuse_wizard.offer_error_circle",
            Self::Hero(e) => e.key(),
        }
    }
}

pub fn offer_chance(rules: &OfferRules, chance: OfferChance, fame: i32, percent: i32) -> i32 {
    let max = chance.max.unwrap_or(rules.max_chance);
    raw_chance(chance, fame, percent).min(max)
}

fn raw_chance(chance: OfferChance, fame: i32, percent: i32) -> i32 {
    let fame = fame * chance.fame_times.max(1);
    (chance.base + fame / chance.fame_per.max(1)) * percent / 100
}

pub fn item_chance(rules: &OfferRules, fame: i32, percent: i32) -> i32 {
    offer_chance(rules, rules.item_chance, fame, percent)
}

pub fn mercenary_chance(rules: &OfferRules, fame: i32, percent: i32, computer: bool) -> i32 {
    let bonus = if computer { rules.ai_bonus } else { 0 };
    let chance = rules.mercenary_chance;
    if rules.bonus_before_cap {
        let max = chance.max.unwrap_or(rules.max_chance);
        (raw_chance(chance, fame, percent) + bonus).min(max)
    } else {
        offer_chance(rules, chance, fame, percent) + bonus
    }
}

pub fn hero_chance(
    rules: &OfferRules,
    fame: i32,
    percent: i32,
    computer: bool,
    heroes: usize,
) -> i32 {
    let chance = offer_chance(rules, rules.hero_chance, fame, percent)
        + if computer { rules.ai_bonus } else { 0 };
    chance / ((heroes as i32 + 1) / 2 + 1)
}

fn steps_reached(steps: &[i32], roll: i32) -> u32 {
    steps.iter().filter(|&&s| roll >= s).count() as u32
}

pub fn mercenary_level(rules: &OfferRules, roll: i32, fame: i32) -> u8 {
    (1 + steps_reached(&rules.mercenary_level_from, roll + fame)) as u8
}

pub fn mercenary_count(rules: &OfferRules, roll: i32, fame: i32) -> u32 {
    1 + steps_reached(&rules.mercenary_count_from, roll + fame)
}

#[derive(Debug, Clone, Copy, Default)]
struct Sure {
    hero: bool,
    item: bool,
    mercenaries: bool,
}

pub fn mercenary_price(rules: &OfferRules, cost: u32, level: u8, count: u32, percent: i32) -> i32 {
    let share = rules.mercenary_price_percent + rules.mercenary_level_percent * i32::from(level);
    let price = (cost as i32 * share / 100) * count as i32;
    price * percent / 100
}

pub fn item_price(rules: &OfferRules, cost: u32, percent: i32) -> i32 {
    let price = cost as i32 * rules.item_price_markup as i32;
    price * percent / 100
}

/// `AI_Accept_Hero`: we follow its comment, not its arithmetic.
pub fn ai_accepts_hero(rules: &OfferRules, price: i32, gold: HalfInt) -> bool {
    within_share(price, gold, rules.ai_hero_gold_percent)
}

/// Whether a price is at most a share (percent) of the gold there is.
fn within_share(price: i32, gold: HalfInt, percent: u32) -> bool {
    HalfInt::from_int(price).raw() as i64 * 100 <= i64::from(gold.raw()) * i64::from(percent)
}

/// Computer wizards meet the merchant too (`divergences.md` 11).
pub fn ai_accepts_item(rules: &OfferRules, price: i32, gold: HalfInt, heroes: usize) -> bool {
    heroes > 0 && within_share(price, gold, rules.ai_item_gold_percent)
}

pub fn ai_accepts_mercenaries(rules: &OfferRules, turn: u32, price: i32, gold: HalfInt) -> bool {
    turn >= rules.ai_first_turn && HalfInt::from_int(price) * 2 <= gold
}

pub fn mercenary_pool(rules: &Rules, arcanus: bool, myrror: bool) -> Vec<&UnitDef> {
    rules
        .units
        .defs()
        .iter()
        .filter(|u| {
            u.kind.is_normal()
                && u.movement != MovementType::Sailing
                && (!u.is_settler() || u.never_built)
                && u.hireable
                && u.race.map(|r| rules.races.get(r)).is_some_and(|race| {
                    if race.myrror {
                        myrror
                    } else {
                        arcanus
                    }
                })
        })
        .collect()
}

impl World {
    pub fn offers(&self, player: PlayerId) -> Vec<Offer> {
        self.player_component::<Offers>(player)
            .map_or_else(Vec::new, |o| o.0.clone())
    }

    fn planes_of(&self, player: PlayerId) -> (bool, bool) {
        use crate::map::Plane;
        let units = self.units();
        let mut planes: Vec<Plane> = units
            .player_units(player)
            .into_iter()
            .filter_map(|u| units.unit_position(u))
            .map(|p| p.plane)
            .collect();
        planes.extend(
            self.economy()
                .cities()
                .into_iter()
                .filter(|(e, ..)| self.economy().city_owner(*e) == Some(player))
                .map(|(.., pos)| pos.plane),
        );
        (
            planes.contains(&Plane::Arcanus),
            planes.contains(&Plane::Myrror),
        )
    }

    pub(crate) fn determine_offers(
        &mut self,
        id: PlayerId,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let old = self
            .player_component_mut::<Offers>(id)
            .map(|o| {
                let (kept, lapsed) = std::mem::take(&mut o.0)
                    .into_iter()
                    .partition(|x| matches!(x, Offer::Summoned { .. }));
                o.0 = kept;
                lapsed
            })
            .unwrap_or_default();
        for offer in &old {
            self.release_offer(id, offer);
        }
        for offer in self.offers_for(id, self.turn_progress(round), rng) {
            if let Some(o) = self.player_component_mut::<Offers>(id) {
                o.0.push(offer.clone());
            }
            events.push(Event::OfferMade { player: id, offer });
        }
        events
    }

    fn release_offer(&mut self, player: PlayerId, offer: &Offer) {
        match offer {
            Offer::Item { item, .. } => {
                if let Some(entity) = self.offered_item(player, item) {
                    self.despawn_item(entity);
                }
                self.release_prefab(item);
            }
            Offer::Resale { item, .. } => {
                if let Some(entity) = self.offered_item(player, item) {
                    self.despawn_item(entity);
                }
            }
            _ => {}
        }
    }

    fn release_prefab(&mut self, item: &Item) {
        if let Some(id) = &item.prefab {
            self.prefab_taken.retain(|t| t != id);
        }
    }

    fn offered_item(&self, player: PlayerId, item: &Item) -> Option<hecs::Entity> {
        let items = self.items();
        items
            .offered_entities(player)
            .into_iter()
            .find(|&e| items.item(e).as_ref() == Some(item))
    }

    fn offers_for(&mut self, player: PlayerId, round: u32, rng: &mut GameRng) -> Vec<Offer> {
        let mut offers = Vec::new();
        self.grow_waiting_heroes(player, round, rng);
        self.shape_own_heroes(player);
        if !self.can_be_offered(player) {
            return offers;
        }
        let percent = self.wizard(player).map_or(100, |m| {
            m.stat(&self.content.rules, Stat::OfferChancePercent, 100)
        });
        let fame = self.fame(player);
        let computer = self.human() != Some(player);
        let mercenary_percent = self.mercenary_percent(player, percent);

        let heroes_on = self.settings.world.heroes_enabled;
        let sure = self.sure_offers(player, round);
        // Each roll is made first, so a sure offer changes no dice.
        let items_come = round >= self.content.rules.config.offer.item_first_turn;
        let out_of = match self.content.rules.config.offer.item_out_of {
            0 => 100,
            n => n,
        };
        if heroes_on
            && items_come
            && (rng.roll(out_of) as i32
                <= item_chance(&self.content.rules.config.offer, fame, percent)
                || sure.item)
        {
            offers.extend(self.item_offer(player, rng));
        }
        if rng.roll(100) as i32
            <= mercenary_chance(
                &self.content.rules.config.offer,
                fame,
                mercenary_percent,
                computer,
            )
            || sure.mercenaries
        {
            offers.extend(self.mercenary_offer(player, round, rng));
        }
        let heroes = self.units().hero_units(player).len();
        let heroes_come = round >= self.content.rules.config.offer.hero_first_turn;
        let most = self.content.rules.config.offer.hero_most;
        if heroes_on
            && heroes_come
            && (most == 0 || heroes < most as usize)
            && (self.hero_calls(fame, percent, computer, heroes, rng) || sure.hero)
        {
            offers.extend(self.hero_offer(player, rng));
        }
        offers
    }

    fn can_be_offered(&self, player: PlayerId) -> bool {
        if self.player(player).is_some_and(|p| p.is_defeated()) {
            return false;
        }
        match self.wizard(player) {
            Some(w) => !w.is_banished() && w.summon_point().is_some(),
            None => self.race_of_player(player).is_some() && self.seat_of(player).is_some(),
        }
    }

    /// Which offers the wizard's retorts bring this turn whatever the dice say.
    fn sure_offers(&self, player: PlayerId, round: u32) -> Sure {
        let month = self.content.rules.config.date(round).0 as u8 + 1;
        let mut sure = Sure::default();
        let Some(wizard) = self.wizard(player) else {
            return sure;
        };
        for offers in wizard
            .retorts()
            .iter()
            .filter_map(|&r| self.content.rules.retorts.try_get(r))
            .filter_map(|d| d.sure_offers.as_ref())
        {
            sure.hero |= offers.hero.contains(&month);
            sure.item |= offers.item.contains(&month);
            sure.mercenaries |= offers.mercenaries.contains(&month);
        }
        sure
    }

    fn mercenary_percent(&self, player: PlayerId, percent: i32) -> i32 {
        self.wizard(player).map_or(percent, |w| {
            w.retorts()
                .iter()
                .filter_map(|&r| self.content.rules.retorts.try_get(r))
                .filter_map(|d| d.mercenary_percent)
                .fold(percent, |all, p| all * p as i32 / 100)
        })
    }

    fn hero_calls(
        &self,
        fame: i32,
        percent: i32,
        computer: bool,
        heroes: usize,
        rng: &mut GameRng,
    ) -> bool {
        let rules = &self.content.rules.config.offer;
        let by_count = if computer { 0 } else { heroes };
        match rules
            .hero_one_in
            .get(by_count)
            .or_else(|| rules.hero_one_in.last())
        {
            Some(&one_in) => rng.roll(one_in.max(1)) == 1,
            None => rng.roll(100) as i32 <= hero_chance(rules, fame, percent, computer, heroes),
        }
    }

    fn hire_percent(&self, player: PlayerId) -> i32 {
        self.wizard(player).map_or(100, |m| {
            m.stat(&self.content.rules, Stat::HireCostPercent, 100)
        })
    }

    fn item_offer(&mut self, player: PlayerId, rng: &mut GameRng) -> Option<Offer> {
        let round = self.turn_progress(self.round());
        let value = match self.content.rules.config.offer.item_value {
            Some(v) if round <= v.until_turn => v.per_turn * round,
            Some(v) => {
                let most = rng.roll(v.bonus);
                v.base + rng.roll(most) - 1
            }
            None => 0,
        };
        let item = make_item(
            rng,
            &self.content.rules,
            Grade::Any,
            value,
            round,
            &mut self.prefab_taken,
        );
        let price = item_price(
            &self.content.rules.config.offer,
            item.cost,
            self.hire_percent(player),
        );
        if HalfInt::from_int(price)
            <= self
                .player(player)
                .map_or(HalfInt::ZERO, |p| p.treasury().gold)
        {
            self.spawn_item(item.clone(), crate::item::entity::HeldBy::Offered(player));
            Some(Offer::Item { item, price })
        } else {
            self.release_prefab(&item);
            None
        }
    }

    fn hero_offer(&mut self, player: PlayerId, rng: &mut GameRng) -> Option<Offer> {
        let kind = self.pick_hero(player, false, Class::Any, rng)?;
        let price = self.units().hero_hire_price(player, kind)?;
        let waits = self.content.rules.config.offer.unpaid_hero_waits_to_level;
        let gold = self
            .player(player)
            .map_or(HalfInt::ZERO, |p| p.treasury().gold);
        if let Some(top) = waits.filter(|_| HalfInt::from_int(price) > gold) {
            self.grow_unpaid_hero(player, kind, top);
            return None;
        }
        Some(Offer::Hero { kind, price })
    }

    fn mercenary_offer(
        &mut self,
        player: PlayerId,
        round: u32,
        rng: &mut GameRng,
    ) -> Option<Offer> {
        let fame = self.fame(player);
        let percent = self.hire_percent(player);
        let gold = self
            .player(player)
            .map_or(HalfInt::ZERO, |p| p.treasury().gold);
        if round < self.content.rules.config.offer.first_turn {
            return None;
        }
        let (arcanus, myrror) = self.planes_of(player);
        let pool = mercenary_pool(&self.content.rules, arcanus, myrror);
        if pool.is_empty() {
            return None;
        }
        let def = pool[rng.roll(pool.len() as u32) as usize - 1];
        let (id, cost) = (UnitId::new(def.num), def.cost);
        let offer = &self.content.rules.config.offer;
        let level = mercenary_level(offer, rng.roll(100) as i32, fame);
        let count = mercenary_count(offer, rng.roll(100) as i32, fame);
        // A level costs nothing more for some.
        let priced = if self.units().hires_level_free(player) {
            0
        } else {
            level
        };
        let mut count = count;
        let mut price = mercenary_price(offer, cost, priced, count, percent);
        if offer.mercenaries_to_purse && HalfInt::from_int(price) > gold {
            let each = mercenary_price(offer, cost, priced, 1, percent).max(1);
            count = count.min(u32::try_from(gold.floor() / each).unwrap_or(0));
            if count == 0 {
                return None;
            }
            price = mercenary_price(offer, cost, priced, count, percent);
        }
        let more = self
            .wizard(player)
            .map_or(0, |m| m.stat(&self.content.rules, Stat::OfferLevels, 0));
        // Raised companies come no higher than the highest the dice give.
        let top = offer.mercenary_level_from.len() + 1;
        let level = usize::from(level) + usize::try_from(more).unwrap_or(0);
        let level = level.min(top) as u8;
        self.summon_point(player)?;
        (HalfInt::from_int(price) <= gold).then_some(Offer::Mercenaries {
            unit: id,
            count,
            level,
            price,
        })
    }

    pub fn cheat_offer(
        &mut self,
        player: PlayerId,
        what: OfferKind,
        round: u32,
        rng: &mut GameRng,
    ) -> Option<Offer> {
        if !self.can_be_offered(player) {
            return None;
        }
        let offer = match what {
            OfferKind::Hero => self.hero_offer(player, rng),
            OfferKind::Mercenaries => self.mercenary_offer(player, round, rng),
            OfferKind::Item => self.item_offer(player, rng),
        }?;
        self.player_component_mut::<Offers>(player)?
            .0
            .push(offer.clone());
        Some(offer)
    }

    pub fn accept_offer(
        &mut self,
        player: PlayerId,
        index: usize,
        name: Option<String>,
        at: Option<Position>,
    ) -> Result<Vec<Event>, OfferError> {
        let offer = self
            .player_component::<Offers>(player)
            .and_then(|o| o.0.get(index).cloned())
            .ok_or(OfferError::NoOffer)?;
        if self
            .player(player)
            .map_or(HalfInt::ZERO, |p| p.treasury().gold)
            < offer.price()
        {
            return Err(OfferError::NoGold);
        }
        let comes_to_a_circle = matches!(
            offer,
            Offer::Hero { .. } | Offer::Summoned { .. } | Offer::Mercenaries { .. }
        );
        let at = match offer {
            Offer::Summoned {
                at: Some(chosen), ..
            } => Some(chosen),
            _ => at,
        };
        if comes_to_a_circle
            && self.has_several_circles(player)
            && !at.is_some_and(|a| self.summon_circles(player).contains(&a))
        {
            return Err(OfferError::Circle);
        }
        let taken = offer.clone();
        let events = match offer {
            Offer::Hero { .. } | Offer::Summoned { .. } => {
                let (kind, price) = match offer {
                    Offer::Hero { kind, price } => (kind, price),
                    Offer::Summoned { kind, .. } => (kind, 0),
                    _ => return Err(OfferError::NoOffer),
                };
                let hero = self
                    .units()
                    .hero_for(player, kind)
                    .filter(|&h| self.units().hero_state(h) == Some(crate::hero::HeroState::Free))
                    .ok_or(OfferError::Hero(crate::hero::HeroError::NotAvailable))?;
                if let Some(name) = name.filter(|n| !n.trim().is_empty()) {
                    if let Ok(mut h) = self.ecs.get::<&mut crate::hero::Hero>(hero) {
                        h.name = name;
                    }
                }
                let unit = if price == 0 {
                    self.arrive_at(player, kind, at)
                } else {
                    self.hire_hero_at(player, kind, at)
                }
                .map_err(OfferError::Hero)?;
                vec![Event::HeroJoined { player, unit, kind }]
            }
            Offer::Mercenaries {
                unit,
                count,
                level,
                price,
            } => {
                let at = at
                    .filter(|a| self.summon_circles(player).contains(a))
                    .or_else(|| self.summon_point(player))
                    .ok_or(OfferError::NoRoom)?;
                let id = self
                    .content
                    .rules
                    .units
                    .try_get(unit)
                    .map(|d| UnitId::new(d.num))
                    .ok_or(OfferError::NoOffer)?;
                let xp = self
                    .content
                    .rules
                    .units
                    .get(id)
                    .level_path
                    .map(|p| self.content.rules.level_paths.get(p))
                    .and_then(|path| {
                        path.levels
                            .get(usize::from(level))
                            .or_else(|| path.levels.last())
                    })
                    .map_or(0, |l| l.xp);
                let units: Vec<_> = (0..count)
                    .map(|_| {
                        let e = self.spawn_unit(player, at, id);
                        self.put(e, Experience(xp));
                        e
                    })
                    .collect();
                if let Some(t) = self.treasury_mut(player) {
                    t.gold -= price;
                }
                vec![Event::MercenariesHired { player, units }]
            }
            Offer::Item { item, price } | Offer::Resale { item, price, .. } => {
                if let Some(t) = self.treasury_mut(player) {
                    t.gold -= price;
                }
                let shown = item.clone();
                let placed: Placed = match self.offered_item(player, &item) {
                    Some(entity) => self.place_item(player, entity),
                    None => self.give_item(player, item),
                };
                vec![Event::ItemMade {
                    player,
                    item: shown,
                    placed,
                }]
            }
        };
        if let Some(o) = self.player_component_mut::<Offers>(player) {
            if let Some(at) = o.0.iter().position(|x| *x == taken) {
                o.0.remove(at);
            }
        }
        Ok(events)
    }

    pub fn reject_offer(
        &mut self,
        player: PlayerId,
        index: usize,
    ) -> Result<Vec<Event>, OfferError> {
        let offer = self
            .player_component_mut::<Offers>(player)
            .filter(|o| index < o.0.len())
            .map(|o| o.0.remove(index))
            .ok_or(OfferError::NoOffer)?;
        self.release_offer(player, &offer);
        Ok(match offer {
            Offer::Resale {
                item, price, rest, ..
            } => self.offer_resale(item, price, player, rest),
            _ => Vec::new(),
        })
    }

    pub fn sell_item(
        &mut self,
        player: PlayerId,
        from: crate::item::armory::Spot,
    ) -> Result<Vec<Event>, crate::item::armory::ItemError> {
        let item = self.take_item_to_sell(player, from)?;
        let price = item.anvil_mana(&self.content.rules);
        if let Some(treasury) = self.treasury_mut(player) {
            treasury.gold += price;
        }
        let shown = item.clone();
        let plane_of = |w: &World, p: PlayerId| w.summon_point(p).map(|at| at.plane);
        let mine = plane_of(self, player);
        let ids: Vec<PlayerId> = crate::player::ids(&self.ecs);
        let start = ids.iter().position(|&p| p == player).unwrap_or(0);
        let others: Vec<PlayerId> = (1..ids.len())
            .map(|n| ids[(start + n) % ids.len()])
            .filter(|&p| self.can_be_offered(p))
            .collect();
        let (same, other): (Vec<_>, Vec<_>) = others
            .into_iter()
            .partition(|&p| mine.is_some() && plane_of(self, p) == mine);
        let queue: Vec<PlayerId> = same.into_iter().chain(other).collect();
        let mut events = vec![Event::ItemSold {
            player,
            item: shown,
            gold: price,
        }];
        events.extend(self.offer_resale(item, price, player, queue));
        Ok(events)
    }

    fn offer_resale(
        &mut self,
        item: Item,
        price: i32,
        seller: PlayerId,
        mut queue: Vec<PlayerId>,
    ) -> Vec<Event> {
        while !queue.is_empty() {
            let buyer = queue.remove(0);
            if !self.can_be_offered(buyer)
                || self
                    .player(buyer)
                    .map_or(HalfInt::ZERO, |p| p.treasury().gold)
                    < price
            {
                continue;
            }
            self.spawn_item(item.clone(), crate::item::entity::HeldBy::Offered(buyer));
            let offer = Offer::Resale {
                item,
                price,
                seller,
                rest: queue,
            };
            if let Some(o) = self.player_component_mut::<Offers>(buyer) {
                o.0.push(offer.clone());
            }
            return vec![Event::OfferMade {
                player: buyer,
                offer,
            }];
        }
        Vec::new()
    }
}
