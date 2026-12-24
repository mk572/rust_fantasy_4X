//! Every command the side to play may give now, spells aside (`World::legal_battle_casts`).

use f4x_def::rules::damage_type::RangedKind;

use super::{Battle, BattleCommand};
use crate::map::{distance, GRID_H, GRID_W};
use crate::side::Side;
use crate::unit::Status;

impl Battle {
    pub fn legal_commands(&self) -> Vec<BattleCommand> {
        if self.winner.is_some() {
            return Vec::new();
        }
        let side = self.active;
        let mut out = Vec::new();
        for u in self.active_units(side) {
            let unit = u.id;
            let mut moves: Vec<_> = self.reachable(unit).into_keys().collect();
            moves.sort_unstable();
            if u.moves_left > 0 {
                out.extend(moves.into_iter().map(|to| BattleCommand::Move { unit, to }));
            }
            if u.can_attack() {
                let shoots = matches!(u.ranged_kind, RangedKind::Missile | RangedKind::Magic)
                    && self.now_of(u).ranged() > 0
                    && u.ammo > 0;
                for t in self
                    .active_units(side.other())
                    .filter(|t| self.seen_by(side, t.id))
                {
                    if distance(u.cell, t.cell) == 1 {
                        out.push(BattleCommand::Attack { unit, target: t.id });
                    }
                    if shoots && !self.blocked_by_darkness(unit, t.id) {
                        out.push(BattleCommand::Shoot { unit, target: t.id });
                    }
                }
                if side == Side::Attacker && self.crushes_walls(u) {
                    for y in 0..GRID_H {
                        for x in 0..GRID_W {
                            let cell = (x, y);
                            if !self.map.has_wall(cell) {
                                continue;
                            }
                            if distance(u.cell, cell) == 1 {
                                out.push(BattleCommand::AttackWall { unit, cell });
                            }
                            if shoots {
                                out.push(BattleCommand::ShootWall { unit, cell });
                            }
                        }
                    }
                }
            }
            if u.can_merge() {
                out.push(BattleCommand::Merge { unit });
            }
            out.push(BattleCommand::Done { unit });
        }
        for u in self
            .units
            .iter()
            .filter(|u| u.side == side && u.status == Status::Merged && !u.merged_this_turn)
        {
            out.extend(
                self.free_squares()
                    .into_iter()
                    .map(|to| BattleCommand::Surface { unit: u.id, to }),
            );
        }
        out.push(BattleCommand::EndTurn);
        out.push(BattleCommand::Flee);
        out
    }
}
