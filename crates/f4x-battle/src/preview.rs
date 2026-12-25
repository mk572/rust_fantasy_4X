//! What one attack is expected to do, set up as `melee` and `shoot` do, so nobody keeps a copy of
//! the rules.

use crate::attack::{preview_attack, AttackPreview};
use crate::battle::Battle;
use crate::unit::BattleUnit;

impl Battle {
    pub fn attack_preview(
        &self,
        attacker: &BattleUnit,
        target: &BattleUnit,
        ranged: bool,
    ) -> AttackPreview {
        let rules = &self.content.rules.battle;
        let (att, def) = (attacker.id, target.id);
        if ranged {
            let (shooter, state) = self.shot_of(att, def);
            let once = preview_attack(rules, &shooter, self.units[att].figures, &state);
            let times = if attacker.is_hasted() { 2 } else { 1 };
            return once.times(times, state.figures, state.hit_points());
        }
        let (a, d) = self.melee_fighters(att, def);
        let (figures, points) = (d.state.figures, d.state.hit_points());
        let times = if a.hasted { 2 } else { 1 };
        let gaze = a.gaze.iter().map(|gaze| {
            let figures = gaze.gaze_figures(a.state.figures);
            preview_attack(rules, gaze, figures, &d.state)
        });
        let thrown = [&a.thrown, &a.thrown_second]
            .into_iter()
            .flatten()
            .map(|thrown| {
                preview_attack(rules, thrown, a.state.figures, &d.state)
                    .times(times, figures, points)
            });
        let first = gaze
            .chain(thrown)
            .reduce(|one, two| one.plus(two, figures, points));
        let swings = if a.hasted { 2 } else { 1 };
        let blows = preview_attack(rules, &a.melee, a.state.figures, &d.state)
            .times(swings, figures, points);
        let Some(first) = first else {
            return blows;
        };
        first.plus(blows, figures, points)
    }
}
