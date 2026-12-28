//! Monsters leaving their lairs (`Make_Monsters`, `AIDATA.c`).

use crate::feature::def::FeatureKind;
use crate::feature::entity::{LairInfo, Placement};
use crate::feature::lair::{candidates, create, Lair};
use crate::map::Position;
use crate::player::MONSTERS;
use crate::rules::{Realm, UnitId};
use crate::unit::Unit;
use crate::world::rng::{GameRng, Rng};
use crate::world::{Event, World};
use f4x_def::half_int::HalfInt;
use rand::SeedableRng;
use rand_pcg::Pcg64Mcg;

/// Who sends the monsters out.
#[derive(Clone, Copy)]
enum Party {
    OfLair { ai_land: bool },
    OfNode(f4x_def::rules::defs::NodeParty),
}

impl World {
    fn guard_realm_of(&self, guards: &[(UnitId, u32)]) -> Option<Realm> {
        let rules = &self.content.rules;
        rules.units.try_get(guards.first()?.0)?.realm
    }

    pub fn wild_of(&self, player: crate::player::PlayerId) -> Option<f4x_def::rules::Wild> {
        self.wizard(player)?
            .global()
            .into_iter()
            .find_map(|s| self.content.rules.spells.get(s).wild)
    }

    fn wild_monsters(&self) -> Option<f4x_def::rules::defs::MonstersGoneWild> {
        let on = self.settings.rules.monsters_gone_wild;
        on.then_some(self.content.rules.config.threat.monsters_gone_wild)
    }

    pub(crate) fn monster_first_turn(&self) -> u32 {
        if let Some(wild) = self.wild_monsters() {
            return wild.first_turn;
        }
        if let Some(turn) = self.content.rules.config.threat.clocks.monster_first_turn {
            return turn;
        }
        if self.difficulty()
            >= self
                .content
                .rules
                .config
                .threat
                .monster_setting_from_difficulty
        {
            u32::from(self.settings.world.monster_start_turn)
        } else {
            self.content.rules.config.threat.monster_first_turn
        }
    }

    fn monster_clock_step(&self, rng: &mut GameRng) -> u32 {
        let d = u32::from(self.difficulty());
        match self.content.rules.config.threat.clocks.monster_roll {
            Some((sides, offset)) => {
                (i64::from(rng.roll(sides.max(1))) + i64::from(offset) + i64::from(d)).max(0) as u32
            }
            None => rng.roll(d + 1),
        }
    }

    /// Each wizard's clock sends monsters out of the lairs around its own cities.
    fn monsters_of_each(
        &mut self,
        zones: &[LairInfo],
        each: f4x_def::rules::WizardClock,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        if round < self.monster_first_turn() {
            return Vec::new();
        }
        let lands = self.all_landmasses();
        let human = self.human();
        let Some(map) = self.map.clone() else {
            return Vec::new();
        };
        let mut events = Vec::new();
        for player in self.wizards() {
            if self.wild_of(player).is_some() {
                continue;
            }
            let cities = self.economy().cities_of(player);
            let times = if Some(player) == human {
                1
            } else {
                each.computer_times
            };
            let limit = each.limit * times / (cities.len() as u32 + each.cities_plus).max(1);
            let grown = self.monster_clock_step(rng);
            let clock = self.threat.monster_clocks.entry(player).or_default();
            *clock += grown;
            if *clock <= limit {
                continue;
            }
            *clock = 0;
            let near: Vec<&LairInfo> = zones
                .iter()
                .filter(|l| {
                    cities.iter().any(|&(_, c)| {
                        Self::same_land(&lands, l.pos, c)
                            && map.plane(c.plane).chebyshev((l.pos.x, l.pos.y), (c.x, c.y))
                                <= each.near
                    })
                })
                .collect();
            if near.len() < each.lairs_least || near.is_empty() {
                continue;
            }
            let lair = near[rng.roll(near.len() as u32) as usize - 1];
            if let Some(realm) = self.guard_realm_of(&lair.guards) {
                let party = Party::OfLair { ai_land: false };
                events.extend(self.send_monsters(lair.pos, lair.site, realm, round, party, rng));
            }
        }
        events
    }

