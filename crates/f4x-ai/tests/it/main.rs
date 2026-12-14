// The tests build worlds and play them through seats (task 906): the AI's type lint is not theirs.
#![allow(clippy::disallowed_types)]
mod c10_drift;
mod c1_seat;
mod c2_refusal;
mod c3_robust;
mod c3_situations;
mod c4_persist;
mod c5_battle;
mod c6_plans;
mod c7_coupling;
mod c8_diplomacy;
mod c9_capability;
mod mod_caster_of_magic;
mod mod_example;
mod mod_warlord;
mod mods;
mod neutral_race;
mod rounds;
mod ships;
mod start_units;
mod support;
// The small worlds of `src/testworld.rs`, built into these tests (`ships.rs`, `c3_situations.rs`).
#[allow(dead_code)]
#[path = "../../src/testworld.rs"]
mod testworld;
mod without;
