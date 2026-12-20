//! Offers each turn: a wandering merchant's magic item, a company of mercenaries and
//! a hero for hire, as `Determine_Offer` (`NEXTTURN.c`) and `Generate_Mercenaries`
//! (`CITYCALC.c`) make them. At the turn change every wizard with a fortress rolls the three
//! offers; what is offered waits in [`Offers`] until the wizard accepts or rejects it
//! (the client's pop-ups show it, the computer wizards answer through `f4x-ai`). An offer
//! not answered by the next turn change lapses.
//!
//! The chances, the prices and the AI's answers are plain functions, so they are tested without
//! a game. Where this differs from the original: `docs/divergences.md`, section 11.
//!
//! Tests: `tests/it/c9_player.rs` (what is offered, hired and turned down); what the computer accepts in `f4x-ai` `offer.rs`.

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

// The first turns of the offers, the most a chance can be and the computer wizards' bonus are
// `offer` of `rules.ron`.

/// What is offered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Offer {
    /// The wizard's hero of type `kind` asks to be hired.
    Hero { kind: usize, price: i32 },
    /// A company of `count` units of `unit`, each of `level` (0-based experience level), for
    /// `price` in all.
    Mercenaries {
        unit: UnitId,
        count: u32,
        level: u8,
        price: i32,
    },
    /// Summon Hero or Summon Champion found the hero `kind` for the human wizard: it asks to be
    /// accepted (`Hire_Hero_Popup` of type 1, or 3 for a `champion`), at no cost. The spell is
    /// spent whatever the answer; a refused hero stays free.
    Summoned {
        kind: usize,
        champion: bool,
        /// The summoning circle the hero comes to, when the wizard chose among several.
        #[serde(default)]
        at: Option<Position>,
    },
    /// A merchant sells a magic item.
    Item { item: Item, price: i32 },
    /// A wizard's item is sold at half its value: it is offered to the other wizards
    /// in turn, `rest` still to be asked after this one.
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

/// The three kinds of offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferKind {
    Hero,
    Mercenaries,
    Item,
}

/// Why an offer could not be taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferError {
    /// There is no such offer (it lapsed, or was answered).
    NoOffer,
    NoGold,
    /// The summoning circle's square is too full for the mercenaries.
    NoRoom,
    /// The wizard has several summoning circles and the one the hero or mercenaries come to is not
    /// given, or is none of theirs.
    Circle,
    Hero(HeroError),
}

impl OfferError {
    /// The key of its sentence in `content/text`.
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

/// The chance in percent of an offer: `base + fame / per` (`chance` of `rules.ron`), changed by the
/// wizard's `percent` (200 for a Famous wizard, 100 normally; `OfferChancePercent`), at most
/// `max_chance`.
pub fn offer_chance(rules: &OfferRules, chance: OfferChance, fame: i32, percent: i32) -> i32 {
    let max = chance.max.unwrap_or(rules.max_chance);
    let chance = (chance.base + fame / chance.fame_per.max(1)) * percent / 100;
    chance.min(max)
}

/// The merchant's chance.
pub fn item_chance(rules: &OfferRules, fame: i32, percent: i32) -> i32 {
    offer_chance(rules, rules.item_chance, fame, percent)
}

/// The mercenaries' chance; the computer wizards get `ai_bonus` more.
pub fn mercenary_chance(rules: &OfferRules, fame: i32, percent: i32, computer: bool) -> i32 {
    offer_chance(rules, rules.mercenary_chance, fame, percent)
        + if computer { rules.ai_bonus } else { 0 }
}

/// The hero's chance: the computer wizards get ten more, and the chance is divided by
/// `(heroes + 1) / 2 + 1`, so it falls the more heroes the wizard already has.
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

/// How many of `steps` (rising) a roll reaches: 0 below the first.
fn steps_reached(steps: &[i32], roll: i32) -> u32 {
    steps.iter().filter(|&&s| roll >= s).count() as u32
}

/// The level of a mercenary company from a `Random(100)` roll with the fame added: level 1, one
/// more for each of `mercenary_level_from` the sum reaches (61 and 91: level 2 and 3).
pub fn mercenary_level(rules: &OfferRules, roll: i32, fame: i32) -> u8 {
    (1 + steps_reached(&rules.mercenary_level_from, roll + fame)) as u8
}

/// The size of a company from a `Random(100)` roll with the fame added: one unit, one more for each
/// of `mercenary_count_from` the sum reaches.
pub fn mercenary_count(rules: &OfferRules, roll: i32, fame: i32) -> u32 {
    1 + steps_reached(&rules.mercenary_count_from, roll + fame)
}

/// What the company costs in all: `mercenary_price_percent` of a unit's cost, plus
/// `mercenary_level_percent` for each level, a unit (150 and 50: `cost * (3 + level) / 2`), times
/// the wizard's `percent` (50 for a Charismatic wizard, 100 normally; `HireCostPercent`).
pub fn mercenary_price(rules: &OfferRules, cost: u32, level: u8, count: u32, percent: i32) -> i32 {
    let share = rules.mercenary_price_percent + rules.mercenary_level_percent * i32::from(level);
    let price = (cost as i32 * share / 100) * count as i32;
    price * percent / 100
}

/// What the merchant asks: the item's value times the merchant's markup (`item_price_markup` of
/// `rules.ron`), times the wizard's `percent` (`HireCostPercent`).
pub fn item_price(rules: &OfferRules, cost: u32, percent: i32) -> i32 {
    let price = cost as i32 * rules.item_price_markup as i32;
    price * percent / 100
}

/// The computer wizard hires a hero whose price is at most nine tenths of its gold
/// (`AI_Accept_Hero`: the original's comment says so, its arithmetic allows a price a ninth over
/// the gold).
pub fn ai_accepts_hero(price: i32, gold: HalfInt) -> bool {
    i64::from(price) * 200 <= i64::from(gold.raw()) * 90
}

/// The computer wizard buys the merchant's item when it has a hero to carry it and the price is
/// at most half its gold (the original's merchant calls on the human only; computer wizards meet
/// him too here, `divergences.md` section 11).
pub fn ai_accepts_item(price: i32, gold: HalfInt, heroes: usize) -> bool {
    heroes > 0 && HalfInt::from_int(price) * 2 <= gold
}

/// The computer wizard hires mercenaries from its `ai_first_turn` if the price is at most half its gold.
pub fn ai_accepts_mercenaries(rules: &OfferRules, turn: u32, price: i32, gold: HalfInt) -> bool {
    turn >= rules.ai_first_turn && HalfInt::from_int(price) * 2 <= gold
}

/// Which units a company can be drawn from: ordinary race units, not settlers (but for the ones no city builds, Warlord's
/// Refugees, which come only this way) or boats and not
/// the Draconian engineers (Draconians fly and need no roads), and only of the races that live
/// on a plane the wizard has a city or unit on (`Generate_Mercenaries`).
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
    /// What a wizard has been offered this turn and not answered.
    pub fn offers(&self, player: PlayerId) -> Vec<Offer> {
        self.player_component::<Offers>(player)
            .map_or_else(Vec::new, |o| o.0.clone())
    }