    pub(super) fn make_monsters(&mut self, round: u32, rng: &mut GameRng) -> Vec<Event> {
        let d = u32::from(self.difficulty());
        let spared = self.content.rules.config.threat.spared_realms.clone();
        let zones: Vec<_> = self
            .economy()
            .lairs()
            .into_iter()
            .filter(|l| l.intact && !l.guards.is_empty())
            .filter(|l| {
                self.guard_realm_of(&l.guards)
                    .is_some_and(|r| !spared.contains(&r))
            })
            .collect();
        let clocks = self.content.rules.config.threat.clocks.clone();
        if let Some(each) = clocks.monster_clock_each {
            return self.monsters_of_each(&zones, each, round, rng);
        }
        if zones.is_empty() || zones.len() as u32 <= clocks.monster_lairs_over {
            return Vec::new();
        }
        let grown = self.monster_clock_step(rng);
        self.threat.monster_clock += grown;
        let threat = &self.content.rules.config.threat;
        let limit = match clocks.monster_limit_over_players {
            Some(n) => n / (self.wizards().len() as u32).max(1),
            None => threat
                .monster_clock_base
                .saturating_sub(threat.monster_clock_step * d),
        };
        if self.threat.monster_clock < limit {
            return Vec::new();
        }
        let keeps_count = clocks.clocks_keep_count || self.wild_monsters().is_some();
        if keeps_count && round < self.monster_first_turn() {
            return Vec::new();
        }
        self.threat.monster_clock = 0;
        if round < self.monster_first_turn() {
            return Vec::new();
        }
        let lands = self.all_landmasses();
        let cities: Vec<(crate::player::PlayerId, Position)> = self
            .economy()
            .cities()
            .into_iter()
            .filter(|(_, c, _)| !self.is_neutral_player(c.owner))
            .filter(|(_, c, _)| self.wild_of(c.owner).is_none())
            .map(|(_, c, p)| (c.owner, p))
            .collect();
        let near_players: Vec<_> = zones
            .into_iter()
            .filter(|l| {
                cities
                    .iter()
                    .any(|&(_, p)| Self::same_land(&lands, l.pos, p))
            })
            .collect();
        if near_players.is_empty() {
            return Vec::new();
        }
        let zone = near_players[rng.roll(near_players.len() as u32) as usize - 1].clone();
        let Some(realm) = self.guard_realm_of(&zone.guards) else {
            return Vec::new();
        };
        let human = self.human();
        let on_land = |p: Position| Self::same_land(&lands, zone.pos, p);
        let human_here = cities.iter().any(|&(o, p)| Some(o) == human && on_land(p));
        let ai_here = cities.iter().any(|&(o, p)| Some(o) != human && on_land(p));
        self.send_monsters(
            zone.pos,
            zone.site,
            realm,
            round,
            Party::OfLair {
                ai_land: ai_here && !human_here,
            },
            rng,
        )
    }

