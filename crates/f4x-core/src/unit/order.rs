//! Standing orders: a walk or road work a unit has under way, and how the world carries it out
//! (`docs/game-flow.md` 3.2). An order is kept in its owner's army ledger. A walk moves its unit
//! as it is given and again at the end of each of the owner's turns; a road is worked on at the
//! start of the turn (`map/road.rs`). What a unit is for is its task (`unit/task.rs`), which
//! orders nothing about by itself.
//!
//! Tests: in `tests/it/c9_order.rs`.

use crate::map::road::RoadWork;
use crate::map::Position;
use crate::player::{PlayerId, MONSTERS};
use crate::unit::ledger::{self, ArmyLedger};
use crate::unit::movement::{Entry, MoveError};
use crate::unit::Standby;
use crate::world::rng::GameRng;
use crate::world::{Event, Rejection, World};

/// What a unit has under way.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Order {
    /// Walk this path (the first entry is the next square).
    GoTo(Vec<Position>),
    /// Build a road, one square after another.
    Road(RoadWork),
}

impl Order {
    /// Whether the order ends when its unit sees an enemy it had not seen when it got it: road
    /// work does, a walk goes on.
    pub fn ends_on_sight(&self) -> bool {
        matches!(self, Order::Road(_))
    }

    /// The order after a step along its path.
    fn stepped(mut self) -> Self {
        if let Order::GoTo(path) = &mut self {
            if !path.is_empty() {
                path.remove(0);
            }
        }
        self
    }
}

/// Why an order ended before it was done, when no step was refused (`Event::OrderOver`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderEnd {
    /// A unit saw monsters, or a unit of a player at war with its owner, that it had not seen.
    EnemySeen,
}

impl OrderEnd {
    /// The key of its sentence in `content/text`.
    pub fn key(self) -> &'static str {
        match self {
            Self::EnemySeen => "order.end_enemy_seen",
        }
    }
}

/// When a standing order is walked: it says what a walk may do on its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Walk {
    /// As it is given, which is the player's own move: a go-to may ask for a battle.
    Given,
    /// At the end of the owner's turn: the units never attack by themselves.
    TurnEnd,
}

impl World {
    /// `Command::GoTo`.
    pub(crate) fn go_to(
        &mut self,
        units: &[hecs::Entity],
        to: Position,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        match self.order_path(units, to) {
            Some(path) => {
                self.set_order(units, Order::GoTo(path));
                self.follow_orders(units, Walk::Given, rng)
            }
            None => vec![Event::Rejected(Rejection::NoPath(
                self.why_no_path_for(units, to),
            ))],
        }
    }

    /// The path of an order, from the tower square of the destination's plane when the stack
    /// stands in a tower (`start_from_tower_on`).
    fn order_path(&mut self, units: &[hecs::Entity], to: Position) -> Option<Vec<Position>> {
        self.start_from_tower_on(units, to);
        // A player plans over what it knows (task 953); the monsters know the whole map.
        match units.first().and_then(|&u| self.units().unit_owner(u)) {
            Some(owner) if owner != MONSTERS => {
                crate::player::view::PlayerView::new(self, owner).plan_path(units, to)
            }
            _ => self.find_path(units, to),
        }
    }

    /// Whether a walk planned over squares its owner had not explored still holds: no square of
    /// the rest of the way that the owner has explored is one the group cannot enter (task 953).
    fn walk_holds(&self, group: &[hecs::Entity], owner: PlayerId, path: &[Position]) -> bool {
        let Some(grid) = self.stack_grid(group) else {
            return true;
        };
        let Some(mut before) = group.first().and_then(|&u| self.units().unit_position(u)) else {
            return true;
        };
        let width = grid.width();
        let square = |p: Position| p.y * width + p.x;
        for &next in path {
            if self.is_explored(owner, next)
                && grid.step_cost(square(before), square(next)).is_none()
            {
                return false;
            }
            before = next;
        }
        true
    }

    /// A walk over squares its owner had not explored when it was planned plans its way again
    /// from where it stands, when what it has seen since shows the way is not open (task 953).
    /// The walk goes on over the old way when there is no new one: its next step then meets
    /// what is there and stops.
    fn replan_walk(&mut self, group: &[hecs::Entity]) {
        let Some(&lead) = group.first() else {
            return;
        };
        let (Some(owner), Some(Order::GoTo(path))) = (
            self.units().unit_owner(lead),
            ledger::order_of(&self.ecs, lead),
        ) else {
            return;
        };
        let Some(&to) = path.last() else {
            return;
        };
        if owner == MONSTERS || self.walk_holds(group, owner, &path) {
            return;
        }
        let planned = crate::player::view::PlayerView::new(self, owner).plan_path(group, to);
        if let Some(new) = planned {
            for &u in group {
                ledger::advance_order(&self.ecs, u, Order::GoTo(new.clone()));
            }
        }
    }

