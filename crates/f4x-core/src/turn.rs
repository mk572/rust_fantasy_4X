//! What the turn order does to the world; the order is `f4x-master`'s (`docs/turn-structure.md`).

use crate::city::economy::{Farmers, Population};
use crate::player::PlayerId;
use crate::world::rng::GameRng;
use crate::world::{Event, World};
use f4x_def::half_int::HalfInt;
use rand::Rng as _;
use rand::SeedableRng;

impl World {
    pub fn start_round(&mut self, round: u32, rng: &mut GameRng) -> Vec<Event> {
        self.round.set(round);
        self.diplomacy.age_wars(1);
        let mut events = vec![Event::TurnStarted { turn: round }];
        let progress = self.turn_progress(round);
        events.extend(self.process_events(progress, rng));
        events.extend(self.process_threats(progress, rng));
        self.reckon_tally(round);
        events.extend(self.check_final_war(round));
        events
    }

    /// Moves on the map from the events that last just now.
    fn event_moves(&self, unit: hecs::Entity) -> HalfInt {
        let creature = self
            .units()
            .unit_def(unit)
            .is_some_and(|d| d.kind == crate::rules::UnitKind::Summoned);
        let gifts = self
            .events
            .unit_gifts(&self.content.rules.config.events, creature);
        let moves = gifts
            .iter()
            .filter(|(stat, _)| *stat == crate::rules::Stat::Moves);
        HalfInt::from_int(moves.map(|&(_, more)| more).sum())
    }

    pub fn start_player_turn(
        &mut self,
        player: PlayerId,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        self.reopen_sales(player);
        let mut events = self.process_stasis(player, rng);
        if round > 1 {
            events.extend(self.run_growth(player, rng));
        }
        let stopper = self.time_stopper();
        let units = self.units().player_units(player);
        for unit in units {
            let moves = if self.unit_in_stasis(unit) || stopper.is_some_and(|s| s != player) {
                HalfInt::ZERO
            } else {
                self.units().unit_max_moves(unit) + self.event_moves(unit)
            };
            self.put(unit, crate::unit::MovesLeft(moves));
            if self.units().unit_standby(unit) == Some(crate::unit::Standby::Done) {
                self.strip::<crate::unit::Standby>(unit);
            }
        }
        events.extend(self.determine_offers(player, round, rng));
        events.extend(self.process_purify(player));
        self.unload_in_ports(player);
        events.extend(self.sail_marooned(player));
        self.end_hovering(&self.units().player_units(player));
        events.extend(self.drown_stranded(Some(player), rng));
        events.extend(self.process_road_work(player));
        self.warn_trespassers(player);
        events
    }

    /// The order lets what changes food and buildings act before they are counted.
    fn run_growth(&mut self, player: PlayerId, rng: &mut GameRng) -> Vec<Event> {
        if player == crate::player::MONSTERS {
            self.process_experience(player);
            self.heal_units(player, rng);
            return Vec::new();
        }
        // Wiki article on Time Stop.
        if self.time_stopper().is_some() {
            self.process_experience(player);
            self.heal_units(player, rng);
            return Vec::new();
        }
        let mut events = self.process_research(player, rng);
        events.extend(self.process_gaias_blessing(player, rng));
        events.extend(self.process_chaos_rifts(player, rng));
        events.extend(self.process_city_aftermath(player, rng));
        for city in self.player_cities(player) {
            events.extend(self.grow_city(city, rng));
        }
        self.process_experience(player);
        self.heal_units(player, rng);
        self.complete_changes(player);
        self.refit_garrisons(player, rng);
        self.rearm_units(player, rng);
        events
    }

