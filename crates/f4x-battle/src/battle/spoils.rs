//! Experience and fame of an ended battle (the original's rules; wiki article "Fame").

use f4x_def::id::MONSTERS;
use f4x_def::rules::{Rules, UnitKind};

use super::Battle;
use crate::unit::{BattleUnit, Status};

#[derive(Debug, Clone, Default)]
pub struct Spoils {
    pub experience: u32,
    pub winner_fame: i32,
    pub loser_fame: i32,
}

fn very_rare(rules: &Rules, u: &BattleUnit) -> bool {
    u.unit_id.is_some_and(|id| {
        let d = rules.units.get(id);
        d.kind == UnitKind::Summoned && d.cost >= rules.config.renown.rare_foe_cost
    })
}

impl Battle {
    pub fn spoils(&self, rules: &Rules) -> Spoils {
        let mut out = Spoils::default();
        let Some(winner) = self.winner else {
            return out;
        };
        if self.player_of(winner) == MONSTERS {
            return out;
        }
        let renown = &rules.config.renown;
        let fallen = |u: &&BattleUnit| u.side != winner && u.status == Status::Dead;
        let killed = self.units.iter().filter(fallen).count();
        out.experience = killed as u32 * renown.xp_per_kill;
        let point = i32::from(killed >= renown.fame_kills)
            + i32::from(
                self.units
                    .iter()
                    .filter(fallen)
                    .any(|u| very_rare(rules, u)),
            );
        out.winner_fame += point;
        out.loser_fame -= point;
        for u in self
            .units
            .iter()
            .filter(fallen)
            .filter(|u| u.source.is_some())
        {
            let Some(def) = u.unit_id.map(|id| rules.units.get(id)) else {
                continue;
            };
            if def.kind == UnitKind::Hero {
                let levels = renown.hero_levels_per_fame.max(1);
                out.loser_fame -= (rules.xp_level(def, u.sheet().xp) as i32 + levels - 1) / levels;
            }
        }
        out
    }
}

impl Battle {
    pub fn revived(&self, u: &BattleUnit) -> bool {
        u.status == Status::Dead
            && self.regenerates_at_end(u)
            && self.winner == Some(u.side)
            && u.fate() == crate::unit::Fate::Slain
    }
}
