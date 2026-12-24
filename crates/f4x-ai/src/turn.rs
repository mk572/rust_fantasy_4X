//! Where a turn stands when it stops at an attack.

use f4x_core::map::Position;
use f4x_core::world::serial::Serial;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    Done,
    Fighting,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum After {
    Fight {
        band: Vec<Serial>,
        from: Position,
        lent: Vec<Serial>,
    },
    Assault {
        site: Position,
        force: Vec<Serial>,
        strength: f32,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Pass {
    pub cities: Vec<Position>,
    pub rest: Vec<(Position, Vec<Serial>)>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Fought {
    pub lost: bool,
    pub cleared: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct TurnState {
    pub stage: u8,
    pub dispatch: u8,
    pub pass: Option<Pass>,
    pub after: Vec<After>,
    pub fought: Fought,
    pub blocked: Vec<(String, u32, String)>,
    pub tower_blocked: Vec<f4x_core::map::Plane>,
    pub missions_reset: u32,
}
