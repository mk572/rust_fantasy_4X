//! Budding (Warlord), after `COSpell.CAS` from line 29. Its branch for a unit's own cast reads as a
//! test leftover; we follow the help text and the item branch.

use f4x_def::rules::UnitId;

use crate::battle::{Battle, BattleEvent};
use crate::map::Pos;

impl Battle {
    pub(crate) fn bud(&mut self, host: usize, kind: UnitId, cell: Pos) -> Vec<BattleEvent> {
        let side = self.units[host].side;
        let bud = self.units[host].bud_of(&self.content.rules, kind, side);
        let id = self.add_summoned(side, bud, cell);
        let lost = self.units[host].bud_wounds(&self.units[id]);
        self.units[id].set_lost(lost);
        vec![BattleEvent::Summoned { unit: id }]
    }
}
