//! The bonuses a side's standing units give every unit of the side, the bearer included: Holy
//! Bonus, Resistance to All (or a hero's Prayermaster) and a hero's Leadership, each the highest
//! level on the side, never added up (`Calc_Battlefield_Bonuses` and `Battle_Unit_Special_Stats`
//! of the original, `docs/combat.md`). The battle gathers the levels of a side
//! (`Battle::field_bonus_for`); the unit estimate (`unit_estimate.rs`) takes a unit's own.
//!
//! Tests: at the end of this file.

/// The levels of a side's bonuses: the highest of each among its standing units.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SideBonus {
    /// Holy Bonus: melee (for a unit that has a melee attack), defence and resistance.
    pub holy: i32,
    /// Resistance to All, or a hero's Prayermaster when it is higher: resistance.
    pub resist_all: i32,
    /// A hero's Leadership: melee, and a part of it for a ranged attack that is not magic, of the
    /// units it leads.
    pub leadership: i32,
}

/// What a unit is, as far as the side bonuses ask.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Receiver {
    /// It has a melee attack of its own.
    pub melee: bool,
    /// It has a ranged attack of its own.
    pub ranged: bool,
    /// Its ranged attack is magic (Leadership does not raise it).
    pub magic_ranged: bool,
    /// Leadership leads it: not a fantastic unit, not undead.
    pub led: bool,
}

/// What the side bonuses add to a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SideBonusGain {
    pub melee: i32,
    pub ranged: i32,
    pub defense: i32,
    pub resistance: i32,
}

impl SideBonus {
    /// What these bonuses add to a unit; `leadership_ranged_percent` is the part of Leadership
    /// a ranged attack gets (`battle.ron`), `holy_ranged_percent` that of Holy Bonus (the
    /// `ranged_percent` of its row in `abilities.ron`).
    pub fn gain(
        &self,
        unit: Receiver,
        leadership_ranged_percent: i32,
        holy_ranged_percent: i32,
    ) -> SideBonusGain {
        let mut g = SideBonusGain::default();
        if self.holy > 0 && unit.melee {
            g.melee += self.holy;
        }
        if unit.ranged {
            g.ranged += self.holy * holy_ranged_percent / 100;
        }
        if self.leadership > 0 && unit.led {
            if unit.melee {
                g.melee += self.leadership;
            }
            if unit.ranged && !unit.magic_ranged {
                g.ranged += self.leadership * leadership_ranged_percent / 100;
            }
        }
        g.defense += self.holy;
        g.resistance += self.holy + self.resist_all;
        g
    }
}
