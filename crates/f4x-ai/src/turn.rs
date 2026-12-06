//! Where a turn stands when it stops at an attack (task 942).
//!
//! An attack the master is to fight begins its battle and gives control back: the turn stops, the
//! master fights the battle, and `play` is called again in the same turn. So the AI keeps what it
//! was doing as state, not in the loops of a call: the stage of the turn, the stage of the
//! dispatcher, the stacks that are still to attack, and what a fight leaves to do once it is over.
//! Whatever follows from the world (the jobs read it afresh) is not kept.
//!
//! Tests: in `attack.rs` (a turn run both ways).

use f4x_core::map::Position;
use f4x_core::world::serial::Serial;
use serde::{Deserialize, Serialize};

/// Whether a job went through or stopped at an attack to go on after its battle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    Done,
    /// A battle is open; the job is called again when it is over.
    Fighting,
}

/// What a fight leaves for the AI to do when it is over.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) enum After {
    /// An attack on units or a city: the winners are off their ship's boarding tile, and a
    /// garrison that went out goes home.
    Fight {
        band: Vec<Serial>,
        from: Position,
        lent: Vec<Serial>,
    },
    /// The assault on a site: the force that went in, and the strength it went with.
    Assault {
        site: Position,
        force: Vec<Serial>,
        strength: f32,
    },
}

/// One pass of the attacks: the stacks that have not been looked at yet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct Pass {
    /// The own cities when the pass began.
    pub cities: Vec<Position>,
    /// The stacks still to look at, in order, each with its units.
    pub rest: Vec<(Position, Vec<Serial>)>,
}

/// What the battle that stopped the turn came to, told by the events the master reported
/// ([`crate::Ai::notice`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Fought {
    /// The AI's side lost it.
    pub lost: bool,
    /// The AI cleared a site in it.
    pub cleared: bool,
}

/// The turn in progress.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct TurnState {
    /// The stage of the turn (`Ai::play_kept`) to go on from.
    pub stage: u8,
    /// The stage of the dispatcher (`dispatch::run`) to go on from.
    pub dispatch: u8,
    /// The pass of attacks that stopped at a battle.
    pub pass: Option<Pass>,
    /// What the open battle leaves to do, oldest first.
    pub after: Vec<After>,
    pub fought: Fought,
    /// The walking orders the game stopped for lack of room, to be sent again when the jobs have
    /// moved (`Ai::retry_blocked`): the line that sent each (file, line) and the order as text.
    /// Kept here while the turn waits, so that a save taken then has them.
    pub blocked: Vec<(String, u32, String)>,
    /// The planes where a rival's city blocks the clearing of towers this turn (`raid.rs`).
    pub tower_blocked: Vec<f4x_core::map::Plane>,
    /// The units whose mission the dispatcher found over this turn, counted in the audit.
    pub missions_reset: u32,
}
