//! What one attack is expected to do, set up as `melee` and `shoot` do. The battle AI and the
//! battle screen both read it here (`docs/combat.md`, section 2.3).

use crate::battle::Battle;
use crate::odds::{AttackPreview, EffectOdds, Sides};
use crate::unit::BattleUnit;
use f4x_def::rules::damage_type::DamageType;

impl Battle {
    pub fn attack_preview(
        &self,
        attacker: &BattleUnit,
        target: &BattleUnit,
        ranged: bool,
    ) -> AttackPreview {
        self.sides_of(attacker.id, target.id, ranged)
            .preview(&self.content.rules.battle)
    }

    /// The special effects either side may bring upon the other in the attack, each with the
    /// chance that it takes hold at least once.
    pub fn attack_effects(
        &self,
        attacker: &BattleUnit,
        target: &BattleUnit,
        ranged: bool,
    ) -> Vec<EffectOdds> {
        self.sides_of(attacker.id, target.id, ranged)
            .effects(&self.content.rules.battle)
    }

    fn sides_of(&self, att: usize, def: usize, ranged: bool) -> Sides {
        if ranged {
            let (by, on) = self.shot_of(att, def);
            let unit = &self.units[att];
            let volleys = if unit.is_hasted() && unit.ammo > 1 {
                2
            } else {
                1
            };
            return Sides::Shot {
                by: Box::new(by),
                figures: unit.figures,
                volleys,
                on: Box::new(on),
            };
        }
        let both = self.melee_fighters(att, def);
        let burns = self.burns_before_striking(att, def);
        let wall = burns.then(|| self.wall_fire()).filter(|fire| {
            let immune = &both.0.state.immunities;
            !(immune.has(DamageType::Magic) || immune.stops(fire.types()))
        });
        Sides::Melee(Box::new(both), wall)
    }
}
