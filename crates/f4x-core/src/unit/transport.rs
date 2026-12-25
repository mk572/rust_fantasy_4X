//! Ships carrying land units.

use crate::city::economy::Economy;
use crate::map::terrain::TerrainClass;
use crate::map::Position;
use crate::player::{PlayerId, MONSTERS};
use crate::rules::unit_flag::UnitFlag;
use crate::rules::{MovementType, Stat};
use crate::unit::movement::MoveError;
use crate::world::rng::GameRng;
use crate::world::serial::Serial;
use f4x_def::half_int::HalfInt;

use crate::world::{Event, World};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Marooned;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bridge;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Aboard(pub Serial);

impl World {
    pub fn set_bridge(&mut self, ship: hecs::Entity, on: bool) -> Result<(), MoveError> {
        if !self.economy().is_ship(ship) {
            return Err(MoveError::BadSelection);
        }
        if !on {
            self.strip::<Bridge>(ship);
            return Ok(());
        }
        let at = self
            .units()
            .unit_position(ship)
            .ok_or(MoveError::BadSelection)?;
        if !self.economy().is_sea(at) {
            return Err(MoveError::Impassable);
        }
        crate::unit::ledger::end_order(&self.ecs, ship);
        self.put(ship, Bridge);
        Ok(())
    }
}

