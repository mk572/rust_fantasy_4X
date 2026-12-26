//! What objective and personality change: emphasis, not capability (`docs/archive/ai-objectives.md`).

use f4x_def::rules::ai_strategy::StrategyAiRules;

use crate::lever::Levered;
use f4x_core::player::view::PlayerView;
use f4x_core::wizard::objective::{Objective, Personality};

pub use f4x_def::rules::ai_strategy::{Focuses, Like};

#[derive(Debug, Clone)]
pub struct Traits {
    pub cities_wanted: usize,
    pub strike_base: usize,
    pub expanding: Focuses,
    pub settled: Focuses,
    pub split_shift: usize,
    pub lean_mana: bool,
    pub likes: Vec<Like>,
    pub like_share: f32,
    pub variety: Option<(Focuses, u64)>,
    pub cast_boost: [(Like, i32); 5],
}

pub(crate) fn traits_of(levers: &StrategyAiRules, objective: Option<Objective>) -> Traits {
    let (table, leanings) = (&levers.objectives, &levers.leanings);
    let (lean, numbers) = match objective {
        None | Some(Objective::Pragmatist) => (&leanings.pragmatist, table.pragmatist),
        Some(Objective::Militarist) => (&leanings.militarist, table.militarist),
        Some(Objective::Theurgist) => (&leanings.theurgist, table.theurgist),
        Some(Objective::Perfectionist) => (&leanings.perfectionist, table.perfectionist),
        Some(Objective::Expansionist) => (&leanings.expansionist, table.expansionist),
    };
    Traits {
        cities_wanted: numbers.cities_wanted,
        strike_base: numbers.strike_base,
        expanding: lean.expanding,
        settled: lean.settled,
        split_shift: numbers.split_shift,
        lean_mana: lean.lean_mana,
        likes: lean.likes.clone(),
        like_share: numbers.like_share,
        variety: lean
            .other
            .filter(|_| numbers.variety_every > 0)
            .map(|other| (other, numbers.variety_every)),
        cast_boost: [
            (Like::Summon, numbers.boost_summon),
            (Like::UnitBuff, numbers.boost_unit_buff),
            (Like::CityBuff, numbers.boost_city_buff),
            (Like::GlobalBuff, numbers.boost_global_buff),
            (Like::Curse, numbers.boost_curse),
        ],
    }
}

pub(crate) fn traits(view: &PlayerView) -> Traits {
    traits_of(view.levers(), view.wizard().and_then(|w| w.objective()))
}

const TEMPERS: &[Personality] = &[
    Personality::Peaceful,
    Personality::Lawful,
    Personality::Chaotic,
    Personality::Aggressive,
    Personality::Ruthless,
    Personality::Maniacal,
];

pub fn aggression_steps(levers: &StrategyAiRules, difficulty: u8) -> i32 {
    i32::from(difficulty.saturating_sub(levers.shared.fiercer_above_difficulty))
}

pub fn slid(
    levers: &StrategyAiRules,
    personality: Personality,
    difficulty: u8,
) -> (Personality, i32) {
    let rank = TEMPERS.iter().position(|&p| p == personality).unwrap_or(2) as i32;
    let want = rank + aggression_steps(levers, difficulty);
    let top = TEMPERS.len() as i32 - 1;
    (TEMPERS[want.min(top) as usize], (want - top).max(0))
}

pub fn temper(levers: &StrategyAiRules, personality: Personality, difficulty: u8) -> Personality {
    slid(levers, personality, difficulty).0
}

pub fn army_bias(levers: &StrategyAiRules, personality: Personality, difficulty: u8) -> i32 {
    let (shown, over) = slid(levers, personality, difficulty);
    let levers = &levers.economy;
    let base = match shown {
        Personality::Maniacal => levers.army_maniacal,
        Personality::Ruthless | Personality::Aggressive => levers.army_fierce,
        Personality::Chaotic | Personality::Lawful => 0,
        Personality::Peaceful => -levers.army_peaceful,
    };
    base + over
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::levers;

    #[test]
    fn a_wizard_without_an_objective_has_the_pragmatist_row() {
        let pragmatist = traits_of(levers(), Some(Objective::Pragmatist));
        let t = traits_of(levers(), None);
        assert_eq!(
            (t.cities_wanted, t.strike_base, t.split_shift),
            (
                pragmatist.cities_wanted,
                pragmatist.strike_base,
                pragmatist.split_shift
            )
        );
        assert_eq!((t.settled, t.likes), (pragmatist.settled, pragmatist.likes));
    }

    #[test]
    fn the_difficulty_slides_every_temper_up_and_the_top_keeps_a_bigger_army() {
        let k = levers();
        let mild = k.shared.fiercer_above_difficulty;
        for (rank, &p) in TEMPERS.iter().enumerate() {
            for difficulty in 0..=mild {
                assert_eq!(slid(k, p, difficulty), (p, 0));
            }
            for more in 1..=TEMPERS.len() {
                let want = rank + more;
                let top = TEMPERS.len() - 1;
                let (shown, over) = slid(k, p, mild + more as u8);
                assert_eq!(shown, TEMPERS[want.min(top)]);
                assert_eq!(over as usize, want.saturating_sub(top));
                assert_eq!(
                    army_bias(k, p, mild + more as u8),
                    army_bias(k, shown, mild) + over
                );
            }
        }
    }
}
