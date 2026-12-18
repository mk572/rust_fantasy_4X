//! The scripted battle AI (`docs/ai-design.md` section 6).
//!
//! [`baseline_command`] is the plain opponent the AI began as: every unit walks at the nearest
//! enemy and hits it. It stays as the yardstick the smarter [`next_command`] is measured against
//! (`f4x-learn`'s mirrored fights). The smarter one chooses targets by what an attack is worth
//! (damage dealt against what the target has left, and what it is worth), so a side focuses its
//! fire on the unit it can kill; shooters stay where they can shoot instead of walking into melee;
//! a defender inside a walled city stays behind the wall. Spells are chosen by the wizard's brain
//! with the whole game (`world.rs`), not here: a [`Battle`] alone knows nothing of the wizard.

use super::lever::levers;
use crate::rank::Rank;
use f4x_battle::attack::Mode;
use f4x_battle::battle::{Battle, BattleCommand, RangedKind};
use f4x_battle::map::{distance, Pos};
use f4x_battle::{BattleUnit, Side};
use f4x_core::rules::unit_flag::UnitFlag;
use f4x_core::rules::Rules;
use f4x_core::world::setting::MeleeVsFliers;
use f4x_def::half_int::HalfInt;
use f4x_def::rules::attack_nature::AttackNature;
use f4x_def::rules::immunity::Immunities;
use f4x_def::rules::Ability;

/// The nearest active enemy the unit's side can see (lowest id on ties).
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

/// The squares on the cheapest way from the unit to `to`, round the walls (by their gate, or a
/// breach), ignoring other units, in order from the first step. Empty if there is no way.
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

/// A wall crusher of the attackers goes for the wall when the city has one: the standing wall
/// section nearest the enemy it can get to, struck from next to it. `None` if it should fight as
/// usual (no wall, a breach already, or an enemy within reach).
fn wall_order(battle: &Battle, unit: &BattleUnit, enemy: &BattleUnit) -> Option<BattleCommand> {
    if unit.side != Side::Attacker || !unit.crushes_walls() || !unit.can_attack() {
        return None;
    }
    let walls = battle.map.standing_walls();
    if walls.is_empty() || battle.map.is_breached() || distance(unit.cell, enemy.cell) == 1 {
        return None;
    }
    // Strike the nearest wall section from where the unit stands.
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
    // Otherwise walk next to the wall section closest to the enemy.
    let target = *walls
        .iter()
        .min_by_key(|&&w| (distance(w, enemy.cell), w))?;
    let to = battle
        .reachable(unit.id)
        .into_iter()
        .filter(|&(p, _)| distance(p, target) == 1)
        .min_by_key(|&(p, cost)| (distance(p, enemy.cell), cost, p))
        .map(|(p, _)| p)?;
    (unit.moves_left > 0).then_some(BattleCommand::Move { unit: unit.id, to })
}

/// The plain AI: the next order for the side whose turn it is. Every order either spends
/// something of a unit's turn or ends the side's turn, so repeating it until the side changes
/// terminates.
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
        // Walk as far towards the enemy as the unit's moves go. Where a wall is in the way, "towards"
        // is along the way round it, not as the crow flies.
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
                    .into_iter()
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

// ---- the smarter AI ------------------------------------------------------------

/// What a unit is worth in a fight as it stands: its measured rating and what it carries, times
/// the share of its hit points it has left (`Battle::unit_worth`).
pub fn worth(battle: &Battle, u: &BattleUnit) -> f32 {
    battle.unit_worth(u)
}

