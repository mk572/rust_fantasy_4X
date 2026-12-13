//! The client's test suite, one module per failure class of `docs/f4x-client-test-design.md`.
//!
//! The crate is a binary, so the suite lives in the binary (`#[cfg(test)] mod suite;` in `main.rs`) and
//! sees what is private. The old inline tests stay beside their code. A frame runs with no window:
//! `gfx::headless` records what is drawn (`gfx.rs`).

mod c0_seam;
mod c10_art;
mod c11_play;
mod c13_time;
mod c1_control;
mod c1_lists;
mod c2_leave;
mod c3_command;
mod c4_know;
mod c5_fit;
mod c6_input;
mod c7_file;
mod c7_save;
mod c8_start;
mod c9_layout;
mod support;
