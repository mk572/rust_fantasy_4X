//! Deterministic game simulation without I/O: all changes go through [`world::World::apply`].

pub use hecs::Entity;

pub mod battle;
#[cfg(any(test, feature = "testutil"))]
pub mod check;
pub mod city;
pub mod diplomacy;
pub mod fast;
pub mod feature;
pub mod hero;
pub mod hook;
pub mod item;
pub mod map;
pub mod path_grid;
pub mod player;
pub mod rules;
pub mod spell;
pub mod threat;
pub mod turn;
pub mod unit;
pub mod wizard;
pub mod world;
pub mod world_event;