    /// The planes on which the wizard has a city or a unit: `(Arcanus, Myrror)`.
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

    /// Roll the offers of a wizard for the turn that begins (`Determine_Offer`). Offers not
    /// answered last turn lapse first.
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
                // A summoned hero waits for its answer however long it takes.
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
        for offer in self.offers_for(id, round, rng) {
            if let Some(o) = self.player_component_mut::<Offers>(id) {
                o.0.push(offer.clone());
            }
            events.push(Event::OfferMade { player: id, offer });
        }
        events
    }

    /// An offer that was not taken is withdrawn: its item is gone from the game and a prefab one
    /// can be offered again.
    fn release_offer(&mut self, player: PlayerId, offer: &Offer) {
        match offer {
            Offer::Item { item, .. } => {
                if let Some(entity) = self.offered_item(player, item) {
                    self.despawn_item(entity);
                }
                self.release_prefab(item);
            }
            // A resold item that nobody takes is gone; its prefab stays taken.
            Offer::Resale { item, .. } => {
                if let Some(entity) = self.offered_item(player, item) {
                    self.despawn_item(entity);
                }
            }
            _ => {}
        }
    }

    /// A prefab item that was not bought can be offered again.
    fn release_prefab(&mut self, item: &Item) {
        if let Some(id) = &item.prefab {
            self.prefab_taken.retain(|t| t != id);
        }
    }

    /// The item entity of an offer to `player` (offers carry the item's description; the entity
    /// is held as `Offered`).
    fn offered_item(&self, player: PlayerId, item: &Item) -> Option<hecs::Entity> {
        let items = self.items();
        items
            .offered_entities(player)
            .into_iter()
            .find(|&e| items.item(e).as_ref() == Some(item))
    }

    /// One wizard's offers this turn: item, mercenaries, hero.
    fn offers_for(&mut self, player: PlayerId, round: u32, rng: &mut GameRng) -> Vec<Offer> {
        let mut offers = Vec::new();
        self.grow_waiting_heroes(player, round, rng);
        if !self.can_be_offered(player) {
            return offers;
        }
        let percent = self.wizard(player).map_or(100, |m| {
            m.stat(&self.content.rules, Stat::OfferChancePercent, 100)
        });
        let fame = self.fame(player);
        let computer = self.human() != Some(player);
        let mercenary_percent = self.mercenary_percent(player, percent);

        // Without heroes and items only the mercenaries call.
        let heroes_on = self.settings.world.heroes_enabled;
        if heroes_on
            && rng.roll(100) as i32 <= item_chance(&self.content.rules.config.offer, fame, percent)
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
        {
            offers.extend(self.mercenary_offer(player, round, rng));
        }
        let heroes = self.units().hero_units(player).len();
        if heroes_on && self.hero_calls(fame, percent, computer, heroes, rng) {
            offers.extend(self.hero_offer(player, rng));
        }
        offers
    }

    /// Wizards with a standing fortress are offered things, and so are the neutral players of
    /// the races (they have a seat); banished and defeated wizards and the monsters are not.
    fn can_be_offered(&self, player: PlayerId) -> bool {
        if self.player(player).is_some_and(|p| p.is_defeated()) {
            return false;
        }
        match self.wizard(player) {
            Some(w) => !w.is_banished() && w.summon_point().is_some(),
            None => self.race_of_player(player).is_some() && self.seat_of(player).is_some(),
        }
    }

    /// `percent` of the mercenaries' chance, with what the wizard's retorts add for them alone.
    fn mercenary_percent(&self, player: PlayerId, percent: i32) -> i32 {
        self.wizard(player).map_or(percent, |w| {
            w.retorts()
                .iter()
                .filter_map(|&r| self.content.rules.retorts.try_get(r))
                .filter_map(|d| d.mercenary_percent)
                .fold(percent, |all, p| all * p as i32 / 100)
        })
    }

    /// Whether a hero calls this turn (`hero_one_in`, or else the chance by fame).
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

    /// The percent of the price of a hire or a purchase the wizard pays (`HireCostPercent`).
    fn hire_percent(&self, player: PlayerId) -> i32 {
        self.wizard(player).map_or(100, |m| {
            m.stat(&self.content.rules, Stat::HireCostPercent, 100)
        })
    }

    /// The merchant's item, if the wizard can pay for it (`Make_Item`). An item the wizard cannot pay for is not offered and a prefab one is given back.
    fn item_offer(&mut self, player: PlayerId, rng: &mut GameRng) -> Option<Offer> {
        let item = make_item(
            rng,
            &self.content.rules,
            Grade::Any,
            0,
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

    /// A hero for hire, if there is somebody to offer.
    fn hero_offer(&mut self, player: PlayerId, rng: &mut GameRng) -> Option<Offer> {
        let kind = self.pick_hero(player, false, Class::Any, rng)?;
        let price = self.units().hero_hire_price(player, kind)?;
        Some(Offer::Hero { kind, price })
    }

    /// `Generate_Mercenaries`: a company, if the turn is late enough, there is something to
    /// offer, it fits the summoning circle's square and the wizard can pay.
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
        let price = mercenary_price(offer, cost, level, count, percent);
        // What a Benefactor's mercenaries have more than they are paid for.
        let more = self
            .wizard(player)
            .map_or(0, |m| m.stat(&self.content.rules, Stat::OfferLevels, 0));
        let level = level.saturating_add(u8::try_from(more).unwrap_or(0));
        self.summon_point(player)?;
        (HalfInt::from_int(price) <= gold).then_some(Offer::Mercenaries {
            unit: id,
            count,
            level,
            price,
        })
    }

    /// Make the wizard an offer of this kind now, whatever the chance (the console's `offer`):
    /// the same offer the turn change would make, put on the list. `None` when there is nothing
    /// to offer (no free slot, too early for mercenaries, not enough gold).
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

    /// Take the offer: pay, and the hero joins, the company arrives or the item goes to the
    /// armory. `name` renames a hero before it joins.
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
        // Heroes and mercenaries come to a circle: one of several is asked for.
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
                // Another wizard may have hired the hero meanwhile.
                let hero = self
                    .units()
                    .hero_entity(kind)
                    .filter(|&h| self.units().hero_state(h) == Some(crate::hero::HeroState::Free))
                    .ok_or(OfferError::Hero(crate::hero::HeroError::NotAvailable))?;
                if let Some(name) = name.filter(|n| !n.trim().is_empty()) {
                    if let Ok(mut h) = self.ecs.get::<&mut crate::hero::Hero>(hero) {
                        h.name = name;
                    }
                }
                // A prisoner freed in a lair costs nothing.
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
                        // A path with fewer levels gives its highest.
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
        // A hero's offers (this one too) were taken off when it was hired.
        if let Some(o) = self.player_component_mut::<Offers>(player) {
            if let Some(at) = o.0.iter().position(|x| *x == taken) {
                o.0.remove(at);
            }
        }
        Ok(events)
    }

    /// Turn the offer down. A resold item goes on to the next wizard in the cycle.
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

    /// Sell the item in a vault slot or on the award list: the seller is paid half its
    /// value in gold at once, and the item is offered at that price to the other wizards, those
    /// whose fortress is on the seller's plane first, each group starting after the seller in the
    /// order of the players. The first to take it pays; if nobody does, the item is gone.
    pub fn sell_item(
        &mut self,
        player: PlayerId,
        from: crate::item::armory::Spot,
    ) -> Result<Vec<Event>, crate::item::armory::ItemError> {
        let item = self.take_item_to_sell(player, from)?;
        let price = item.anvil_mana(&self.content.rules.config.item);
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

    /// Offer a resold item to the next wizard of `queue` who can pay for it; with nobody left it
    /// is gone.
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
