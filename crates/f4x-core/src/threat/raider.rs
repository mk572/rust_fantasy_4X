//! Raiding parties (`Make_Raiders`, `AIDATA.c`). Unlike the original, the garrison is not drained.

use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::{Stat, UnitId};
use crate::unit::{Experience, Unit, Unpaid};
use crate::world::rng::GameRng;
use crate::world::{Event, World};

struct Source {
    city: hecs::Entity,
    owner: PlayerId,
    pos: Position,
    troops: Vec<UnitId>,
    ai_fortress: bool,
}

pub(super) fn raider_level(threat: &f4x_def::rules::ThreatRules, round: u32) -> usize {
    threat
        .raider_level_from
        .iter()
        .filter(|&&t| round >= t)
        .count()
}

impl World {
    pub(super) fn make_raiders(&mut self, rng: &mut GameRng) -> Vec<Event> {
        let round = self.turn_progress();
        let d = u32::from(self.difficulty());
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
        let options = self.option_rules();
        self.threat.raider_clock = options.raider_clock_from;
        if round < clocks.raider_first_turn {
            return Vec::new();
        }
        if self.sea_raid_comes(rng) {
            if let Some(events) = self.make_sea_raid(rng) {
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
        let revolt = self.settings.rules.revolting_raiders;
        let revolt = revolt.then_some(threat.revolting_raiders);
        if revolt.is_none()
            && pos.plane == crate::map::Plane::Myrror
            && round < threat.myrror_raider_until
        {
            count /= threat.myrror_raider_divisor.max(1);
        }
        count += options.raiders_more + revolt.map_or(0, |r| r.more);
        let ramp = revolt.map_or(threat.clocks.raider_ramp_turns, |r| r.ramp_turns);
        if ramp > 0 && round < ramp {
            count = count * round / ramp;
        }
        let count = count.max(1) as usize;
        let troops = source.troops.clone();
        let xp_level = raider_level(threat, round);
        if let Some(r) = revolt {
            self.threat.raider_clock = r.clock_from;
        }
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

    fn is_raider_owner(&self, owner: PlayerId) -> bool {
        self.race_of_player(owner).is_some()
    }

    pub(crate) fn level_xp(&self, unit: hecs::Entity, level: usize) -> Option<u32> {
        let path = self.units().unit_level_path(unit)?;
        path.levels
            .get(level.min(path.levels.len().checked_sub(1)?))
            .map(|l| l.xp)
    }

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
            let on_land = |p: Position| Self::same_land(&lands, pos, p);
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
