//! Renders the original's XMI songs on an emulated MT-32. Its own workspace: `mt32-rs` is LGPL and
//! the CC0 game must not link it (`docs/installer-design.md` 3.3).

pub mod driver;
pub mod ogg;
pub mod render;
pub mod startup;
pub mod xmi;