    /// Give the units an order, in place of whatever they had been told. An order that ends on
    /// sight starts with the enemies they see now, which do not end it.
    pub(crate) fn set_order(&mut self, units: &[hecs::Entity], order: Order) {
        let seen = if order.ends_on_sight() {
            self.in_sight_of(units, |me, them| self.is_enemy(me, them))
        } else {
            Vec::new()
        };
        for &u in units {
            self.strip::<Standby>(u);
            ledger::give_order(&self.ecs, u, order.clone(), &seen);
        }
    }

    /// Monsters, and players at war with `me`.
    fn is_enemy(&self, me: PlayerId, them: PlayerId) -> bool {
        them == MONSTERS || self.treaty(me, them) == crate::diplomacy::Treaty::War
    }

    /// An order that ends on sight ends for the units that walk together when one of them sees an
    /// enemy none of them knew of.
    pub(crate) fn end_orders_on_sight(&mut self, events: &mut Vec<Event>) {
        let mut watchers: Vec<hecs::Entity> = self
            .ecs
            .query::<(hecs::Entity, &ArmyLedger)>()
            .iter()
            .flat_map(|(_, ledger)| {
                ledger
                    .ordered()
                    .filter(|(_, order)| order.ends_on_sight())
                    .map(|(unit, _)| unit)
                    .collect::<Vec<_>>()
            })
            .collect();
        if watchers.is_empty() {
            return;
        }
        self.units().sort_by_serial(&mut watchers);
        let sighted = self.serials_seen_by(&watchers, |me, them| self.is_enemy(me, them));
        for (watcher, enemies) in sighted {
            // Ended with its group already.
            let Some(order) = ledger::order_of(&self.ecs, watcher) else {
                continue;
            };
            let known = ledger::seen_of(&self.ecs, watcher);
            if enemies.iter().all(|enemy| known.contains(enemy)) {
                continue;
            }
            let (Some(player), Some(at)) = (
                self.units().unit_owner(watcher),
                self.units().unit_position(watcher),
            ) else {
                continue;
            };
            let group: Vec<hecs::Entity> = self
                .units()
                .player_units(player)
                .into_iter()
                .filter(|&u| {
                    self.units().unit_position(u) == Some(at)
                        && ledger::order_of(&self.ecs, u).as_ref() == Some(&order)
                })
                .collect();
            for &u in &group {
                ledger::end_order(&self.ecs, u);
            }
            events.push(Event::OrderOver {
                player,
                units: group,
                at,
                why: OrderEnd::EnemySeen,
            });
        }
    }

    /// End the orders of units that are moved by hand or by a spell.
    pub(crate) fn end_orders_of_moved(&mut self, units: &[hecs::Entity]) {
        for &u in units {
            ledger::end_order(&self.ecs, u);
        }
    }

    /// The units of `player` with a standing order walk on, oldest first: what the end of the
    /// turn does.
    pub(crate) fn walk_orders(&mut self, player: PlayerId, rng: &mut GameRng) -> Vec<Event> {
        let ordered: Vec<hecs::Entity> = self
            .player_entity(player)
            .and_then(|p| self.ecs.get::<&ArmyLedger>(p).ok())
            .map(|ledger| ledger.ordered().map(|(unit, _)| unit).collect())
            .unwrap_or_default();
        self.follow_orders(&ordered, Walk::TurnEnd, rng)
    }