impl Economy<'_> {
    pub fn is_ship(&self, unit: hecs::Entity) -> bool {
        let units = self.units();
        units.unit_stat(unit, Stat::Transport) > 0
            && units
                .unit_def(unit)
                .is_some_and(|d| d.movement == MovementType::Sailing)
    }

    pub fn is_walker(&self, unit: hecs::Entity) -> bool {
        let units = self.units();
        units
            .unit_def(unit)
            .is_some_and(|d| d.movement == MovementType::Walking)
            && ![
                UnitFlag::Flies,
                UnitFlag::NonCorporeal,
                UnitFlag::WaterWalking,
                UnitFlag::WindWalking,
            ]
            .iter()
            .any(|&f| units.flags_of(&units.unit_abilities(unit)).contains(f))
    }

    pub fn is_walker_in_stack(&self, unit: hecs::Entity) -> bool {
        self.is_walker(unit)
            && self
                .units()
                .unit_position(unit)
                .is_none_or(|at| !self.stack_flies(&self.army_at(at)))
    }

    pub fn needs_ship(&self, unit: hecs::Entity, stack_flies: bool) -> bool {
        let units = self.units();
        !stack_flies
            && units.unit_def(unit).is_some_and(|d| {
                d.movement == MovementType::Walking
                    && ![
                        UnitFlag::Flies,
                        UnitFlag::NonCorporeal,
                        UnitFlag::WaterWalking,
                    ]
                    .iter()
                    .any(|&f| units.flags_of(&units.unit_abilities(unit)).contains(f))
            })
    }

    pub fn carrier_of(&self, unit: hecs::Entity) -> Option<hecs::Entity> {
        let serial = self.ecs.get::<&Aboard>(unit).ok()?.0;
        self.units().entity_of_serial(serial)
    }

    pub fn passengers_of(&self, ship: hecs::Entity) -> Vec<hecs::Entity> {
        let units = self.units();
        let serial = units.serial_of(ship);
        let mut out: Vec<_> = self
            .ecs
            .query::<(hecs::Entity, &Aboard)>()
            .iter()
            .filter(|(_, a)| a.0 == serial)
            .map(|(e, _)| e)
            .collect();
        units.sort_by_serial(&mut out);
        out
    }

    pub fn ship_room(&self, ship: hecs::Entity) -> u32 {
        let cap = self.units().unit_stat(ship, Stat::Transport).max(0) as u32;
        let serial = self.units().serial_of(ship);
        let mut aboard = self.ecs.query::<&Aboard>();
        cap.saturating_sub(aboard.iter().filter(|a| a.0 == serial).count() as u32)
    }

    pub fn ships_at(&self, at: Position, owner: PlayerId) -> Vec<hecs::Entity> {
        let units = self.units();
        units
            .units_at(at)
            .into_iter()
            .filter(|&u| units.unit_owner(u) == Some(owner) && self.is_ship(u))
            .collect()
    }

    pub fn ship_room_at(&self, at: Position, owner: PlayerId) -> bool {
        if let Some((o, squares)) = self.ship_room {
            if o == owner {
                return squares.contains(&at);
            }
        }
        let units = self.units();
        units.units_at(at).into_iter().any(|u| {
            units.unit_owner(u) == Some(owner)
                && units
                    .unit_def(u)
                    .is_some_and(|d| d.movement == MovementType::Sailing)
                && self.ship_room(u) > 0
        })
    }

    pub fn ship_room_squares_for(
        &self,
        owner: PlayerId,
        units: &[hecs::Entity],
    ) -> crate::fast::FastSet<Position> {
        let flies = self.stack_traits(units).flies;
        let walkers = units
            .iter()
            .filter(|&&u| self.needs_ship(u, flies))
            .count()
            .max(1) as u32;
        let mut room: crate::fast::FastMap<Position, u32> = Default::default();
        for u in self.units().player_units(owner) {
            let Some(def) = self.units().unit_def(u) else {
                continue;
            };
            if def.movement != MovementType::Sailing {
                continue;
            }
            if let Some(p) = self.units().unit_position(u) {
                *room.entry(p).or_default() += self.ship_room(u);
            }
        }
        room.into_iter()
            .filter(|&(_, n)| n >= walkers)
            .map(|(p, _)| p)
            .collect()
    }

    pub fn is_bridge(&self, ship: hecs::Entity) -> bool {
        self.ecs.get::<&Bridge>(ship).is_ok()
    }

    pub fn bridge_squares(&self, owner: PlayerId) -> crate::fast::FastSet<Position> {
        let units = self.units();
        self.ecs
            .query::<(hecs::Entity, (&crate::unit::Unit, &Position, &Bridge))>()
            .iter()
            .filter(|&(u, _)| units.unit_owner(u) == Some(owner) && self.is_ship(u))
            .map(|(_, (_, p, _))| *p)
            .collect()
    }

    pub(crate) fn next_to(&self, a: Position, b: Position) -> bool {
        self.map
            .is_some_and(|m| crate::unit::movement::adjacent(m.width(), a, b))
    }

    pub(crate) fn is_sea(&self, at: Position) -> bool {
        self.terrain_class_at(at) == Some(TerrainClass::Ocean)
    }

    fn ledger_units_where(
        &self,
        only: Option<PlayerId>,
        keep: impl Fn(hecs::Entity, Position) -> bool,
    ) -> Vec<(PlayerId, hecs::Entity, Position)> {
        let units = self.units();
        let owners: Vec<PlayerId> = match only {
            Some(p) => vec![p],
            None => self
                .ecs
                .query::<(hecs::Entity, &PlayerId)>()
                .iter()
                .map(|(_, p)| *p)
                .collect(),
        };
        let mut found = Vec::new();
        for owner in owners {
            for unit in units.player_units(owner) {
                if let Some(at) = units.unit_position(unit).filter(|&at| keep(unit, at)) {
                    found.push((owner, unit, at));
                }
            }
        }
        found.sort_by_cached_key(|&(_, unit, _)| (units.serial_of(unit), unit.id()));
        found
    }

    pub(crate) fn stranded_ships(&self, only: Option<PlayerId>) -> Vec<(PlayerId, hecs::Entity)> {
        let units = self.units();
        let ships = self.ledger_units_where(only, |unit, at| {
            !self.is_sea(at)
                && units
                    .unit_def(unit)
                    .is_some_and(|d| d.movement == MovementType::Sailing)
        });
        let mut lost = Vec::new();
        for (owner, unit, at) in ships {
            let stack: Vec<hecs::Entity> = units
                .units_at(at)
                .into_iter()
                .filter(|&u| units.unit_owner(u) == Some(owner))
                .collect();
            let traits = self.stack_traits(&stack);
            let allowed = self
                .step_profile(unit)
                .is_ok_and(|p| self.step_entry(&p, at, traits).is_ok());
            if !allowed {
                lost.push((owner, unit));
            }
        }
        lost
    }

    pub(crate) fn stranded(&self, only: Option<PlayerId>) -> Vec<(PlayerId, hecs::Entity)> {
        let units = self.units();
        let swimmers = self.ledger_units_where(only, |unit, at| {
            self.is_sea(at) && self.needs_ship(unit, false)
        });
        let mut lost = Vec::new();
        for (owner, unit, at) in swimmers {
            let stack: Vec<hecs::Entity> = units
                .units_at(at)
                .into_iter()
                .filter(|&u| units.unit_owner(u) == Some(owner))
                .collect();
            if self.stack_flies(&stack) {
                continue;
            }
            let held = self
                .carrier_of(unit)
                .is_some_and(|s| units.unit_position(s) == Some(at));
            if !held {
                lost.push((owner, unit));
            }
        }
        lost
    }
}

