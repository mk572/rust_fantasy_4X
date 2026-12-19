//! Install Trap (Warlord): a unit sets a trap on the square it stands on. The first enemy unit that
//! ends its turn on the square, if it is on the ground (it neither flies nor is bodiless) and has no
//! Trap Immunity, is attacked by it and the trap is used up. A unit the attack hurts is trapped: it
//! cannot move or act for the turns `trap.trapped_turns` of `battle.ron` says. The state ends with
//! the battle.
//!
//! The trap is a fact of the battle that only its owner's side sees: `Battle::traps_seen_by` is the
//! one list the client draws and the AI reads (the original has no hidden things on the field, this
//! is ours; `docs/warlord.md`, "Install Trap").
//!
//! This follows Warlord's `CombatEndTurn.CAS` ("Step into the trap", "Trap expiration") and
//! `COSpell.CAS` (`SInstallTrap`): the strength is five dice for each of the most moves of the unit that
//! steps on it (at least ten), at twice the usual chance to hit, rolled against its defence as a blow that is
//! not magical.
//!
//! Tests: `tests/it/c10_magic.rs` (`install_trap_`).

use f4x_def::rules::Ability;
use rand::Rng;

use crate::attack::{process_attack, Combatant};
use crate::battle::{Battle, BattleEvent};
use crate::map::Pos;
use crate::side::Side;

/// A trap on a square of the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Trap {
    pub cell: Pos,
    /// The side that set it: it springs for the other side's units.
    pub owner: Side,
}

impl Battle {
    /// The traps `side` may see: its own.
    pub fn traps_seen_by(&self, side: Side) -> impl Iterator<Item = &Trap> {
        self.traps.iter().filter(move |t| t.owner == side)
    }

    /// Whether `side` has a trap on `cell`.
    pub fn has_trap(&self, side: Side, cell: Pos) -> bool {
        self.traps_seen_by(side).any(|t| t.cell == cell)
    }

    /// The unit sets a trap on its own square.
    pub fn set_trap(&mut self, unit: usize) -> BattleEvent {
        let (cell, owner) = (self.units[unit].cell, self.units[unit].side);
        self.traps.push(Trap { cell, owner });
        BattleEvent::TrapSet { side: owner, cell }
    }

    /// The end of a turn of `side`: the trapped units of the side count a turn down, then each unit of
    /// the side that stands on an enemy trap and can spring it does, and the trap goes.
    pub fn spring_traps(&mut self, side: Side) -> Vec<BattleEvent> {
        for u in self.units.iter_mut().filter(|u| u.side == side) {
            u.trapped = u.trapped.saturating_sub(1);
        }
        let mut events = Vec::new();
        for id in 0..self.units.len() {
            let u = &self.units[id];
            if u.side != side || !u.is_active() || !u.on_the_ground() {
                continue;
            }
            let rules = &self.content.rules;
            let immune = u
                .abilities
                .iter()
                .any(|&a: &Ability| rules.abilities.try_get(a).is_some_and(|d| d.trap_immune));
            let Some(at) = self
                .traps
                .iter()
                .position(|t| t.owner != side && t.cell == u.cell)
            else {
                continue;
            };
            if immune {
                continue;
            }
            self.traps.remove(at);
            events.extend(self.trap_attack(id));
        }
        events
    }

    /// The attack of a trap on a unit.
    fn trap_attack(&mut self, id: usize) -> Vec<BattleEvent> {
        let rules = &self.content.rules.battle;
        let trap = rules.trap;
        let moves = self.units[id].moves.floor();
        let attacker = Combatant {
            strength: (moves * trap.strength_per_move).max(trap.least_strength),
            hit_sides: rules.combat_die.sides_of_percent(trap.hit_percent_more),
            ..Combatant::default()
        };
        let bonus = self.field_bonus_for(&self.units[id]);
        let mut state = self.units[id].defender_state(&self.content.rules, bonus);
        let rng: &mut dyn Rng = &mut self.rng;
        let dmg = process_attack(&self.content.rules.battle, &attacker, 1, &mut state, rng);
        let u = &mut self.units[id];
        u.set_from(&state);
        u.record(dmg);
        let cell = u.cell;
        let held = dmg.points > 0;
        if held {
            u.trapped = trap.trapped_turns;
        }
        let mut events = vec![BattleEvent::TrapSprung {
            unit: id,
            cell,
            dealt: dmg.points,
            kills: dmg.kills,
            held,
        }];
        if !self.units[id].is_active() {
            events.push(BattleEvent::UnitDied { unit: id });
        }
        events
    }
}
