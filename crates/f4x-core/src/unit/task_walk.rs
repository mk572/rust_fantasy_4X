//! The movement helper of unit tasks.

use crate::map::Position;
use crate::player::view::PlayerView;
use crate::player::PlayerId;
use crate::unit::movement::MoveError;
use crate::unit::task::{Change, Crossing, Role};
use crate::unit::travel::Travel;
use crate::world::rng::GameRng;
use crate::world::serial::Serial;
use crate::world::{Command, Event, Rejection, World};
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::{MovementType, Stat};

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Check {
    Missions { unfit_sites: Vec<Serial> },
    Escorts,
    Passengers,
    Boarding,
    Voyages,
    Bridges,
}

const MISSIONS: &[Role] = &[
    Role::Raid,
    Role::Scout,
    Role::Meld,
    Role::March,
    Role::Settle,
    Role::Road,
    Role::Reinforce,
];

enum NotSent {
    NoWay,
    Refused,
}

fn takes_doors(role: Role) -> bool {
    matches!(
        role,
        Role::Raid | Role::March | Role::Perimeter | Role::Muster | Role::Scout
    )
}

impl World {
    pub fn task_destination(&self, unit: hecs::Entity) -> Option<Position> {
        let owner = self.units().unit_owner(unit)?;
        let serial = self.units().serial_of(unit);
        let view = PlayerView::new(self, owner);
        let tasks = view.tasks();
        let task = tasks.roles.get(serial)?;
        let of_tied = || {
            let tied = task.with?;
            view.my_unit(tied).and_then(|u| view.own_position(u))
        };
        match task.role {
            Role::Escort => of_tied(),
            Role::Rest => of_tied().or(task.to),
            _ => task.to,
        }
    }

    pub(crate) fn walk_tasks(
        &mut self,
        units: &[hecs::Entity],
        door: Option<Position>,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let bad = || vec![Event::Rejected(Rejection::Move(MoveError::BadSelection))];
        let Some(&lead) = units.first() else {
            return bad();
        };
        let (Some(owner), Some(to)) = (self.units().unit_owner(lead), self.task_destination(lead))
        else {
            return bad();
        };
        let serial = self.units().serial_of(lead);
        let Some(role) = self.player_tasks(owner).roles.role_of(serial) else {
            return bad();
        };
        if takes_doors(role) {
            self.travel_step(owner, units, to, door, round, rng)
        } else if self.units().unit_position(lead) == Some(to) {
            Vec::new()
        } else {
            self.go_to(units, to, rng)
        }
    }

    fn travel_step(
        &mut self,
        owner: PlayerId,
        units: &[hecs::Entity],
        to: Position,
        door: Option<Position>,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let step = {
            let mut travel = Travel::new(self, owner, door);
            travel.step(&PlayerView::new(self, owner), units, to)
        };
        match step {
            Ok(None) => Vec::new(),
            Ok(Some(step)) => {
                let others = self
                    .economy()
                    .army_at(step.to())
                    .into_iter()
                    .filter(|u| !units.contains(u))
                    .count();
                if others + units.len() > self.max_tile() {
                    return vec![Event::Rejected(Rejection::Move(MoveError::StackFull))];
                }
                self.execute_command(step.command(units.to_vec()), round, rng)
            }
            Err(_) => vec![Event::Rejected(Rejection::NoPath(
                self.why_no_path_for(units, to),
            ))],
        }
    }

    pub(crate) fn helper_order(
        &mut self,
        player: PlayerId,
        order: Command,
        round: u32,
        rng: &mut GameRng,
        events: &mut Vec<Event>,
    ) -> bool {
        let out = self.execute_command(order.clone(), round, rng);
        let why = out.iter().find_map(|e| match e {
            Event::Rejected(why) => Some(*why),
            _ => None,
        });
        let failed = why.is_some()
            || out
                .iter()
                .any(|e| matches!(e, Event::OrderFailed { player: p, .. } if *p == player));
        events.extend(out.into_iter().filter(|e| !matches!(e, Event::Rejected(_))));
        if failed {
            events.push(Event::HelperOrderFailed {
                player,
                order: Box::new(order),
                why,
            });
        }
        !failed
    }

