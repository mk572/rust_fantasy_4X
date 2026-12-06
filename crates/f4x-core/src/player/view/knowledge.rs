//! What a player knows of the others: what the client's screens show the human, the Astrologer,
//! History, the Mirror, the Diplomat list and the Trade lists (`docs/player-knowledge.md`). The
//! computer player and the client read it here alike, so neither knows more than the other.
//!
//! Tests: in tests/it/c9_knowledge.rs.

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

/// What another's world map would show the viewer ([`PlayerView::map_news`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MapNews {
    /// The squares the other has explored.
    pub squares: usize,
    /// Those of them the viewer has not.
    pub new: usize,
}

/// A known wizard's sheet as the Mirror shows it ([`PlayerView::mirror`]): each method reads one
/// line of it.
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

    /// Its books of one realm.
    pub fn books_in(&self, realm: Realm) -> i32 {
        self.wizard().map_or(0, |w| w.books_in(realm))
    }

    pub fn retorts(&self) -> BTreeSet<Retort> {
        self.wizard().map_or_else(BTreeSet::new, |w| w.retorts())
    }

    /// A figure its retorts set (`wizard/retort.rs`), from `base`.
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

    /// Its gold and mana.
    pub fn treasury(&self) -> Treasury {
        self.world
            .player(self.of)
            .map_or_else(Treasury::default, |p| p.treasury())
    }

    /// The kinds of its heroes.
    pub fn heroes(&self) -> Vec<UnitId> {
        self.world.wizard_heroes(self.of)
    }

    /// The treaty it has with the viewer (none with itself).
    pub fn treaty(&self) -> Treaty {
        if self.of == self.viewer {
            Treaty::None
        } else {
            self.world.treaty(self.viewer, self.of)
        }
    }
}

/// A kind of goods a trade list holds (gold is an amount, not a list).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoodsKind {
    Spell,
    Item,
    Unit,
    Hero,
}

impl<'a> PlayerView<'a> {
    /// Whether the player knows `other`: itself, or a player it has met.
    pub fn knows(&self, other: PlayerId) -> bool {
        other == self.me || self.world.have_met(self.me, other)
    }

    /// Whether the player is told of this event of a step: its refusals and battles' blow by
    /// blow, the founding of a city that is not its own and the like stay hidden. The client shows
    /// the human these events and the AI's `notice` takes only these (task 951).
    pub fn told(&self, event: &Event) -> bool {
        match event {
            Event::Rejected(_) | Event::Battle(_) | Event::BattleStarted { .. } => false,
            Event::CityFounded { city, .. } => {
                self.world.economy().city_owner(*city) == Some(self.me)
            }
            // What goes on in the affairs of a player never met is not news.
            _ => self
                .own_affairs_of(event)
                .is_none_or(|p| p == self.me || self.world.have_met(self.me, p)),
        }
    }

    /// The player whose own affairs the event is about (a city's production or growth, its army's
    /// upkeep, its heroes, its fortress), if it is one of those; None for everything that can
    /// reach someone else (a spell on you, a battle, a capture, the world's events).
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

    /// The wizards still in the game that the player knows, itself among them, in the order of
    /// their numbers.
    pub fn wizards_known(&self) -> Vec<PlayerId> {
        let mut out = self.world.living_wizards();
        out.sort();
        out.retain(|&p| self.knows(p));
        out
    }

    /// Whether `player` is a wizard (not the player of a race or the monsters): the Diplomat list
    /// shows the wizards apart from the races.
    pub fn is_wizard(&self, player: PlayerId) -> bool {
        self.world.is_wizard(player)
    }

    /// The players met that take part in diplomacy and are not dormant, in the order of their
    /// numbers: the rows of the Diplomat list.
    pub fn contacts(&self) -> Vec<PlayerId> {
        self.world
            .player_ids()
            .into_iter()
            .filter(|&p| p != self.me && self.knows(p))
            .filter(|&p| self.world.takes_part_in_diplomacy(p) && !self.world.is_dormant(p))
            .collect()
    }

    /// The contacts the player can still deal with: none that is out of diplomacy
    /// (`World::out_of_diplomacy`, a defeated wizard). A computer player weighs only these.
    pub fn partners(&self) -> Vec<PlayerId> {
        self.contacts()
            .into_iter()
            .filter(|&p| !self.world.out_of_diplomacy(p))
            .collect()
    }

    /// How strong a known player was as the round began (`world/tally.rs`): what the Astrologer
    /// shows.
    pub fn strength_of(&self, other: PlayerId) -> Option<Strength> {
        self.knows(other)
            .then(|| self.world.tally().strength(other))
    }

    /// The Astrologer's scores of the known wizards, and the power the History draws of each.
    pub fn astrology(&self) -> Vec<(PlayerId, Astrology, u8)> {
        let mut table = self.world.astrology_table();
        table.retain(|(p, ..)| self.knows(*p));
        table
    }

    /// The power of a known player over the turns, the oldest first: its line on the History.
    pub fn power_history(&self, other: PlayerId) -> Option<Vec<u8>> {
        if !self.knows(other) {
            return None;
        }
        self.world.player(other).map(|p| p.history())
    }

    /// The sheet of a known wizard, as the Mirror shows it.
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

    /// The global enchantments a known wizard keeps: each is announced when it is cast, and the
    /// whole world lives under it.
    pub fn globals_of(&self, other: PlayerId) -> Vec<crate::rules::SpellId> {
        if !self.knows(other) {
            return Vec::new();
        }
        self.world
            .wizard(other)
            .map_or_else(Vec::new, |w| w.global())
    }

