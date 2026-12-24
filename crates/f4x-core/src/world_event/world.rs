//! Random events on the game: the draw each turn (`Determine_Event`) and the playing out of what
//! was drawn and of the events that last (`Event_Twiddle`). The state and the plain rules are in
//! `world_event/mod.rs`; `docs/game-flow.md` 13 has the whole model.
//!
//! The draw picks a kind and a victim and vetoes what cannot happen; what it arms is played out
//! at once, in the order of the table, together with the lasting events that were already going.
//!
//! Tests: `tests/it/c9_event.rs`.

use crate::city::conquest::city_size_class;
use crate::city::economy::Population;
use crate::city::production::{Production, ProductionItem};
use crate::item::make::{make_item, Grade};
use crate::map::{FeatureId, Position};
use crate::player::PlayerId;
use crate::world::rng::GameRng;
use f4x_def::half_int::HalfInt;

use crate::rules::UnitKind;
use crate::world::{Event, World};
use crate::world_event::{
    donation, fires, flat_end, pick_victim, pirates_take, victim_weights, world_end, EventKind,
    EventNotice, Voice,
};

use f4x_def::rules::event::EventRow;

/// A mineral square an event works on: the city whose area holds it, the square and the mineral.
#[derive(Debug, Clone, Copy)]
struct Deposit {
    city: hecs::Entity,
    at: Position,
    ore: FeatureId,
}

/// A square that could hold or lose a mineral: its city, the square and the minerals it could have, with weights.
type Candidate = (hecs::Entity, Position, Vec<(FeatureId, u32)>);

/// What a draw armed.
#[derive(Debug, Clone, Copy)]
struct Armed {
    kind: EventKind,
    victim: PlayerId,
    city: Option<hecs::Entity>,
    /// The neutral city of a marriage.
    other: Option<hecs::Entity>,
    deposit: Option<Deposit>,
    /// A lasting event starting this turn rather than going on.
    fresh: bool,
}

impl World {
    /// The turn's events: a draw, if random events are on, and the playing out.
    pub(crate) fn process_events(&mut self, round: u32, rng: &mut GameRng) -> Vec<Event> {
        let mut out = Vec::new();
        let armed = if self.settings.events.random_events {
            self.determine_event(round, rng)
        } else {
            None
        };
        self.twiddle_events(armed, rng, &mut out);
        out
    }

