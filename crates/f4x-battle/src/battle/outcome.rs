//! What a finished battle hands back to the game (task 939): who won, and for each unit that was
//! copied from the world what became of it. The world writes this and nothing else back; it reads
//! no [`Battle`] for it.
//!
//! Tests: `tests/it/c11_end.rs` (the outcome of battles played to the end); `f4x-core`'s
//! `c9_battle.rs`, on what the world holds after.

use f4x_def::half_int::HalfInt;
use f4x_def::id::PlayerId;
use f4x_def::map::Position;
use f4x_def::rules::global_effect::GlobalEffect;
use f4x_def::rules::{Rules, UnitKind};

use super::spoils::Spoils;
use super::{Battle, ItemCharge};
use crate::side::Side;
use crate::unit::{Fate, Resurrection, Status};

/// Whether the winner takes a dead unit as an undead one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    /// It does not.
    No,
    /// Drained to death: it joins the winner as an undead unit.
    Undead,
    /// Turned into a zombie by the winner's Zombie Mastery.
    Zombie,
}

/// What became of one unit copied from the world.
#[derive(Debug, Clone)]
pub struct UnitOutcome {
    /// Which unit of the world it was: the index in [`Battle`]'s `BattleUnit::source`.
    pub source: usize,
    pub side: Side,
    pub status: Status,
    pub fate: Fate,
    /// The hit points it has lost (the damage it keeps).
    pub lost: i32,
    pub regenerates: bool,
    /// A slain unit that regenerates and comes back because its side won.
    pub revived: bool,
    pub settler: bool,
    pub hero: bool,
    /// For a dead unit: whether the winner takes it as an undead one.
    pub raised: Raised,
    /// A spell of the battle brought it back from the dead (Raise or Animate Dead): its wounds
    /// and lasting spells are gone, and an animated unit is undead.
    pub resurrected: Option<Resurrection>,
    /// Chaos Channels mutated it in the battle.
    pub mutation: Option<f4x_def::rules::mutation::Mutation>,
    /// The lasting spells on its overland unit that a Dispel in the battle took off.
    pub dispelled: Vec<(f4x_def::rules::SpellId, PlayerId)>,
    /// Where a hero taken off the field by Recall Hero goes, if the spell named a place.
    pub recalled_to: Option<Position>,
    /// It fled and did not slip away (a fled unit that did costs nothing).
    pub fled: bool,
    /// A fled unit that was asleep, confused or in an unbroken web: it is always lost.
    pub held: bool,
    /// The charges its items' spells have left.
    pub item_charges: Vec<ItemCharge>,
    /// It has Life Steal or Create Undead.
    pub creates_undead: bool,
}

/// A finished battle.
#[derive(Debug, Clone)]
pub struct BattleOutcome {
    pub attacker: PlayerId,
    pub defender: PlayerId,
    pub winner: Option<Side>,
    /// The overland square it was fought on.
    pub site: Option<Position>,
    /// The damage the attackers inside the city did to it.
    pub city_damage: u32,
    /// The experience and fame of the win.
    pub spoils: Spoils,
    /// What each side's wizard has left in the reserve.
    pub mana: [Option<HalfInt>; 2],
    /// The units copied from the world, in the order of the battle.
    pub units: Vec<UnitOutcome>,
}

impl BattleOutcome {
    pub fn player_of(&self, side: Side) -> PlayerId {
        match side {
            Side::Attacker => self.attacker,
            Side::Defender => self.defender,
        }
    }

    pub fn winner_player(&self) -> Option<PlayerId> {
        self.winner.map(|s| self.player_of(s))
    }

    /// The outcome of the unit that came from `source`.
    pub fn unit(&self, source: usize) -> Option<&UnitOutcome> {
        self.units.iter().find(|u| u.source == source)
    }
}

impl Battle {
    /// What the battle leaves behind, worked out from the units as they stand.
    pub fn outcome(&self, rules: &Rules) -> BattleOutcome {
        let mastery = self.winner.is_some_and(|w| {
            self.wizards[w.index()]
                .globals
                .iter()
                .any(|&s| GlobalEffect::ZombieMastery.is_in(rules.spells.get(s)))
        });
        let own_raised = self.raised_by_necromancy(rules);
        let units = self
            .units
            .iter()
            .filter_map(|u| {
                let source = u.source?;
                let kind = u.unit_id.map(|id| rules.units.get(id).kind);
                let raised = if own_raised.contains(&u.id)
                    && !self.is_raised_by(u, kind, mastery, rules)
                {
                    Raised::Undead
                } else if u.status != Status::Dead || !self.is_raised_by(u, kind, mastery, rules) {
                    Raised::No
                } else if self.is_zombified(u, kind, mastery, rules) {
                    Raised::Zombie
                } else {
                    Raised::Undead
                };
                let held = u.is_held(rules);
                let special = u.special_attacks();
                Some(UnitOutcome {
                    source,
                    side: u.side,
                    // A unit that retreated is back after its side's victory and lost with its defeat.
                    status: match u.status {
                        Status::Retreated if self.winner == Some(u.side) => Status::Active,
                        Status::Retreated => Status::Dead,
                        other => other,
                    },
                    fate: u.fate(),
                    // Mystic Surge leaves what is left of its unit one hit point.
                    lost: if u.surged && u.status != Status::Dead {
                        (u.max_hit_points() - 1).max(0)
                    } else {
                        u.lost()
                    },
                    regenerates: self.regenerates_at_end(u),
                    revived: self.revived(u),
                    settler: u.is_settler(),
                    hero: kind == Some(UnitKind::Hero),
                    raised,
                    resurrected: u.resurrected,
                    mutation: u.mutation,
                    dispelled: u.dispelled.clone(),
                    recalled_to: u.recalled_to,
                    fled: u.status == Status::Fled && !u.slipped,
                    held,
                    item_charges: u.casting.item_charges.clone(),
                    creates_undead: Some(u.side) == self.winner
                        && (special.life_steal || special.create_undead),
                })
            })
            .collect();
        BattleOutcome {
            attacker: self.attacker,
            defender: self.defender,
            winner: self.winner,
            site: self.site,
            city_damage: self.city_damage,
            spoils: self.spoils(rules),
            mana: [
                self.casters[0].as_ref().map(|c| c.mana),
                self.casters[1].as_ref().map(|c| c.mana),
            ],
            units,
        }
    }
}