pub(crate) fn update_aboard(
    ecs: &mut hecs::World,
    map: Option<&crate::map::Map>,
    content: &f4x_def::content::Content,
    stack: &[hecs::Entity],
    to: Position,
    stack_flies: bool,
) {
    fn economy<'a>(
        ecs: &'a hecs::World,
        map: Option<&'a crate::map::Map>,
        content: &'a f4x_def::content::Content,
    ) -> Economy<'a> {
        Economy::new(ecs, map, content)
    }
    let e = economy(ecs, map, content);
    let (to_sea, owner) = (e.is_sea(to), e.units().unit_owner(stack[0]));
    let Some(owner) = owner else {
        return;
    };
    for &u in stack {
        let board = {
            let e = economy(ecs, map, content);
            if !e.needs_ship(u, stack_flies) {
                continue;
            }
            if !to_sea {
                None
            } else if e.carrier_of(u).is_some_and(|c| stack.contains(&c)) {
                continue;
            } else {
                let mut ships: Vec<hecs::Entity> =
                    stack.iter().copied().filter(|&s| e.is_ship(s)).collect();
                ships.extend(
                    e.ships_at(to, owner)
                        .into_iter()
                        .filter(|s| !stack.contains(s)),
                );
                let ship = ships.into_iter().find(|&s| e.ship_room(s) > 0);
                match ship {
                    Some(ship) => Some(Aboard(e.units().serial_of(ship))),
                    None => continue,
                }
            }
        };
        match board {
            Some(aboard) => {
                crate::world::put_in(ecs, u, aboard);
            }
            None => {
                crate::world::strip_in::<Aboard>(ecs, u);
            }
        }
    }
}

impl World {
    pub(crate) fn sail_marooned(&mut self, player: crate::player::PlayerId) -> Vec<Event> {
        let mut ships: Vec<hecs::Entity> = self
            .ecs
            .query::<(hecs::Entity, &Marooned)>()
            .iter()
            .map(|(e, _)| e)
            .filter(|&e| self.units().unit_owner(e) == Some(player))
            .collect();
        self.units().sort_by_serial(&mut ships);
        let mut events = Vec::new();
        for ship in ships {
            let passengers = self.economy().passengers_of(ship);
            let (Some(mut at), Some(&first)) =
                (self.units().unit_position(ship), passengers.first())
            else {
                self.remove_unit(ship, crate::hero::Fate::Released);
                continue;
            };
            let owner = self.units().unit_owner(first).unwrap_or(MONSTERS);
            let Some((path, landing)) = self.nearest_landing(ship, at, owner, &passengers) else {
                let lost = passengers.len() as u32;
                for p in passengers {
                    self.remove_unit(p, crate::hero::Fate::Slain);
                }
                self.remove_unit(ship, crate::hero::Fate::Released);
                events.push(Event::UnitsDrowned {
                    player: owner,
                    units: lost,
                });
                continue;
            };
            let traits = self.economy().stack_traits(&[ship]);
            let mut left = self.units().unit_max_moves(ship);
            for next in path {
                let cost = self
                    .economy()
                    .step_cost(ship, at, next, traits)
                    .unwrap_or(HalfInt::from_int(1));
                if cost > left {
                    break;
                }
                left -= cost;
                at = next;
                self.put(ship, at);
                for &p in &passengers {
                    self.put(p, at);
                }
            }
            if self.economy().next_to(at, landing) {
                for &p in &passengers {
                    self.strip::<Aboard>(p);
                    self.put(p, landing);
                }
                self.remove_unit(ship, crate::hero::Fate::Released);
                events.push(Event::ShipLanded {
                    player: owner,
                    units: passengers.len() as u32,
                    at: landing,
                });
            }
        }
        events
    }

