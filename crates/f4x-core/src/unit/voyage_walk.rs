//! The movement helper's work for the ships (`unit/task_walk.rs`): it looks the passengers over,
//! walks them to their boarding tiles and carries out the voyages: the ships sail, the units go
//! aboard and step ashore. A player calls it with `Command::CheckTasks` (`Check::Passengers`,
//! `Check::Boarding`, `Check::Voyages`). It reads the voyages from the army ledger
//! (`unit/voyage.rs`), takes off a ship's list who cannot be carried and moves the units that can
//! move; which ship takes whom is the player's choice (`docs/ai-unit-registry.md`, "Ships").
//!
//! Tests: in `tests/it/c9_voyage.rs`, and the voyages of the computer player in `f4x-ai`,
//! `pickup.rs`.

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

/// Why the helper took a booked unit off its ship's list, when it is not the world's doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PassengerFault {
    /// It flies, walks on water or the like.
    NoWalker,
    /// It is booked and does not wait for a ship.
    NoSeaTag,
    /// It is not aboard and not on the way to its boarding tile.
    Astray {
        ship: Serial,
        tile: Position,
        at: Option<Position>,
    },
}

impl World {
    /// `Check::Passengers`: the sweep of the ship ties in the ledger.
    ///
    /// **The sea tag** (`Crossing::Sea`: the unit waits for a ship) survives only for a walker
    /// (`PlayerView::is_walker`, the unit alone: a stack with a Wind Walker is left out on purpose, it
    /// would give false alarms) that either rides a ship or has a destination that needs the sea. Any
    /// other unit with the tag loses it, together with its place on a passenger list: the job that
    /// owns the unit decides again (walk, a new tag, a new job).
    ///
    /// **A unit booked on a ship** (a boarding tile and a ship) must also be where a passenger is:
    /// aboard that ship, or on its way to the boarding tile (standing on it, under an order, or
    /// waiting for room there or on the way: [`places_at`], [`behind_full_squares`]), and the ship
    /// must exist. One that is not is taken off the list but keeps its tag, if the tag survives, and
    /// is booked again.
    ///
    /// What the world changed is dropped without a word: an ended plan (no destination, no tag), a
    /// ship that is gone, a target that no longer needs the sea, a boarding tile that can no longer be
    /// walked onto. Any other fault of a booked unit is told as `Event::PassengerLeft`, so that the
    /// computer player's refused-order log (`BadPassenger`) shows the job that left a passenger behind
    /// (the strike that walked one into a city) instead of a ship that waits for it for hundreds of
    /// turns. Last, the ships that have nobody left to fetch are released.
    pub(crate) fn look_over_passengers(&mut self, player: PlayerId, round: u32) -> Vec<Event> {
        let world: &World = self;
        // (unit, whether to clear its sea tag, what to say about it)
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
                // The plan is over: no tag, or no target to cross to and no ship under the unit.
                let on_ship = world.economy().carrier_of(u).is_some();
                if to.is_none() && !on_ship {
                    broken.push((s, true, None));
                    continue;
                }
                let mut faults: Vec<PassengerFault> = Vec::new();
                // The tag: a walker that rides a ship or has a target over the sea.
                let walker = view.is_walker(u);
                let sea = on_ship || to.is_some_and(|t| needs_the_sea(world, u, t));
                let tag_dies = !tagged || !walker || !sea;
                // Whether the booking is over for a reason that is the world's, not a job's.
                let mut over = false;
                if !walker {
                    faults.push(PassengerFault::NoWalker);
                } else if !sea {
                    over = true;
                } else if !tagged {
                    faults.push(PassengerFault::NoSeaTag);
                }
                // The booking: on its ship, or on the way to board it. One whose crossing is over
                // by the world's doing (the unit stands where the sea no longer lies between it and
                // its target: it walked ashore beside the ship) is no fault (task 915).
                if let Some((tile, ship_serial)) = booking.filter(|_| !over) {
                    match mine
                        .iter()
                        .copied()
                        .find(|&x| view.serial_of(x) == ship_serial)
                    {
                        None => over = true,
                        Some(ship) => {
                            let pos = view.unit_position(u);
                            let aboard = pos.is_some() && pos == view.unit_position(ship);
                            let on_its_way = || {
                                pos == Some(tile)
                                    || walks_to(&view, u, tile)
                                    || places_at(&tasks.roles, &view, world, tile) == 0
                                    || behind_full_squares(world, &[u], tile)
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
                // Only a booked unit is reported: a tag that goes stale with the world is no news.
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
            // A ship of the campaign has no party; one of a pickup has, and it needs its units.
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

    /// `Check::Boarding`: the units tied to a ship that stand elsewhere walk to their boarding tile
    /// (a walk elsewhere is replaced); one that stands on its tile holds no other order.
    pub(crate) fn walk_to_boarding(
        &mut self,
        player: PlayerId,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let mut sends: Vec<(Position, Position, Vec<hecs::Entity>)> = Vec::new();
        // Units on their tile that still hold an order: it would walk them off at the end of the turn.
        let mut stay: Vec<hecs::Entity> = Vec::new();
        {
            let view = PlayerView::new(self, player);
            let tasks = view.tasks();
            let mine = view.my_units();
            // Where the unit's own ship stands: a unit there is aboard, also in a port, where it
            // is in the city and no passenger (task 917: it was walked off, back to the tile, and
            // the ship sailed without it).
            let ship_at = |serial: Serial| {
                let ship = tasks.roles.with_of(serial)?;
                let ship = mine.iter().copied().find(|&x| view.serial_of(x) == ship)?;
                view.unit_position(ship)
            };
            for &u in &mine {
                let serial = view.serial_of(u);
                let Some(tile) = tasks.roles.boarding_of(serial) else {
                    continue;
                };
                let Some(pos) = view.unit_position(u) else {
                    continue;
                };
                // A unit aboard another ship than its own walks ashore to its tile (task 915: it was
                // passed over as aboard, and dropped every turn).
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
        // The ship moves each turn and the tile with it: a walk the unit held for another goal
        // (its muster point) ends where the unit stands on its tile (task 937).
        for unit in stay {
            crate::unit::ledger::end_order(&self.ecs, unit);
        }
        sends.sort_by_key(|(p, t, _)| (p.plane as u8, p.y, p.x, t.y, t.x));
        for (_, tile, mut waiting) in sends {
            // The largest part of the stack that has room on the tile and a way to it goes, then the
            // largest of the rest. Who is left waits for room, as `look_over_passengers` expects.
            loop {
                let free = places_at(
                    &self.player_tasks(player).roles,
                    &PlayerView::new(self, player),
                    self,
                    tile,
                );
                let Some(count) = (1..=free.min(waiting.len()))
                    .rev()
                    .find(|&n| self.find_path(&waiting[..n], tile).is_some())
                else {
                    break;
                };
                let units = waiting.drain(..count).collect();
                // Once one is refused or stopped, no more are sent to the tile.
                if !self.helper_walk(player, units, tile, round, rng, &mut events) {
                    break;
                }
            }
            let Some(&first) = waiting.first() else {
                continue;
            };
            // No way to the tile, and not for full squares: the units were grouped by what one of them
            // reaches and cannot walk there. They are let off the plan, which is made again, and the
            // log says why.
            let places = places_at(
                &self.player_tasks(player).roles,
                &PlayerView::new(self, player),
                self,
                tile,
            );
            if places == 0
                || self.find_path(&[first], tile).is_some()
                || behind_full_squares(self, &[first], tile)
            {
                continue;
            }
            let why = self.why_no_path(&waiting, tile);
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

    /// `Check::Voyages`: every voyage of the ledger takes its next step.
    pub(crate) fn sail_voyages(
        &mut self,
        player: PlayerId,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        // Read once: what one voyage changes does not reach the others in this step.
        let all = voyages(&self.player_tasks(player).roles);
        for pickup in all {
            self.advance_voyage(player, &pickup, round, rng, &mut events);
        }
        events
    }

    /// The units of the group, aboard at `at`, step onto the land square beside it that is nearest to
    /// `dest`. Whether they were sent.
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
            let units: Vec<hecs::Entity> = view
                .my_units()
                .into_iter()
                .filter(|&u| {
                    group.contains(&view.serial_of(u)) && view.unit_position(u) == Some(at)
                })
                .collect();
            (units, shore_of(&view, at, dest))
        };
        let Some(shore) = shore.filter(|_| !units.is_empty()) else {
            return false;
        };
        self.helper_walk(player, units, shore, round, rng, events)
    }

    /// One step of a voyage: sail to the sea square, take the units aboard, sail to the destination,
    /// put them ashore.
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
            let Some(ship) = view
                .my_units()
                .into_iter()
                .find(|&u| view.serial_of(u) == pickup.ship)
            else {
                return;
            };
            let ship_pos = view.unit_position(ship);
            let group: Vec<hecs::Entity> = view
                .my_units()
                .into_iter()
                .filter(|&u| pickup.group.contains(&view.serial_of(u)))
                .collect();
            let aboard: Vec<hecs::Entity> = group
                .iter()
                .copied()
                .filter(|&u| view.unit_position(u) == ship_pos && ship_pos != Some(pickup.tile))
                .collect();
            let on_land: Vec<hecs::Entity> = group
                .iter()
                .copied()
                .filter(|&u| view.unit_position(u) == Some(pickup.tile))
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
                // No landing the ship reaches for the destination (task 935: it waited at sea with
                // its load for good). The units go back ashore where they boarded, the ship
                // sailing back first, and the voyage ends; a plan is not made again while the
                // destination has no landing (`plan_group`).
                self.give_up_voyage(player, pickup, ship_pos, idle, round, rng, events);
                return;
            };
            if ship_pos == drop {
                let in_port = PlayerView::new(self, player).city_at(ship_pos).is_some();
                // In a port the units are in their city; at sea they step ashore first. Units with
                // no moves left walk later, and the ship waits: sailing, it would carry them off.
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
            // In a port the units are in the city, not aboard: they sail out with the ship, which
            // would leave them behind (task 917). So a ship there is sent again with them even when
            // it holds its order on, from a stop on its way (task 915).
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
            // The square holds the ship, what is aboard and whatever else stands there, up to the
            // limit of a square: no more units are sent than it has room for.
            let room = self
                .max_tile()
                .saturating_sub(self.economy().army_at(pickup.sea).len());
            let mut on_land = on_land;
            // The ship is full: a unit sent to it is refused ("target is water") every turn, so the
            // ship sails with what it has and the units left behind are let off the plan, which is
            // made again for them with another ship.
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
            // Units of the group in the ship's port are in the city, not aboard: they sail out with
            // it to the pickup, where the others join them (task 915: the ship left them behind).
            let mut stack = vec![ship];
            if PlayerView::new(self, player).city_at(ship_pos).is_some() {
                stack.extend(aboard.iter().copied());
            }
            self.helper_walk(player, stack, pickup.sea, round, rng, events);
        }
    }

    /// The units are ashore: their tags and bookings go, and the ship is free.
    fn end_voyage(&mut self, player: PlayerId, pickup: &Pickup, round: u32) {
        for &serial in &pickup.group {
            let crossing = None;
            self.change_task(player, Change::SetCrossing { serial, crossing }, round);
            self.change_task(player, Change::Unboard { serial }, round);
            // A unit that was on the march is free again once ashore: its player judges it where
            // it stands. The other roles walk on to their target.
            let role = Role::March;
            self.change_task(player, Change::Release { serial, role }, round);
        }
        let serial = pickup.ship;
        self.change_task(player, Change::ReleaseAny { serial }, round);
    }

    /// A loaded ship with no landing for its destination brings its units back to the tile they
    /// boarded at (task 935): it sails to the sea square beside the tile, they step ashore there
    /// (or stand in the port the ship is in), and the voyage ends.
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
                    view.my_units()
                        .into_iter()
                        .find(|&u| view.serial_of(u) == pickup.ship)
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

    /// Whether one more unit fits on the square (a tower is one square on both planes).
    fn room_for_one(&self, to: Position) -> bool {
        self.economy().army_at(to).len() < self.max_tile()
    }
}
