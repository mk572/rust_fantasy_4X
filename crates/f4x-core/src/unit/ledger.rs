//! The army ledger: units, orders and tasks (`docs/ecs-structure.md` 3.12).

use std::collections::{BTreeMap, BTreeSet};

use crate::hero::{Fate, Hero};
use crate::map::Position;
use crate::player::Owner;
use crate::rules::UnitId;
use crate::unit::task::{Change, Tasks};
use crate::unit::{Experience, Order, Unit};
use crate::world::serial::Serial;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Departure {
    Slain,
    Destroyed,
    LetGo,
    UsedUp,
    ChangedSides,
}

impl From<Fate> for Departure {
    fn from(fate: Fate) -> Self {
        match fate {
            Fate::Slain => Departure::Slain,
            Fate::Released => Departure::LetGo,
            Fate::Gone => Departure::Destroyed,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    Troop { kind: UnitId, xp: u32 },
    Hero(hecs::Entity),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DepartedUnit {
    pub serial: Serial,
    pub who: Who,
    pub how: Departure,
    pub at: Position,
}

#[derive(Debug, Clone)]
struct Standing {
    order: Order,
    seen: BTreeSet<Serial>,
}

#[derive(Debug, Clone, Default)]
pub struct ArmyLedger {
    living: BTreeMap<Serial, hecs::Entity>,
    orders: BTreeMap<Serial, Standing>,
    departed: Vec<DepartedUnit>,
    tasks: Tasks,
}

impl ArmyLedger {
    pub fn living(&self) -> impl Iterator<Item = hecs::Entity> + '_ {
        self.living.values().copied()
    }

    pub fn len(&self) -> usize {
        self.living.len()
    }

    pub fn is_empty(&self) -> bool {
        self.living.is_empty()
    }

    pub fn order(&self, serial: Serial) -> Option<&Order> {
        self.orders.get(&serial).map(|s| &s.order)
    }

    pub fn ordered(&self) -> impl Iterator<Item = (hecs::Entity, &Order)> + '_ {
        self.orders
            .iter()
            .filter_map(|(serial, s)| Some((*self.living.get(serial)?, &s.order)))
    }

    pub fn unit(&self, serial: Serial) -> Option<hecs::Entity> {
        self.living.get(&serial).copied()
    }

    pub fn tasks(&self) -> &Tasks {
        &self.tasks
    }

    pub fn departed(&self) -> &[DepartedUnit] {
        &self.departed
    }
}

pub(crate) fn change_tasks(ecs: &hecs::World, owner: hecs::Entity, change: Change, round: u32) {
    let ledger = ecs.get::<&mut ArmyLedger>(owner);
    debug_assert!(ledger.is_ok(), "every player has a ledger");
    if let Ok(mut ledger) = ledger {
        let ledger = &mut *ledger;
        let living = &ledger.living;
        ledger
            .tasks
            .apply(change, round, |s| living.contains_key(&s));
    }
}

pub enum TasksRef<'a> {
    Held(hecs::Ref<'a, ArmyLedger>),
    Nobody(Tasks),
}

impl std::ops::Deref for TasksRef<'_> {
    type Target = Tasks;

    fn deref(&self) -> &Tasks {
        match self {
            TasksRef::Held(ledger) => ledger.tasks(),
            TasksRef::Nobody(none) => none,
        }
    }
}

fn entry_of(ecs: &hecs::World, thing: hecs::Entity) -> Option<(hecs::Entity, Serial)> {
    let thing = ecs.entity(thing).ok()?;
    if !thing.has::<Unit>() {
        return None;
    }
    let owner = thing.get::<&Owner>()?.0;
    let serial = *thing.get::<&Serial>()?;
    Some((owner, serial))
}

pub(crate) fn enlist(ecs: &hecs::World, unit: hecs::Entity) {
    let entry = entry_of(ecs, unit);
    debug_assert!(entry.is_some(), "only a unit with an owner is enlisted");
    let Some((owner, serial)) = entry else {
        return;
    };
    let ledger = ecs.get::<&mut ArmyLedger>(owner);
    debug_assert!(ledger.is_ok(), "every player has a ledger");
    if let Ok(mut ledger) = ledger {
        ledger.living.insert(serial, unit);
    }
}

