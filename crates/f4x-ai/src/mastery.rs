//! The power split that wins soonest by the Spell of Mastery (`docs/ai-design.md` 7).

use f4x_core::player::view::PlayerView;
use f4x_core::wizard::magic::base_casting_skill;
use f4x_def::rules::SpellId;

use crate::lever::Levered;

/// The mana, research and skill a turn that a split brings.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Yield {
    mana: f32,
    research: f32,
    skill: f32,
}

/// What a wizard still owes for the win, and what it has.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Course {
    research_left: f32,
    cost: f32,
    mana: f32,
    points: f32,
    bonus: i32,
    /// With all the power in mana, in research and in skill.
    all: [Yield; 3],
}

impl Course {
    fn of(view: &PlayerView, mastery: SpellId) -> Option<Self> {
        let magic = view.wizard()?;
        let cost = match magic.casting() {
            Some(c) if c.spell == mastery => c.remaining,
            _ => view.casting_cost(mastery),
        };
        let research_left = if magic.knows(mastery) {
            0
        } else if magic.researching() == Some(mastery) {
            magic.research_remaining()
        } else {
            view.research_cost(mastery)
        };
        // Gold is turned into mana when the casting needs it.
        let gold_income = view.budget().net_gold().floor().max(0);
        let mana_income = (gold_income * view.alchemy_percent() / 100) as f32;
        let at = |mana, research, skill| {
            let income = view.income_at_split(mana, research, skill)?;
            Some(Yield {
                mana: (income.split.mana - income.mana_upkeep).as_f32() + mana_income,
                research: income.research as f32,
                skill: income.split.skill as f32,
            })
        };
        let gold = (view.treasury().gold.floor() - view.levers().magic.gold_kept).max(0);
        let from_gold = gold * view.alchemy_percent() / 100;
        let points = magic.skill_points();
        Some(Self {
            research_left: research_left.max(0) as f32,
            cost: cost.max(0) as f32,
            mana: view.treasury().mana.as_f32() + from_gold as f32,
            points: points as f32,
            bonus: magic.casting_skill(&view.content().rules) - base_casting_skill(points, 0),
            all: [at(100, 0, 0)?, at(0, 100, 0)?, at(0, 0, 100)?],
        })
    }

    fn at(&self, split: [i32; 3]) -> Yield {
        let sum = |f: fn(&Yield) -> f32| -> f32 {
            self.all
                .iter()
                .zip(split)
                .map(|(y, share)| f(y) * share as f32 / 100.0)
                .sum()
        };
        Yield {
            mana: sum(|y| y.mana),
            research: sum(|y| y.research),
            skill: sum(|y| y.skill),
        }
    }

    /// The turns the casting takes, if it ends before `limit`.
    fn casting_turns(&self, mut mana: f32, mut points: f32, y: Yield, limit: f32) -> Option<f32> {
        let mut left = self.cost;
        let mut turns = 0.0;
        while left > 0.0 {
            turns += 1.0;
            if turns >= limit {
                return None;
            }
            let skill = base_casting_skill(points as i32, self.bonus) as f32;
            let paid = skill.min(mana).min(left).max(0.0);
            left -= paid;
            mana += y.mana - paid;
            points += y.skill;
        }
        Some(turns)
    }

    /// The split for this turn that wins soonest, and the turns it takes; none without a way to win.
    fn best(&self, step: i32) -> Option<([i32; 3], f32)> {
        let shares = || (0..=100).rev().step_by(step.max(1) as usize);
        let casting: Vec<[i32; 3]> = shares().map(|skill| [100 - skill, 0, skill]).collect();
        let mut best: Option<([i32; 3], f32)> = None;
        let mut limit = LONGEST;
        if self.research_left <= 0.0 {
            for &split in &casting {
                if let Some(t) = self.casting_turns(self.mana, self.points, self.at(split), limit) {
                    limit = t;
                    best = Some((split, t));
                }
            }
            return best;
        }
        for research in shares() {
            for skill in shares().filter(|s| s + research <= 100) {
                let split = [100 - research - skill, research, skill];
                let y = self.at(split);
                if y.research <= 0.0 {
                    continue;
                }
                let turns = (self.research_left / y.research).ceil();
                let mana = self.mana + turns * y.mana;
                if turns >= limit || mana < 0.0 {
                    continue;
                }
                let points = self.points + turns * y.skill;
                for &then in &casting {
                    if let Some(t) = self.casting_turns(mana, points, self.at(then), limit - turns)
                    {
                        limit = turns + t;
                        best = Some((split, limit));
                    }
                }
            }
        }
        best
    }
}

/// No plan looks further ahead than this many turns.
const LONGEST: f32 = 10_000.0;

pub(crate) fn split(view: &PlayerView, mastery: SpellId) -> Option<[i32; 3]> {
    Course::of(view, mastery)?
        .best(view.levers().split.split_step)
        .map(|(split, _)| split)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn course(research_left: f32, mana: f32, points: f32) -> Course {
        let only = |mana, research, skill| Yield {
            mana,
            research,
            skill,
        };
        Course {
            research_left,
            cost: 15_000.0,
            mana,
            points,
            bonus: 0,
            all: [
                only(1000.0, 0.0, 0.0),
                only(0.0, 1000.0, 0.0),
                only(0.0, 0.0, 1000.0),
            ],
        }
    }

    #[test]
    fn a_rich_wizard_that_casts_puts_all_power_in_skill() {
        let best = course(0.0, 50_000.0, 10_000.0).best(5);
        assert_eq!(best.map(|(s, _)| s), Some([0, 0, 100]));
    }

    #[test]
    fn a_skilled_wizard_without_mana_puts_its_power_in_mana() {
        let split = course(0.0, 0.0, 4_000_000.0).best(5).map(|(s, _)| s);
        assert!(split.is_some_and(|s| s[0] > s[2]), "{split:?}");
    }

    #[test]
    fn a_wizard_with_mana_and_skill_enough_researches_with_all_its_power() {
        let best = course(100_000.0, 50_000.0, 4_000_000.0).best(5);
        assert_eq!(best.map(|(s, _)| s), Some([0, 100, 0]));
    }

    #[test]
    fn the_split_found_wins_no_later_than_any_fixed_one() {
        for (research, mana, points) in [
            (300_000.0, 0.0, 2_500.0),
            (300_000.0, 20_000.0, 40_000.0),
            (20_000.0, 500.0, 10_000.0),
        ] {
            let c = course(research, mana, points);
            let (_, turns) = c.best(5).expect("a way to win");
            let y = c.at([15, 65, 20]);
            let first = (research / y.research).ceil();
            let fixed = c
                .casting_turns(
                    mana + first * y.mana,
                    points + first * y.skill,
                    c.at([50, 0, 50]),
                    LONGEST,
                )
                .map(|t| t + first);
            assert!(
                fixed.is_none_or(|f| turns <= f),
                "{turns} against {fixed:?}"
            );
        }
    }

    #[test]
    fn without_power_there_is_no_plan() {
        let mut c = course(1000.0, 0.0, 0.0);
        c.all = [Yield {
            mana: 0.0,
            research: 0.0,
            skill: 0.0,
        }; 3];
        assert_eq!(c.best(5), None);
    }
}
