//! Big Red Button (Warlord): a unit blows itself up. Every other unit on its square or next to it,
//! of either side, loses `self_destruct.damage_per_figure` hit points for each figure it has left,
//! its defence ignored, and the unit is destroyed. It can be set off only at `at_most_percent` of its
//! hit points or fewer (`Battle::check_unit_cast`). `COSpell.CAS`, "Self-destruction protocol".
//!
//! Tests: `tests/it/c15_self_destruct.rs`.

use crate::attack::unblockable;
use crate::battle::{Battle, BattleEvent};
use crate::map;

impl Battle {
    /// The unit `host` blows up.
    pub(crate) fn self_destruct(&mut self, host: usize) -> Vec<BattleEvent> {
        let at = self.units[host].cell;
        let per_figure = self.content.rules.battle.self_destruct.damage_per_figure;
        let mut events = Vec::new();
        for id in 0..self.units.len() {
            let u = &self.units[id];
            if id == host || !u.is_active() || map::distance(u.cell, at) > 1 {
                continue;
            }
            let mut state = u.defender_state(&self.content.rules, self.field_bonus_for(u));
            let points = per_figure * state.figures as i32;
            let lost = unblockable(&mut state, points);
            self.units[id].set_from(&state);
            self.units[id].record(lost);
            events.push(BattleEvent::SpellDamaged {
                unit: id,
                dealt: lost.points,
                kills: lost.kills,
            });
            if !self.units[id].is_active() {
                events.push(BattleEvent::UnitDied { unit: id });
            }
        }
        self.units[host].kill();
        self.units[host].status = crate::unit::Status::Dead;
        events.push(BattleEvent::UnitDied { unit: host });
        events
    }
}
