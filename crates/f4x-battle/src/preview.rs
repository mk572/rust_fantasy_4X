//! A preview of one attack: what the dice are expected to do. It sets the attack up as `melee`
//! and `shoot` do (`melee_fighters`, `shot_of`) and reads it with the steps `process_attack` rolls
//! (`attack::preview_attack`), so nobody else (the battle AI, a client's tooltip) keeps a copy of
//! the rules and a change to a rule moves the preview with the attack.

use crate::attack::{preview_attack, AttackPreview};
use crate::battle::Battle;
use crate::unit::BattleUnit;

impl Battle {
    /// What one attack of `attacker` on `target` is expected to do, ranged or in melee: the
    /// attacker's thrown or breath attack and its blows, the touches, gazes and poison that go with
    /// them, and a hasted attacker's second volley or swing. Nothing when the target is immune to
    /// what the attack is made of.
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
            // A gaze is made once, whatever the haste.
            let times = if attacker.is_hasted() && !shooter.special.has_gaze() {
                2
            } else {
                1
            };
            return once.times(times, state.figures, state.hit_points());
        }
        let (a, d) = self.melee_fighters(att, def);
        let (figures, points) = (d.state.figures, d.state.hit_points());
        // The thrown or breath attack comes first, with every figure the attacker has.
        let first = [&a.thrown, &a.thrown_second]
            .into_iter()
            .flatten()
            .map(|thrown| {
                let times = if a.hasted && !thrown.special.has_gaze() {
                    2
                } else {
                    1
                };
                preview_attack(rules, thrown, a.state.figures, &d.state)
                    .times(times, figures, points)
            })
            .reduce(|one, two| one.plus(two, figures, points));
        // The blows are the attacker's with every figure it has: the defender's counter-attack and the
        // first strike's order are not part of the preview.
        let swings = if a.hasted { 2 } else { 1 };
        let blows = preview_attack(rules, &a.melee, a.state.figures, &d.state)
            .times(swings, figures, points);
        let Some(first) = first else {
            return blows;
        };
        // What the thrown attack kills the blows do not meet: the sum is held to what the target has.
        first.plus(blows, figures, points)
    }
}
