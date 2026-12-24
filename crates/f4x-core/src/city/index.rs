//! The cities, indexed by the world so lookups need not scan.

use crate::city::City;
use crate::fast::FastMap;
use crate::map::Position;
use crate::player::Owner;
use f4x_def::id::Serial;

fn key(ecs: &hecs::World, e: hecs::Entity) -> (Serial, u32) {
    (ecs.get::<&Serial>(e).map_or(Serial(0), |s| *s), e.id())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CityRow {
    pub city: hecs::Entity,
    pub at: Position,
    pub owner: hecs::Entity,
    pub key: (Serial, u32),
}

#[derive(Default, Debug)]
pub struct CityIndex {
    squares: FastMap<Position, hecs::Entity>,
    rows: Vec<CityRow>,
    slot: FastMap<hecs::Entity, usize>,
}

impl CityIndex {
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

    pub(crate) fn owned_by(&mut self, city: hecs::Entity, owner: hecs::Entity) {
        if let Some(&i) = self.slot.get(&city) {
            self.rows[i].owner = owner;
        }
    }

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
