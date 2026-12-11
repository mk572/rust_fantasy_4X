//! Which units stand on each square, kept by the world so that a question about one square need
//! not look at every unit (task 901, `docs/headless-ai-performance.md`).
//!
//! The ECS stays the truth, the index is exact within a turn and is built afresh at each round end
//! ([`Occupancy::build`], `World::end_round`). Only units are in it, and an answer is read from it
//! without a look at the ECS. Every way a unit gets a square or loses it goes through
//! [`crate::world::World::put`], `World::strip`, `World::spawn_unit` and
//! `World::despawn_with_spells`, which tell the index; a load builds it afresh. A hole lasts until
//! the round end, so `check::world_problems` compares the whole index with one built afresh
//! (`unit-index`); `F4X_CHECK_SQUARES=1` compares every answer with a scan of all units.
//!
//! Tests: `world_problems`, which the scripted plays and the AI test games run turn after turn;
//! its negative test in `check.rs`.

use crate::fast::FastMap;
use crate::map::Position;
use crate::unit::Unit;
use f4x_def::id::Serial;

/// A unit's place in the order of a square: oldest first (`UnitView::sort_by_serial`).
type Key = (Serial, u32);

fn key(ecs: &hecs::World, e: hecs::Entity) -> Key {
    (ecs.get::<&Serial>(e).map_or(Serial(0), |s| *s), e.id())
}

#[derive(Default, Debug)]
pub struct Occupancy {
    squares: FastMap<Position, Vec<(Key, hecs::Entity)>>,
}

impl Occupancy {
    /// The index of every unit of `ecs`.
    pub(crate) fn build(ecs: &hecs::World) -> Self {
        let mut squares: FastMap<Position, Vec<(Key, hecs::Entity)>> = FastMap::default();
        for (e, (_, at)) in ecs.query::<(hecs::Entity, (&Unit, &Position))>().iter() {
            squares.entry(*at).or_default().push((key(ecs, e), e));
        }
        for bucket in squares.values_mut() {
            bucket.sort_by_key(|&(k, _)| k);
        }
        Occupancy { squares }
    }

    /// `entity` goes from the square `from` (none: it had no square) to `to`: it is taken off
    /// `from` and put on `to`. Only a unit is kept; any other entity that is given a square is
    /// only taken off `from`.
    pub(crate) fn moved(
        &mut self,
        entity: hecs::Entity,
        from: Option<Position>,
        to: Position,
        ecs: &hecs::World,
    ) {
        if let Some(from) = from.filter(|&f| f != to) {
            self.removed(entity, from);
        }
        if !ecs.satisfies::<&Unit>(entity) {
            return;
        }
        let k = key(ecs, entity);
        let bucket = self.squares.entry(to).or_default();
        if let Err(place) = bucket.binary_search_by_key(&k, |&(k, _)| k) {
            bucket.insert(place, (k, entity));
        }
    }

    /// `entity` leaves the square `at` (it died, or lost its square or its unit parts).
    pub(crate) fn removed(&mut self, entity: hecs::Entity, at: Position) {
        if let Some(bucket) = self.squares.get_mut(&at) {
            bucket.retain(|&(_, e)| e != entity);
            if bucket.is_empty() {
                self.squares.remove(&at);
            }
        }
    }

    /// The units on `at`, oldest first (`UnitView::sort_by_serial`).
    pub(crate) fn units_on(&self, ecs: &hecs::World, at: Position) -> Vec<hecs::Entity> {
        let out: Vec<hecs::Entity> = self
            .squares
            .get(&at)
            .map(|bucket| bucket.iter().map(|&(_, e)| e).collect())
            .unwrap_or_default();
        if checking() {
            let mut scan: Vec<hecs::Entity> = ecs
                .query::<(hecs::Entity, (&Unit, &Position))>()
                .iter()
                .filter(|(_, (_, p))| **p == at)
                .map(|(e, _)| e)
                .collect();
            scan.sort_by_cached_key(|&e| key(ecs, e));
            assert_eq!(
                out, scan,
                "the square index differs from the units at {at:?} (task 901)"
            );
        }
        out
    }
}

impl Occupancy {
    /// How many units stand on each occupied square, from the index: no pass over every unit.
    pub(crate) fn counts(&self, ecs: &hecs::World) -> FastMap<Position, usize> {
        let mut out: FastMap<Position, usize> = FastMap::default();
        for (&at, bucket) in &self.squares {
            out.insert(at, bucket.len());
        }
        if checking() {
            assert_eq!(
                out,
                scan_counts(ecs),
                "the square index counts differ from the units (task 960)"
            );
        }
        out
    }

    /// The squares where the index differs from one built afresh from the units (a unit missing,
    /// one left behind, or the order of a square), by square (for `check::world_problems`).
    #[cfg(any(test, feature = "testutil"))]
    pub(crate) fn differences(&self, ecs: &hecs::World) -> Vec<String> {
        let fresh = Occupancy::build(ecs);
        let units = |o: &Occupancy, at| -> Vec<hecs::Entity> {
            o.squares
                .get(&at)
                .map(|b| b.iter().map(|&(_, e)| e).collect())
                .unwrap_or_default()
        };
        let mut squares: Vec<Position> = self
            .squares
            .keys()
            .chain(fresh.squares.keys())
            .copied()
            .collect();
        squares.sort_by_key(|p| (p.plane as u8, p.y, p.x));
        squares.dedup();
        squares
            .into_iter()
            .filter(|&at| units(self, at) != units(&fresh, at))
            .map(|at| {
                format!(
                    "at {at:?} it lists {:?}, the units are {:?}",
                    units(self, at),
                    units(&fresh, at)
                )
            })
            .collect()
    }
}

/// The counts of a scan of every unit.
pub(crate) fn scan_counts(ecs: &hecs::World) -> FastMap<Position, usize> {
    let mut count: FastMap<Position, usize> = FastMap::default();
    for (_, (_, p)) in ecs.query::<(hecs::Entity, (&Unit, &Position))>().iter() {
        *count.entry(*p).or_default() += 1;
    }
    count
}

/// Whether every answer of the index is compared with a scan of all units: with
/// `F4X_CHECK_SQUARES` set (slow; for soaks). Tests compare the whole index instead, in
/// `check::world_problems`: a scan for each answer took two thirds of a long AI test game.
pub(crate) fn checking() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("F4X_CHECK_SQUARES").is_some())
}
