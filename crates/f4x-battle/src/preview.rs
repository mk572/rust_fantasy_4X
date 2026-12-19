//! A preview of one attack: what the dice are expected to do. It sets the attack up as `melee`
//! and `shoot` do (`melee_fighters`, `shot_of`) and reads it with the steps `process_attack` rolls
//! (`attack::preview_attack`), so nobody else (the battle AI, a client's tooltip) keeps a copy of
//! the rules and a change to a rule moves the preview with the attack.

use crate::attack::{preview_attack, AttackPreview};
use crate::battle::Battle;
use crate::unit::BattleUnit;

impl Battle {
    /// What one attack of `attacker` on `target` is expected to do, ranged or in melee: the
    /// attacker's thrown or breath attack and its blows. Nothing when the target is immune to
    /// what the attack is made of. A hasted shooter's second volley is not counted.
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
            return preview_attack(rules, &shooter, self.units[att].figures, &state);
        }
        let (a, d) = self.melee_fighters(att, def);
        let blows = preview_attack(rules, &a.melee, a.state.figures, &d.state);
        let thrown = a
            .thrown
            .as_ref()
            .map(|t| preview_attack(rules, t, a.state.figures, &d.state))
            .unwrap_or_default();
        AttackPreview {
            hits: blows.hits + thrown.hits,
            blocked: blows.blocked + thrown.blocked,
            damage: blows.damage + thrown.damage,
            wasted: blows.wasted && (a.thrown.is_none() || thrown.wasted),
        }
    }
}
