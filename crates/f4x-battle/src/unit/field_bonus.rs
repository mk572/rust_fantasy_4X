//! What the battlefield enchantments ask of a unit's numbers.

use f4x_def::rules::battle_number::StatBonus;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::Rules;

use crate::attack::{Combatant, DefenderState};

use super::BattleUnit;
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub struct FieldBonus {
    pub melee: i32,
    pub ranged: i32,
    pub defense: i32,
    pub resistance: i32,
    pub hits: i32,
    pub to_hit: i32,
    pub to_block: i32,
    pub hit_sides: i32,
    pub block_sides: i32,
    pub magical: bool,
    pub invisible: bool,
    pub blur: bool,
    /// Added to the to-hit of shots and thrown weapons, and of breath, alone.
    pub shot_to_hit: i32,
    pub breath_to_hit: i32,
    /// The same in sides of the combat die.
    pub shot_sides: i32,
    pub breath_sides: i32,
}

impl FieldBonus {
    pub fn add(&mut self, bonus: StatBonus, melee: bool, ranged: bool) {
        if melee {
            self.melee += bonus.melee;
        }
        if ranged {
            self.ranged += bonus.ranged;
        }
        self.defense += bonus.defense;
        self.resistance += bonus.resistance;
        self.to_hit += bonus.to_hit;
        self.to_block += bonus.to_block;
    }
}

impl BattleUnit {
    pub fn is_fantastic(&self) -> bool {
        (self.realm.is_some() && self.sentient_path().is_none()) || self.surged
    }
}

#[derive(Debug, Clone, Copy)]
pub struct UnitNow<'a> {
    unit: &'a BattleUnit,
    bonus: FieldBonus,
}

impl<'a> UnitNow<'a> {
    pub fn new(unit: &'a BattleUnit, bonus: FieldBonus) -> Self {
        Self { unit, bonus }
    }

    pub fn bonus(&self) -> FieldBonus {
        self.bonus
    }

    pub fn unit(&self) -> &'a BattleUnit {
        self.unit
    }

    pub fn melee(&self) -> i32 {
        (self.unit.own_melee + self.bonus.melee).max(0)
    }

    pub fn ranged(&self) -> i32 {
        if self.unit.own_ranged <= 0 {
            return 0;
        }
        (self.unit.own_ranged + self.bonus.ranged).max(0)
    }

    pub fn thrown(&self) -> i32 {
        if self.unit.own_thrown <= 0 {
            return 0;
        }
        (self.unit.own_thrown + self.bonus.ranged).max(0)
    }

    pub fn thrown_second(&self) -> i32 {
        if self.unit.own_thrown_second <= 0 {
            return 0;
        }
        (self.unit.own_thrown_second + self.bonus.ranged).max(0)
    }

    pub fn gaze(&self) -> i32 {
        if self.unit.own_gaze <= 0 {
            return 0;
        }
        (self.unit.own_gaze + self.bonus.ranged).max(0)
    }

    pub fn defense(&self) -> i32 {
        (self.unit.own_defense + self.bonus.defense).max(0)
    }

    pub fn resistance(&self) -> i32 {
        (self.unit.own_resistance + self.bonus.resistance).max(0)
    }

    pub fn to_hit(&self) -> i32 {
        self.unit.own_to_hit + self.bonus.to_hit
    }

    pub fn to_block(&self) -> i32 {
        self.unit.own_to_block + self.bonus.to_block
    }

    pub fn hit_chance(&self, die: f4x_def::rules::CombatDie) -> f32 {
        die.odds_by(self.to_hit() * die.plus_sides + self.bonus.hit_sides)
    }

    pub fn block_chance(&self, die: f4x_def::rules::CombatDie) -> f32 {
        die.odds_by(self.to_block() * die.plus_sides + self.bonus.block_sides)
    }

    pub fn flag(&self, flag: UnitFlag) -> bool {
        self.unit.flag(flag) || (flag == UnitFlag::MagicalWeapon && self.bonus.magical)
    }

    pub fn is_invisible(&self) -> bool {
        self.unit.flag(UnitFlag::Invisible) || self.bonus.invisible
    }

    pub fn blur(&self) -> bool {
        self.bonus.blur
    }

    pub fn defender_state(&self, rules: &Rules) -> DefenderState {
        self.unit.defender_state(rules, self.bonus)
    }

    pub fn body_state(&self) -> DefenderState {
        self.unit.body_state(self.bonus)
    }

    pub fn web_strength(&self, rules: &Rules) -> i32 {
        self.unit.web_strength(rules, self.bonus)
    }

    pub fn melee_combatant(&self, rules: &Rules, magic_exceptions: bool) -> Combatant {
        self.unit
            .melee_combatant(rules, magic_exceptions, self.bonus)
    }

    pub fn thrown_second_combatant(
        &self,
        rules: &Rules,
        magic_exceptions: bool,
    ) -> Option<Combatant> {
        self.unit
            .thrown_second_combatant(rules, magic_exceptions, self.bonus)
    }

    pub fn gaze_combatant(&self, rules: &Rules, magic_exceptions: bool) -> Option<Combatant> {
        self.unit
            .gaze_combatant(rules, magic_exceptions, self.bonus)
    }

    pub fn thrown_combatant(&self, rules: &Rules, magic_exceptions: bool) -> Option<Combatant> {
        self.unit
            .thrown_combatant(rules, magic_exceptions, self.bonus)
    }
}

impl std::ops::Deref for UnitNow<'_> {
    type Target = BattleUnit;

    fn deref(&self) -> &BattleUnit {
        self.unit
    }
}
