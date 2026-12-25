//! The movement helper's voyages.

use crate::map::Position;
use crate::player::view::PlayerView;
use crate::player::PlayerId;
use crate::unit::task::{Change, Crossing, Role};
use crate::unit::voyage::{
    any_at, behind_full_squares, can_walk_onto, drop_for, needs_the_sea, places_at, shore_of,
    tied_to, voyages, walks_to, Pickup,
};
use crate::world::rng::GameRng;
use crate::world::serial::Serial;
use crate::world::{Event, World};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassengerFault {
    NoWalker,
    NoSeaTag,
    Astray {
        ship: Serial,
        tile: Position,
        at: Option<Position>,
    },
}

impl World {
    /// A stack with a Wind Walker is left out on purpose (false alarms).
    pub(crate) fn look_over_passengers(&mut self, player: PlayerId, round: u32) -> Vec<Event> {
        let world: &World = self;
        let mut broken: Vec<(Serial, bool, Option<Vec<PassengerFault>>)> = Vec::new();
        {
            let view = PlayerView::new(world, player);
            let tasks = view.tasks();
            let mine = view.my_units();
            for &u in &mine {
                let s = view.serial_of(u);
                let tagged = tasks.roles.crossing_of(s) == Some(Crossing::Sea);
                let booking = tasks.roles.boarding_of(s).zip(tasks.roles.with_of(s));
                if !tagged && booking.is_none() {
                    continue;
                }
                let to = tasks.roles.destination_of(s);
                let on_ship = world.economy().carrier_of(u).is_some();
                if to.is_none() && !on_ship {
                    broken.push((s, true, None));
                    continue;
                }
                let mut faults: Vec<PassengerFault> = Vec::new();
                let walker = view.is_walker(u);
                let sea = on_ship || to.is_some_and(|t| needs_the_sea(&view, u, t));
                let tag_dies = !tagged || !walker || !sea;
                let mut over = false;
                if !walker {
                    faults.push(PassengerFault::NoWalker);
                } else if !sea {
                    over = true;
                } else if !tagged {
                    faults.push(PassengerFault::NoSeaTag);
                }
                if let Some((tile, ship_serial)) = booking.filter(|_| !over) {
                    match view.my_unit(ship_serial) {
                        None => over = true,
                        Some(ship) => {
                            let pos = view.own_position(u);
                            let aboard = pos.is_some() && pos == view.own_position(ship);
                            let on_its_way = || {
                                pos == Some(tile)
                                    || walks_to(&view, u, tile)
                                    || places_at(&tasks.roles, &view, world, tile) == 0
                                    || behind_full_squares(&view, &[u], tile)
                            };
                            if !aboard && !can_walk_onto(&view, tile) {
                                over = true;
                            } else if !aboard && !on_its_way() {
                                faults.push(PassengerFault::Astray {
                                    ship: ship_serial,
                                    tile,
                                    at: pos,
                                });
                            }
                        }
                    }
                }
                if faults.is_empty() && !over {
                    continue;
                }
                let said = (booking.is_some() && !faults.is_empty()).then_some(faults);
                broken.push((s, tag_dies, said));
            }
        }
        let mut events = Vec::new();
        for (serial, clear_tag, faults) in broken {
            if let Some(faults) = faults {
                events.push(Event::PassengerLeft {
                    player,
                    unit: serial,
                    faults,
                });
            }
            self.change_task(player, Change::Unboard { serial }, round);
            if clear_tag {
                let change = Change::SetCrossing {
                    serial,
                    crossing: None,
                };
                self.change_task(player, change, round);
            }
        }
        let planned = {
            let tasks = self.player_tasks(player);
            let mut planned = tasks.roles.members(Role::TransportSpace);
            planned.extend(tasks.roles.members(Role::TransportReady));
            planned.extend(tasks.roles.members(Role::Transporting));
            planned
        };
        for serial in planned {
            let empty = {
                let tasks = self.player_tasks(player);
                tasks.roles.party_of(serial).is_some() && tied_to(&tasks.roles, serial).is_empty()
            };
            if empty {
                self.change_task(player, Change::ReleaseAny { serial }, round);
            }
        }
        events
    }