/// The damage (hit points) `attacker` is expected to do to `target` with one attack of kind
/// `ranged`: its dice that hit, less what the target's defence blocks. Zero when the target is
/// immune to what the attack is made of.
pub fn expected_damage(
    battle: &Battle,
    rules: &Rules,
    attacker: &BattleUnit,
    target: &BattleUnit,
    ranged: bool,
    vs_fliers: MeleeVsFliers,
    magic_exceptions: bool,
) -> f32 {
    let (attacker, target) = (battle.now_of(attacker), battle.now_of(target));
    let (mode, strength, parts) = if ranged {
        (Mode::Ranged, attacker.ranged(), &attacker.ranged_parts)
    } else if target.flag(UnitFlag::Flies) && !attacker.flag(UnitFlag::Flies) {
        (
            Mode::Melee,
            vs_fliers.strength(attacker.melee()),
            &attacker.melee_parts,
        )
    } else {
        (Mode::Melee, attacker.melee(), &attacker.melee_parts)
    };
    let nature = AttackNature::of_unit_attack(
        mode,
        &attacker.abilities_for(mode),
        attacker.flag(UnitFlag::MagicalWeapon) || attacker.weapons_beat_immunity(rules),
        magic_exceptions,
        rules,
    );
    let immunities = Immunities::of(&target.abilities, &target.enchantments, rules);
    if immunities.meets(nature.types) {
        return 0.0;
    }
    // The dice of a part the target is immune to do nothing to it.
    let lost: i32 = parts
        .iter()
        .filter(|(_, types)| immunities.stops(*types))
        .map(|(dice, _)| dice)
        .sum();
    let strength = strength - lost.clamp(0, strength);
    if strength <= 0 {
        return 0.0;
    }
    let die = rules.battle.combat_die;
    let p_hit = die.odds_by(attacker.to_hit() * die.plus_sides + attacker.bonus().hit_sides);
    let p_block = die.odds_by(target.to_block() * die.plus_sides + target.bonus().block_sides);
    // An invisible target loses a part of the hits.
    let p_lands = 1.0
        - if target.is_invisible() && !attacker.has(Ability::new(30 /* illusion_immunity */)) {
            rules
                .abilities
                .by_num(32 /* invisibility */)
                .map_or(0, |a| a.miss_percent) as f32
                / 100.0
        } else {
            0.0
        };
    let hits = attacker.figures as f32 * strength as f32 * p_hit * p_lands;
    let defence = if nature.armor_piercing {
        rules.battle.pierced(target.defense())
    } else {
        target.defense()
    }
    .max(0) as f32;
    let blocked = attacker.figures.min(target.figures) as f32 * defence * p_block;
    (hits - blocked).max(hits * levers(rules).orders.least_hit_share)
}

/// What an attack is worth: how much of the target it takes (a kill is worth all of it) times
/// what the target is worth, with a premium on the units that shoot back (`shooter_threat`).
fn attack_value(
    battle: &Battle,
    rules: &Rules,
    attacker: &BattleUnit,
    target: &BattleUnit,
    ranged: bool,
    vs_fliers: MeleeVsFliers,
    magic_exceptions: bool,
) -> f32 {
    let left = target.hit_points().max(1) as f32;
    let taken = (expected_damage(
        battle,
        rules,
        attacker,
        target,
        ranged,
        vs_fliers,
        magic_exceptions,
    ) / left)
        .min(1.0);
    let threat = if can_shoot(battle, target) {
        levers(rules).orders.shooter_threat
    } else {
        1.0
    };
    taken * worth(battle, target) * threat
}

/// What a side has on the field: the worth of its active units.
fn field_worth(battle: &Battle, side: Side) -> f32 {
    battle.active_units(side).map(|u| worth(battle, u)).sum()
}

/// Whether the side's fight is lost: the enemy is `flee_strength_ratio` times as strong as what
/// the side has left, and it has more than one unit. A lone unit fights its duel out.
fn hopeless(battle: &Battle, side: Side) -> bool {
    let (mine, theirs) = (field_worth(battle, side), field_worth(battle, side.other()));
    let ratio = levers(&battle.content.rules).orders.flee_strength_ratio;
    battle.active_units(side).count() > 1 && theirs > mine * ratio
}

/// A unit with Merging sinks into the ground when it is hurt (`merge_hurt_health`) and an
/// enemy that can hurt it is near, unless it is the last unit its side has on the field and not
/// nearly dead (`merge_dying_health`) (it would give up the battle for nothing). Not part of [`next_command`]: the
/// scripted wizard asks (`cast.rs`), the learned player has no such order.
pub fn merge_order(battle: &Battle) -> Option<BattleCommand> {
    let side = battle.active;
    let on_field = battle.active_units(side).count();
    let orders = levers(&battle.content.rules).orders;
    battle
        .active_units(side)
        .filter(|u| u.can_merge())
        .find(|u| {
            let left = u.health();
            let threatened = battle.active_units(side.other()).any(|e| {
                distance(u.cell, e.cell) <= orders.merge_reach
                    && expected_damage(
                        battle,
                        &battle.content.rules,
                        e,
                        u,
                        can_shoot(battle, e),
                        battle.melee_vs_fliers,
                        battle.magic_immunity_exceptions,
                    ) > 0.0
            });
            let alone = on_field <= 1;
            threatened
                && (left < orders.merge_dying_health || (left < orders.merge_hurt_health && !alone))
        })
        .map(|u| BattleCommand::Merge { unit: u.id })
}

