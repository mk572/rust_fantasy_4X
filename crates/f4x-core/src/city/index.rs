//! The city on each square, kept by the world so that `Economy::city_at` need not look at every
//! city (task 966, the city counterpart of `unit/occupancy.rs`).
//!
//! A city never moves and never changes its square: it enters the index when it is founded
//! (`World::spawn_city`) or loaded, and leaves it when it is removed (`World::despawn_with_spells`).
//! The index is not saved; it is built afresh from the cities at each round end
//! (`World::end_round`) and on a load. Test builds and `F4X_CHECK_SQUARES=1` compare every answer
//! with a scan of all cities.

use crate::city::City;
use crate::fast::FastMap;
use crate::map::Position;

#[derive(Default, Debug)]
pub struct CityIndex {
    squares: FastMap<Position, hecs::Entity>,
}

impl CityIndex {
    /// The index of every city of `ecs`.
    pub(crate) fn build(ecs: &hecs::World) -> Self {
        let mut squares = FastMap::default();
        for (e, (_, at)) in ecs.query::<(&City, &Position)>().iter() {
            squares.insert(*at, e);
        }
        CityIndex { squares }
    }

    /// A city stands on `at` now.
    pub(crate) fn founded(&mut self, entity: hecs::Entity, at: Position) {
        self.squares.insert(at, entity);
    }

    /// The city `entity` that stood on `at` is gone.
    pub(crate) fn razed(&mut self, entity: hecs::Entity, at: Position) {
        if self.squares.get(&at) == Some(&entity) {
            self.squares.remove(&at);
        }
    }

    /// The city on `at`; in test builds checked against a scan of all cities.
    pub(crate) fn at(&self, ecs: &hecs::World, at: Position) -> Option<hecs::Entity> {
        let city = self.squares.get(&at).copied();
        if crate::unit::occupancy::checking() {
            let scan = ecs
                .query::<(&City, &Position)>()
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

    /// Whether the index has `entity` on `at` (for `check::world_problems`).
    #[cfg(any(test, feature = "testutil"))]
    pub(crate) fn knows(&self, entity: hecs::Entity, at: Position) -> bool {
        self.squares.get(&at) == Some(&entity)
    }
}