    pub(crate) fn walk_to_boarding(
        &mut self,
        player: PlayerId,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let mut sends: Vec<(Position, Position, Vec<hecs::Entity>)> = Vec::new();
        let mut stay: Vec<hecs::Entity> = Vec::new();
        {
            let view = PlayerView::new(self, player);
            let tasks = view.tasks();
            let mine = view.my_units();
            let ship_at = |serial: Serial| {
                let ship = tasks.roles.with_of(serial)?;
                let ship = view.my_unit(ship)?;
                view.own_position(ship)
            };
            for &u in &mine {
                let serial = view.serial_of(u);
                let Some(tile) = tasks.roles.boarding_of(serial) else {
                    continue;
                };
                let Some(pos) = view.own_position(u) else {
                    continue;
                };
                if pos == tile {
                    if view.unit_has_order(u) {
                        stay.push(u);
                    }
                    continue;
                }
                if walks_to(&view, u, tile) || ship_at(serial) == Some(pos) {
                    continue;
                }
                match sends.iter_mut().find(|(p, t, _)| *p == pos && *t == tile) {
                    Some((_, _, list)) => list.push(u),
                    None => sends.push((pos, tile, vec![u])),
                }
            }
        }
        for unit in stay {
            crate::unit::ledger::end_order(&self.ecs, unit);
        }
        sends.sort_by_key(|(p, t, _)| (p.plane as u8, p.y, p.x, t.y, t.x));
        for (_, tile, mut waiting) in sends {
            loop {
                let free = places_at(
                    &self.player_tasks(player).roles,
                    &PlayerView::new(self, player),
                    self,
                    tile,
                );
                let Some(count) = (1..=free.min(waiting.len()))
                    .rev()
                    .find(|&n| self.find_path_for(&waiting[..n], tile).is_some())
                else {
                    break;
                };
                let units = waiting.drain(..count).collect();
                if !self.helper_walk(player, units, tile, round, rng, &mut events) {
                    break;
                }
            }
            let Some(&first) = waiting.first() else {
                continue;
            };
            let places = places_at(
                &self.player_tasks(player).roles,
                &PlayerView::new(self, player),
                self,
                tile,
            );
            if places == 0
                || self.find_path_for(&[first], tile).is_some()
                || behind_full_squares(&PlayerView::new(self, player), &[first], tile)
            {
                continue;
            }
            let why = self.why_no_path_for(&waiting, tile);
            let serials: Vec<_> = {
                let view = PlayerView::new(self, player);
                waiting.iter().map(|&u| view.serial_of(u)).collect()
            };
            events.push(Event::BoardingBlocked {
                player,
                units: serials.clone(),
                tile,
                why,
            });
            for serial in serials {
                self.change_task(player, Change::Unboard { serial }, round);
            }
        }
        events
    }

    pub(crate) fn sail_voyages(
        &mut self,
        player: PlayerId,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let all = voyages(&self.player_tasks(player).roles);
        for pickup in all {
            self.advance_voyage(player, &pickup, round, rng, &mut events);
        }
        events
    }

    #[allow(clippy::too_many_arguments)]
    fn step_ashore(
        &mut self,
        player: PlayerId,
        group: &[Serial],
        at: Position,
        dest: Position,
        round: u32,
        rng: &mut GameRng,
        events: &mut Vec<Event>,
    ) -> bool {
        let (units, shore) = {
            let view = PlayerView::new(self, player);
            let mut serials = group.to_vec();
            serials.sort();
            serials.dedup();
            let units: Vec<hecs::Entity> = serials
                .into_iter()
                .filter_map(|s| view.my_unit(s))
                .filter(|&u| view.own_position(u) == Some(at))
                .collect();
            (units, shore_of(&view, at, dest))
        };
        let Some(shore) = shore.filter(|_| !units.is_empty()) else {
            return false;
        };
        self.helper_walk(player, units, shore, round, rng, events)
    }