    pub(crate) fn helper_walk(
        &mut self,
        player: PlayerId,
        units: Vec<hecs::Entity>,
        to: Position,
        round: u32,
        rng: &mut GameRng,
        events: &mut Vec<Event>,
    ) -> bool {
        let walk = Command::GoTo { units, to };
        self.helper_order(player, walk, round, rng, events)
    }

    pub(crate) fn check_tasks(
        &mut self,
        player: PlayerId,
        check: &Check,
        door: Option<Position>,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        match check {
            Check::Missions { unfit_sites } => {
                let (mut given_up, lost) = self.look_over_missions(player, unfit_sites);
                for (unit, role) in lost {
                    self.shift_by_itself(player, unit, round, rng, &mut events);
                    if self.send_on(unit, role, door, round, rng, &mut events) {
                        continue;
                    }
                    given_up.push((unit, role));
                }
                let mut stopped = Vec::new();
                for (unit, role) in given_up {
                    let serial = self.units().serial_of(unit);
                    self.change_task(player, Change::Release { serial, role }, round);
                    stopped.push(unit);
                }
                for unit in stopped {
                    crate::unit::ledger::end_order(&self.ecs, unit);
                }
            }
            Check::Escorts => {
                for unit in self.escorts_behind(player) {
                    self.send_on(unit, Role::Escort, door, round, rng, &mut events);
                }
            }
            Check::Passengers => events = self.look_over_passengers(player, round),
            Check::Boarding => events = self.walk_to_boarding(player, round, rng),
            Check::Voyages => events = self.sail_voyages(player, round, rng),
            Check::Bridges => events = self.keep_bridges(player, round, rng),
        }
        events
    }

    pub(crate) fn change_task(&mut self, player: PlayerId, change: Change, round: u32) {
        if let Some(owner) = self.player_entity(player) {
            crate::unit::ledger::change_tasks(&self.ecs, owner, change, round);
        }
    }

    #[allow(clippy::type_complexity)]
    fn look_over_missions(
        &self,
        player: PlayerId,
        unfit_sites: &[Serial],
    ) -> (Vec<(hecs::Entity, Role)>, Vec<(hecs::Entity, Role)>) {
        let mut over = Vec::new();
        let mut lost = Vec::new();
        let view = PlayerView::new(self, player);
        let tasks = view.tasks();
        for unit in view.my_units() {
            let serial = view.serial_of(unit);
            let Some(task) = tasks.roles.get(serial) else {
                continue;
            };
            let role = task.role;
            if !MISSIONS.contains(&role) {
                continue;
            }
            let attacks = matches!(role, Role::Raid | Role::March);
            let target = if attacks {
                tasks.roles.objective_of(serial, role)
            } else {
                task.to
            };
            let Some(target) = target else {
                continue;
            };
            let here = view.own_position(unit);
            let arrived = here.is_some_and(|h| {
                Some(h) == task.to || (attacks && view.distance(h, target).is_some_and(|d| d <= 1))
            });
            let arrived_ship = role == Role::Scout
                && arrived
                && view.unit_stat(unit, Stat::Transport) > 0
                && view
                    .unit_def(unit)
                    .is_some_and(|d| d.movement == MovementType::Sailing);
            let valid = match role {
                Role::Raid => {
                    view.has_lair(target)
                        && view
                            .towers()
                            .iter()
                            .all(|&(t, intact)| t != target || intact)
                }
                Role::Settle => {
                    view.city_at(target).is_none()
                        && view.can_found_city(target)
                        && !unfit_sites.contains(&serial)
                }
                Role::Scout => {
                    !view.explored(target)
                        || view.unexplored_near(target, view.unit_sight(unit)) > 0
                }
                Role::Meld => view.nodes().iter().any(|n| {
                    n.pos == target && !n.warped && n.owner != Some(player) && !view.has_lair(n.pos)
                }),
                Role::Reinforce => view.my_cities().into_iter().any(|(_, p)| p == target),
                _ => true,
            };
            if !arrived_ship && !valid {
                over.push((unit, role));
            } else if !view.unit_has_order(unit)
                && !view.unit_builds_road(unit)
                && !arrived
                && task.crossing.is_none()
            {
                lost.push((unit, role));
            }
        }
        (over, lost)
    }

