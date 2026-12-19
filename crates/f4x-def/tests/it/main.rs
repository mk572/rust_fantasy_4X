//! The tests of f4x-def, by the five failure classes of `docs/f4x-def-test-design.md`.
//!
//! One test program for the crate (one module per class), so the crate links once.

mod c10_patch;
mod c11_alias;
mod c12_shipped_mods;
mod c13_unit;
mod c1_content;
mod c2_loading;
mod c3_drift;
mod c4_values;
mod c5_coupling;
mod c6_behaviour;
mod c7_degrade;
mod c8_setting;
mod c9_modding;
mod support;