pub(crate) fn strike(ecs: &hecs::World, thing: hecs::Entity) {
    let Some((owner, serial)) = entry_of(ecs, thing) else {
        return;
    };
    if let Ok(mut ledger) = ecs.get::<&mut ArmyLedger>(owner) {
        ledger.living.remove(&serial);
        ledger.orders.remove(&serial);
        ledger.tasks.roles.keep_living(|s| s != serial);
    }
}

pub(crate) fn order_of(ecs: &hecs::World, unit: hecs::Entity) -> Option<Order> {
    let (owner, serial) = entry_of(ecs, unit)?;
    let ledger = ecs.get::<&ArmyLedger>(owner).ok()?;
    ledger.order(serial).cloned()
}

pub(crate) fn has_order(ecs: &hecs::World, unit: hecs::Entity) -> bool {
    entry_of(ecs, unit).is_some_and(|(owner, serial)| {
        ecs.get::<&ArmyLedger>(owner)
            .is_ok_and(|ledger| ledger.order(serial).is_some())
    })
}

pub(crate) fn give_order(ecs: &hecs::World, unit: hecs::Entity, order: Order, seen: &[Serial]) {
    let Some((owner, serial)) = entry_of(ecs, unit) else {
        return;
    };
    if let Ok(mut ledger) = ecs.get::<&mut ArmyLedger>(owner) {
        if ledger.living.get(&serial) == Some(&unit) {
            let seen = seen.iter().copied().collect();
            ledger.orders.insert(serial, Standing { order, seen });
        }
    }
}

pub(crate) fn advance_order(ecs: &hecs::World, unit: hecs::Entity, order: Order) {
    let Some((owner, serial)) = entry_of(ecs, unit) else {
        return;
    };
    if let Ok(mut ledger) = ecs.get::<&mut ArmyLedger>(owner) {
        if let Some(standing) = ledger.orders.get_mut(&serial) {
            standing.order = order;
        }
    }
}

pub(crate) fn seen_of(ecs: &hecs::World, unit: hecs::Entity) -> Vec<Serial> {
    let Some((owner, serial)) = entry_of(ecs, unit) else {
        return Vec::new();
    };
    ecs.get::<&ArmyLedger>(owner)
        .ok()
        .and_then(|ledger| {
            ledger
                .orders
                .get(&serial)
                .map(|s| s.seen.iter().copied().collect())
        })
        .unwrap_or_default()
}

pub(crate) fn end_order(ecs: &hecs::World, unit: hecs::Entity) {
    let Some((owner, serial)) = entry_of(ecs, unit) else {
        return;
    };
    if let Ok(mut ledger) = ecs.get::<&mut ArmyLedger>(owner) {
        ledger.orders.remove(&serial);
    }
}

pub(crate) fn transfer(ecs: &mut hecs::World, unit: hecs::Entity, to: hecs::Entity) {
    strike(ecs, unit);
    crate::world::put_in(ecs, unit, Owner(to));
    enlist(ecs, unit);
}

pub(crate) fn record(ecs: &hecs::World, unit: hecs::Entity, how: Departure) {
    let Some((owner, serial)) = entry_of(ecs, unit) else {
        return;
    };
    let who = if ecs.get::<&Hero>(unit).is_ok() {
        Who::Hero(unit)
    } else {
        let Ok(kind) = ecs.get::<&Unit>(unit).map(|u| u.0) else {
            return;
        };
        let xp = ecs.get::<&Experience>(unit).map_or(0, |x| x.0);
        Who::Troop { kind, xp }
    };
    let at = ecs.get::<&Position>(unit).map(|p| *p);
    debug_assert!(at.is_ok(), "a unit stands somewhere");
    if let Ok(at) = at {
        keep(
            ecs,
            owner,
            DepartedUnit {
                serial,
                who,
                how,
                at,
            },
        );
    }
}

pub(crate) fn keep(ecs: &hecs::World, owner: hecs::Entity, departed: DepartedUnit) {
    let ledger = ecs.get::<&mut ArmyLedger>(owner);
    debug_assert!(ledger.is_ok(), "every player has a ledger");
    if let Ok(mut ledger) = ledger {
        ledger.departed.push(departed);
    }
}