/// A merged unit of the side to play comes up: hurt, as far from the enemy as the field allows;
/// otherwise beside the enemy it would hurt most, ready to strike (it comes up with its whole
/// turn). Not part of [`next_command`] (see [`merge_order`]).
pub fn surface_order(battle: &Battle) -> Option<BattleCommand> {
    let side = battle.active;
    let unit = battle.units.iter().find(|u| {
        u.side == side && u.status == f4x_battle::Status::Merged && !u.merged_this_turn
    })?;
    let enemies: Vec<&BattleUnit> = battle.active_units(side.other()).collect();
    let free = battle.free_squares();
    let hurt = unit.health() < levers(&battle.content.rules).orders.surface_far_health;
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
        // The best blow from a free square beside an enemy, the one with the fewest enemies
        // around it on a tie.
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
                .map(|e| {
                    attack_value(
                        battle,
                        &battle.content.rules,
                        &at,
                        e,
                        false,
                        battle.melee_vs_fliers,
                        battle.magic_immunity_exceptions,
                    )
                })
                .fold(0.0, f32::max);
            let key = (blow, std::cmp::Reverse(near.len()), p);
            if blow > 0.0 && best.as_ref().is_none_or(|b| (key.0, key.1) > (b.0, b.1)) {
                best = Some(key);
            }
        }
        best.map(|b| b.2).or_else(|| {
            // Nothing to strike from a free square: as near the enemy as it gets.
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

/// Whether running saves enough to be worth it: each unit may be lost on the way
/// (`Battle::flight_loss_percent`), and one that would be fights instead.
fn worth_running(battle: &Battle, side: Side) -> bool {
    let saved: f32 = battle
        .active_units(side)
        .map(|u| {
            let loss = battle.flight_loss_percent(u).min(100);
            worth(battle, u) * (100 - loss) as f32 / 100.0
        })
        .sum();
    let least = levers(&battle.content.rules).orders.flee_least_saved;
    saved > 0.0 && saved >= field_worth(battle, side) * least
}

/// Whether defenders leave their walls: the attackers left are so weak that they finish them.
fn sallies(battle: &Battle) -> bool {
    let ratio = levers(&battle.content.rules).orders.sally_strength_ratio;
    field_worth(battle, Side::Defender) >= field_worth(battle, Side::Attacker) * ratio
}

/// The order to run, if the active side's fight is lost. It is not part of
/// [`next_command`], which gives unit orders only (the learned player takes the unit orders from
/// it and decides to flee on its own); the scripted wizard asks for it first (`brain.rs`).
pub fn retreat(battle: &Battle) -> Option<BattleCommand> {
    let side = battle.active;
    (hopeless(battle, side) && worth_running(battle, side)).then_some(BattleCommand::Flee)
}

/// The next order for the side whose turn it is: the smarter AI.
pub fn next_command(battle: &Battle) -> BattleCommand {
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
            let melee = enemies
                .iter()
                .filter(|e| distance(unit.cell, e.cell) == 1)
                .map(|e| {
                    (
                        attack_value(
                            battle,
                            &battle.content.rules,
                            unit,
                            e,
                            false,
                            battle.melee_vs_fliers,
                            battle.magic_immunity_exceptions,
                        ),
                        e.id,
                    )
                })
                .max_by(|a, b| a.0.rank_cmp(&b.0).then(b.1.cmp(&a.1)));
            let shot = if shooter {
                enemies
                    .iter()
                    .filter(|e| !battle.blocked_by_darkness(unit.id, e.id))
                    .map(|e| {
                        (
                            attack_value(
                                battle,
                                &battle.content.rules,
                                unit,
                                e,
                                true,
                                battle.melee_vs_fliers,
                                battle.magic_immunity_exceptions,
                            ),
                            e.id,
                        )
                    })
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
                (Some((_, target)), None) => {
                    return BattleCommand::Attack {
                        unit: unit.id,
                        target,
                    }
                }
                (None, None) => {}
            }
        }
        // Shooters with shots left stay where they can shoot; so does a defender behind walls,
        // unless the attack has all but failed.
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
        // A unit that can hurt none of them (walkers against fliers, with the melee rule that
        // gives them nothing against fliers) does not walk into them when its side is outmatched:
        // it holds its place instead of dying for nothing.
        let hurts = |e: &&BattleUnit| {
            attack_value(
                battle,
                &battle.content.rules,
                unit,
                e,
                false,
                battle.melee_vs_fliers,
                battle.magic_immunity_exceptions,
            ) > 0.0
        };
        if !enemies.iter().any(hurts)
            && field_worth(battle, side.other()) > field_worth(battle, side)
        {
            return BattleCommand::Done { unit: unit.id };
        }
        // Walk towards the enemy that is worth the most for the walk.
        let goal = *enemies
            .iter()
            .max_by(|a, b| {
                let value = |e: &&BattleUnit| {
                    attack_value(
                        battle,
                        &battle.content.rules,
                        unit,
                        e,
                        false,
                        battle.melee_vs_fliers,
                        battle.magic_immunity_exceptions,
                    ) / (1.0 + distance(unit.cell, e.cell) as f32)
                };
                value(a).rank_cmp(&value(b)).then(b.id.cmp(&a.id))
            })
            .unwrap_or(&nearest);
        if let Some(to) = approach(battle, unit, goal) {
            return BattleCommand::Move { unit: unit.id, to };
        }
        return BattleCommand::Done { unit: unit.id };
    }
    BattleCommand::EndTurn
}