    pub(crate) fn nearest_landing(
        &self,
        ship: hecs::Entity,
        from: Position,
        owner: PlayerId,
        passengers: &[hecs::Entity],
    ) -> Option<(Vec<Position>, Position)> {
        use std::collections::{HashMap, VecDeque};
        let _ = ship;
        let e = self.economy();
        let mut came: HashMap<Position, Option<Position>> = HashMap::new();
        let mut queue = VecDeque::new();
        came.insert(from, None);
        queue.push_back(from);
        while let Some(here) = queue.pop_front() {
            for next in crate::unit::pathing::neighbours(self, here) {
                if e.is_sea(next) {
                    if !came.contains_key(&next) && e.hostile_at(next, owner).is_none() {
                        came.insert(next, Some(here));
                        queue.push_back(next);
                    }
                    continue;
                }
                if self.free_landing(next, here, owner, passengers) {
                    let mut path = Vec::new();
                    let mut at = here;
                    while let Some(Some(prev)) = came.get(&at).copied() {
                        path.push(at);
                        at = prev;
                    }
                    path.reverse();
                    return Some((path, next));
                }
            }
        }
        None
    }

    pub(crate) fn free_landing(
        &self,
        land: Position,
        from: Position,
        owner: PlayerId,
        passengers: &[hecs::Entity],
    ) -> bool {
        let e = self.economy();
        if e.hostile_at(land, owner).is_some() || e.lair_at(land).is_some() {
            return false;
        }
        let traits = crate::unit::movement::StackTraits::default();
        passengers
            .iter()
            .all(|&p| e.step_cost(p, from, land, traits).is_ok())
    }

    pub(crate) fn unload_in_ports(&mut self, player: crate::player::PlayerId) {
        let aboard: Vec<hecs::Entity> = self
            .ecs
            .query::<(hecs::Entity, &Aboard)>()
            .iter()
            .map(|(e, _)| e)
            .filter(|&e| self.units().unit_owner(e) == Some(player))
            .collect();
        for unit in aboard {
            let in_port = self
                .units()
                .unit_position(unit)
                .is_some_and(|p| self.economy().city_at(p).is_some());
            if in_port && self.economy().carrier_of(unit).is_some() {
                self.strip::<Aboard>(unit);
            }
        }
    }