    /// Make an event happen to a wizard now (an override, for tests and the console). The vetoes
    /// apply, except the wait for the event's first turn. Returns what the player is told, or why the event
    /// cannot happen.
    pub fn cheat_event(
        &mut self,
        kind: EventKind,
        victim: PlayerId,
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, String> {
        // As late as can be, so that no event's first turn vetoes it.
        let armed = self.try_event(kind, victim, u32::MAX, rng);
        let Some(armed) = armed else {
            return Err(format!(
                "{} cannot happen to that wizard now",
                kind.id().replace('_', " ")
            ));
        };
        let mut out = Vec::new();
        self.play_event(armed, rng, &mut out);
        self.override_log.push(format!("event {}", kind.id()));
        Ok(out)
    }

    /// `Determine_Event`: whether an event is drawn this turn, and which.
    fn determine_event(&mut self, round: u32, rng: &mut GameRng) -> Option<Armed> {
        let pressure = self.events.pressure(
            round,
            self.settings.events.pressure_percent,
            self.settings.events.frequency,
            self.settings.events.start_turn,
        );
        let rules = self.content.rules.config.events.clone();
        if !fires(pressure, rng.roll(rules.pressure_die)) {
            return None;
        }
        for _ in 0..rules.draw_tries {
            let Some(kind) = draw_kind(&rules.table, rng) else {
                continue;
            };
            let Some(victim) = self.event_victim(kind.is_good(), rng) else {
                continue;
            };
            if let Some(armed) = self.try_event(kind, victim, round, rng) {
                self.events.drawn(round);
                return Some(armed);
            }
        }
        None
    }

    /// The vetoes of a draw: `None` when the event cannot happen to this wizard now.
    fn try_event(
        &mut self,
        kind: EventKind,
        victim: PlayerId,
        round: u32,
        rng: &mut GameRng,
    ) -> Option<Armed> {
        self.economy().fortress_city(victim)?;
        if self.events.is_ongoing(kind) {
            return None;
        }
        if kind.is_world() && self.events.world_event().is_some() {
            return None;
        }
        // A gift is an item.
        if kind == EventKind::Gift && !self.settings.world.heroes_enabled {
            return None;
        }
        if kind == EventKind::Piracy
            && self
                .player(victim)
                .map_or(HalfInt::ZERO, |p| p.treasury().gold)
                < self.content.rules.config.events.piracy_min_gold
        {
            return None;
        }
        let (mut city, mut other) = (None, None);
        if kind.needs_city() {
            city = Some(self.pick_random_city(victim, rng)?);
            if kind == EventKind::Marriage {
                other = Some(self.pick_neutral_city(rng)?);
            }
        }
        let table = &self.content.rules.config.events.table;
        if table.iter().any(|r| r.event == kind && round < r.from_turn) {
            return None;
        }
        if kind == EventKind::Rebellion && !self.can_rebel(victim, city?) {
            return None;
        }
        let deposit = match kind {
            EventKind::Depletion => Some(self.find_deposit(victim, false, rng)?),
            EventKind::NewMinerals => Some(self.find_deposit(victim, true, rng)?),
            _ => None,
        };
        if kind == EventKind::Disjunction
            && self
                .player_ids()
                .into_iter()
                .all(|id| self.wizard(id).is_none_or(|w| w.global().is_empty()))
        {
            return None;
        }
        // A plague and a population boom do not share a city.
        let other_kind = match kind {
            EventKind::Plague => Some(EventKind::PopulationBoom),
            EventKind::PopulationBoom => Some(EventKind::Plague),
            _ => None,
        };
        if let (Some(other_kind), Some(c)) = (other_kind, city) {
            if self.events.on_city(other_kind, self.units().serial_of(c)) {
                return None;
            }
        }
        Some(Armed {
            kind,
            victim,
            city,
            other,
            deposit,
            fresh: kind.lasts(),
        })
    }

    /// `Get_Event_Victim`: the wizard an event of this kind falls on, weighted by power.
    fn event_victim(&mut self, good: bool, rng: &mut GameRng) -> Option<PlayerId> {
        let wizards = self.living_wizards();
        let powers: Vec<i32> = wizards
            .iter()
            .map(|&w| {
                let a = self.astrology(w);
                a.power + a.research + a.strength
            })
            .collect();
        let weights = victim_weights(&self.content.rules.config.events, &powers, good);
        let total: i32 = weights.iter().sum();
        if total < 1 {
            return None;
        }
        pick_victim(&weights, rng.roll(total as u32) as i32).map(|i| wizards[i])
    }

    /// A random city of the wizard that has people in it.
    fn pick_random_city(&self, owner: PlayerId, rng: &mut GameRng) -> Option<hecs::Entity> {
        let cities: Vec<_> = self.cities_with_people(|o| o == owner);
        (!cities.is_empty()).then(|| cities[rng.roll(cities.len() as u32) as usize - 1])
    }

    fn pick_neutral_city(&self, rng: &mut GameRng) -> Option<hecs::Entity> {
        let cities: Vec<_> = self.cities_with_people(|o| self.is_neutral_player(o));
        (!cities.is_empty()).then(|| cities[rng.roll(cities.len() as u32) as usize - 1])
    }

    fn cities_with_people(&self, owned_by: impl Fn(PlayerId) -> bool) -> Vec<hecs::Entity> {
        let mut cities: Vec<_> = self
            .economy()
            .cities()
            .into_iter()
            .filter(|(e, c, _)| {
                owned_by(c.owner) && self.ecs.get::<&Population>(*e).is_ok_and(|p| p.figures > 0)
            })
            .map(|(e, ..)| e)
            .collect();
        self.units().sort_by_serial(&mut cities);
        cities
    }

    /// Whether a city can rise against its wizard: not the fortress city, no hero in it, and no
    /// more conjured creatures than normal units.
    fn can_rebel(&self, owner: PlayerId, city: hecs::Entity) -> bool {
        if self.economy().is_fortress_city(city) {
            return false;
        }
        let Some(pos) = self.city_position(city) else {
            return false;
        };
        let (mut normal, mut conjured) = (0, 0);
        for u in self.units().units_at(pos) {
            if self.units().unit_owner(u) != Some(owner) {
                continue;
            }
            match self.units().unit_def(u).map(|d| d.kind) {
                Some(UnitKind::Hero) => return false,
                Some(UnitKind::Normal) => normal += 1,
                _ => conjured += 1,
            }
        }
        if self.content.rules.config.events.rebellion_held_on_tie {
            conjured < normal
        } else {
            conjured <= normal
        }
    }

    /// A square in the area of one of the wizard's cities that holds a mineral (to deplete) or
    /// could (to find), and the mineral.
    fn find_deposit(&self, owner: PlayerId, new: bool, rng: &mut GameRng) -> Option<Deposit> {
        let map = self.map.as_ref()?;
        let rules = &self.content;
        let ores: Vec<_> = rules
            .rules
            .config
            .event_ores
            .iter()
            .filter_map(|&num| rules.features.id_numbered(num))
            .collect();
        let mut found: Vec<Candidate> = Vec::new();
        for city in self.cities_with_people(|o| o == owner) {
            let Some(at) = self.city_position(city) else {
                continue;
            };
            for (sq, _) in self.economy().city_area(at) {
                let grid = map.plane(sq.plane);
                let feature = grid
                    .mineral(sq.x as i32, sq.y as i32)
                    .or_else(|| self.economy().feature_id_at(sq));
                if new {
                    let Some(class) = self.economy().terrain_class_at(sq) else {
                        continue;
                    };
                    if feature.is_some() || class == crate::map::terrain::TerrainClass::Ocean {
                        continue;
                    }
                    let options: Vec<_> = rules
                        .features
                        .weighted(
                            crate::feature::def::FeatureKind::Mineral,
                            class,
                            sq.plane,
                            self.mineral_level(),
                        )
                        .into_iter()
                        .filter(|(f, _)| ores.contains(f))
                        .collect();
                    if !options.is_empty() {
                        found.push((city, sq, options));
                    }
                } else if let Some(f) = feature.filter(|f| ores.contains(f)) {
                    found.push((city, sq, vec![(f, 1)]));
                }
            }
        }
        if found.is_empty() {
            return None;
        }
        let (city, at, options) = found[rng.roll(found.len() as u32) as usize - 1].clone();
        let total: u32 = options.iter().map(|(_, w)| w).sum();
        let mut left = rng.roll(total);
        let ore = options
            .iter()
            .find(|(_, w)| {
                if left <= *w {
                    true
                } else {
                    left -= w;
                    false
                }
            })
            .map(|(f, _)| *f)?;
        Some(Deposit { city, at, ore })
    }

    /// `Event_Twiddle`: play out the event just drawn and move the lasting ones on.
    fn twiddle_events(&mut self, armed: Option<Armed>, rng: &mut GameRng, out: &mut Vec<Event>) {
        let mut plays: Vec<Armed> = Vec::new();
        for l in self.events.ongoing().copied().collect::<Vec<_>>() {
            if armed.is_some_and(|a| a.kind == l.kind) {
                continue;
            }
            let city = l.city.and_then(|s| self.units().entity_of_serial(s));
            plays.push(Armed {
                kind: l.kind,
                victim: l
                    .victim
                    .and_then(|e| crate::player::id_of(&self.ecs, e))
                    .unwrap_or(PlayerId(0)),
                city,
                other: None,
                deposit: None,
                fresh: false,
            });
        }
        plays.extend(armed);
        plays.sort_by_key(|a| a.kind);
        for play in plays {
            self.play_event(play, rng, out);
        }
    }

    fn play_event(&mut self, play: Armed, rng: &mut GameRng, out: &mut Vec<Event>) {
        let Armed {
            kind,
            victim,
            city,
            other,
            deposit,
            fresh,
        } = play;
        let mut notice = EventNotice::new(kind, Voice::Started);
        match kind {
            EventKind::GreatMeteor => {
                let Some(city) = city.filter(|&c| self.economy().city_owner(c) == Some(victim))
                else {
                    return;
                };
                let (units, buildings, people) = self.strike_city(city, rng, true);
                notice.lost_units = units;
                notice.lost_buildings = buildings;
                notice.lost_population = people;
            }
            EventKind::Gift => {
                let events = &self.content.rules.config.events;
                let grade = if events.gift_any_item {
                    Grade::Any
                } else {
                    Grade::Artifact
                };
                let item = make_item(
                    rng,
                    &self.content.rules,
                    grade,
                    events.gift_value,
                    &mut self.prefab_taken,
                );
                notice.item = Some(item.clone());
                self.give_item(victim, item);
            }
            EventKind::Disjunction => {
                self.end_all_globals();
                notice.voice = Voice::Happened;
            }
            EventKind::StrokeOfGenius => {
                self.stroke_of_genius();
                notice.voice = Voice::Happened;
            }
            EventKind::Marriage => {
                let (Some(neutral), Some(_)) = (other, city) else {
                    return;
                };
                self.marry(neutral, victim);
                notice.city = Some(neutral);
            }
            EventKind::Earthquake => {
                let Some(city) = city else {
                    return;
                };
                let (units, buildings, people) = self.strike_city(city, rng, false);
                if units + buildings + people == 0 {
                    return;
                }
                notice.lost_units = units;
                notice.lost_buildings = buildings;
                notice.lost_population = people;
            }
            EventKind::Piracy => {
                let gold = self
                    .player(victim)
                    .map_or(HalfInt::ZERO, |p| p.treasury().gold);
                let rules = self.content.rules.config.events.clone();
                let take = pirates_take(&rules, gold.floor(), rng.roll(rules.pirates_die))
                    .min(gold.floor());
                if let Some(t) = self.treasury_mut(victim) {
                    t.gold = (t.gold - take).max(HalfInt::ZERO);
                }
                notice.number = take;
            }
            EventKind::Plague => {
                let Some(city) = city else {
                    self.events.end(kind);
                    return;
                };
                if !self.play_plague(city, victim, fresh, rng, &mut notice) {
                    return;
                }
            }
            EventKind::Rebellion => {
                let Some(city) = city else {
                    return;
                };
                self.make_city_neutral(city, victim);
            }
            EventKind::Donation => {
                let rules = self.content.rules.config.events.clone();
                let gold = donation(
                    &rules,
                    rng.roll(rules.donation_die),
                    self.tally().round.max(1),
                );
                if let Some(t) = self.treasury_mut(victim) {
                    t.gold += gold;
                }
                notice.number = gold;
            }
            EventKind::Depletion | EventKind::NewMinerals => {
                let Some(d) = deposit else {
                    return;
                };
                let feature = (kind == EventKind::NewMinerals).then_some(d.ore);
                if let Some(map) = self.map.as_mut() {
                    map.plane_mut(d.at.plane)
                        .set_mineral(d.at.x, d.at.y, feature);
                }
                notice.ore = self
                    .content
                    .rules
                    .config
                    .event_ores
                    .contains(&d.ore.num())
                    .then_some(d.ore.num());
                notice.city = Some(d.city);
            }
            EventKind::PopulationBoom => {
                if !self.play_boom(city, victim, fresh, rng, &mut notice) {
                    return;
                }
            }
            _ => {
                if !self.play_world_event(kind, fresh, rng, &mut notice) {
                    return;
                }
            }
        }
        if (kind.is_world() || kind.is_for_all()) && notice.voice != Voice::Ended {
            notice.voice = Voice::Happened;
        }
        self.announce(notice, city, victim, out);
    }

    /// Fill in the notice's names and decide whether the player hears of it at all: a world event
    /// to everyone, one that fell on the human as it happened to them, one that fell on a
    /// wizard they have met as news, and the others not.
    fn announce(
        &mut self,
        mut notice: EventNotice,
        city: Option<hecs::Entity>,
        victim: PlayerId,
        out: &mut Vec<Event>,
    ) {
        let world = notice.kind.is_world() || notice.kind.is_for_all();
        let human = self.human();
        if !world {
            notice.player = Some(victim);
            notice.player_name = self.player(victim).map_or_else(String::new, |p| p.name());
            let heard = match human {
                Some(h) if h == victim => {
                    if notice.voice != Voice::Ended {
                        notice.voice = Voice::Started;
                    }
                    true
                }
                Some(h) => {
                    notice.voice = if notice.voice == Voice::Ended {
                        return;
                    } else {
                        Voice::Elsewhere
                    };
                    self.diplomacy.have_met(h, victim)
                }
                None => false,
            };
            if !heard {
                return;
            }
        } else if human.is_none() {
            return;
        }
        let city = notice.city.or(city);
        if let Some(c) = city {
            notice.city = Some(c);
            notice.city_name = self.city_name(c).unwrap_or_default();
            let people = self.ecs.get::<&Population>(c).map_or(0, |p| p.figures);
            notice.city_size = city_size_class(&self.content.rules, people);
        }
        out.push(Event::RandomEvent(notice));
    }

    /// Meteor and earthquake on a city: the units, buildings and citizens lost.
    fn strike_city(
        &mut self,
        city: hecs::Entity,
        rng: &mut GameRng,
        meteor: bool,
    ) -> (u32, u32, u32) {
        if meteor {
            return self.call_the_void(city, rng);
        }
        // The earthquake kills no citizens (`Apply_Damage_To_City(city, 0, 15)`).
        match self.earthquake(city, rng) {
            Ok(Event::EarthquakeStruck {
                units_lost,
                buildings_lost,
                ..
            }) => (units_lost, buildings_lost, 0),
            // The event is picked from the cities of a player: a shake that finds no city is a
            // bug, and changes nothing.
            Ok(_) | Err(crate::spell::wizard::ShakeError::NotACity) => (0, 0, 0),
        }
    }

    /// Every wizard's research is done, to be learned on their turn; the Spell of Mastery only
    /// comes nearer.
    fn stroke_of_genius(&mut self) {
        let points = self.content.rules.config.events.stroke_mastery_research;
        for wizard in self.living_wizards() {
            let Some(spell) = self.wizard(wizard).and_then(|w| w.researching()) else {
                continue;
            };
            let mastery = self
                .content
                .rules
                .spells
                .get(spell)
                .has_hook(crate::spell::special::SPELL_OF_MASTERY);
            if let Some(mut w) = self.wizard_mut(wizard) {
                w.add_research(if mastery { points } else { i32::MAX });
            }
        }
    }

    /// A neutral city and the units in it go to the wizard, who sets it to Trade Goods and sees
    /// the land round it.
    fn marry(&mut self, city: hecs::Entity, to: PlayerId) {
        let Some(pos) = self.city_position(city) else {
            return;
        };
        let from = self.economy().city_owner(city);
        for u in self.units().units_at(pos) {
            if self.units().unit_owner(u) == from {
                self.set_owner(u, to);
            }
        }
        self.set_owner(city, to);
        if let Some(from) = from {
            self.city_lost_relations(from);
        }
        self.put(
            city,
            Production {
                item: Some(ProductionItem::TradeGoods),
                progress: HalfInt::ZERO,
            },
        );
        self.explore(to, pos, crate::map::fog::sight_for(3));
    }

    /// The plague on a city for a turn. False when the plague is over and nobody is told (it
    /// ended with a city that is gone).
    fn play_plague(
        &mut self,
        city: hecs::Entity,
        victim: PlayerId,
        fresh: bool,
        rng: &mut GameRng,
        notice: &mut EventNotice,
    ) -> bool {
        let kind = EventKind::Plague;
        let rules = self.content.rules.config.events.clone();
        let figures = self.ecs.get::<&Population>(city).map_or(0, |p| p.figures);
        if rng.roll(rules.plague_die) < figures && figures > rules.plague_least {
            self.set_figures(city, figures - 1);
        }
        if fresh {
            let serial = self.units().serial_of(city);
            self.events
                .start(kind, self.player_entity(victim), Some(serial));
            return true;
        }
        let turns = self.events.get(kind).map_or(0, |l| l.turns);
        let mut over = flat_end(&rules, rng.roll(rules.end_die), turns);
        self.events.age(kind);
        if self.ecs.get::<&Population>(city).map_or(0, |p| p.figures) < rules.plague_least {
            over = true;
            self.set_figures(city, rules.plague_least);
        }
        if over {
            self.events.end(kind);
            notice.voice = Voice::Ended;
            return true;
        }
        false
    }

    /// The population boom on a city for a turn. False while it goes on quietly.
    fn play_boom(
        &mut self,
        city: Option<hecs::Entity>,
        victim: PlayerId,
        fresh: bool,
        rng: &mut GameRng,
        notice: &mut EventNotice,
    ) -> bool {
        let kind = EventKind::PopulationBoom;
        if fresh {
            let serial = city.map(|c| self.units().serial_of(c));
            self.events.start(kind, self.player_entity(victim), serial);
            return true;
        }
        let turns = self.events.get(kind).map_or(0, |l| l.turns);
        let rules = self.content.rules.config.events.clone();
        let over = flat_end(&rules, rng.roll(rules.end_die), turns);
        self.events.age(kind);
        if over {
            self.events.end(kind);
            notice.voice = Voice::Ended;
        }
        over
    }

    /// A moon, a conjunction or Mana Short for a turn. False while it goes on quietly.
    fn play_world_event(
        &mut self,
        kind: EventKind,
        fresh: bool,
        rng: &mut GameRng,
        notice: &mut EventNotice,
    ) -> bool {
        if fresh {
            self.events.start(kind, None, None);
            return true;
        }
        let turns = self.events.get(kind).map_or(0, |l| l.turns);
        let rules = self.content.rules.config.events.clone();
        let over = world_end(&rules, rng.roll(rules.end_die), turns);
        self.events.age(kind);
        if over {
            self.events.end(kind);
            notice.voice = Voice::Ended;
        }
        over
    }

    fn set_figures(&mut self, city: hecs::Entity, figures: u32) {
        self.change_population(city, |p| p.figures = figures);
    }
}

/// One event drawn from the table by its weights; none from an empty table.
fn draw_kind(table: &[EventRow], rng: &mut GameRng) -> Option<EventKind> {
    let total = table.iter().map(|r| r.weight).sum();
    if total == 0 {
        return None;
    }
    let mut roll = rng.roll(total);
    table.iter().find_map(|r| {
        if roll <= r.weight {
            Some(r.event)
        } else {
            roll -= r.weight;
            None
        }
    })
}
