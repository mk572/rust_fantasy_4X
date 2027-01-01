//! Big Red Button (Warlord; `COSpell.CAS`, "Self-destruction protocol").

use rand::RngExt as _;

use crate::attack::unblockable;
use crate::battle::{Battle, BattleEvent};
use crate::map;

impl Battle {
    pub(crate) fn self_destruct(&mut self, host: usize) -> Vec<BattleEvent> {
        let at = self.units[host].cell;
        let per_figure = self.content.rules.battle.self_destruct.damage_per_figure;
        let mut events = Vec::new();
        for id in 0..self.units.len() {
            let u = &self.units[id];
            if id == host || !u.is_active() || map::distance(u.cell, at) > 1 {
                continue;
            }
            let points = per_figure * u.figures as i32;
            events.extend(self.wound_unblocked(id, points));
        }
        self.units[host].kill();
        self.units[host].status = crate::unit::Status::Dead;
        events.push(BattleEvent::UnitDied { unit: host });
        events
    }

    /// Random damage, up to the hit points of a figure, to every unit on the square and next to it.
    pub(crate) fn shrapnel(&mut self, at: map::Pos) -> Vec<BattleEvent> {
        let mut events = Vec::new();
        for id in 0..self.units.len() {
            let u = &self.units[id];
            if !u.is_active() || map::distance(u.cell, at) > 1 {
                continue;
            }
            let points = self.rng.random_range(0..=u.hits.max(0));
            if points > 0 {
                events.extend(self.wound_unblocked(id, points));
            }
        }
        events
    }

    /// The unit loses these hit points, whatever its armor.
    pub(crate) fn wound_unblocked(&mut self, id: usize, points: i32) -> Vec<BattleEvent> {
        let u = &self.units[id];
        let mut state = u.defender_state(&self.content.rules, self.field_bonus_for(u));
        let lost = unblockable(&mut state, points);
        self.units[id].set_from(&state);
        self.units[id].record(lost);
        let mut events = vec![BattleEvent::SpellDamaged {
            unit: id,
            dealt: lost.points,
            kills: lost.kills,
        }];
        if !self.units[id].is_active() {
            events.push(BattleEvent::UnitDied { unit: id });
        }
        events
    }
}