    fn escorts_behind(&self, player: PlayerId) -> Vec<hecs::Entity> {
        let view = PlayerView::new(self, player);
        let tasks = view.tasks();
        tasks
            .roles
            .members(Role::Escort)
            .into_iter()
            .filter(|&e| tasks.roles.crossing_of(e).is_none())
            .filter_map(|e| {
                let unit = view.my_unit(e)?;
                let there = self.task_destination(unit)?;
                let here = view.own_position(unit)?;
                (there != here && !view.unit_has_order(unit)).then_some(unit)
            })
            .collect()
    }

    fn shift_by_itself(
        &mut self,
        player: PlayerId,
        unit: hecs::Entity,
        round: u32,
        rng: &mut GameRng,
        events: &mut Vec<Event>,
    ) {
        let Some(target) = self.task_destination(unit) else {
            return;
        };
        let shifts = {
            let view = PlayerView::new(self, player);
            view.own_position(unit)
                .is_some_and(|p| p.plane != target.plane)
                && view.unit_has_flag(unit, UnitFlag::PlanarTravel)
                && view.can_shift_plane(&[unit])
        };
        if shifts {
            let command = crate::world::Command::ShiftPlane { units: vec![unit] };
            let out = self.execute_command(command, round, rng);
            events.extend(out.into_iter().filter(|e| !matches!(e, Event::Rejected(_))));
        }
    }

    fn send_on(
        &mut self,
        unit: hecs::Entity,
        role: Role,
        door: Option<Position>,
        round: u32,
        rng: &mut GameRng,
        events: &mut Vec<Event>,
    ) -> bool {
        let (Some(owner), Some(target)) =
            (self.units().unit_owner(unit), self.task_destination(unit))
        else {
            return false;
        };
        let out = if takes_doors(role) {
            self.travel_step(owner, &[unit], target, door, round, rng)
        } else {
            self.go_to(&[unit], target, rng)
        };
        let no_way = |why: &MoveError| *why == MoveError::Impassable;
        let failed = out.iter().find_map(|e| match e {
            Event::Rejected(Rejection::NoPath(_)) => Some(NotSent::NoWay),
            Event::Rejected(Rejection::Move(why)) if no_way(why) => Some(NotSent::NoWay),
            Event::OrderFailed { player, why, .. } if *player == owner => Some(if no_way(why) {
                NotSent::NoWay
            } else {
                NotSent::Refused
            }),
            Event::Rejected(_) => Some(NotSent::Refused),
            _ => None,
        });
        events.extend(out.into_iter().filter(|e| !matches!(e, Event::Rejected(_))));
        let Some(failed) = failed else {
            return true;
        };
        let serial = self.units().serial_of(unit);
        let view = PlayerView::new(self, owner);
        let crossing = match view.own_position(unit) {
            Some(here) if here.plane != target.plane => Some(Crossing::Plane),
            Some(_) if matches!(failed, NotSent::NoWay) && view.is_walker(unit) => {
                Some(Crossing::Sea)
            }
            _ => None,
        };
        let Some(crossing) = crossing else {
            return false;
        };
        let change = Change::SetCrossing {
            serial,
            crossing: Some(crossing),
        };
        self.change_task(owner, change, round);
        true
    }
}
