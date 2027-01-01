//! The scripted unit orders; [`baseline_command`] stays as the yardstick.

use super::lever::levers;
use crate::rank::Rank;
use f4x_battle::battle::{Battle, BattleCommand, RangedKind};
use f4x_battle::map::squares::Squares;
use f4x_battle::map::{distance, Pos};
use f4x_battle::odds::AttackPreview;
use f4x_battle::{BattleUnit, Side};
use f4x_def::half_int::HalfInt;

fn closest_enemy<'a>(battle: &'a Battle, unit: &BattleUnit) -> Option<&'a BattleUnit> {
    battle
        .active_units(unit.side.other())
        .filter(|e| battle.seen_by(unit.side, e.id))
        .min_by_key(|e| (distance(unit.cell, e.cell), e.id))
}

fn can_shoot(battle: &Battle, unit: &BattleUnit) -> bool {
    let unit = battle.now_of(unit);
    matches!(unit.ranged_kind, RangedKind::Missile | RangedKind::Magic)
        && unit.ranged() > 0
        && unit.ammo > 0
}

fn route(battle: &Battle, unit: &BattleUnit, to: Pos) -> Vec<Pos> {
    let reach = battle
        .map
        .reachable_as(unit.cell, HalfInt::from_int(5_000), unit.mover(), &|_| {
            false
        });
    let mut path = Vec::new();
    let mut at = to;
    while at != unit.cell {
        let Some(&(_, from)) = reach.get(&at) else {
            return Vec::new();
        };
        path.push(at);
        at = from;
    }
    path.reverse();
    path
}

fn wall_order(battle: &Battle, unit: &BattleUnit, enemy: &BattleUnit) -> Option<BattleCommand> {
    if unit.side != Side::Attacker || !battle.crushes_walls(unit) || !unit.can_attack() {
        return None;
    }
    let walls = battle.map.standing_walls();
    if walls.is_empty() || battle.map.is_breached() || distance(unit.cell, enemy.cell) == 1 {
        return None;
    }
    if let Some(&cell) = walls
        .iter()
        .filter(|&&w| distance(unit.cell, w) == 1)
        .min_by_key(|&&w| (distance(w, enemy.cell), w))
    {
        return Some(BattleCommand::AttackWall {
            unit: unit.id,
            cell,
        });
    }
    let target = *walls
        .iter()
        .min_by_key(|&&w| (distance(w, enemy.cell), w))?;
    let to = battle
        .reachable(unit.id)
        .entries()
        .filter(|&(p, _)| distance(p, target) == 1)
        .min_by_key(|&(p, cost)| (distance(p, enemy.cell), cost, p))
        .map(|(p, _)| p)?;
    (unit.moves_left > 0).then_some(BattleCommand::Move { unit: unit.id, to })
}

/// Every order spends part of a turn or ends it, so repeating it terminates.
pub fn baseline_command(battle: &Battle) -> BattleCommand {
    let side = battle.active;
    for unit in battle.active_units(side) {
        if unit.moves_left == 0 {
            continue;
        }
        let Some(enemy) = closest_enemy(battle, unit) else {
            return BattleCommand::EndTurn;
        };
        if let Some(order) = wall_order(battle, unit, enemy) {
            return order;
        }
        if unit.can_attack() {
            if distance(unit.cell, enemy.cell) == 1 {
                return BattleCommand::Attack {
                    unit: unit.id,
                    target: enemy.id,
                };
            }
            if can_shoot(battle, unit) && !battle.blocked_by_darkness(unit.id, enemy.id) {
                return BattleCommand::Shoot {
                    unit: unit.id,
                    target: enemy.id,
                };
            }
        }
        if unit.moves_left > 0 {
            if battle.map.is_walled() {
                let reach = battle.reachable(unit.id);
                let furthest = route(battle, unit, enemy.cell)
                    .into_iter()
                    .rfind(|p| reach.contains_key(p));
                if let Some(to) = furthest {
                    return BattleCommand::Move { unit: unit.id, to };
                }
            } else {
                let here = distance(unit.cell, enemy.cell);
                let best: Option<(Pos, HalfInt)> = battle
                    .reachable(unit.id)
                    .entries()
                    .min_by_key(|&(p, cost)| (distance(p, enemy.cell), cost, p));
                if let Some((to, _)) = best {
                    if distance(to, enemy.cell) < here {
                        return BattleCommand::Move { unit: unit.id, to };
                    }
                }
            }
        }
        return BattleCommand::Done { unit: unit.id };
    }
    BattleCommand::EndTurn
}

pub fn worth(battle: &Battle, u: &BattleUnit) -> f32 {
    battle.unit_worth(u)
}

pub fn expected_damage(
    battle: &Battle,
    attacker: &BattleUnit,
    target: &BattleUnit,
    ranged: bool,
) -> f32 {
    likely_damage(battle, &battle.attack_preview(attacker, target, ranged))
}

fn likely_damage(battle: &Battle, preview: &AttackPreview) -> f32 {
    let dealt = preview.dealt;
    if preview.wasted {
        return dealt.damage;
    }
    dealt
        .damage
        .max(dealt.hits * levers(&battle.content).orders.least_hit_share)
}

