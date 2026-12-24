//! Who comes back as undead after a battle.

use f4x_def::rules::damage_type::DamageType;
use f4x_def::rules::realm::Realm;
use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::{Rules, UnitKind};

use super::Battle;
use crate::unit::{BattleUnit, Fate};

impl Battle {
    pub fn is_zombified(
        &self,
        u: &BattleUnit,
        kind: Option<UnitKind>,
        zombie_mastery: bool,
        rules: &Rules,
    ) -> bool {
        self.winner.is_some()
            && u.fate() != Fate::Gone
            && !u.is_immune_to(&[DamageType::Death], rules)
            && kind.is_some_and(|k| k.is_normal() && k != UnitKind::Ship)
            && zombie_mastery
    }

    pub fn is_raised_by(
        &self,
        u: &BattleUnit,
        kind: Option<UnitKind>,
        zombie_mastery: bool,
        rules: &Rules,
    ) -> bool {
        let Some(winner) = self.winner else {
            return false;
        };
        self.is_zombified(u, kind, zombie_mastery, rules)
            || (winner != u.side
                && u.fate() == Fate::Drained
                && u.realm != Some(Realm::Death)
                && !u.is_immune_to(&[DamageType::Death], rules)
                && self.skill_raises(winner, u, rules)
                && !(u.effects(rules).contains(UnitEffect::BlackSleep)
                    && rules
                        .abilities
                        .by_num(12 /* create_undead */)
                        .is_some_and(|a| a.spares_sleepers))
                && kind.is_some_and(|k| k != UnitKind::Hero))
    }

    fn skill_raises(&self, winner: crate::Side, u: &BattleUnit, rules: &Rules) -> bool {
        let needed = u
            .abilities
            .iter()
            .filter_map(|&a| rules.abilities.try_get(a))
            .map(|d| d.raised_only_with_skill)
            .max()
            .unwrap_or(0);
        needed <= self.casters[winner.index()].as_ref().map_or(0, |c| c.skill)
    }

    pub fn undead_creator<C: Ord>(&self, cost_of: impl Fn(usize) -> Option<C>) -> Option<usize> {
        let winner = self.winner?;
        self.units
            .iter()
            .filter(|u| u.side == winner)
            .filter(|u| {
                let special = u.special_attacks();
                special.life_steal || special.create_undead
            })
            .filter_map(|u| u.source)
            .filter_map(|i| Some((i, cost_of(i)?)))
            .max_by(|a, b| a.1.cmp(&b.1))
            .map(|(i, _)| i)
    }
}
