//! Raiders (`Make_Raiders`, `AIDATA.c`): a neutral city on a landmass with a player's city gets
//! a raiding party of its own kind of troops. Unlike the original, which takes the troops out
//! of the garrison, the troops are new and the city pays no upkeep for them. They belong to the
//! neutral player of the city's race, whose AI (`f4x_ai::AiController`) decides what they do: this is
//! the neutral players' advantage instead of a difficulty bonus.
//!
//! Tests: `tests/it/c9_threat.rs`.

use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::{Stat, UnitId};
use crate::unit::{Experience, Unit, Unpaid};
use crate::world::rng::GameRng;
use crate::world::{Event, World};

/// A neutral city that can raise a party: where it stands, who owns it and the kinds of troops
/// it has (one entry for each unit, so a common kind is drawn more often).
struct Source {
    city: hecs::Entity,
    owner: PlayerId,
    pos: Position,
    troops: Vec<UnitId>,
    ai_fortress: bool,
}

/// The level of raiders that come on turn `round`: one for each of `raider_level_from` reached.
pub(super) fn raider_level(threat: &f4x_def::rules::ThreatRules, round: u32) -> usize {
    threat
        .raider_level_from
        .iter()
        .filter(|&&t| round >= t)
        .count()
}

impl World {
    /// Run the raider clock and, when it runs out, raise a party in a random neutral city.
    pub(super) fn make_raiders(&mut self, round: u32, rng: &mut GameRng) -> Vec<Event> {
        let d = u32::from(self.difficulty());
        // A sea raid needs no city of its own, so with the setting on the clock always runs.
        if !self.settings.world.sea_raids
            && !self
                .economy()
                .cities()
                .iter()
                .any(|(_, c, _)| self.is_raider_owner(c.owner))
        {
            return Vec::new();
        }
        self.threat.raider_clock += rng.roll(d + 1);
        if self.threat.raider_clock < self.content.rules.config.threat.raider_limit {
            return Vec::new();
        }
        let clocks = &self.content.rules.config.threat.clocks;
        if clocks.clocks_keep_count && round < clocks.raider_first_turn {
            return Vec::new();
        }
        self.threat.raider_clock = 0;
        if round < clocks.raider_first_turn {
            return Vec::new();
        }
        if self.sea_raid_comes(rng) {
            if let Some(events) = self.make_sea_raid(round, rng) {
                return events;
            }
        }
        let sources = self.raider_sources();
        if sources.is_empty() {
            self.threat.monster_clock += self.content.rules.config.threat.no_raider_monster_clock;
            return Vec::new();
        }
        let source = &sources[rng.roll(sources.len() as u32) as usize - 1];
        let (city, owner, pos) = (source.city, source.owner, source.pos);
        let mut count =
            source.troops.len() as u32 * u32::from(self.settings.world.raider_percent) / 100;
        let threat = &self.content.rules.config.threat;
        if source.ai_fortress {
            let (part, whole) = threat.fortress_raiders;
            count = count * part / whole.max(1);
        }
        if pos.plane == crate::map::Plane::Myrror && round < threat.myrror_raider_until {
            count /= threat.myrror_raider_divisor.max(1);
        }
        let ramp = threat.clocks.raider_ramp_turns;
        if ramp > 0 && round < ramp {
            count = count * round / ramp;
        }
        let count = count.max(1) as usize;
        let troops = source.troops.clone();
        let xp_level = raider_level(threat, round);
        let mut made = 0;
        for _ in 0..count {
            let kind = troops[rng.roll(troops.len() as u32) as usize - 1];
            let unit = self.spawn_unit(owner, pos, kind);
            self.put(unit, Unpaid);
            if let Some(xp) = self.level_xp(unit, xp_level) {
                self.put(unit, Experience(xp));
            }
            made += 1;
        }
        vec![Event::RaidersRaised {
            city,
            owner,
            count: made,
        }]
    }

    /// Whether the player is a race's: the owner of the independent cities.
    fn is_raider_owner(&self, owner: PlayerId) -> bool {
        self.race_of_player(owner).is_some()
    }

    /// The experience that makes the unit reach `level` (0-based; the highest it has when it
    /// has fewer), if it has levels.
    pub(super) fn level_xp(&self, unit: hecs::Entity, level: usize) -> Option<u32> {
        let path = self.units().unit_level_path(unit)?;
        path.levels
            .get(level.min(path.levels.len().checked_sub(1)?))
            .map(|l| l.xp)
    }

    /// The neutral cities that may raise a party: a player's city stands on their landmass and
    /// they have troops of the kinds that raid.
    fn raider_sources(&self) -> Vec<Source> {
        let lands = self.all_landmasses();
        let mut cities: Vec<(hecs::Entity, PlayerId, Position)> = self
            .economy()
            .cities()
            .into_iter()
            .map(|(e, c, p)| (e, c.owner, p))
            .collect();
        cities.sort_by_key(|&(e, ..)| (self.units().serial_of(e), e.id()));
        let human = self.human();
        let mut out = Vec::new();
        for &(city, owner, pos) in &cities {
            if !self.is_raider_owner(owner) {
                continue;
            }
            let on_land = |p: Position| self.same_land(&lands, pos, p);
            if !cities
                .iter()
                .any(|&(_, o, p)| !self.is_neutral_player(o) && on_land(p))
            {
                continue;
            }
            let ai_fortress = cities.iter().any(|&(e, o, p)| {
                !self.is_neutral_player(o)
                    && Some(o) != human
                    && on_land(p)
                    && self.economy().is_fortress_city(e)
            });
            let present = self.units().units_at(pos);
            let troops: Vec<UnitId> = present
                .iter()
                .copied()
                .filter(|&u| self.units().unit_owner(u) == Some(owner) && self.raids(u))
                .filter_map(|u| self.ecs.get::<&Unit>(u).ok().map(|k| k.0))
                .collect();
            if troops.is_empty() {
                continue;
            }
            out.push(Source {
                city,
                owner,
                pos,
                troops,
                ai_fortress,
            });
        }
        out
    }

    /// Whether a unit is of a kind a party is made of: an ordinary fighter, neither a settler nor
    /// a ship.
    fn raids(&self, unit: hecs::Entity) -> bool {
        let units = self.units();
        units.unit_def(unit).is_some_and(|d| d.kind.is_normal())
            && !units.unit_is_settler(unit)
            && units.unit_stat(unit, Stat::Transport) == 0
            && units
                .unit_stat(unit, Stat::Melee)
                .max(units.unit_stat(unit, Stat::Ranged))
                > 0
    }
}