/// What a unit counts for as a target or as a loss: one that shoots does its harm from afar.
fn stake(battle: &Battle, unit: &BattleUnit) -> f32 {
    let threat = if can_shoot(battle, unit) {
        levers(&battle.content).orders.shooter_threat
    } else {
        1.0
    };
    worth(battle, unit) * threat
}

fn share_of(damage: f32, unit: &BattleUnit) -> f32 {
    (damage / unit.hit_points().max(1) as f32).min(1.0)
}

fn attack_value(battle: &Battle, attacker: &BattleUnit, target: &BattleUnit, ranged: bool) -> f32 {
    let damage = expected_damage(battle, attacker, target, ranged);
    share_of(damage, target) * stake(battle, target)
}

/// What an attack does to the enemy, less what it costs the attacker.
#[derive(Debug, Clone, Copy)]
struct Exchange {
    harm: f32,
    net: f32,
}

fn exchange(battle: &Battle, by: &BattleUnit, on: &BattleUnit, ranged: bool) -> Exchange {
    let preview = battle.attack_preview(by, on, ranged);
    let harm = share_of(likely_damage(battle, &preview), on) * stake(battle, on);
    let cost = share_of(preview.taken.damage, by) * stake(battle, by);
    Exchange {
        harm,
        net: harm - cost * levers(&battle.content).orders.own_loss_share,
    }
}

/// Whether striking now is better than letting the enemies beside the unit strike it. An enemy that would not strike
/// either is left alone by a defender; an attacker has only so many turns.
fn better_strike(battle: &Battle, unit: &BattleUnit, beside: &[&BattleUnit], net: f32) -> bool {
    if net >= 0.0 {
        return true;
    }
    let theirs = beside
        .iter()
        .filter(|e| !can_shoot(battle, e))
        .map(|e| exchange(battle, e, unit, false).net)
        .fold(0.0, f32::max);
    if theirs > 0.0 {
        net >= -theirs
    } else {
        unit.side == Side::Attacker
    }
}

fn field_worth(battle: &Battle, side: Side) -> f32 {
    battle.active_units(side).map(|u| worth(battle, u)).sum()
}

fn hopeless(battle: &Battle, side: Side) -> bool {
    let (mine, theirs) = (field_worth(battle, side), field_worth(battle, side.other()));
    let ratio = levers(&battle.content).orders.flee_strength_ratio;
    battle.active_units(side).count() > 1 && theirs > mine * ratio
}

pub fn merge_order(battle: &Battle) -> Option<BattleCommand> {
    let side = battle.active;
    let on_field = battle.active_units(side).count();
    let orders = levers(&battle.content).orders;
    battle
        .active_units(side)
        .filter(|u| u.can_merge())
        .find(|u| {
            let left = u.health();
            let threatened = battle.active_units(side.other()).any(|e| {
                distance(u.cell, e.cell) <= orders.merge_reach
                    && expected_damage(battle, e, u, can_shoot(battle, e)) > 0.0
            });
            let alone = on_field <= 1;
            threatened
                && (left < orders.merge_dying_health || (left < orders.merge_hurt_health && !alone))
        })
        .map(|u| BattleCommand::Merge { unit: u.id })
}

pub fn surface_order(battle: &Battle) -> Option<BattleCommand> {
    let side = battle.active;
    let unit = battle.units.iter().find(|u| {
        u.side == side && u.status == f4x_battle::Status::Merged && !u.merged_this_turn
    })?;
    let enemies: Vec<&BattleUnit> = battle.active_units(side.other()).collect();
    let free = battle.free_squares();
    let hurt = unit.health() < levers(&battle.content).orders.surface_far_health;
    let to = if hurt || enemies.is_empty() {
        free.iter().copied().max_by_key(|&p| {
            (
                enemies
                    .iter()
                    .map(|e| distance(p, e.cell))
                    .min()
                    .unwrap_or(0),
                std::cmp::Reverse(p),
            )
        })
    } else {
        let mut best: Option<(f32, std::cmp::Reverse<usize>, Pos)> = None;
        for &p in &free {
            let mut at = unit.clone();
            at.cell = p;
            let near: Vec<&&BattleUnit> = enemies
                .iter()
                .filter(|e| distance(p, e.cell) == 1)
                .collect();
            let blow = near
                .iter()
                .map(|e| attack_value(battle, &at, e, false))
                .fold(0.0, f32::max);
            let key = (blow, std::cmp::Reverse(near.len()), p);
            if blow > 0.0 && best.as_ref().is_none_or(|b| (key.0, key.1) > (b.0, b.1)) {
                best = Some(key);
            }
        }
        best.map(|b| b.2).or_else(|| {
            free.iter().copied().min_by_key(|&p| {
                enemies
                    .iter()
                    .map(|e| distance(p, e.cell))
                    .min()
                    .unwrap_or(0)
            })
        })
    }?;
    Some(BattleCommand::Surface { unit: unit.id, to })
}

fn worth_running(battle: &Battle, side: Side) -> bool {
    let saved: f32 = battle
        .active_units(side)
        .map(|u| {
            let loss = battle.flight_loss_percent(u).min(100);
            worth(battle, u) * (100 - loss) as f32 / 100.0
        })
        .sum();
    let least = levers(&battle.content).orders.flee_least_saved;
    saved > 0.0 && saved >= field_worth(battle, side) * least
}