/// The square to walk to to get closer to `goal`, if there is one: the furthest along the way
/// round the walls where there are walls, else the reachable square nearest to it.
fn approach(battle: &Battle, unit: &BattleUnit, goal: &BattleUnit) -> Option<Pos> {
    if battle.map.is_walled() {
        let reach = battle.reachable(unit.id);
        return route(battle, unit, goal.cell)
            .into_iter()
            .rfind(|p| reach.contains_key(p));
    }
    let here = distance(unit.cell, goal.cell);
    battle
        .reachable(unit.id)
        .into_iter()
        .min_by_key(|&(p, cost)| (distance(p, goal.cell), cost, p))
        .filter(|&(p, _)| distance(p, goal.cell) < here)
        .map(|(p, _)| p)
}

#[cfg(test)]
#[allow(clippy::disallowed_types)] // a test builds the world, then plays through a seat (task 906)
mod tests {
    use super::*;
    use crate::testworld::real_battle;
    use f4x_battle::map::BattleMap;
    use f4x_battle::Side;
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
        let ratio = lopsided.content.rules.ai_battle.orders.flee_strength_ratio;
        assert!(
            field_worth(&lopsided, Side::Defender) > field_worth(&lopsided, Side::Attacker) * ratio
        );
        assert_eq!(retreat(&lopsided), Some(BattleCommand::Flee));
        let even = real_battle(&[(strong, (3, 5))], &[(strong, (10, 5))], 1);
        assert_eq!(retreat(&even), None);
        // A lone unit fights its duel out.
        let lone = real_battle(&[(weak, (3, 5))], &[(strong, (10, 5))], 1);
        assert_eq!(retreat(&lone), None);
        // The strong side does not run from the weak one.
        let mut strong_turn = real_battle(&[(weak, (3, 5))], &[(strong, (4, 5))], 1);
        strong_turn.active = Side::Defender;
        assert_eq!(retreat(&strong_turn), None);
    }

    #[test]
    fn a_unit_hits_the_enemy_it_can_finish_rather_than_the_first_one() {
        // Two enemies stand next to the attacker: a full-strength unit and a nearly dead one of
        // the same kind. The wounded one gives the bigger share of a kill.
        let mut b = real_battle(
            &[(105 /* high_men_swordsmen */, (5, 5))],
            &[
                (113 /* high_men_paladins */, (6, 5)),
                (113 /* high_men_paladins */, (6, 6)),
            ],
            1,
        );
        b.units[2].set_figures(1);
        let damage = b.units[2].per_figure() - 1;
        b.units[2].set_front_damage(damage);
        assert_eq!(
            next_command(&b),
            BattleCommand::Attack { unit: 0, target: 2 }
        );
        // The plain AI takes the lowest id of the nearest.
        assert_eq!(
            baseline_command(&b),
            BattleCommand::Attack { unit: 0, target: 1 }
        );
    }

    #[test]
    fn a_unit_seized_by_confusion_is_ordered_against_its_own_side() -> TestResult {
        // Unit 0 is ours; units 1 and 2 are the enemy's, and unit 1 is seized: it stands on our
        // side for this turn (as `side_turn_effects` leaves it) next to unit 2, its old ally.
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
        b.apply(BattleCommand::Shoot { unit: 0, target: 1 })
            .map_err(|e| format!("{e:?}"))?;
        // The shot used up its movement (1.50 note 747): nothing is left to do this turn, for the
        // plain AI too, which no longer walks up after shooting.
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
        let expect = |rule| expected_damage(&b, &b.content.rules, walker, bat, false, rule, false);
        assert_eq!(expect(MeleeVsFliers::Zero), 0.0);
        assert!(expect(MeleeVsFliers::Half) > 0.0);
        assert!(expect(MeleeVsFliers::Full) > expect(MeleeVsFliers::Half));
    }

    #[test]
    fn expected_damage_falls_with_defence_and_is_nothing_against_an_immunity() {
        // Paladins strike spearmen (defence 2) and klackon spearmen (defence 4, as many figures
        // with as many hit points), and werewolves, which are immune to normal weapons.
        let b = real_battle(
            &[(113 /* high_men_paladins */, (3, 5))],
            &[
                (104 /* high_men_spearmen */, (10, 5)),
                (114 /* klackon_spearmen */, (10, 6)),
                (168 /* werewolves */, (10, 7)),
            ],
            1,
        );
        let (a, soft, hard, stone) = (&b.units[0], &b.units[1], &b.units[2], &b.units[3]);
        assert!(soft.own_defense < hard.own_defense);
        let rule = MeleeVsFliers::default();
        assert!(
            expected_damage(&b, &b.content.rules, a, soft, false, rule, false)
                > expected_damage(&b, &b.content.rules, a, hard, false, rule, false)
        );
        assert_eq!(
            expected_damage(&b, &b.content.rules, a, stone, false, rule, false),
            0.0
        );
        let mut magic = a.clone();
        magic.put_flag(UnitFlag::MagicalWeapon);
        assert!(expected_damage(&b, &b.content.rules, &magic, stone, false, rule, false) > 0.0);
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
        // Not outmatched: the walk goes on (it blocks and fights what comes).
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
        // Stronger (a sky drake), and out of reach for a walker's melee: it stays.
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
        let orders = b.content.rules.ai_battle.orders;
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
        // Hurt, it comes up as far from the enemy as the field allows.
        let Some(BattleCommand::Surface { unit: 0, to }) = surface_order(&b) else {
            return Err("no surfacing".into());
        };
        assert!(distance(to, (6, 5)) > 10, "{to:?}");
        // Whole, it comes up beside the enemy.
        let whole = b.units[0].figures_start;
        b.units[0].set_figures(whole);
        b.units[0].set_front_damage(0);
        let Some(BattleCommand::Surface { unit: 0, to }) = surface_order(&b) else {
            return Err("no surfacing".into());
        };
        assert_eq!(distance(to, (6, 5)), 1, "{to:?}");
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
    fn a_whole_fight_ends() -> TestResult {
        let mut b = duel((3, 5), (10, 5));
        for _ in 0..2000 {
            if b.winner.is_some() {
                break;
            }
            let c = next_command(&b);
            b.apply(c).map_err(|e| format!("{e:?}"))?;
        }
        assert!(b.winner.is_some());
        Ok(())
    }

    #[test]
    fn the_battle_ai_takes_a_walled_city() -> TestResult {
        // Attackers with a crusher against a few guards behind the wall: the fight ends, and the
        // crusher has opened the walls or the army has come through the gate.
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
}