    /// How many cities of `other` the player has found (its own, for itself): what it could count
    /// on its map.
    pub fn cities_found_of(&self, other: PlayerId) -> usize {
        if other == self.me {
            return self.world.city_count(self.me);
        }
        self.known_cities()
            .into_iter()
            .filter(|&(_, owner, _)| owner == other)
            .count()
    }

    /// Whether `other` is out of the game (the Diplomat list greys it): defeat is announced.
    pub fn is_defeated_player(&self, other: PlayerId) -> bool {
        self.world.player(other).is_some_and(|p| p.is_defeated())
    }

    /// Whether a known wizard has been banished (it is announced).
    pub fn is_banished(&self, other: PlayerId) -> bool {
        self.knows(other) && self.world.wizard(other).is_some_and(|w| w.is_banished())
    }

    /// The treaty between two known players: the Diplomat list shows a contact's treaties with
    /// the other contacts.
    pub fn treaty_between(&self, a: PlayerId, b: PlayerId) -> Option<Treaty> {
        (self.knows(a) && self.knows(b)).then(|| self.world.treaty(a, b))
    }

    /// How many squares the viewer has explored (its own map).
    pub fn explored_squares(&self) -> usize {
        self.world.explored_squares(self.me)
    }

    /// What a known player's world map would show the viewer in a swap: how many squares it holds
    /// and how many of them the viewer has not explored. The Diplomacy screen shows both by the
    /// swap of maps (the user, 5 December 2026, task 906). Nothing for itself or a stranger.
    pub fn map_news(&self, other: PlayerId) -> Option<MapNews> {
        (other != self.me && self.knows(other)).then(|| MapNews {
            squares: self.world.explored_squares(other),
            new: self.world.map_news(other, self.me),
        })
    }

    /// What `goods` are worth in gold to a known `holder` (`trade::worth`): the worth the Trade
    /// screen shows by each thing. Nothing for a player the viewer does not know.
    pub fn worth(&self, holder: PlayerId, goods: Goods) -> i32 {
        if self.knows(holder) {
            trade::worth(self.world, holder, goods)
        } else {
            0
        }
    }

    /// What a spell is worth to a known `holder` (`trade::spell_worth`).
    pub fn spell_worth(&self, holder: PlayerId, spell: crate::rules::SpellId) -> i32 {
        if self.knows(holder) {
            trade::spell_worth(self.world, holder, spell)
        } else {
            0
        }
    }

    /// Whether known `owner` could hand `goods` to known `to` now (`trade::can_hand_over`): what
    /// the Trade screen offers.
    pub fn can_hand_over(&self, owner: PlayerId, to: PlayerId, goods: Goods) -> bool {
        self.knows(owner) && self.knows(to) && trade::can_hand_over(self.world, owner, to, goods)
    }

    /// The unit with this creation number if known `owner` may give it (`trade::giveable_unit`).
    pub fn giveable_unit(
        &self,
        owner: PlayerId,
        serial: crate::world::serial::Serial,
    ) -> Option<hecs::Entity> {
        self.knows(owner)
            .then(|| trade::giveable_unit(self.world, owner, serial))
            .flatten()
    }

    /// The viewer's own units of `lot` it may give, the one that goes when it picks none first
    /// (`trade::lot_units`): what it chooses from when it hands the lot over.
    pub fn my_lot_units(&self, lot: trade::UnitLot) -> Vec<hecs::Entity> {
        trade::lot_units(self.world, self.me, lot)
    }

    /// The lot (kind and level) of one of the viewer's units.
    pub fn lot_of(&self, unit: hecs::Entity) -> Option<trade::UnitLot> {
        (self.world.units().unit_owner(unit) == Some(self.me))
            .then(|| trade::UnitLot::of(self.world, unit))
            .flatten()
    }

    /// The hero with this creation number if known `owner` may give it (`trade::giveable_hero`).
    pub fn giveable_hero(
        &self,
        owner: PlayerId,
        serial: crate::world::serial::Serial,
    ) -> Option<hecs::Entity> {
        self.knows(owner)
            .then(|| trade::giveable_hero(self.world, owner, serial))
            .flatten()
    }

    /// Whether a proposal between the viewer and another may be put now (`World::check_proposal`):
    /// the entries the diplomacy screen greys out.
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

    /// Since which round two known players have been at war (a declaration is announced).
    pub fn war_age(&self, a: PlayerId, b: PlayerId) -> Option<u32> {
        if self.knows(a) && self.knows(b) {
            self.world.war_age(a, b)
        } else {
            None
        }
    }

    /// The race of a race player (the Diplomat list names it); none for a wizard.
    pub fn race_of_player(&self, player: PlayerId) -> Option<f4x_def::rules::RaceId> {
        self.world.race_of_player(player)
    }

    /// What `owner` could hand to `to` of one kind, each with its worth to `to` (the core's
    /// `trade::worth`): the list the Trade screen shows to give from (`owner` the viewer) or to ask
    /// from (`to` the viewer). Spells are those `owner` knows and `to` lacks and its books allow.
    /// Empty unless both are known and one of them is the viewer.
    pub fn trade_goods(&self, owner: PlayerId, to: PlayerId, kind: GoodsKind) -> Vec<(Goods, i32)> {
        if !(self.knows(owner) && self.knows(to)) || (owner != self.me && to != self.me) {
            return Vec::new();
        }
        let w = self.world;
        let units = w.units();
        let goods: Vec<Goods> = match kind {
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
            // Each kind and level once, never where the units stand (task 910).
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
