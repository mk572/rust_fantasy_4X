//! The game's one seeded random generator; it counts its draws.

use std::convert::Infallible;

use rand::{Rng, RngExt, SeedableRng, TryRng};
use rand_pcg::Pcg64Mcg;
use serde::{Deserialize, Serialize};

/// A `n` below 1 rolls 1, so an empty table never panics.
pub fn random(rng: &mut impl RngExt, n: i32) -> i32 {
    rng.random_range(1..=n.max(1))
}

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

    pub fn resume(seed: u64, draws: u64) -> Self {
        let mut rng = Self::new(seed);
        for _ in 0..draws {
            rng.inner.next_u64();
        }
        rng.draws = draws;
        rng
    }

    pub fn seed(&self) -> u64 {
        self.seed
    }

    pub fn draws(&self) -> u64 {
        self.draws
    }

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
