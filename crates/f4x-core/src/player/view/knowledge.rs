//! What a player knows of the others (`docs/game-flow.md` 15).

use std::collections::{BTreeMap, BTreeSet};

use super::PlayerView;
use crate::diplomacy::trade::{self, Goods};
use crate::diplomacy::Treaty;
use crate::player::{PlayerId, Treasury};
use crate::rules::{Realm, UnitId};
use crate::wizard::astrology::Astrology;
use crate::wizard::magic::Retort;
use crate::wizard::objective::{Objective, Personality};
use crate::world::tally::Strength;
use crate::world::Event;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapNews {
    pub squares: usize,
    pub new: usize,
}

#[derive(Clone, Copy)]
pub struct Mirror<'a> {
    world: &'a crate::world::World,
    viewer: PlayerId,
    of: PlayerId,
}

impl Mirror<'_> {
    fn wizard(&self) -> Option<crate::wizard::entity::Wizard<'_>> {
        self.world.wizard(self.of)
    }

    pub fn name(&self) -> String {
        self.world
            .player(self.of)
            .map_or_else(String::new, |p| p.name())
    }

    pub fn portrait(&self) -> u8 {
        self.world.player(self.of).map_or(0, |p| p.portrait())
    }

    pub fn banner(&self) -> u8 {
        self.world
            .player(self.of)
            .map_or(crate::player::NEUTRAL_BANNER, |p| p.banner())
    }

    pub fn books(&self) -> BTreeMap<Realm, u8> {
        self.wizard().map_or_else(BTreeMap::new, |w| w.books())
    }

    pub fn books_in(&self, realm: Realm) -> i32 {
        self.wizard().map_or(0, |w| w.books_in(realm))
    }

    pub fn retorts(&self) -> BTreeSet<Retort> {
        self.wizard().map_or_else(BTreeSet::new, |w| w.retorts())
    }

    pub fn retort_stat(&self, stat: crate::rules::Stat, base: i32) -> i32 {
        self.wizard()
            .map_or(base, |w| w.stat(&self.world.content().rules, stat, base))
    }

    pub fn fame(&self) -> i32 {
        self.world.fame(self.of)
    }

    pub fn personality(&self) -> Personality {
        self.wizard()
            .map_or_else(Default::default, |w| w.personality())
    }

    pub fn objective(&self) -> Option<Objective> {
        self.wizard().and_then(|w| w.objective())
    }

    pub fn treasury(&self) -> Treasury {
        self.world
            .player(self.of)
            .map_or_else(Treasury::default, |p| p.treasury())
    }

    pub fn heroes(&self) -> Vec<UnitId> {
        self.world.wizard_heroes(self.of)
    }

    pub fn treaty(&self) -> Treaty {
        if self.of == self.viewer {
            Treaty::None
        } else {
            self.world.treaty(self.viewer, self.of)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoodsKind {
    Spell,
    Item,
    Unit,
    Hero,
}

impl<'a> PlayerView<'a> {
    pub fn knows(&self, other: PlayerId) -> bool {
        other == self.me || self.world.have_met(self.me, other)
    }

    pub fn told(&self, event: &Event) -> bool {
        match event {
            Event::Rejected(_) | Event::Battle(_) | Event::BattleStarted { .. } => false,
            Event::RandomEvent(notice) => notice.reader.is_none_or(|p| p == self.me),
            Event::CityFounded { city, .. } => {
                self.world.economy().city_owner(*city) == Some(self.me)
            }
            _ => self
                .own_affairs_of(event)
                .is_none_or(|p| p == self.me || self.world.have_met(self.me, p)),
        }
    }

    fn own_affairs_of(&self, event: &Event) -> Option<PlayerId> {
        let city_owner = |city: &hecs::Entity| self.world.economy().city_owner(*city);
        match event {
            Event::ProductionCompleted { city, .. }
            | Event::ProductionBlocked { city, .. }
            | Event::ProductionImpossible { city, .. }
            | Event::QueueDropped { city, .. }
            | Event::ChaosRiftStrikes { city, .. }
            | Event::CityGrew { city, .. }
            | Event::CityShrank { city, .. }
            | Event::BuildingsCollapsed { city, .. }
            | Event::EarthquakeStruck { city, .. } => city_owner(city),
            Event::Shortage { player, .. }
            | Event::HeroLeft { player, .. }
            | Event::UnitLost { player, .. }
            | Event::UnitsDisbanded { player, .. }
            | Event::FortressPlaced { player, .. }
            | Event::FortressMoved { player, .. }
            | Event::SummoningCircleMoved { player, .. }
            | Event::ShipLanded { player, .. }
            | Event::ShipStranded { player, .. }
            | Event::PassengerLeft { player, .. }
            | Event::BoardingBlocked { player, .. }
            | Event::HelperOrderFailed { player, .. }
            | Event::OrderFailed { player, .. }
            | Event::OrderOver { player, .. }
            | Event::ItemMade { player, .. }
            | Event::ItemsAwarded { player, .. }
            | Event::HeroJoined { player, .. }
            | Event::HeroSummoned { player, .. }
            | Event::MercenariesHired { player, .. }
            | Event::ItemSold { player, .. }
            | Event::ItemScrapped { player, .. }
            | Event::OfferMade { player, .. }
            | Event::HeroSpellFailed { player, .. }
            | Event::SpellLearned { player, .. }
            | Event::EnchantmentLapsed { player, .. }
            | Event::UnitsDrowned { player, .. } => Some(*player),
            _ => None,
        }
    }

    pub fn wizards_known(&self) -> Vec<PlayerId> {
        let mut out = self.world.living_wizards();
        out.sort();
        out.retain(|&p| self.knows(p));
        out
    }

    pub fn is_wizard(&self, player: PlayerId) -> bool {
        self.world.is_wizard(player)
    }

    pub fn contacts(&self) -> Vec<PlayerId> {
        self.world
            .player_ids()
            .into_iter()
            .filter(|&p| p != self.me && self.knows(p))
            .filter(|&p| self.world.takes_part_in_diplomacy(p) && !self.world.is_dormant(p))
            .collect()
    }

    pub fn partners(&self) -> Vec<PlayerId> {
        self.contacts()
            .into_iter()
            .filter(|&p| !self.world.out_of_diplomacy(p))
            .collect()
    }

    pub fn strength_of(&self, other: PlayerId) -> Option<Strength> {
        self.knows(other)
            .then(|| self.world.tally().strength(other))
    }

    pub fn astrology(&self) -> Vec<(PlayerId, Astrology, u8)> {
        let mut table = self.world.astrology_table();
        table.retain(|(p, ..)| self.knows(*p));
        table
    }

    pub fn power_history(&self, other: PlayerId) -> Option<Vec<u8>> {
        if !self.knows(other) {
            return None;
        }
        self.world.player(other).map(|p| p.history())
    }

    pub fn mirror(&self, other: PlayerId) -> Option<Mirror<'a>> {
        if !self.knows(other) {
            return None;
        }
        self.world.wizard(other)?;
        Some(Mirror {
            world: self.world,
            viewer: self.me,
            of: other,
        })
    }

    pub fn globals_of(&self, other: PlayerId) -> Vec<crate::rules::SpellId> {
        if !self.knows(other) {
            return Vec::new();
        }
        self.world
            .wizard(other)
            .map_or_else(Vec::new, |w| w.global())
    }

    pub fn cities_found_of(&self, other: PlayerId) -> usize {
        if other == self.me {
            return self.world.city_count(self.me);
        }
        self.known_cities()
            .into_iter()
            .filter(|&(_, owner, _)| owner == other)
            .count()
    }

    pub fn is_banished(&self, other: PlayerId) -> bool {
        self.knows(other) && self.world.wizard(other).is_some_and(|w| w.is_banished())
    }

    pub fn treaty_between(&self, a: PlayerId, b: PlayerId) -> Option<Treaty> {
        (self.knows(a) && self.knows(b)).then(|| self.world.treaty(a, b))
    }

    pub fn explored_squares(&self) -> usize {
        self.world.explored_squares(self.me)
    }

    pub fn map_news(&self, other: PlayerId) -> Option<MapNews> {
        (other != self.me && self.knows(other)).then(|| MapNews {
            squares: self.world.explored_squares(other),
            new: self.world.map_news(other, self.me),
        })
    }

    pub fn worth(&self, holder: PlayerId, goods: Goods) -> i32 {
        if self.knows(holder) {
            trade::worth(self.world, holder, goods)
        } else {
            0
        }
    }

    pub fn spell_worth(&self, holder: PlayerId, spell: crate::rules::SpellId) -> i32 {
        if self.knows(holder) {
            trade::spell_worth(self.world, holder, spell)
        } else {
            0
        }
    }

    pub fn can_hand_over(&self, owner: PlayerId, to: PlayerId, goods: Goods) -> bool {
        self.knows(owner) && self.knows(to) && trade::can_hand_over(self.world, owner, to, goods)
    }

    pub fn giveable_unit(
        &self,
        owner: PlayerId,
        serial: crate::world::serial::Serial,
    ) -> Option<hecs::Entity> {
        self.knows(owner)
            .then(|| trade::giveable_unit(self.world, owner, serial))
            .flatten()
    }

    pub fn my_lot_units(&self, lot: trade::UnitLot) -> Vec<hecs::Entity> {
        trade::lot_units(self.world, self.me, lot)
    }

    pub fn lot_of(&self, unit: hecs::Entity) -> Option<trade::UnitLot> {
        (self.world.units().unit_owner(unit) == Some(self.me))
            .then(|| trade::UnitLot::of(self.world, unit))
            .flatten()
    }

    pub fn giveable_hero(
        &self,
        owner: PlayerId,
        serial: crate::world::serial::Serial,
    ) -> Option<hecs::Entity> {
        self.knows(owner)
            .then(|| trade::giveable_hero(self.world, owner, serial))
            .flatten()
    }

    pub fn proposal_allowed(
        &self,
        from: PlayerId,
        to: PlayerId,
        kind: crate::diplomacy::ProposalKind,
    ) -> Result<(), crate::diplomacy::DiplomacyError> {
        if from != self.me && to != self.me {
            return Err(crate::diplomacy::DiplomacyError::NotContacted);
        }
        self.world.check_proposal(from, to, kind)
    }

    pub fn war_age(&self, a: PlayerId, b: PlayerId) -> Option<u32> {
        if self.knows(a) && self.knows(b) {
            self.world.war_age(a, b)
        } else {
            None
        }
    }

    pub fn race_of_player(&self, player: PlayerId) -> Option<f4x_def::rules::RaceId> {
        self.world.race_of_player(player)
    }

    pub fn trade_goods(&self, owner: PlayerId, to: PlayerId, kind: GoodsKind) -> Vec<(Goods, i32)> {
        if !(self.knows(owner) && self.knows(to)) || (owner != self.me && to != self.me) {
            return Vec::new();
        }
        let w = self.world;
        let units = w.units();
        let goods: Vec<Goods> = match kind {
            GoodsKind::Spell if w.option_rules().no_spell_trade => Vec::new(),
            GoodsKind::Spell => match (w.wizard(owner), w.wizard(to)) {
                (Some(mine), Some(theirs)) => w
                    .content()
                    .rules
                    .spells
                    .iter()
                    .filter(|&(id, def)| {
                        mine.knows(id) && !theirs.knows(id) && theirs.books_allow(def)
                    })
                    .map(|(id, _)| Goods::spell(id))
                    .collect(),
                _ => Vec::new(),
            },
            GoodsKind::Item => w
                .items()
                .armory_items(owner)
                .into_iter()
                .map(|(entity, _)| Goods::item(units.serial_of(entity)))
                .collect(),
            GoodsKind::Unit => trade::giveable_lots(w, owner)
                .into_iter()
                .map(Goods::lot)
                .collect(),
            GoodsKind::Hero => units
                .hero_units(owner)
                .into_iter()
                .map(|h| units.serial_of(h))
                .filter(|&s| trade::giveable_hero(w, owner, s).is_some())
                .map(Goods::hero)
                .collect(),
        };
        goods
            .into_iter()
            .filter(|&g| trade::can_hand_over(w, owner, to, g))
            .map(|g| (g, trade::worth(w, to, g)))
            .collect()
    }
}
