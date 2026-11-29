//! The movement helper's work for the ships (`unit/task_walk.rs`): it looks the passengers over
//! and walks them to their boarding tiles. A player calls it with `Command::CheckTasks`
//! (`Check::Passengers`, `Check::Boarding`). It reads the voyages from the army ledger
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
    behind_full_squares, can_walk_onto, is_aboard, needs_the_sea, places_at, tied_to,
};
use crate::world::rng::GameRng;
use crate::world::serial::Serial;
use crate::world::{Command, Event, World};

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
                // The booking: on its ship, or on the way to board it.
                if let Some((tile, ship_serial)) = booking {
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
                                    || view.unit_has_order(u)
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

    /// `Check::Boarding`: the units tied to a ship that stand elsewhere and have no order walk to
    /// their boarding tile.
    pub(crate) fn walk_to_boarding(
        &mut self,
        player: PlayerId,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let mut sends: Vec<(Position, Position, Vec<hecs::Entity>)> = Vec::new();
        {
            let view = PlayerView::new(self, player);
            let tasks = view.tasks();
            for u in view.my_units() {
                let serial = view.serial_of(u);
                let Some(tile) = tasks.roles.boarding_of(serial) else {
                    continue;
                };
                let Some(pos) = view.unit_position(u) else {
                    continue;
                };
                if pos == tile || view.unit_has_order(u) || is_aboard(&view, u) {
                    continue;
                }
                match sends.iter_mut().find(|(p, t, _)| *p == pos && *t == tile) {
                    Some((_, _, list)) => list.push(u),
                    None => sends.push((pos, tile, vec![u])),
                }
            }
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
                let command = Command::GoTo { units, to: tile };
                let out = self.execute_command(command, round, rng);
                // Refused, or taken and stopped on the first step: no more are sent to the tile.
                let stopped = out.iter().any(|e| match e {
                    Event::Rejected(_) => true,
                    Event::OrderFailed { player: p, .. } => *p == player,
                    _ => false,
                });
                events.extend(out);
                if stopped {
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
}