    fn advance_voyage(
        &mut self,
        player: PlayerId,
        pickup: &Pickup,
        round: u32,
        rng: &mut GameRng,
        events: &mut Vec<Event>,
    ) {
        let (ship, ship_pos, aboard, total, on_land, drop, idle, free) = {
            let view = PlayerView::new(self, player);
            let Some(ship) = view.my_unit(pickup.ship) else {
                return;
            };
            let ship_pos = view.own_position(ship);
            let group: Vec<hecs::Entity> = view
                .my_units()
                .into_iter()
                .filter(|&u| pickup.group.contains(&view.serial_of(u)))
                .collect();
            let aboard: Vec<hecs::Entity> = group
                .iter()
                .copied()
                .filter(|&u| view.own_position(u) == ship_pos && ship_pos != Some(pickup.tile))
                .collect();
            let on_land: Vec<hecs::Entity> = group
                .iter()
                .copied()
                .filter(|&u| view.own_position(u) == Some(pickup.tile))
                .collect();
            (
                ship,
                ship_pos,
                aboard,
                group.len(),
                on_land,
                drop_for(&view, ship, pickup.dest),
                !view.unit_has_order(ship),
                self.economy().ship_room(ship) as usize,
            )
        };
        let Some(ship_pos) = ship_pos else {
            return;
        };
        let everyone = aboard.len() == total;
        if everyone {
            let Some(drop) = drop else {
                self.give_up_voyage(player, pickup, ship_pos, idle, round, rng, events);
                return;
            };
            if ship_pos == drop {
                let in_port = PlayerView::new(self, player).city_at(ship_pos).is_some();
                let landed = in_port
                    || self.step_ashore(
                        player,
                        &pickup.group,
                        ship_pos,
                        pickup.dest,
                        round,
                        rng,
                        events,
                    ) && !any_at(&PlayerView::new(self, player), &pickup.group, ship_pos);
                if landed {
                    self.end_voyage(player, pickup, round);
                }
                return;
            }
            let in_port = PlayerView::new(self, player).city_at(ship_pos).is_some();
            if (idle || in_port) && self.room_for_one(drop) {
                let mut stack = vec![ship];
                if in_port {
                    stack.extend(aboard.iter().copied());
                }
                let sailed = self.helper_walk(player, stack, drop, round, rng, events);
                if sailed {
                    let change = Change::Depart {
                        ship: pickup.ship,
                        to: drop,
                    };
                    self.change_task(player, change, round);
                }
            }
            return;
        }
        if ship_pos == pickup.sea {
            let room = self
                .max_tile()
                .saturating_sub(self.economy().army_at(pickup.sea).len());
            let mut on_land = on_land;
            if free == 0 && !aboard.is_empty() {
                let left: Vec<Serial> = {
                    let view = PlayerView::new(self, player);
                    on_land.iter().map(|&u| view.serial_of(u)).collect()
                };
                for serial in left {
                    self.change_task(player, Change::Unboard { serial }, round);
                }
                return;
            }
            on_land.truncate(room.min(free));
            if !on_land.is_empty() {
                self.helper_walk(player, on_land, pickup.sea, round, rng, events);
            }
            return;
        }
        if idle && self.room_for_one(pickup.sea) {
            let mut stack = vec![ship];
            if PlayerView::new(self, player).city_at(ship_pos).is_some() {
                stack.extend(aboard.iter().copied());
            }
            self.helper_walk(player, stack, pickup.sea, round, rng, events);
        }
    }

    fn end_voyage(&mut self, player: PlayerId, pickup: &Pickup, round: u32) {
        for &serial in &pickup.group {
            let crossing = None;
            self.change_task(player, Change::SetCrossing { serial, crossing }, round);
            self.change_task(player, Change::Unboard { serial }, round);
            let role = Role::March;
            self.change_task(player, Change::Release { serial, role }, round);
        }
        let serial = pickup.ship;
        self.change_task(player, Change::ReleaseAny { serial }, round);
    }

    #[allow(clippy::too_many_arguments)]
    fn give_up_voyage(
        &mut self,
        player: PlayerId,
        pickup: &Pickup,
        ship_pos: Position,
        idle: bool,
        round: u32,
        rng: &mut GameRng,
        events: &mut Vec<Event>,
    ) {
        let in_port = PlayerView::new(self, player).city_at(ship_pos).is_some();
        if !in_port && ship_pos != pickup.sea {
            if idle && self.room_for_one(pickup.sea) {
                let ship = {
                    let view = PlayerView::new(self, player);
                    view.my_unit(pickup.ship)
                };
                if let Some(ship) = ship {
                    self.helper_walk(player, vec![ship], pickup.sea, round, rng, events);
                }
            }
            return;
        }
        let landed = in_port
            || self.step_ashore(
                player,
                &pickup.group,
                ship_pos,
                pickup.tile,
                round,
                rng,
                events,
            ) && !any_at(&PlayerView::new(self, player), &pickup.group, ship_pos);
        if landed {
            self.end_voyage(player, pickup, round);
        }
    }

    fn room_for_one(&self, to: Position) -> bool {
        self.economy().army_at(to).len() < self.max_tile()
    }
}
