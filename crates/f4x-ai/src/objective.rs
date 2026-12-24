//! What objective and personality change: emphasis, not capability (`docs/archive/ai-objectives.md`).

use f4x_def::rules::ai_strategy::{EconomyLevers, StrategyAiRules};

use crate::lever::Levered;
use f4x_core::city::autobuild::Focus;
use f4x_core::player::view::PlayerView;
use f4x_core::wizard::objective::{Objective, Personality};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Like {
    Summon,
    UnitBuff,
    CityBuff,
    GlobalBuff,
    Explore,
    Holy,
    Curse,
}

pub type Focuses = (Focus, Option<Focus>);

#[derive(Debug, Clone, Copy)]
pub struct Traits {
    pub cities_wanted: usize,
    pub strike_base: usize,
    pub expanding: Focuses,
    pub settled: Focuses,
    pub split_shift: usize,
    pub lean_mana: bool,
    pub likes: &'static [Like],
    pub like_share: f32,
    pub variety: Option<(Focuses, u64)>,
    pub cast_boost: [(Like, i32); 5],
}

struct Lean {
    expanding: Focuses,
    settled: Focuses,
    lean_mana: bool,
    likes: &'static [Like],
    other: Option<Focuses>,
}

const PRAGMATIST: Lean = Lean {
    expanding: (Focus::Production, Some(Focus::Population)),
    settled: (Focus::Balanced, None),
    lean_mana: false,
    likes: &[],
    other: None,
};

const MILITARIST: Lean = Lean {
    expanding: (Focus::Production, Some(Focus::Offense)),
    settled: (Focus::Offense, Some(Focus::Production)),
    likes: &[Like::Summon, Like::UnitBuff],
    other: Some((Focus::Gold, Some(Focus::Production))),
    ..PRAGMATIST
};

const THEURGIST: Lean = Lean {
    expanding: (Focus::Production, Some(Focus::Magic)),
    settled: (Focus::Magic, Some(Focus::Population)),
    lean_mana: true,
    likes: &[Like::Holy],
    other: Some((Focus::Production, Some(Focus::Gold))),
};

const PERFECTIONIST: Lean = Lean {
    expanding: (Focus::Population, Some(Focus::Production)),
    settled: (Focus::Magic, Some(Focus::Gold)),
    lean_mana: true,
    likes: &[Like::CityBuff, Like::GlobalBuff],
    other: Some((Focus::Population, Some(Focus::Production))),
};

const EXPANSIONIST: Lean = Lean {
    expanding: (Focus::Population, Some(Focus::Production)),
    settled: (Focus::Production, Some(Focus::Population)),
    likes: &[Like::Explore],
    other: Some((Focus::Gold, Some(Focus::Production))),
    ..PRAGMATIST
};

pub(crate) fn traits_of(levers: &StrategyAiRules, objective: Option<Objective>) -> Traits {
    let table = &levers.objectives;
    let (lean, numbers) = match objective {
        None | Some(Objective::Pragmatist) => (PRAGMATIST, table.pragmatist),
        Some(Objective::Militarist) => (MILITARIST, table.militarist),
        Some(Objective::Theurgist) => (THEURGIST, table.theurgist),
        Some(Objective::Perfectionist) => (PERFECTIONIST, table.perfectionist),
        Some(Objective::Expansionist) => (EXPANSIONIST, table.expansionist),
    };
    Traits {
        cities_wanted: numbers.cities_wanted,
        strike_base: numbers.strike_base,
        expanding: lean.expanding,
        settled: lean.settled,
        split_shift: numbers.split_shift,
        lean_mana: lean.lean_mana,
        likes: lean.likes,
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

pub fn aggression_steps(difficulty: u8) -> i32 {
    i32::from(difficulty.saturating_sub(2))
}

pub fn slid(personality: Personality, difficulty: u8) -> (Personality, i32) {
    let rank = TEMPERS.iter().position(|&p| p == personality).unwrap_or(2) as i32;
    let want = rank + aggression_steps(difficulty);
    let top = TEMPERS.len() as i32 - 1;
    (TEMPERS[want.min(top) as usize], (want - top).max(0))
}

pub fn temper(personality: Personality, difficulty: u8) -> Personality {
    slid(personality, difficulty).0
}

pub fn army_bias(levers: &EconomyLevers, personality: Personality, difficulty: u8) -> i32 {
    let (shown, over) = slid(personality, difficulty);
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

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn only_the_pragmatist_keeps_every_city_alike_and_likes_every_spell_alike() -> TestResult {
        let none = traits_of(levers(), None);
        assert!(none.variety.is_none() && none.cast_boost.iter().all(|&(_, by)| by == 0));
        for o in [
            Objective::Militarist,
            Objective::Theurgist,
            Objective::Perfectionist,
            Objective::Expansionist,
        ] {
            let t = traits_of(levers(), Some(o));
            let (alt, every) = t
                .variety
                .ok_or("every objective but the pragmatist varies")?;
            assert!(every >= 2, "{o:?}");
            assert_ne!(alt, t.settled, "{o:?}");
            assert!(t.cast_boost.iter().any(|&(_, by)| by > 0), "{o:?}");
        }
        Ok(())
    }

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
        assert_eq!(t.settled, (Focus::Balanced, None));
        assert_eq!(t.split_shift, 0);
        assert!(t.likes.is_empty());
    }

    #[test]
    fn each_objective_moves_its_numbers_in_the_stated_direction() {
        let base = traits_of(levers(), Some(Objective::Pragmatist));
        assert!(
            traits_of(levers(), Some(Objective::Expansionist)).cities_wanted > base.cities_wanted
        );
        assert!(traits_of(levers(), Some(Objective::Militarist)).strike_base > base.strike_base);
        assert!(traits_of(levers(), Some(Objective::Militarist)).split_shift > 0);
        assert!(
            traits_of(levers(), Some(Objective::Perfectionist)).cities_wanted < base.cities_wanted
        );
        assert!(traits_of(levers(), Some(Objective::Theurgist)).lean_mana);
        for o in Objective::all() {
            assert!(traits_of(levers(), Some(o)).like_share <= 1.0);
        }
    }

    #[test]
    fn the_difficulty_slides_every_temper_up_and_the_top_keeps_a_bigger_army() {
        for d in 0..=2 {
            for &p in TEMPERS {
                assert_eq!(slid(p, d), (p, 0));
            }
        }
        assert_eq!(temper(Personality::Peaceful, 3), Personality::Lawful);
        assert_eq!(temper(Personality::Peaceful, 4), Personality::Chaotic);
        assert_eq!(temper(Personality::Ruthless, 4), Personality::Maniacal);
        assert_eq!(slid(Personality::Maniacal, 4), (Personality::Maniacal, 2));
        let k = levers().economy;
        assert_eq!(
            army_bias(&k, Personality::Maniacal, 4),
            army_bias(&k, Personality::Maniacal, 2) + 2
        );
        for &p in TEMPERS {
            assert!(army_bias(&k, p, 4) >= army_bias(&k, p, 2));
        }
    }

    #[test]
    fn a_crueller_temper_keeps_a_bigger_army() {
        let k = levers().economy;
        let bias: Vec<i32> = TEMPERS.iter().map(|&p| army_bias(&k, p, 2)).collect();
        assert!(bias.windows(2).all(|w| w[0] <= w[1]), "{bias:?}");
        assert!(bias[0] < 0 && bias[5] > 0);
    }
}
