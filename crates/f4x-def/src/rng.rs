//! The game's random numbers: one seeded generator that counts what it hands out.
//!
//! All randomness in the rules comes from a [`GameRng`] (the base rule in `design.md`: logic takes
//! the pieces it needs). It is a struct of its own, kept by the game beside its
//! world: whatever draws is handed `&mut GameRng`. The count of draws is what a save keeps: a
//! loaded game replays that many values from the seed to resume the stream
//! ([`GameRng::resume`]).

use std::convert::Infallible;

use rand::{Rng, RngExt, SeedableRng, TryRng};
use rand_pcg::Pcg64Mcg;
use serde::{Deserialize, Serialize};

/// A `n` below 1 is a roll of 1, so a table that is empty or a content value of 0 never panics.
pub fn random(rng: &mut impl RngExt, n: i32) -> i32 {
    rng.random_range(1..=n.max(1))
}

/// What is written of a generator: where it started and how far it has gone.
#[derive(Serialize, Deserialize)]
struct RngState {
    seed: u64,
    draws: u64,
}

impl From<GameRng> for RngState {
    fn from(rng: GameRng) -> Self {
        Self {
            seed: rng.seed,
            draws: rng.draws,
        }
    }
}

/// The most draws a saved battle may claim: resuming replays them one by one, so a damaged count
/// would keep the game busy for good. A battle draws a few thousand.
const MOST_DRAWS: u64 = 1 << 24;

impl TryFrom<RngState> for GameRng {
    type Error = String;

    fn try_from(state: RngState) -> Result<Self, String> {
        if state.draws > MOST_DRAWS {
            return Err(format!("{} draws are too many for a battle", state.draws));
        }
        Ok(Self::resume(state.seed, state.draws))
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(into = "RngState", try_from = "RngState")]
pub struct GameRng {
    seed: u64,
    /// Values drawn so far.
    draws: u64,
    inner: Pcg64Mcg,
}

impl GameRng {
    pub fn new(seed: u64) -> Self {
        Self {
            seed,
            draws: 0,
            inner: Pcg64Mcg::seed_from_u64(seed),
        }
    }

    /// The generator of a game that has drawn `draws` values from `seed` already.
    pub fn resume(seed: u64, draws: u64) -> Self {
        let mut rng = Self::new(seed);
        for _ in 0..draws {
            rng.inner.next_u64();
        }
        rng.draws = draws;
        rng
    }

    /// The seed the game started from.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// How many values have been drawn.
    pub fn draws(&self) -> u64 {
        self.draws
    }

    /// Uniform random integer in `1..=n`.
    pub fn roll(&mut self, n: u32) -> u32 {
        (self.next_u64() % u64::from(n.max(1))) as u32 + 1
    }
}

impl TryRng for GameRng {
    type Error = Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Infallible> {
        self.draws += 1;
        Ok(self.inner.next_u32())
    }

    fn try_next_u64(&mut self) -> Result<u64, Infallible> {
        self.draws += 1;
        Ok(self.inner.next_u64())
    }

    /// Bytes are made of whole values, each counted (the inner generator fills them the same way,
    /// so the bytes are the ones it would give).
    fn try_fill_bytes(&mut self, dest: &mut [u8]) -> Result<(), Infallible> {
        let (whole, rest) = dest.as_chunks_mut::<8>();
        for chunk in whole {
            *chunk = self.next_u64().to_le_bytes();
        }
        if rest.len() > 4 {
            let n = rest.len();
            rest.copy_from_slice(&self.next_u64().to_le_bytes()[..n]);
        } else if !rest.is_empty() {
            let n = rest.len();
            rest.copy_from_slice(&self.next_u32().to_le_bytes()[..n]);
        }
        Ok(())
    }
}