    /// Monsters of the realm come out beside a site.
    fn send_monsters(
        &mut self,
        pos: Position,
        site: f4x_def::map::FeatureId,
        realm: Realm,
        round: u32,
        party: Party,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let Some(exile_square) = self.adjacent_free_square(pos) else {
            return Vec::new();
        };
        let d = u32::from(self.difficulty());
        let clocks = self.content.rules.config.threat.clocks.clone();
        let threat = &self.content.rules.config.threat;
        // In hundredths.
        let turns = round as i32 * clocks.monster_budget_turn_percent.unwrap_or(100);
        let grown = |(level_plus, turn_plus, flat): (i32, i32, i32)| {
            (d as i32 + level_plus) * (turns + (d as i32 + turn_plus) * 100) + flat * 100
        };
        if let Party::OfNode(node) = party {
            let (part, whole) = (node.share.0, node.share.1.max(1));
            let budget = grown(node.budget) * part / whole / 100;
            let budget = budget.max(clocks.monster_budget_least);
            let cap = clocks.monster_cap;
            let cap = cap.map(|c| c.at(round, d + node.cap_rank_plus, 0) * part / whole);
            let list = self.monster_list(budget, cap, realm, rng);
            return self.monsters_appear(list, pos, exile_square, site);
        }
        let wild = self.wild_monsters();
        let mut budget = match clocks.monster_budget {
            Some(by_turn) => {
                let more = 100 + i32::from(self.settings.world.monster_strength_more_percent);
                let budget = i64::from(grown(by_turn)) * i64::from(more) / 10_000;
                (budget as i32).max(clocks.monster_budget_least)
            }
            None => {
                let turns = wild.map_or(threat.monster_budget_turns, |w| w.budget_turns);
                ((rng.roll(d + 1) + rng.roll(d + 1)) * round / turns.max(1)) as i32
            }
        };
        if let Some(percent) = self.option_rules().monster_budget_percent {
            budget = budget * i32::from(percent) / 100;
        }
        if let Some(wild) = wild {
            budget = budget * wild.budget_percent / 100;
        }
        if matches!(party, Party::OfLair { ai_land: true }) {
            let share = wild.map_or(threat.ai_land_budget_percent, |w| w.ai_land_budget_percent);
            budget = budget * share / 100;
        }
        let more = self.settings.world.monster_cap_more_percent;
        let cap = clocks.monster_cap.map(|c| c.at(round, d, more));
        let list = self.monster_list(budget, cap, realm, rng);
        self.monsters_appear(list, pos, exile_square, site)
    }

    fn monsters_appear(
        &mut self,
        list: Vec<UnitId>,
        pos: Position,
        exile_square: Position,
        site: f4x_def::map::FeatureId,
    ) -> Vec<Event> {
        if list.is_empty() {
            return Vec::new();
        }
        let guards = tally(&list);
        for &(kind, count) in &guards {
            for _ in 0..count {
                let raider = self.spawn_unit(MONSTERS, exile_square, kind);
                let sight = self.units().unit_sight(raider);
                self.explore(MONSTERS, exile_square, sight);
            }
        }
        vec![Event::MonstersRaided {
            pos,
            site,
            count: list.len() as u32,
        }]
    }

    /// The nodes a wizard friend of the wild does not hold stir.
    pub(super) fn node_raids(&mut self, round: u32, rng: &mut GameRng) -> Vec<Event> {
        if let Some(party) = self.content.rules.config.threat.clocks.node_party {
            return self.node_parties(party, round, rng);
        }
        let friends: Vec<_> = self
            .wizards()
            .into_iter()
            .filter_map(|p| Some((p, self.wild_of(p)?.node_raid_percent)))
            .collect();
        let Some(percent) = friends.iter().map(|f| f.1).max() else {
            return Vec::new();
        };
        let nodes: Vec<_> = self
            .economy()
            .nodes()
            .into_iter()
            .filter(|n| n.owner.is_none_or(|o| friends.iter().all(|&(p, _)| p != o)))
            .collect();
        let mut events = Vec::new();
        for node in nodes {
            if rng.roll(100) > percent {
                continue;
            }
            let Some(site) = self.economy().lair_at(node.pos).map(|l| l.site) else {
                continue;
            };
            let party = Party::OfLair { ai_land: false };
            events.extend(self.send_monsters(node.pos, site, node.realm, round, party, rng));
        }
        events
    }

