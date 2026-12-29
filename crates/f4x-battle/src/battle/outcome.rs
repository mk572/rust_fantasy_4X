//! What a finished battle hands back to the game.

use f4x_def::half_int::HalfInt;
use f4x_def::id::PlayerId;
use f4x_def::map::Position;
use f4x_def::rules::global_effect::GlobalEffect;
use f4x_def::rules::{Rules, UnitKind};

use super::spoils::Spoils;
use super::{Battle, ItemCharge};
use crate::side::Side;
use crate::unit::{Fate, Resurrection, Status};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    No,
    Undead,
    Zombie,
}

#[derive(Debug, Clone)]
pub struct UnitOutcome {
    pub source: usize,
    pub side: Side,
    pub status: Status,
    pub fate: Fate,
    pub lost: i32,
    pub regenerates: bool,
    pub revived: bool,
    pub settler: bool,
    pub hero: bool,
    pub raised: Raised,
    pub resurrected: Option<Resurrection>,
    pub mutation: Option<f4x_def::rules::mutation::Mutation>,
    pub keeps: Vec<crate::unit::Kept>,
    pub dispelled: Vec<(f4x_def::rules::SpellId, PlayerId)>,
    pub recalled_to: Option<Position>,
    pub fled: bool,
    pub held: bool,
    pub item_charges: Vec<ItemCharge>,
    pub creates_undead: bool,
    /// A spell of the battle made it Undead.
    pub made_undead: bool,
    pub pacted: bool,
    pub rusted: Option<f4x_def::rules::SpellId>,
    /// The curses the unit takes home.
    pub curses: Vec<crate::unit::LastingCurse>,
    /// A Stasis that never ends holds it.
    pub stasis_for_good: bool,
}

#[derive(Debug, Clone)]
pub struct BattleOutcome {
    pub attacker: PlayerId,
    pub defender: PlayerId,
    pub winner: Option<Side>,
    pub site: Option<Position>,
    pub city_damage: u32,
    pub spoils: Spoils,
    pub mana: [Option<HalfInt>; 2],
    pub casts: u32,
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

    pub fn unit(&self, source: usize) -> Option<&UnitOutcome> {
        self.units.iter().find(|u| u.source == source)
    }
}

impl Battle {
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
                    status: match u.status {
                        Status::Retreated if self.winner == Some(u.side) => Status::Active,
                        Status::Retreated => Status::Dead,
                        other => other,
                    },
                    fate: u.fate(),
                    lost: if u.mends {
                        0
                    } else if u.surged && u.status != Status::Dead {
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
                    keeps: u.takes_home(),
                    made_undead: u.made_undead,
                    pacted: u.pacted,
                    rusted: u.rusted,
                    curses: self.lasting_curses(u),
                    stasis_for_good: u.stasis_for_good,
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
            casts: self.casts,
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
