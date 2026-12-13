//! What a hero's items do by themselves in a battle: Pandora's Box calls creatures, Necromancy
//! raises the side's fallen once the battle is won.

use f4x_def::rules::damage_type::DamageType;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::{AbilityDef, MovementType, Rules, UnitId, UnitKind};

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

impl Battle {
    /// Each carrier of Pandora's Box on `side` calls a random summoned creature that what is
    /// left of its box can pay.
    pub(super) fn open_boxes(&mut self, side: Side) -> Vec<BattleEvent> {
        let content = self.content.arc();
        let rules = &content.rules;
        let carriers: Vec<usize> = self.active_units(side).map(|u| u.id).collect();
        let mut events = Vec::new();
        for id in carriers {
            let u = &self.units[id];
            let left = budget(u, rules, |d| d.summons_per_level) - u.summon_spent;
            if left <= 0 {
                continue;
            }
            let creatures: Vec<(u16, i32)> = rules
                .units
                .defs()
                .iter()
                .filter(|d| d.kind == UnitKind::Summoned && d.realm.is_some())
                .filter(|d| d.movement != MovementType::Sailing)
                .map(|d| (d.num, d.cost as i32))
                .filter(|&(_, cost)| cost > 0 && cost <= left)
                .collect();
            let squares = self.edge_squares(side);
            if creatures.is_empty() || squares.is_empty() {
                continue;
            }
            let (num, cost) = creatures[self.roll(creatures.len() as u32) as usize - 1];
            let cell = squares[self.roll(squares.len() as u32) as usize - 1];
            self.units[id].summon_spent += cost;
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