    /// For each friend of the wild, the nodes it does not hold that lie near a city of another.
    fn node_parties(
        &mut self,
        party: f4x_def::rules::defs::NodeParty,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        for friend in self.wizards() {
            if self.wild_of(friend).is_none() {
                continue;
            }
            for node in self.economy().nodes() {
                if node.owner == Some(friend) || rng.roll(party.one_in.max(1)) != 1 {
                    continue;
                }
                let from = node.pos;
                let near = self.map.as_ref().is_some_and(|map| {
                    self.economy().cities().into_iter().any(|(_, c, at)| {
                        let far = map
                            .plane(at.plane)
                            .chebyshev((from.x, from.y), (at.x, at.y));
                        c.owner != friend && at.plane == from.plane && far <= party.city_within
                    })
                });
                let Some(site) = self.economy().lair_at(node.pos).map(|l| l.site) else {
                    continue;
                };
                if near {
                    let party = Party::OfNode(party);
                    events
                        .extend(self.send_monsters(node.pos, site, node.realm, round, party, rng));
                }
            }
        }
        events
    }

    fn monster_list(
        &mut self,
        budget: i32,
        cap: Option<i32>,
        realm: Realm,
        rng: &mut GameRng,
    ) -> Vec<UnitId> {
        let mut pool = candidates(&self.content, realm);
        pool.retain(|(_, cost)| cap.is_none_or(|most| *cost <= most));
        let mut left = budget.max(0);
        let mut list = Vec::new();
        if pool.is_empty() {
            return list;
        }
        let cheapest = self.content.rules.config.threat.cheapest_monster;
        let cheapest = self
            .wild_monsters()
            .map_or(cheapest, |w| w.cheapest_monster);
        for _ in 0..2000 {
            if left < cheapest || list.len() >= self.max_battle_side() {
                break;
            }
            let (id, cost) = &pool[rng.roll(pool.len() as u32) as usize - 1];
            if *cost <= left {
                left -= cost;
                list.push(*id);
            }
        }
        list
    }

    pub(crate) fn occupy_zone(
        &mut self,
        units: &[hecs::Entity],
        to: Position,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let Some(zone) = self.vacant_zone(to) else {
            return Vec::new();
        };
        let mut guards: Vec<UnitId> = Vec::new();
        for &u in units {
            if let Some(kind) = self.units().unit_kind_id(u) {
                guards.push(kind);
            }
        }
        if guards.is_empty() {
            return Vec::new();
        }
        let Some(site) = self.economy().lair_of(zone).map(|l| l.site) else {
            return Vec::new();
        };
        let Some(kind) = self.content.features.try_get(site).map(create::site_type) else {
            return Vec::new();
        };
        let at = self.economy().lair_of(zone).map_or(to, |l| l.pos);
        for &u in units {
            crate::unit::ledger::end_order(&self.ecs, u);
            self.put(u, at);
            self.put(u, crate::unit::Hiding);
        }
        let style = self.lair_style();
        let treasure = i32::from(self.settings.world.lair_treasure_percent);
        if let Ok(mut lair) = self.ecs.get::<&mut Lair>(zone) {
            lair.intact = true;
            let tallied = tally(&guards);
            let mut rng = Pcg64Mcg::seed_from_u64(rng.next_u64());
            create::restock(
                &mut rng,
                &self.content,
                style,
                &mut lair,
                &tallied,
                kind,
                to.plane,
                treasure,
            );
            lair.fought_by.clear();
            lair.look(&self.content, to, &tallied);
        }
        vec![Event::MonstersSettled {
            pos: to,
            site,
            count: guards.len() as u32,
        }]
    }

    pub fn vacant_zone(&self, at: Position) -> Option<hecs::Entity> {
        let economy = self.economy();
        let entity = economy.feature_entity_at(at)?;
        let lair = economy.lair_of(entity)?;
        let units = self.units().units_at(at);
        if units.iter().any(|&u| self.units().unit_is_hiding(u))
            || !units
                .iter()
                .all(|&u| self.units().unit_owner(u) == Some(MONSTERS))
        {
            return None;
        }
        match economy.feature_kind_at(at)? {
            FeatureKind::Encounter => lair.intact.then_some(entity),
            FeatureKind::Node => economy
                .node_at(at)
                .is_none_or(|n| n.owner.is_none())
                .then_some(entity),
            FeatureKind::Tower => economy.tower_owner(at).is_none().then_some(entity),
            _ => None,
        }
    }