    pub(crate) fn drown_stranded(
        &mut self,
        only: Option<crate::player::PlayerId>,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        for (owner, ship) in self.economy().stranded_ships(only) {
            if only.is_some_and(|p| p != owner) {
                continue;
            }
            let Some(at) = self.units().unit_position(ship) else {
                continue;
            };
            let passengers = self.economy().passengers_of(ship);
            for &p in &passengers {
                self.strip::<Aboard>(p);
            }
            self.remove_unit(ship, crate::hero::Fate::Slain);
            events.push(Event::ShipStranded {
                player: owner,
                units: passengers.len() as u32,
                at,
            });
        }
        let mut drowned: Vec<(crate::player::PlayerId, u32)> = Vec::new();
        for (owner, unit) in self.economy().stranded(only) {
            if only.is_some_and(|p| p != owner) {
                continue;
            }
            let at = self.units().unit_position(unit);
            let landing = at.and_then(|at| {
                crate::unit::pathing::neighbours(self, at)
                    .into_iter()
                    .find(|&next| {
                        !self.economy().is_sea(next) && self.free_landing(next, at, owner, &[unit])
                    })
            });
            let hero = self
                .units()
                .unit_def(unit)
                .is_some_and(|d| d.kind == crate::rules::UnitKind::Hero);
            let city_rules = &self.content.rules.config.city;
            let percent = if hero {
                city_rules.sunk_hero_lands_percent
            } else {
                city_rules.sunk_unit_lands_percent
            };
            if let Some(land) = landing.filter(|_| rng.roll(100) <= percent) {
                self.strip::<Aboard>(unit);
                self.put(unit, land);
                continue;
            }
            self.remove_unit(unit, crate::hero::Fate::Slain);
            match drowned.iter_mut().find(|(p, _)| *p == owner) {
                Some((_, n)) => *n += 1,
                None => drowned.push((owner, 1)),
            }
        }
        for (player, units) in drowned {
            events.push(Event::UnitsDrowned { player, units });
        }
        events
    }
}

#[cfg(test)]
mod marooned_tests {
    use super::*;
    use crate::map::{Plane, Position};
    use crate::rules::UnitId;
    use crate::world::testutil::{fresh, FRESH_WORLDS};
    use crate::world::Command;

    #[test]
    fn a_marooned_ship_sails_no_further_than_its_moves_in_a_turn_and_lands_only_at_the_shore() {
        let mut sailed = 0;
        for (wizards, seed) in FRESH_WORLDS {
            let mut w = fresh(wizards, seed).expect("a fresh game");
            let p = w.wizards()[0];
            let home = w.economy().cities_of(p)[0].1;
            let (width, height) = {
                let map = w.map().expect("a map");
                (map.width(), map.height())
            };
            let seas: Vec<Position> = (0..height)
                .flat_map(|y| {
                    (0..width).map(move |x| Position {
                        x,
                        y,
                        plane: Plane::Arcanus,
                    })
                })
                .filter(|&at| w.economy().is_sea(at))
                .collect();
            let Some(&first) = seas.first() else {
                continue;
            };
            let before = w.units().all_units();
            w.apply(Command::CreateUnit {
                owner: p,
                pos: first,
                unit: UnitId::new(36 /* galley */),
            });
            let ship = *w
                .units()
                .all_units()
                .iter()
                .find(|u| !before.contains(u))
                .expect("a ship");
            w.apply(Command::CreateUnit {
                owner: p,
                pos: home,
                unit: UnitId::new(104 /* high_men_spearmen */),
            });
            let passenger = *w.units().all_units().last().expect("a passenger");
            let moves = w.units().unit_max_moves(ship).floor() as usize;
            let far = seas.iter().copied().find(|&at| {
                w.nearest_landing(ship, at, p, &[passenger])
                    .is_some_and(|(path, _)| path.len() > moves + 1)
            });
            let Some(far) = far else {
                continue;
            };
            w.put(ship, far);
            w.put(passenger, far);
            let serial = w.units().serial_of(ship);
            w.put(passenger, Aboard(serial));
            w.put(ship, Marooned);
            let (path, _) = w
                .nearest_landing(ship, far, p, &[passenger])
                .expect("a landing");
            let events = w.sail_marooned(p);
            assert!(
                !events.iter().any(|e| matches!(e, Event::ShipLanded { .. })),
                "{wizards}/{seed}: landed after one turn of {moves} moves over {} squares",
                path.len()
            );
            let now = w
                .units()
                .unit_position(ship)
                .expect("the ship is still there");
            assert_ne!(now, far, "{wizards}/{seed}: it did not sail");
            assert!(
                path[..=moves].contains(&now),
                "{wizards}/{seed}: {now:?} is past a turn's sail"
            );
            assert_eq!(
                w.units().unit_position(passenger),
                Some(now),
                "{wizards}/{seed}"
            );
            sailed += 1;
        }
        assert!(sailed > 0, "no shore was further than a turn's sail");
    }
}
