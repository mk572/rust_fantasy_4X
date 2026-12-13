//! What a hero's items do by themselves in a battle: Pandora's Box calls creatures, Necromancy
//! raises the side's fallen once the battle is won.

use f4x_def::rules::damage_type::DamageType;
use f4x_def::rules::effects::Effect;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::{AbilityDef, Rules, Stat, UnitId, UnitKind};

use super::{Battle, BattleEvent};
use crate::unit::{BattleUnit, Fate, Status};
use crate::Side;

/// The most a unit's abilities say for `field`, times the levels of the unit.
fn budget(u: &BattleUnit, rules: &Rules, field: fn(&AbilityDef) -> i32) -> i32 {
    let per_level = u
        .abilities
        .iter()
        .filter_map(|&a| rules.abilities.try_get(a))
        .map(field)
        .max()
        .unwrap_or(0);
    per_level * (u.level() as i32 + 1)
}

/// What is left of the budget of the unit's box, `None` without a box.
fn box_left(u: &BattleUnit, rules: &Rules) -> Option<i32> {
    let budgets = u
        .abilities
        .iter()
        .filter_map(|&a| rules.abilities.try_get(a))
        .map(|d| &d.summon_budgets)
        .find(|b| !b.is_empty())?;
    let budget = budgets[u.level().min(budgets.len() - 1)];
    Some(budget - u.summon_spent)
}

fn surcharge(u: &BattleUnit, rules: &Rules) -> i32 {
    u.abilities
        .iter()
        .filter_map(|&a| rules.abilities.try_get(a))
        .map(|d| d.summon_surcharge)
        .max()
        .unwrap_or(0)
}

/// The creatures a box may call with `left` of its budget, with their casting cost.
fn box_creatures(rules: &Rules, left: i32) -> Vec<(u16, i32)> {
    let summoned: std::collections::BTreeSet<u16> = rules
        .spells
        .defs()
        .iter()
        .flat_map(|s| &s.effects)
        .filter_map(|e| match e.effect {
            Effect::Summon { unit, .. } => Some(unit.num()),
            _ => None,
        })
        .collect();
    summoned
        .into_iter()
        .map(|n| rules.units.get(UnitId::new(n)))
        .filter(|d| !d.stats.contains_key(&Stat::Transport))
        .map(|d| (d.num, d.cost as i32))
        .filter(|&(_, cost)| cost > 0 && cost <= left)
        .collect()
}

impl Battle {
    /// Each carrier of Pandora's Box on `side` calls a random creature that some spell summons
    /// (no transport) and that what is left of its budget can pay.
    pub(super) fn open_boxes(&mut self, side: Side) -> Vec<BattleEvent> {
        let content = self.content.arc();
        let rules = &content.rules;
        let carriers: Vec<usize> = self.active_units(side).map(|u| u.id).collect();
        let mut events = Vec::new();
        for id in carriers {
            let u = &self.units[id];
            let Some(left) = box_left(u, rules) else {
                continue;
            };
            let creatures = box_creatures(rules, left);
            let squares = self.edge_squares(side);
            if creatures.is_empty() || squares.is_empty() {
                continue;
            }
            let (num, cost) = creatures[self.roll(creatures.len() as u32) as usize - 1];
            let cell = squares[self.roll(squares.len() as u32) as usize - 1];
            self.units[id].summon_spent += cost + surcharge(&self.units[id], rules);
            let creature = BattleUnit::from_def(rules, UnitId::new(num), side);
            let unit = self.add_summoned(side, creature, cell);
            events.push(BattleEvent::Summoned { unit });
        }
        events
    }

    /// The fallen of the winner that its best Necromancy raises: the costliest first, as far as
    /// its budget goes. No hero, nothing destroyed for good, nothing undead or immune to death.
    pub(super) fn raised_by_necromancy(&self, rules: &Rules) -> Vec<usize> {
        let Some(winner) = self.winner else {
            return Vec::new();
        };
        let mut left = self
            .active_units(winner)
            .map(|u| budget(u, rules, |d| d.raises_own_per_level))
            .max()
            .unwrap_or(0);
        if left <= 0 {
            return Vec::new();
        }
        let mut fallen: Vec<(i32, usize)> = self
            .units
            .iter()
            .filter(|u| u.side == winner && u.status == Status::Dead && u.fate() != Fate::Gone)
            .filter(|u| u.source.is_some() && !u.undead && u.realm != Some(Realm::Death))
            .filter(|u| !u.is_immune_to(&[DamageType::Death], rules))
            .filter_map(|u| {
                let def = rules.units.get(u.unit_id?);
                (def.kind != UnitKind::Hero).then_some((def.cost as i32, u.id))
            })
            .collect();
        fallen.sort_by_key(|&(cost, id)| (std::cmp::Reverse(cost), id));
        fallen.retain(|&(cost, _)| {
            let pays = cost <= left;
            if pays {
                left -= cost;
            }
            pays
        });
        fallen.into_iter().map(|(_, id)| id).collect()
    }
}