fn sallies(battle: &Battle) -> bool {
    let ratio = levers(&battle.content).orders.sally_strength_ratio;
    field_worth(battle, Side::Defender) >= field_worth(battle, Side::Attacker) * ratio
}

pub fn retreat(battle: &Battle) -> Option<BattleCommand> {
    let side = battle.active;
    (hopeless(battle, side) && worth_running(battle, side)).then_some(BattleCommand::Flee)
}

pub fn next_command(battle: &Battle) -> BattleCommand {
    let _held = battle.hold();
    let side = battle.active;
    for unit in battle.active_units(side) {
        if unit.moves_left == 0 {
            continue;
        }
        let enemies: Vec<&BattleUnit> = battle
            .active_units(side.other())
            .filter(|e| battle.seen_by(side, e.id))
            .collect();
        let Some(&nearest) = enemies
            .iter()
            .min_by_key(|e| (distance(unit.cell, e.cell), e.id))
        else {
            return BattleCommand::EndTurn;
        };
        if let Some(order) = wall_order(battle, unit, nearest) {
            return order;
        }
        let shooter = can_shoot(battle, unit);
        let adjacent = enemies.iter().any(|e| distance(unit.cell, e.cell) == 1);
        if unit.can_attack() {
            let beside: Vec<&BattleUnit> = enemies
                .iter()
                .copied()
                .filter(|e| distance(unit.cell, e.cell) == 1)
                .collect();
            let melee = beside
                .iter()
                .map(|e| (exchange(battle, unit, e, false).net, e.id))
                .max_by(|a, b| a.0.rank_cmp(&b.0).then(b.1.cmp(&a.1)));
            let shot = if shooter {
                enemies
                    .iter()
                    .filter(|e| !battle.blocked_by_darkness(unit.id, e.id))
                    .map(|e| (exchange(battle, unit, e, true).net, e.id))
                    .max_by(|a, b| a.0.rank_cmp(&b.0).then(b.1.cmp(&a.1)))
            } else {
                None
            };
            match (melee, shot) {
                (Some((m, target)), Some((s, _))) if m >= s => {
                    return BattleCommand::Attack {
                        unit: unit.id,
                        target,
                    }
                }
                (_, Some((_, target))) => {
                    return BattleCommand::Shoot {
                        unit: unit.id,
                        target,
                    }
                }
                (Some((m, target)), None) => {
                    return if better_strike(battle, unit, &beside, m) {
                        BattleCommand::Attack {
                            unit: unit.id,
                            target,
                        }
                    } else {
                        BattleCommand::Done { unit: unit.id }
                    }
                }
                (None, None) => {}
            }
        }
        let behind_walls = side == Side::Defender
            && battle.map.is_walled()
            && !battle.map.is_breached()
            && battle.map.in_city_area(unit.cell)
            && !sallies(battle);
        let has_shot = shooter
            && enemies
                .iter()
                .any(|e| !battle.blocked_by_darkness(unit.id, e.id));
        if unit.moves_left == 0 || (has_shot && !adjacent) || behind_walls {
            return BattleCommand::Done { unit: unit.id };
        }
        let blows: Vec<(Exchange, &BattleUnit)> = enemies
            .iter()
            .map(|&e| (exchange(battle, unit, e, false), e))
            .collect();
        if !blows.iter().any(|(blow, _)| blow.harm > 0.0)
            && field_worth(battle, side.other()) > field_worth(battle, side)
        {
            return BattleCommand::Done { unit: unit.id };
        }
        let ways = Ways::of(battle, unit);
        let goal = blows
            .iter()
            .map(|&(blow, e)| {
                let way = ways.to(e.cell);
                // A loss does not shrink with the way to it.
                let score = if blow.net > 0.0 {
                    blow.net / (1.0 + way.unwrap_or(distance(unit.cell, e.cell) as f32))
                } else {
                    blow.net
                };
                ((way.is_some(), score), e)
            })
            .max_by(|(a, e), (b, f)| {
                let order = a.0.cmp(&b.0).then(a.1.rank_cmp(&b.1));
                order.then(f.id.cmp(&e.id))
            })
            .map_or(nearest, |(_, e)| e);
        if let Some(to) = ways.approach(battle, unit, goal.cell) {
            return BattleCommand::Move { unit: unit.id, to };
        }
        return BattleCommand::Done { unit: unit.id };
    }
    BattleCommand::EndTurn
}

type Search = Squares<(HalfInt, Pos)>;

/// Every way over the field for a unit, round whatever it cannot cross.
struct Ways {
    /// As if no unit stood in the way; none for a unit that needs no way.
    bare: Option<Search>,
}

impl Ways {
    fn search(battle: &Battle, unit: &BattleUnit, occupied: &dyn Fn(Pos) -> bool) -> Search {
        let far = HalfInt::from_int(5_000);
        battle
            .map
            .reachable_as(unit.cell, far, unit.mover(), occupied)
    }

    fn of(battle: &Battle, unit: &BattleUnit) -> Ways {
        Ways {
            bare: (!unit.moves_instantly()).then(|| Ways::search(battle, unit, &|_| false)),
        }
    }

