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

/// A wizard's sheet as the Mirror shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mirror {
    pub name: String,
    pub portrait: u8,
    pub banner: u8,
    pub books: BTreeMap<Realm, u8>,
    pub retorts: BTreeSet<Retort>,
    pub fame: i32,
    pub personality: Personality,
    pub objective: Option<Objective>,
    /// Its gold and mana.
    pub treasury: Treasury,
    /// The kinds of its heroes.
    pub heroes: Vec<UnitId>,
    /// The treaty it has with the viewer (none with itself).
    pub treaty: Treaty,
}

/// A kind of goods a trade list holds (gold is an amount, not a list).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoodsKind {
    Spell,
    Item,
    Unit,
    Hero,
}

impl PlayerView<'_> {
    /// Whether the player knows `other`: itself, or a player it has met.
    pub fn knows(&self, other: PlayerId) -> bool {
        other == self.me || self.world.have_met(self.me, other)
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
    pub fn mirror(&self, other: PlayerId) -> Option<Mirror> {
        if !self.knows(other) {
            return None;
        }
        let wizard = self.world.wizard(other)?;
        let player = self.world.player(other)?;
        Some(Mirror {
            name: player.name(),
            portrait: player.portrait(),
            banner: player.banner(),
            books: wizard.books(),
            retorts: wizard.retorts(),
            fame: self.world.fame(other),
            personality: wizard.personality(),
            objective: wizard.objective(),
            treasury: player.treasury(),
            heroes: self.world.wizard_heroes(other),
            treaty: if other == self.me {
                Treaty::None
            } else {
                self.world.treaty(self.me, other)
            },
        })
    }

    /// The treaty between two known players: the Diplomat list shows a contact's treaties with
    /// the other contacts.
    pub fn treaty_between(&self, a: PlayerId, b: PlayerId) -> Option<Treaty> {
        (self.knows(a) && self.knows(b)).then(|| self.world.treaty(a, b))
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
            GoodsKind::Unit => units
                .player_units(owner)
                .into_iter()
                .map(|u| units.serial_of(u))
                .filter(|&s| trade::giveable_unit(w, owner, s).is_some())
                .map(Goods::unit)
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
