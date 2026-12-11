//! The cities, kept by the world so that `Economy::city_at` and the lists of cities need not
//! query every city (tasks 966 and 967, the city counterpart of `unit/occupancy.rs`): the city on
//! each square, and every city with its square and owner.
//!
//! A city never moves: it enters the index when it is founded (`World::found_city`) or loaded,
//! changes its owner in `World::set_owner`, and leaves it when it is removed
//! (`World::despawn_with_spells`).
//! The index is not saved; it is built afresh from the cities at each round end
//! (`World::end_round`) and on a load. `check::world_problems` compares the whole index with one
//! built afresh (`city-index`); `F4X_CHECK_SQUARES=1` compares every answer with a scan of all
//! cities.
//!
//! Tests: `world_problems` and its negative test in `check.rs`; `tests/it/c9_city.rs` founds, takes and razes cities.

use crate::city::City;
use crate::fast::FastMap;
use crate::map::Position;
use crate::player::Owner;
use f4x_def::id::Serial;

fn key(ecs: &hecs::World, e: hecs::Entity) -> (Serial, u32) {
    (ecs.get::<&Serial>(e).map_or(Serial(0), |s| *s), e.id())
}

/// A city, its square and the entity of its owner (`Economy::city_rows`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CityRow {
    pub city: hecs::Entity,
    pub at: Position,
    pub owner: hecs::Entity,
    /// Its place in the order oldest first (`UnitView::sort_by_serial`).
    pub key: (Serial, u32),
}

#[derive(Default, Debug)]
pub struct CityIndex {
    squares: FastMap<Position, hecs::Entity>,
    /// Every city, in no order.
    rows: Vec<CityRow>,
    /// Where each city is in `rows`.
    slot: FastMap<hecs::Entity, usize>,
}

impl CityIndex {
    /// The index of every city of `ecs`.
    pub(crate) fn build(ecs: &hecs::World) -> Self {
        let mut index = CityIndex::default();
        for (city, (_, at, owner)) in ecs
            .query::<(hecs::Entity, (&City, &Position, &Owner))>()
            .iter()
        {
            index.founded(ecs, city, *at, owner.0);
        }
        index
    }

    /// A city stands on `at` now, owned by the player entity `owner`.
    pub(crate) fn founded(
        &mut self,
        ecs: &hecs::World,
        city: hecs::Entity,
        at: Position,
        owner: hecs::Entity,
    ) {
        self.squares.insert(at, city);
        let row = CityRow {
            city,
            at,
            owner,
            key: key(ecs, city),
        };
        match self.slot.get(&city) {
            Some(&i) => self.rows[i] = row,
            None => {
                self.slot.insert(city, self.rows.len());
                self.rows.push(row);
            }
        }
    }

    /// The city `city` that stood on `at` is gone.
    pub(crate) fn razed(&mut self, city: hecs::Entity, at: Position) {
        if self.squares.get(&at) == Some(&city) {
            self.squares.remove(&at);
        }
        if let Some(i) = self.slot.remove(&city) {
            self.rows.swap_remove(i);
            if let Some(moved) = self.rows.get(i) {
                self.slot.insert(moved.city, i);
            }
        }
    }

    /// The city `city` is the player entity `owner`'s now.
    pub(crate) fn owned_by(&mut self, city: hecs::Entity, owner: hecs::Entity) {
        if let Some(&i) = self.slot.get(&city) {
            self.rows[i].owner = owner;
        }
    }

    /// Every city with its square and owner, in no order; with `F4X_CHECK_SQUARES` checked against
    /// a scan.
    pub(crate) fn rows(&self, ecs: &hecs::World) -> &[CityRow] {
        if crate::unit::occupancy::checking() {
            let mut kept = self.rows.clone();
            let mut scan = scan_rows(ecs);
            kept.sort_by_key(|r| r.city.to_bits());
            scan.sort_by_key(|r| r.city.to_bits());
            assert_eq!(
                kept, scan,
                "the city index differs from the cities (task 967)"
            );
        }
        &self.rows
    }

    /// The city on `at`; with `F4X_CHECK_SQUARES` checked against a scan of all cities.
    pub(crate) fn at(&self, ecs: &hecs::World, at: Position) -> Option<hecs::Entity> {
        let city = self.squares.get(&at).copied();
        if crate::unit::occupancy::checking() {
            let scan = ecs
                .query::<(hecs::Entity, (&City, &Position))>()
                .iter()
                .find(|(_, (_, p))| **p == at)
                .map(|(e, _)| e);
            assert_eq!(
                city, scan,
                "the city index differs from the cities at {at:?} (task 966)"
            );
        }
        city
    }

    /// Where the index differs from one built afresh from the cities: the city on a square, the
    /// list of cities, or where a city is in the list (for `check::world_problems`).
    #[cfg(any(test, feature = "testutil"))]
    pub(crate) fn differences(&self, ecs: &hecs::World) -> Vec<String> {
        let fresh = CityIndex::build(ecs);
        let mut out = Vec::new();
        let mut squares: Vec<Position> = self
            .squares
            .keys()
            .chain(fresh.squares.keys())
            .copied()
            .collect();
        squares.sort_by_key(|p| (p.plane as u8, p.y, p.x));
        squares.dedup();
        for at in squares {
            let (kept, there) = (self.squares.get(&at), fresh.squares.get(&at));
            if kept != there {
                out.push(format!(
                    "at {at:?} it lists {kept:?}, the city there is {there:?}"
                ));
            }
        }
        let mut scan = scan_rows(ecs);
        scan.sort_by_key(|r| r.key);
        let mut kept = self.rows.clone();
        kept.sort_by_key(|r| r.key);
        for r in kept.iter().filter(|r| !scan.contains(r)) {
            out.push(format!("it lists {r:?}, no such city"));
        }
        for r in scan.iter().filter(|r| !kept.contains(r)) {
            out.push(format!("it lacks {r:?}"));
        }
        let slots_hold = self.slot.len() == self.rows.len()
            && self
                .rows
                .iter()
                .enumerate()
                .all(|(i, r)| self.slot.get(&r.city) == Some(&i));
        if !slots_hold {
            out.push(format!("its slots {:?} do not match its rows", self.slot));
        }
        out
    }
}

/// Every city with its square and owner, by a query of the cities.
pub(crate) fn scan_rows(ecs: &hecs::World) -> Vec<CityRow> {
    ecs.query::<(hecs::Entity, (&City, &Position, &Owner))>()
        .iter()
        .map(|(city, (_, at, o))| CityRow {
            city,
            at: *at,
            owner: o.0,
            key: key(ecs, city),
        })
        .collect()
}
