//! Budding (Warlord): a goblin unit buds a copy of itself on a free square. The bud is a unit of the
//! kind the spell names, made from its definition with what the host has for good (its
//! enchantments and what its spells gave it) and none of what it earned or carries; it has the
//! host's share of wounds and never more hit points than the host; it is a reinforcement
//! (`BattleUnit::is_reinforcement`: it has no overland unit, `source`): it exists in this battle only, and a Warboss's horde does not
//! count it. `COSpell.CAS` from line 29 is the source; its branch for a unit's own cast (a level 3
//! unit with a random Chaos Channels mark) reads as a leftover of the test of the spell, the help
//! text and the item branch (`-999999`) are what we follow.
//!
//! Tests: `tests/it/c15_bud.rs`.

use f4x_def::rules::UnitId;

use crate::battle::{Battle, BattleEvent};
use crate::map::Pos;

impl Battle {
    /// The unit `host` buds a `kind` on `cell`.
    pub(crate) fn bud(&mut self, host: usize, kind: UnitId, cell: Pos) -> Vec<BattleEvent> {
        let side = self.units[host].side;
        let bud = self.units[host].bud_of(&self.content.rules, kind, side);
        let id = self.add_summoned(side, bud, cell);
        let lost = self.units[host].bud_wounds(&self.units[id]);
        self.units[id].set_lost(lost);
        vec![BattleEvent::Summoned { unit: id }]
    }
}
