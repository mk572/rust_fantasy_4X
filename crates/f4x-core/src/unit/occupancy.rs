//! Which units stand on each square, kept by the world so that a question about one square need
//! not look at every unit (task 901, `docs/headless-ai-performance.md`).
//!
//! The ECS stays the truth: the index holds entity handles only and an answer is checked against
//! the unit's own `Position` when it is read. An entry can therefore go stale without harm (a unit
//! that died, left the map or was moved by code that does not tell the index); what must never
//! happen is a unit on a square the index does not know of. Every way a unit gets a square goes
//! through [`crate::world::World::put`] or `World::spawn_unit`, which tell the index; a load builds
//! it afresh. Test builds and `F4X_CHECK_SQUARES=1` compare every answer with a scan of all units.

use crate::fast::FastMap;
use crate::map::Position;
use crate::unit::Unit;

#[derive(Default, Debug)]
pub struct Occupancy {
    squares: FastMap<Position, Vec<hecs::Entity>>,
}

impl Occupancy {
    /// The index of every unit of `ecs`.
    pub(crate) fn build(ecs: &hecs::World) -> Self {
        let mut squares: FastMap<Position, Vec<hecs::Entity>> = FastMap::default();
        for (e, (_, at)) in ecs.query::<(&Unit, &Position)>().iter() {
            squares.entry(*at).or_default().push(e);
        }
        Occupancy { squares }
    }

    /// `entity` goes from the square `from` (none: it had no square) to `to`: it is taken off
    /// `from` and put on `to`, whose stale entries are dropped on the way. `ecs` is read only for
    /// those stale entries, so it may hold the entity on either square. Any entity that is given a
    /// square is noted, unit or not.
    pub(crate) fn moved(
        &mut self,
        entity: hecs::Entity,
        from: Option<Position>,
        to: Position,
        ecs: &hecs::World,
    ) {
        if let Some(from) = from.filter(|&f| f != to) {
            if let Some(bucket) = self.squares.get_mut(&from) {
                bucket.retain(|&e| e != entity);
                if bucket.is_empty() {
                    self.squares.remove(&from);
                }
            }
        }
        let bucket = self.squares.entry(to).or_default();
        bucket.retain(|&e| e != entity && stands_on(ecs, e, to));
        bucket.push(entity);
    }

    /// The units on `at`, in no particular order.
    pub(crate) fn units_on(&self, ecs: &hecs::World, at: Position) -> Vec<hecs::Entity> {
        let out: Vec<hecs::Entity> = match self.squares.get(&at) {
            Some(bucket) => bucket
                .iter()
                .copied()
                .filter(|&e| ecs.satisfies::<&Unit>(e).unwrap_or(false) && stands_on(ecs, e, at))
                .collect(),
            None => Vec::new(),
        };
        if checking() {
            let mut kept = out.clone();
            let mut scan: Vec<hecs::Entity> = ecs
                .query::<(&Unit, &Position)>()
                .iter()
                .filter(|(_, (_, p))| **p == at)
                .map(|(e, _)| e)
                .collect();
            kept.sort_by_key(|e| e.to_bits());
            scan.sort_by_key(|e| e.to_bits());
            assert_eq!(
                kept, scan,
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
            let n = bucket
                .iter()
                .filter(|&&e| ecs.satisfies::<&Unit>(e).unwrap_or(false) && stands_on(ecs, e, at))
                .count();
            if n > 0 {
                out.insert(at, n);
            }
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

    /// Whether the index has `entity` on `at` (for `check::world_problems`).
    #[cfg(any(test, feature = "testutil"))]
    pub(crate) fn knows(&self, entity: hecs::Entity, at: Position) -> bool {
        self.squares.get(&at).is_some_and(|b| b.contains(&entity))
    }
}

/// The counts of a scan of every unit.
pub(crate) fn scan_counts(ecs: &hecs::World) -> FastMap<Position, usize> {
    let mut count: FastMap<Position, usize> = FastMap::default();
    for (_, (_, p)) in ecs.query::<(&Unit, &Position)>().iter() {
        *count.entry(*p).or_default() += 1;
    }
    count
}

fn stands_on(ecs: &hecs::World, e: hecs::Entity, at: Position) -> bool {
    ecs.get::<&Position>(e).is_ok_and(|p| *p == at)
}

/// Whether every answer of the index is compared with a scan of all units: always in test and
/// dev builds, and with `F4X_CHECK_SQUARES` set in a release build (slow).
pub(crate) fn checking() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(debug_assertions) || *ON.get_or_init(|| std::env::var_os("F4X_CHECK_SQUARES").is_some())
}
