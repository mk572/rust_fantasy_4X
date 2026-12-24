//! A bank of scenarios with odds measured by the scripted AI, not guessed.

use f4x_core::battle::Side;
use f4x_def::content::Content;

use crate::env::BattleEnv;
use crate::policy;
use crate::scenario::{BattleScenario, Odds};

pub const SIMS: u64 = 4;

pub fn calibrate(content: &Content, scenario: &BattleScenario) -> Option<u32> {
    let mut wins = 0;
    for k in 0..SIMS {
        let mut s = scenario.clone();
        s.seed = scenario.seed.wrapping_add(k * 1_000_003);
        let mut env = BattleEnv::new(content, s).ok()?;
        while !env.done() {
            let c = policy::scripted_command(env.battle()?);
            env.step(c).ok()?;
        }
        wins += u32::from(env.outcome.winner == Some(Side::Attacker));
    }
    Some(wins)
}

pub fn class(wins: u32) -> Odds {
    match wins {
        0 => Odds::Overwhelmed,
        w if u64::from(w) == SIMS => Odds::Overwhelming,
        _ => Odds::Even,
    }
}

#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct Bank {
    pub scenarios: Vec<BattleScenario>,
}

impl Bank {
    pub fn to_text(&self) -> String {
        ron::ser::to_string(self).unwrap_or_default()
    }

    pub fn from_text(text: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(text)
    }

    pub fn pick(&self, k: u64) -> BattleScenario {
        let class = [Odds::Even, Odds::Overwhelming, Odds::Overwhelmed][(k % 3) as usize];
        let of: Vec<&BattleScenario> = self.scenarios.iter().filter(|s| s.odds == class).collect();
        let pool: Vec<&BattleScenario> = if of.is_empty() {
            self.scenarios.iter().collect()
        } else {
            of
        };
        let mut x = k / 3 + 0x9e37_79b9;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        pool[(x % pool.len() as u64) as usize].clone()
    }
}
