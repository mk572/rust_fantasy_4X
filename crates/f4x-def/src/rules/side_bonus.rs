//! Side-wide unit bonuses: the highest level on the side, never added up.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SideBonus {
    pub holy: i32,
    pub resist_all: i32,
    pub leadership: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Receiver {
    pub melee: bool,
    pub ranged: bool,
    pub magic_ranged: bool,
    pub led: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SideBonusGain {
    pub melee: i32,
    pub ranged: i32,
    pub defense: i32,
    pub resistance: i32,
}

impl SideBonus {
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