    /// The square beside the goal that is the shortest way off, with the moves it takes.
    fn beside(search: &Search, goal: Pos) -> Option<(HalfInt, Pos)> {
        (-1..=1)
            .flat_map(|dy| (-1..=1).map(move |dx| (goal.0 + dx, goal.1 + dy)))
            .filter(|&p| p != goal)
            .filter_map(|p| search.get(&p).map(|&(cost, _)| (cost, p)))
            .min()
    }

    /// The moves it takes to stand beside the goal; none where no way leads there.
    fn to(&self, goal: Pos) -> Option<f32> {
        match &self.bare {
            Some(bare) => Ways::beside(bare, goal).map(|(cost, _)| cost.as_f32()),
            None => Some(0.0),
        }
    }

    /// The square to walk to in this turn.
    fn approach(&self, battle: &Battle, unit: &BattleUnit, goal: Pos) -> Option<Pos> {
        let reach = battle.reachable(unit.id);
        let Some(bare) = &self.bare else {
            return reach
                .entries()
                .min_by_key(|&(p, cost)| (distance(p, goal), cost, p))
                .filter(|&(p, _)| distance(p, goal) < distance(unit.cell, goal))
                .map(|(p, _)| p);
        };
        let along = |search: &Search, end: Pos| {
            let mut at = end;
            while at != unit.cell {
                if reach.contains_key(&at) {
                    return Some(at);
                }
                at = search.get(&at)?.1;
            }
            None
        };
        let Some((cost, end)) = Ways::beside(bare, goal) else {
            let (end, _) = bare
                .entries()
                .min_by_key(|&(p, (cost, _))| (distance(p, goal), cost, p))?;
            return along(bare, end);
        };
        // Units move on, so the way round them is taken only if it costs no more than a turn.
        let taken = battle.taken_squares();
        let round = Ways::search(battle, unit, &|p| taken.contains_key(&p));
        match Ways::beside(&round, goal) {
            Some((more, end)) if more <= cost + unit.moves_left => along(&round, end),
            other => along(bare, end).or_else(|| along(&round, other?.1)),
        }
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::real_battle;
    use f4x_battle::map::BattleMap;
    use f4x_battle::Side;
    use f4x_core::rules::unit_flag::UnitFlag;
    use f4x_core::world::setting::MeleeVsFliers;
    use f4x_def::testdir::TestResult;

    fn duel(a: Pos, d: Pos) -> Battle {
        real_battle(
            &[(105 /* high_men_swordsmen */, a)],
            &[(104 /* high_men_spearmen */, d)],
            1,
        )
    }

    #[test]
    fn a_side_that_the_enemy_far_outweighs_flees_and_an_even_one_fights() {
        let (weak, strong) = (111 /* high_men_settlers */, 189 /* great_wyrm */);
        let lopsided = real_battle(
            &[(weak, (3, 5)), (weak, (3, 6))],
            &[(strong, (10, 5)), (strong, (10, 6))],
            1,
        );
        let ratio = f4x_ai::setting::of(&lopsided.content)
            .battle
            .orders
            .flee_strength_ratio;
        assert!(
            field_worth(&lopsided, Side::Defender) > field_worth(&lopsided, Side::Attacker) * ratio
        );
        assert_eq!(retreat(&lopsided), Some(BattleCommand::Flee));
        let even = real_battle(&[(strong, (3, 5))], &[(strong, (10, 5))], 1);
        assert_eq!(retreat(&even), None);
        let lone = real_battle(&[(weak, (3, 5))], &[(strong, (10, 5))], 1);
        assert_eq!(retreat(&lone), None);
        let mut strong_turn = real_battle(&[(weak, (3, 5))], &[(strong, (4, 5))], 1);
        strong_turn.active = Side::Defender;
        assert_eq!(retreat(&strong_turn), None);
    }

    #[test]
    fn a_unit_does_not_spend_its_attack_on_overkill() {
        let mut b = real_battle(
            &[(113 /* high_men_paladins */, (5, 5))],
            &[
                (105 /* high_men_swordsmen */, (6, 5)),
                (105 /* high_men_swordsmen */, (6, 6)),
            ],
            1,
        );
        b.units[2].set_figures(1);
        let damage = b.units[2].per_figure() - 1;
        b.units[2].set_front_damage(damage);
        let (healthy, wounded) = (&b.units[1], &b.units[2]);
        assert!(
            expected_damage(&b, &b.units[0], healthy, false)
                > expected_damage(&b, &b.units[0], wounded, false)
        );
        assert_eq!(
            next_command(&b),
            BattleCommand::Attack { unit: 0, target: 1 }
        );
    }

    #[test]
    fn a_unit_seized_by_confusion_is_ordered_against_its_own_side() -> TestResult {
        let mut b = real_battle(
            &[(105 /* high_men_swordsmen */, (3, 5))],
            &[
                (113 /* high_men_paladins */, (8, 5)),
                (104 /* high_men_spearmen */, (9, 5)),
            ],
            1,
        );
        b.units[1].side = Side::Attacker;
        b.units[1].turned_from = Some(Side::Defender);
        b.units[0].end_moves();
        b.units[0].attacked = true;
        let mut targets = Vec::new();
        for _ in 0..8 {
            let command = next_command(&b);
            if let BattleCommand::Attack { unit: 1, target } = command {
                targets.push(target);
            }
            if matches!(command, BattleCommand::EndTurn) {
                break;
            }
            b.apply(command).map_err(|e| format!("{e:?}"))?;
        }
        assert!(!targets.is_empty(), "the seized paladin strikes");
        assert!(
            targets.iter().all(|&t| t == 2),
            "the seized paladin strikes only its old ally: {targets:?}"
        );
        Ok(())
    }

    #[test]
    fn a_shooter_with_shots_left_stays_put_instead_of_walking_into_melee() -> TestResult {
        let mut b = real_battle(
            &[(101 /* high_elf_longbowmen */, (3, 5))],
            &[(104 /* high_men_spearmen */, (12, 5))],
            1,
        );
        assert_eq!(
            next_command(&b),
            BattleCommand::Shoot { unit: 0, target: 1 }
        );
        let mut spent = b.clone();
        spent.units[0].attacked = true;
        assert!(spent.units[0].moves_left > 0);
        assert_eq!(next_command(&spent), BattleCommand::Done { unit: 0 });
        b.apply(BattleCommand::Shoot { unit: 0, target: 1 })
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(next_command(&b), BattleCommand::EndTurn);
        assert_eq!(baseline_command(&b), BattleCommand::EndTurn);
        Ok(())
    }

    #[test]
    fn a_shooter_out_of_shots_walks_up_to_the_enemy() {
        let mut b = real_battle(
            &[(101 /* high_elf_longbowmen */, (3, 5))],
            &[(104 /* high_men_spearmen */, (12, 5))],
            1,
        );
        b.units[0].set_ammo(0);
        assert!(matches!(
            next_command(&b),
            BattleCommand::Move { unit: 0, .. }
        ));
    }

    #[test]
    fn a_defender_behind_walls_holds_its_ground() -> TestResult {
        let mut b = real_battle(
            &[(105 /* high_men_swordsmen */, (3, 12))],
            &[(104 /* high_men_spearmen */, (13, 11))],
            1,
        );
        b.map = BattleMap::open(b.content.rules.battle.movement)
            .with_city(true, b.content.rules.battle.city_wall);
        b.apply(BattleCommand::EndTurn)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(b.active, Side::Defender);
        assert_eq!(next_command(&b), BattleCommand::Done { unit: 1 });
        Ok(())
    }

    #[test]
    fn defenders_sally_when_the_attack_has_all_but_failed() -> TestResult {
        let mut b = real_battle(
            &[(111 /* high_men_settlers */, (3, 12))],
            &[(189 /* great_wyrm */, (13, 11))],
            1,
        );
        let rules = &b.content.rules.battle;
        b.map = BattleMap::open(rules.movement).with_city(true, rules.city_wall);
        b.apply(BattleCommand::EndTurn)
            .map_err(|e| format!("{e:?}"))?;
        assert!(sallies(&b));
        assert!(matches!(
            next_command(&b),
            BattleCommand::Move { unit: 1, .. }
        ));
        Ok(())
    }

    #[test]
    fn a_walker_expects_nothing_from_a_flier_in_melee_unless_the_setting_allows_it() {
        let b = real_battle(
            &[(105 /* high_men_swordsmen */, (3, 5))],
            &[(103 /* high_elf_pegasai */, (10, 5))],
            1,
        );
        let (walker, bat) = (&b.units[0], &b.units[1]);
        assert!(bat.flag(UnitFlag::Flies));
        let expect = |rule| {
            let mut b = b.clone();
            b.melee_vs_fliers = rule;
            expected_damage(&b, walker, bat, false)
        };
        assert_eq!(expect(MeleeVsFliers::Zero), 0.0);
        assert!(expect(MeleeVsFliers::Half) > 0.0);
        assert!(expect(MeleeVsFliers::Full) > expect(MeleeVsFliers::Half));
    }

    #[test]
    fn expected_damage_falls_with_defence_and_with_an_immunity_the_weapon_meets() {
        let b = real_battle(
            &[(113 /* high_men_paladins */, (3, 5))],
            &[
                (104 /* high_men_spearmen */, (10, 5)),
                (113 /* high_men_paladins */, (10, 6)),
                (168 /* werewolves */, (10, 7)),
            ],
            1,
        );
        let (a, soft, hard, stone) = (&b.units[0], &b.units[1], &b.units[2], &b.units[3]);
        assert!(soft.own_defense < hard.own_defense);
        assert!(expected_damage(&b, a, soft, false) > expected_damage(&b, a, hard, false));
        let blunt = expected_damage(&b, a, stone, false);
        let mut armed = b.clone();
        armed.units[0].put_flag(UnitFlag::MagicalWeapon);
        let (magic, stone) = (&armed.units[0], &armed.units[3]);
        assert!(expected_damage(&armed, magic, stone, false) > blunt);
    }

    #[test]
    fn walks_towards_the_enemy_then_attacks() -> TestResult {
        let mut b = duel((3, 5), (10, 5));
        let first = next_command(&b);
        assert!(matches!(first, BattleCommand::Move { unit: 0, .. }));
        b.apply(first).map_err(|e| format!("{e:?}"))?;
        assert!(distance(b.units[0].cell, (10, 5)) < 7);
        Ok(())
    }

    #[test]
    fn a_walker_outmatched_by_fliers_it_cannot_hurt_holds_its_place() {
        let b = real_battle(
            &[(113 /* high_men_paladins */, (3, 5))],
            &[(66 /* draconian_spearmen */, (10, 5))],
            1,
        );
        assert!(b.units[1].flag(UnitFlag::Flies));
        assert!(
            worth(&b, &b.units[1]) <= worth(&b, &b.units[0]),
            "the fliers are no stronger than ours"
        );
        assert!(matches!(
            next_command(&b),
            BattleCommand::Move { unit: 0, .. }
        ));
        let b = real_battle(
            &[(105 /* high_men_swordsmen */, (3, 5))],
            &[(196 /* sky_drake */, (10, 5))],
            1,
        );
        assert!(b.units[1].flag(UnitFlag::Flies));
        assert_eq!(next_command(&b), BattleCommand::Done { unit: 0 });
    }

    #[test]
    fn a_hurt_merging_unit_with_an_enemy_near_goes_under_and_comes_up_beside_a_target() -> TestResult
    {
        let mut b = real_battle(
            &[
                (189 /* great_wyrm */, (5, 5)),
                (104 /* high_men_spearmen */, (2, 2)),
            ],
            &[(113 /* high_men_paladins */, (6, 5))],
            1,
        );
        assert_eq!(merge_order(&b), None, "whole: it fights");
        b.units[0].set_figures(1);
        let damage = b.units[0].per_figure() - 1;
        b.units[0].set_front_damage(damage);
        let orders = f4x_ai::setting::of(&b.content).battle.orders;
        assert!(b.units[0].health() < orders.merge_hurt_health);
        assert!(b.units[0].health() < orders.surface_far_health);
        assert_eq!(merge_order(&b), Some(BattleCommand::Merge { unit: 0 }));
        b.apply(BattleCommand::Merge { unit: 0 })
            .map_err(|e| format!("{e:?}"))?;
        b.apply(BattleCommand::EndTurn)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(surface_order(&b), None, "not its side's turn");
        b.apply(BattleCommand::EndTurn)
            .map_err(|e| format!("{e:?}"))?;
        let Some(BattleCommand::Surface { unit: 0, to }) = surface_order(&b) else {
            return Err("no surfacing".into());
        };
        assert!(distance(to, (6, 5)) > 10, "{to:?}");
        let whole = b.units[0].figures_start;
        b.units[0].set_figures(whole);
        b.units[0].set_front_damage(0);
        let Some(BattleCommand::Surface { unit: 0, to }) = surface_order(&b) else {
            return Err("no surfacing".into());
        };
        assert_eq!(distance(to, (6, 5)), 1, "{to:?}");
        Ok(())
    }

    /// A walled city, the unit given at `cell` as its attacker, and a defender inside.
    fn before_the_walls(unit: u16, cell: Pos) -> Battle {
        let mut b = real_battle(
            &[(unit, cell)],
            &[(104 /* high_men_spearmen */, (13, 11))],
            1,
        );
        let rules = &b.content.rules.battle;
        b.map = BattleMap::open(rules.movement).with_city(true, rules.city_wall);
        b
    }

    fn order_at_the_walls(b: &Battle) -> Option<BattleCommand> {
        wall_order(b, &b.units[0], &b.units[1])
    }

    #[test]
    fn a_wall_crusher_walks_to_the_wall_and_breaks_it() -> TestResult {
        let crusher = 110 /* high_men_engineers */;
        let near_wall =
            |b: &Battle, p: Pos| b.map.standing_walls().iter().any(|&w| distance(p, w) == 1);
        let mut b = before_the_walls(crusher, (3, 12));
        assert!(!near_wall(&b, (3, 12)));
        let mut walked = 0;
        while !near_wall(&b, b.units[0].cell) {
            let Some(BattleCommand::Move { unit: 0, to }) = order_at_the_walls(&b) else {
                b.units[0].cell.0 += 1;
                walked += 1;
                assert!(walked < 10, "never in reach of the wall");
                continue;
            };
            assert!(near_wall(&b, to), "{to:?} is beside no wall");
            b.units[0].cell = to;
        }
        let from = b.units[0].cell;
        let Some(BattleCommand::AttackWall { unit: 0, cell }) = order_at_the_walls(&b) else {
            return Err("no blow at the wall".into());
        };
        assert_eq!(distance(from, cell), 1);
        assert!(b.map.standing_walls().contains(&cell));

        b.units[0].attacked = true;
        assert_eq!(order_at_the_walls(&b), None, "its attack is spent");
        b.units[0].attacked = false;
        let inside = b.units[1].cell;
        b.units[1].cell = (from.0, from.1 + 1);
        assert_eq!(order_at_the_walls(&b), None, "an enemy stands beside it");
        b.units[1].cell = inside;
        b.map.break_wall(cell);
        assert!(!b.map.standing_walls().is_empty());
        assert_eq!(order_at_the_walls(&b), None, "there is a breach");

        let b = before_the_walls(105 /* high_men_swordsmen */, from);
        assert_eq!(order_at_the_walls(&b), None, "it breaks no wall");
        Ok(())
    }

    #[test]
    fn a_merging_unit_goes_under_only_when_hurt_and_threatened() {
        let wyrm = 189 /* great_wyrm */;
        let spearmen = 104 /* high_men_spearmen */;
        let with = |friends: usize, foe: Pos, limit: f32, below: bool| {
            let ours: Vec<_> = [(wyrm, (5, 5)), (spearmen, (2, 2))]
                .into_iter()
                .take(1 + friends)
                .collect();
            let mut b = real_battle(&ours, &[(113 /* high_men_paladins */, foe)], 1);
            let unit = &mut b.units[0];
            let least = (limit * unit.max_hit_points() as f32).ceil() as i32;
            let points = least - i32::from(below);
            unit.set_figures(1);
            unit.set_front_damage(unit.per_figure() - points);
            assert_eq!(unit.health() < limit, below, "{points} hit points");
            merge_order(&b).is_some()
        };
        let b = duel((5, 5), (6, 5));
        let orders = f4x_ai::setting::of(&b.content).battle.orders;
        let reach = orders.merge_reach as i32;
        let (near, far) = ((5 + reach, 5), (6 + reach, 5));
        let (dying, hurt) = (orders.merge_dying_health, orders.merge_hurt_health);
        assert!(dying < hurt);
        assert!(with(1, near, hurt, true), "hurt, with a friend to fight on");
        assert!(!with(1, near, hurt, false), "hardly hurt");
        assert!(!with(0, near, hurt, true), "hurt, but alone on the field");
        assert!(with(0, near, dying, true), "dying");
        assert!(!with(0, near, dying, false), "not yet dying");
        assert!(!with(1, far, dying, true), "no enemy in reach");
    }

    #[test]
    fn a_unit_under_ground_comes_up_beside_the_enemy_its_blow_is_worth_most_against() -> TestResult
    {
        let up_beside = |foes: &[(u16, Pos)]| -> Result<(Battle, Pos), Box<dyn std::error::Error>> {
            let ours = [
                (189 /* great_wyrm */, (5, 5)),
                (104 /* high_men_spearmen */, (2, 2)),
            ];
            let mut b = real_battle(&ours, foes, 1);
            for c in [
                BattleCommand::Merge { unit: 0 },
                BattleCommand::EndTurn,
                BattleCommand::EndTurn,
            ] {
                b.apply(c).map_err(|e| format!("{e:?}"))?;
            }
            match surface_order(&b) {
                Some(BattleCommand::Surface { unit: 0, to }) => Ok((b, to)),
                other => Err(format!("{other:?}").into()),
            }
        };
        let (paladins, spearmen) = (
            113, /* high_men_paladins */
            104, /* high_men_spearmen */
        );
        for foes in [
            [(paladins, (4, 14)), (spearmen, (14, 12))],
            [(spearmen, (4, 14)), (paladins, (14, 12))],
        ] {
            let (b, to) = up_beside(&foes)?;
            let blow = |e: &BattleUnit| attack_value(&b, &b.units[0], e, false);
            let (one, two) = (&b.units[2], &b.units[3]);
            assert_ne!(blow(one), blow(two));
            let best = if blow(one) > blow(two) { one } else { two };
            assert_eq!(distance(to, best.cell), 1, "{to:?}");
        }
        let (b, to) = up_beside(&[(196 /* sky_drake */, (14, 12))])?;
        assert_eq!(attack_value(&b, &b.units[0], &b.units[2], false), 0.0);
        assert_eq!(distance(to, b.units[2].cell), 1, "beside the flier: {to:?}");
        Ok(())
    }

    #[test]
    fn attacks_when_adjacent() {
        let b = duel((5, 5), (6, 5));
        assert_eq!(
            next_command(&b),
            BattleCommand::Attack { unit: 0, target: 1 }
        );
    }

    #[test]
    fn the_battle_ai_takes_a_walled_city() -> TestResult {
        let mut results = (0, 0);
        for seed in 0..12 {
            let mut b = real_battle(
                &[
                    (110 /* high_men_engineers: wall crusher */, (6, 12)),
                    (113 /* high_men_paladins */, (6, 11)),
                    (113 /* high_men_paladins */, (6, 13)),
                    (113 /* high_men_paladins */, (5, 12)),
                ],
                &[
                    (104 /* high_men_spearmen */, (12, 12)),
                    (104 /* high_men_spearmen */, (13, 11)),
                    (104 /* high_men_spearmen */, (13, 12)),
                ],
                seed,
            );
            b.map = BattleMap::open(b.content.rules.battle.movement)
                .with_city(true, b.content.rules.battle.city_wall);
            for _ in 0..5_000 {
                if b.winner.is_some() {
                    break;
                }
                let c = next_command(&b);
                b.apply(c).map_err(|e| format!("{e:?}"))?;
            }
            assert!(b.winner.is_some(), "seed {seed} never ended");
            match b.winner {
                Some(Side::Attacker) => results.0 += 1,
                _ => results.1 += 1,
            }
        }
        assert!(results.0 > 0, "the attackers never get in: {results:?}");
        Ok(())
    }

    #[test]
    fn a_unit_walks_round_what_it_cannot_cross_and_does_not_stop_before_it() {
        use f4x_def::rules::battle_ground::Laid;
        for laid in [Laid::Peak, Laid::Well] {
            walks_round_a_bay_of(laid);
        }
    }

    fn walks_round_a_bay_of(laid: f4x_def::rules::battle_ground::Laid) {
        let (from, to) = ((4, 10), (12, 10));
        let mut b = duel(from, to);
        // A bay that opens towards the unit, with the enemy right behind its end.
        for y in 7..=13 {
            b.map.lay((10, y), Some(laid));
        }
        for x in 7..10 {
            b.map.lay((x, 7), Some(laid));
            b.map.lay((x, 13), Some(laid));
        }
        for _ in 0..200 {
            if distance(b.units[0].cell, to) == 1 {
                return;
            }
            if b.active == Side::Defender {
                b.apply(BattleCommand::EndTurn).expect("the turn ends");
                continue;
            }
            let order = next_command(&b);
            b.apply(order).expect("an order the battle takes");
        }
        panic!("{laid:?}: it still stands at {:?}", b.units[0].cell);
    }

    /// A wall of holes from edge to edge, but for the squares given.
    fn chasm(b: &mut Battle, x: i32, gaps: &[i32]) {
        use f4x_battle::map::GRID_H;
        use f4x_def::rules::battle_ground::Laid;
        for y in (0..GRID_H).filter(|y| !gaps.contains(y)) {
            b.map.lay((x, y), Some(Laid::Well));
        }
    }

    #[test]
    fn a_unit_goes_for_the_enemy_it_can_get_at_before_a_nearer_one_it_cannot() -> TestResult {
        let spearmen = 104 /* high_men_spearmen */;
        let mut b = real_battle(
            &[(105 /* high_men_swordsmen */, (8, 10))],
            &[(spearmen, (12, 10)), (spearmen, (1, 10))],
            1,
        );
        chasm(&mut b, 10, &[]);
        let Some(BattleCommand::Move { unit: 0, to }) = Some(next_command(&b)) else {
            return Err("it stays".into());
        };
        assert!(distance(to, (1, 10)) < distance((8, 10), (1, 10)), "{to:?}");
        Ok(())
    }

    #[test]
    fn a_unit_takes_another_gap_when_a_friend_stands_in_the_first() -> TestResult {
        let swordsmen = 105 /* high_men_swordsmen */;
        let mut b = real_battle(
            &[(swordsmen, (9, 10)), (swordsmen, (10, 10))],
            &[(104 /* high_men_spearmen */, (13, 10))],
            1,
        );
        chasm(&mut b, 10, &[10, 12]);
        // The friend has nothing left to do this turn, or any other.
        for _ in 0..50 {
            if b.units[0].cell.0 > 10 {
                return Ok(());
            }
            let order = match b.active {
                Side::Defender => BattleCommand::EndTurn,
                Side::Attacker => {
                    b.units[1].end_moves();
                    next_command(&b)
                }
            };
            b.apply(order).map_err(|e| format!("{e:?}"))?;
        }
        Err(format!("it still stands at {:?}", b.units[0].cell).into())
    }

    #[test]
    fn a_unit_counts_what_an_attack_costs_it() -> TestResult {
        let content = crate::testworld::content();
        let mut soldiers: Vec<u16> = content
            .rules
            .units
            .iter()
            .filter(|(_, u)| {
                u.kind == f4x_def::rules::UnitKind::Normal
                    && u.movement != f4x_core::rules::MovementType::Sailing
            })
            .map(|(id, _)| id.num())
            .collect();
        soldiers.sort_unstable();
        // Two enemies of which the one worth the harder blow strikes back so hard that the other is the better target.
        for pair in soldiers.windows(2) {
            let b = real_battle(
                &[(113 /* high_men_paladins */, (5, 5))],
                &[(pair[0], (6, 5)), (pair[1], (6, 6))],
                1,
            );
            let of = |i: usize| {
                let (by, on) = (&b.units[0], &b.units[i]);
                let taken = b.attack_preview(by, on, false).taken.damage;
                (
                    attack_value(&b, by, on, false),
                    taken,
                    exchange(&b, by, on, false).net,
                )
            };
            let (one, two) = (of(1), of(2));
            let (dear, cheap, target) = if one.0 > two.0 {
                (one, two, 2)
            } else {
                (two, one, 1)
            };
            if dear.1 > cheap.1 && cheap.2 > dear.2 && cheap.2 > 0.0 {
                assert_eq!(next_command(&b), BattleCommand::Attack { unit: 0, target });
                return Ok(());
            }
        }
        Err("no two enemies show it".into())
    }

    #[test]
    fn a_defender_lets_be_an_enemy_that_would_only_beat_it_back() -> TestResult {
        let b = real_battle(
            &[(113 /* high_men_paladins */, (5, 5))],
            &[(104 /* high_men_spearmen */, (6, 5))],
            1,
        );
        let (ours, theirs) = (&b.units[0], &b.units[1]);
        assert!(better_strike(&b, theirs, &[ours], 0.0), "nothing to lose");
        let blow = exchange(&b, ours, theirs, false).net;
        assert!(blow > 0.0, "the paladins would strike the spearmen");
        assert!(
            better_strike(&b, theirs, &[ours], -blow / 2.0),
            "waiting costs more"
        );
        assert!(
            !better_strike(&b, theirs, &[ours], -blow * 2.0),
            "waiting costs less"
        );
        assert!(
            !better_strike(&b, theirs, &[], -1.0),
            "nobody comes: it waits"
        );
        assert!(
            better_strike(&b, ours, &[], -1.0),
            "an attacker has no time to wait"
        );
        Ok(())
    }
}
