//! A wizard casting in a battle: skill, reserve, cost by range, aim.

use f4x_def::half_int::HalfInt;

use crate::map::Pos;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BattleCaster {
    #[serde(default)]
    pub skill: i32,
    pub skill_left: i32,
    pub mana: HalfInt,
    pub range: i32,
    pub cast_this_turn: bool,
    pub budget: Option<HalfInt>,
    pub upkeep: HalfInt,
}

impl BattleCaster {
    pub fn new(skill: i32, mana: i32, range: i32) -> Self {
        Self::with_mana(skill, HalfInt::from_int(mana.max(0)), range)
    }

    pub fn with_mana(skill: i32, mana: HalfInt, range: i32) -> Self {
        Self {
            skill: skill.max(0),
            skill_left: skill.max(0),
            mana: if mana < 0 { HalfInt::from_int(0) } else { mana },
            range: range.max(1),
            cast_this_turn: false,
            budget: None,
            upkeep: HalfInt::from_int(0),
        }
    }

    pub fn mana_for(&self, skill: i32) -> HalfInt {
        HalfInt::from_int(skill.saturating_mul(self.range)).percent(10)
    }

    pub fn affordable(&self) -> i32 {
        let skill_for = |mana: HalfInt| (mana.max(HalfInt::ZERO) * 10).floor() / self.range;
        let by_budget = self.budget.map_or(i32::MAX, skill_for);
        self.skill_left.min(skill_for(self.mana)).min(by_budget)
    }
}

/// `Combat_Casting_Cost_Multiplier`.
pub fn range_percent(
    range: &f4x_def::rules::CastingRange,
    distance: Option<u32>,
    counted: impl FnOnce(i32) -> i32,
) -> i32 {
    let distance = distance.unwrap_or(range.far);
    if distance == 0 {
        return range.at_fortress;
    }
    let distance = u32::try_from(counted(i32::try_from(distance).unwrap_or(i32::MAX))).unwrap_or(0);
    let passed = range.beyond.iter().filter(|&&t| distance > t).count();
    match passed.checked_sub(1).and_then(|i| range.values.get(i)) {
        Some(&value) => value,
        None => range.base + range.step * passed as i32,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SpellAim {
    None,
    Unit(usize),
    UnitTo(usize, f4x_def::map::Position),
    Tile(Pos),
}