    /// Advance each listed unit along its standing order as far as its moves allow.
    fn follow_orders(
        &mut self,
        units: &[hecs::Entity],
        walk: Walk,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        // Units sharing a tile and an order walk together.
        let mut groups: Vec<(Order, Vec<hecs::Entity>)> = Vec::new();
        for &u in units {
            let Some(pos) = self.units().unit_position(u) else {
                continue;
            };
            let Some(order) = ledger::order_of(&self.ecs, u) else {
                continue;
            };
            // A road is worked on at the start of the turn.
            if matches!(order, Order::Road(_)) {
                continue;
            }
            match groups
                .iter_mut()
                .find(|(o, g)| *o == order && self.units().unit_position(g[0]) == Some(pos))
            {
                Some((_, g)) => g.push(u),
                None => groups.push((order, vec![u])),
            }
        }
        // A group whose next square is full waits for the others to move (they may be the ones
        // standing on it) and tries again; what is still blocked when nothing more moves has its
        // order end with the reason, as before. So a column of big stacks walking one way clears
        // from its head, whatever the order of their serial numbers.
        let mut waiting: Vec<Vec<hecs::Entity>> = groups.into_iter().map(|(_, g)| g).collect();
        loop {
            let mut blocked = Vec::new();
            let mut moved = false;
            for group in waiting {
                let (went, stuck) = self.follow_group(&group, walk, false, &mut events, rng);
                moved |= went;
                if stuck {
                    blocked.push(group);
                }
            }
            if blocked.is_empty() || !moved {
                for group in blocked {
                    self.follow_group(&group, walk, true, &mut events, rng);
                }
                break;
            }
            waiting = blocked;
        }
        events
    }

    /// One group of units that walk together, as far as its moves and its path go. Returns
    /// whether it moved, and whether it stopped for lack of room on the next square
    /// (`StackFull`, `NoRoom`): unless `last`, such a group keeps its order for another try;
    /// with `last` its order ends with the reason.
    fn follow_group(
        &mut self,
        group: &[hecs::Entity],
        walk: Walk,
        last: bool,
        events: &mut Vec<Event>,
        rng: &mut GameRng,
    ) -> (bool, bool) {
        let (mut went, mut stuck) = (false, false);
        // The lead unit of a group may have been lost to a battle that an earlier group's
        // move brought on: then the group has no order to follow any more.
        while let Some(order) = ledger::order_of(&self.ecs, group[0]) {
            // A stack that settled in a vacant lair on the last step is gone from the map.
            let Some(from) = self.units().unit_position(group[0]) else {
                self.end_group(group);
                break;
            };
            let owner = self.units().unit_owner(group[0]);
            let next = match &order {
                Order::GoTo(path) => path.first().copied(),
                Order::Road(_) => break,
            };
            let Some(next) = next else {
                self.end_group(group);
                break;
            };
            match self.order_step(group, next, walk == Walk::Given) {
                Ok(Entry::Free) => {
                    went = true;
                    for &u in group {
                        if let Some(order) = ledger::order_of(&self.ecs, u) {
                            ledger::advance_order(&self.ecs, u, order.stepped());
                        }
                    }
                    events.push(Event::UnitsMoved {
                        units: group.to_vec(),
                        from,
                        to: next,
                    });
                    self.replan_walk(group);
                    events.extend(self.collect_site(group, next, rng));
                    // A walk of several steps may pass what no longer shows at its end.
                    self.end_patrols_on_sight();
                    self.end_orders_on_sight(events);
                }
                Ok(Entry::Site(lair)) => {
                    went = true;
                    events.push(Event::SiteEncounter {
                        units: group.to_vec(),
                        from,
                        to: next,
                        lair,
                    });
                    self.end_group(group);
                    break;
                }
                Ok(Entry::Hostile(defenders)) => {
                    went = true;
                    events.extend(self.hostile_entry(group, from, next, defenders, rng));
                    self.end_group(group);
                    break;
                }
                Err(MoveError::NoMovesLeft) => break,
                Err(MoveError::StackFull | MoveError::NoRoom) if !last => {
                    stuck = true;
                    break;
                }
                Err(why) => {
                    // The order is over, and the caller is told why.
                    if let Some(player) = owner {
                        events.push(Event::OrderFailed {
                            player,
                            units: group.to_vec(),
                            at: from,
                            to: next,
                            why,
                        });
                    }
                    self.end_group(group);
                    break;
                }
            }
        }
        (went, stuck)
    }

    fn end_group(&mut self, group: &[hecs::Entity]) {
        for &u in group {
            ledger::end_order(&self.ecs, u);
        }
    }

    /// One step of a walk for an order: unless the player is making the move, it starts no fight.
    fn order_step(
        &mut self,
        units: &[hecs::Entity],
        to: Position,
        may_fight: bool,
    ) -> Result<Entry, MoveError> {
        match self.move_stack(units, to) {
            Ok(Entry::Hostile(_) | Entry::Site(_)) if !may_fight => Err(MoveError::WouldFight),
            step => step,
        }
    }
}