    /// Orders walk first; production comes after, so a finished defender meets the rivals.
    pub fn end_player_turn(&mut self, player: PlayerId, rng: &mut GameRng) -> Vec<Event> {
        self.diplomacy.lapse_proposals();
        self.lapse_trespass(player);
        self.lapse_free_casts(player);
        let mut events = self.walk_orders(player, rng);
        self.close_raze_windows(player);
        if player == crate::player::MONSTERS {
            return events;
        }
        let stopper = self.time_stopper();
        if stopper.is_some_and(|keeper| keeper != player) {
            return events;
        }
        match self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .time_stop_growth
        {
            Some((a_turn, _)) if stopper == Some(player) => {
                self.extras.time_stop_upkeep += a_turn;
            }
            _ if stopper.is_none() => {
                self.extras.time_stop_upkeep = 0;
                self.extras.time_stop_casts = 0;
                self.extras.time_stop_turns = 0;
            }
            _ => {}
        }
        if stopper == Some(player) {
            self.extras.time_stop_turns += 1;
        }
        for city in self.player_cities(player) {
            if self.ecs.get::<&Population>(city).map_or(0, |p| p.figures) == 0 {
                continue;
            }
            let min = self.economy().city_min_farmers(city);
            let farmers = self.ecs.get::<&Farmers>(city).map_or(0, |f| f.0);
            if farmers < min {
                self.put(city, Farmers(min));
            }
        }
        if self.time_stopper() != Some(player) {
            events.extend(self.settle_treasury(player));
        }
        events.extend(self.process_magic(player, rng));
        if stopper.is_none() {
            self.net_gold_memo.set(crate::world::NetGoldMemo::Empty);
            *self.budget_parts.borrow_mut() = None;
            for city in self.player_cities(player) {
                let before = self.economy().city_production(city).item;
                let done = self.produce_city(city, rng);
                if before != self.economy().city_production(city).item
                    || done
                        .iter()
                        .any(|e| matches!(e, Event::ProductionCompleted { .. }))
                {
                    self.net_gold_memo.set(crate::world::NetGoldMemo::Empty);
                    self.mark_budget_dirty(player, city);
                }
                events.extend(done);
            }
            self.net_gold_memo.set(crate::world::NetGoldMemo::Off);
            *self.budget_parts.borrow_mut() = None;
        }
        events
    }

    pub(crate) fn player_cities(&self, player: PlayerId) -> Vec<hecs::Entity> {
        self.economy()
            .cities_of(player)
            .into_iter()
            .map(|(e, _)| e)
            .collect()
    }

    pub fn end_round(&mut self, rng: &mut GameRng) -> Vec<Event> {
        let mut events = Vec::new();
        self.occupancy = crate::unit::occupancy::Occupancy::build(&self.ecs);
        self.city_index = crate::city::index::CityIndex::build(&self.ecs);
        self.process_globals();
        events.extend(self.process_world_enchantments(rng));
        let mut cooling = rand_pcg::Pcg64Mcg::seed_from_u64(rng.next_u64() ^ 0xC001);
        self.cool_volcanoes(&mut cooling);
        self.fade_corruption(&mut cooling);
        events.extend(self.change_land(rng));
        self.climate_curses(self.round.get(), rng);
        self.record_history();
        self.process_diplomacy();
        events
    }

    fn produce_city(&mut self, city: hecs::Entity, rng: &mut GameRng) -> Vec<Event> {
        let mut events = Vec::new();
        if self.ecs.get::<&Population>(city).map_or(0, |p| p.figures) == 0 {
            return events;
        }
        events.extend(self.production_impossible(city));
        self.autobuild_refresh(city, rng);
        let Some(eco) = self.economy().city_economy(city) else {
            return events;
        };
        if self.economy().city_production(city).item
            == Some(crate::city::production::ProductionItem::Housing)
            && eco.figures >= eco.max_size
        {
            let mut p = self.economy().city_production(city);
            p.item = None;
            self.put(city, p);
            events.push(Event::ProductionCompleted {
                city,
                item: crate::city::production::ProductionItem::Housing,
            });
            return events;
        }
        if let Some(item) = self.production_blocked(city, eco.production) {
            events.push(Event::ProductionBlocked { city, item });
        } else if let Some(done) = self.apply_production(city, eco.production, rng) {
            events.push(Event::ProductionCompleted {
                city,
                item: done.item,
            });
            events.extend(
                done.dropped
                    .into_iter()
                    .map(|item| Event::QueueDropped { city, item }),
            );
        }
        events
    }

    fn grow_city(&mut self, city: hecs::Entity, rng: &mut GameRng) -> Vec<Event> {
        let mut events = Vec::new();
        let figures = self.ecs.get::<&Population>(city).map_or(0, |p| p.figures);
        if figures == 0 {
            match self.grow_outpost(city, rng) {
                crate::city::growth::OutpostTurn::BecameCity => {
                    events.push(Event::CityGrew { city, figures: 1 });
                }
                crate::city::growth::OutpostTurn::Lost => {
                    events.extend(self.remove_city(city, rng));
                }
                crate::city::growth::OutpostTurn::Stays => {}
            }
            return events;
        }
        let Some(eco) = self.economy().city_economy(city) else {
            return events;
        };
        let (before, mut after) = self.apply_growth(city, eco.growth_tens);
        if self
            .economy()
            .city_has_effect(city, crate::spell::city::CityEffect::Pestilence)
        {
            let die = self.content.rules.config.city.pestilence_die;
            let dead = (1..after).filter(|_| rng.roll(die) == 1).count() as u32;
            after -= dead;
            self.change_population(city, |p| p.figures = after);
        }
        if after > before {
            events.push(Event::CityGrew {
                city,
                figures: after,
            });
        } else if after < before {
            events.push(Event::CityShrank {
                city,
                figures: after,
            });
        }
        events
    }
}