    pub(crate) fn rampage_city(
        &mut self,
        city: hecs::Entity,
        city_damage: u32,
        monsters: &[hecs::Entity],
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let Some(owner) = self.economy().city_owner(city) else {
            return Vec::new();
        };
        let Some(pos) = self.ecs.get::<&Position>(city).ok().map(|p| *p) else {
            return Vec::new();
        };
        let name = self
            .ecs
            .get::<&crate::city::City>(city)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        let citizens = self.economy().citizens(city);
        let built: Vec<_> = self
            .ecs
            .get::<&crate::city::economy::Buildings>(city)
            .map(|b| b.0.clone())
            .unwrap_or_default();
        let city_rules = &self.content.rules.config.city;
        let toll = crate::city::conquest::fighting_toll(
            (city_rules.citizen_toll, city_rules.building_toll),
            citizens,
            city_damage + self.content.rules.config.threat.rampage_damage,
            &built,
            rng,
            |b| {
                crate::city::conquest::destroy_building(
                    &mut self.ecs,
                    self.map.as_ref(),
                    &self.content,
                    city,
                    b,
                )
                .is_ok()
            },
        );
        self.change_population(city, |p| p.figures -= toll.citizens_lost);
        let ruins = self.content.features.id_numbered(18 /* ruins */);
        let die = self.content.rules.config.threat.ruins_die;
        let ruined = rng.roll(die) == die
            && !self.economy().is_fortress_city(city)
            && self.settings.world.lairs_enabled;
        let (Some(feature), true) = (ruins, ruined) else {
            for &m in monsters {
                self.despawn_with_spells(m);
            }
            return vec![Event::CityRampaged {
                pos,
                name,
                owner,
                ruined: false,
            }];
        };
        let gold = self.economy().conquest_loot(city).max(HalfInt::ZERO);
        if let Some(t) = self.treasury_mut(owner) {
            t.gold = (t.gold - gold).max(HalfInt::ZERO);
        }
        let rules = &self.content.rules;
        let mut kinds: Vec<(UnitId, u32)> = Vec::new();
        for &m in monsters {
            if let Some(kind) = self.ecs.get::<&Unit>(m).ok().map(|u| u.0) {
                match kinds.iter_mut().find(|(id, _)| *id == kind) {
                    Some((_, n)) => *n += 1,
                    None => kinds.push((kind, 1)),
                }
            }
        }
        kinds.sort_by_key(|(id, _)| std::cmp::Reverse(rules.units.get(*id).cost));
        kinds.truncate(rules.config.threat.ruin_guard_kinds);
        for &m in monsters {
            self.despawn_with_spells(m);
        }
        let mut events = self.remove_city(city, rng);
        self.spawn_feature(Placement {
            at: pos,
            feature,
            node: None,
            lair: Some(Lair {
                intact: true,
                gold: gold.floor() as u32,
                mana: 0,
                items: Vec::new(),
                prisoner: false,
                special: 0,
                spell: 0,
                vial: false,
                fought_by: Vec::new(),
                apparent: None,
            }),
            guards: kinds,
        });
        events.push(Event::CityRampaged {
            pos,
            name,
            owner,
            ruined: true,
        });
        events
    }
}

fn tally(list: &[UnitId]) -> Vec<(UnitId, u32)> {
    let mut out: Vec<(UnitId, u32)> = Vec::new();
    for id in list {
        match out.iter_mut().find(|(k, _)| k == id) {
            Some((_, n)) => *n += 1,
            None => out.push((*id, 1)),
        }
    }
    out
}
