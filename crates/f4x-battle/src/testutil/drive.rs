//! The players of the tests: random, scripted, and [`battle_policy`] for the crates above.

use f4x_def::rules::defs::CastContext;
use f4x_def::rules::unit_effect::UnitEffect;
use f4x_def::rules::SpellId;
use rand::seq::IndexedRandom;
use rand::{RngExt, SeedableRng};
use rand_pcg::Pcg64Mcg;

use super::stub::StubWorld;
use crate::battle::{Battle, BattleCommand, BattleError, BattleEvent, SpellAim, SpellError};
use crate::battlemagic::field::Field;
use crate::battlemagic::spell::Cast;
use crate::battlemagic::spell_type::SpellType;
use crate::battlemagic::unit_cast::SpellSource;
use crate::map::{distance, GRID_H, GRID_W};

pub fn spell_for(field: Field) -> SpellId {
    super::content()
        .rules
        .spells
        .iter()
        .find(|(_, def)| Field::of(def) == Some(field))
        .map(|(id, _)| id)
        .expect("a shipped spell raises the field")
}

pub fn act(
    b: &mut Battle,
    world: &StubWorld,
    command: BattleCommand,
) -> Result<Vec<BattleEvent>, BattleError> {
    world.install(b);
    match command {
        BattleCommand::Cast { spell, aim, mana } => wizard_cast(b, spell, aim, mana),
        BattleCommand::UnitCast {
            unit,
            spell,
            aim,
            mana,
        } => unit_cast(b, unit, spell, aim, mana),
        BattleCommand::SummonDemon { unit } => {
            let mut events = vec![b.summon_demon(unit)?];
            events.extend(b.check_winner());
            Ok(events)
        }
        other => b.apply(other),
    }
}

pub fn check_wizard_spell(
    b: &Battle,
    spell: SpellId,
    mana: u32,
) -> Result<(SpellType, i32), BattleError> {
    let err = BattleError::Spell;
    let caster = b.check_caster()?;
    let def = b.content.rules.spells.get(spell);
    if !def.contexts.contains(&CastContext::Battle) {
        return Err(err(SpellError::NotForBattle));
    }
    let kind = SpellType::of(spell, def)
        .filter(|kind| !kind.unit_only())
        .ok_or(err(SpellError::Unsupported))?;
    let pool = if !kind.takes_extra_mana(&b.content.rules.battle) || mana == 0 {
        def.cost as i32
    } else {
        mana as i32
    };
    if pool < def.cost as i32 {
        return Err(err(SpellError::TooLittle));
    }
    if pool > caster.affordable() {
        return Err(err(SpellError::TooExpensive));
    }
    if b.ward_stops(b.active, Some(def.realm)) {
        return Err(err(SpellError::Warded));
    }
    Ok((kind, pool))
}

fn wizard_cast(
    b: &mut Battle,
    spell: SpellId,
    aim: SpellAim,
    mana: u32,
) -> Result<Vec<BattleEvent>, BattleError> {
    if b.winner.is_some() {
        return Err(BattleError::Over);
    }
    let (kind, pool) = check_wizard_spell(b, spell, mana)?;
    let content = b.content.arc();
    let def = content.rules.spells.get(spell);
    let side = b.active;
    b.check_aim(side, spell, def, &kind, aim)
        .map_err(BattleError::Spell)?;
    let paid = b.pay_for_spell(pool);
    let mut events = vec![BattleEvent::SpellCast {
        side,
        spell,
        skill: pool,
        mana: paid,
    }];
    let stopped =
        b.node_stops(Some(def.realm), pool as u32) || b.counter_magic_stops(side, pool as u32);
    if stopped {
        events.push(BattleEvent::SpellCountered { side, spell });
    } else {
        let cast = Cast {
            spell,
            def,
            kind,
            side,
            player: b.player_of(side),
            aim,
            pool,
        };
        events.extend(b.apply_spell(&cast));
    }
    b.note_invisibility();
    events.extend(b.check_winner());
    Ok(events)
}

fn unit_cast(
    b: &mut Battle,
    unit: usize,
    spell: SpellId,
    aim: SpellAim,
    mana: u32,
) -> Result<Vec<BattleEvent>, BattleError> {
    let (def, kind, source, paid, pool) = b.check_unit_cast(unit, spell, aim, mana)?;
    let side = b.active;
    let save = b.pay_unit_cast(unit, spell, source, paid);
    let mut events = vec![BattleEvent::UnitSpellCast {
        unit,
        spell,
        mana: paid,
    }];
    let exempt = source == SpellSource::Ability && UnitEffect::of(&def) == Some(UnitEffect::Web);
    let stopped = !exempt
        && (b.node_stops(Some(def.realm), pool as u32) || b.counter_magic_stops(side, pool as u32));
    if stopped {
        events.push(BattleEvent::SpellCountered { side, spell });
    } else {
        b.save_penalty = save;
        b.spell_caster = Some(unit);
        let cast = Cast {
            spell,
            def: &def,
            kind,
            side,
            player: b.player_of(side),
            aim,
            pool,
        };
        events.extend(b.apply_spell(&cast));
        b.save_penalty = 0;
        b.spell_caster = None;
    }
    b.note_invisibility();
    events.extend(b.check_winner());
    Ok(events)
}

pub fn aim_candidates(b: &Battle) -> Vec<SpellAim> {
    let mut out = vec![SpellAim::None];
    out.extend(b.units.iter().map(|u| SpellAim::Unit(u.id)));
    for y in 0..GRID_H {
        for x in 0..GRID_W {
            if b.map.is_playable((x, y)) {
                out.push(SpellAim::Tile((x, y)));
            }
        }
    }
    out
}

pub fn wizard_aims(b: &Battle, world: &StubWorld, spell: SpellId) -> Vec<SpellAim> {
    let mut b = b.clone();
    world.install(&mut b);
    let b = &b;
    let Ok((kind, _)) = check_wizard_spell(b, spell, 0) else {
        return Vec::new();
    };
    let def = b.content.rules.spells.get(spell);
    aim_candidates(b)
        .into_iter()
        .filter(|&aim| b.check_aim(b.active, spell, def, &kind, aim).is_ok())
        .collect()
}

#[derive(Debug, Clone)]
pub struct Step {
    pub command: BattleCommand,
    pub result: Result<Vec<BattleEvent>, BattleError>,
}

#[derive(Debug, Clone, Default)]
pub struct Play {
    pub steps: usize,
    pub turns_ended: usize,
    pub casts: usize,
}

pub fn random_play(
    b: &mut Battle,
    world: &StubWorld,
    seed: u64,
    limit: usize,
    mut each: impl FnMut(&Battle, &Step, &Battle),
) -> Play {
    world.install(b);
    let mut rng = Pcg64Mcg::seed_from_u64(seed);
    let spells = super::battle_spells();
    let mut play = Play::default();
    while b.winner.is_none() && play.steps < limit {
        let command = pick(b, world, &spells, &mut rng);
        let before = b.clone();
        let result = act(b, world, command.clone());
        if matches!(command, BattleCommand::EndTurn) {
            play.turns_ended += 1;
        }
        if result.is_ok()
            && matches!(
                command,
                BattleCommand::Cast { .. } | BattleCommand::UnitCast { .. }
            )
        {
            play.casts += 1;
        }
        play.steps += 1;
        each(&before, &Step { command, result }, b);
    }
    play
}

fn pick(b: &Battle, world: &StubWorld, spells: &[SpellId], rng: &mut Pcg64Mcg) -> BattleCommand {
    if rng.random_ratio(1, 8) && b.check_caster().is_ok() {
        let spell = *spells.choose(rng).expect("the content has battle spells");
        let aims = wizard_aims(b, world, spell);
        if let Some(&aim) = aims.choose(rng) {
            let mana = rng.random_range(0..=b.content.rules.spells.get(spell).cost * 3);
            return BattleCommand::Cast { spell, aim, mana };
        }
    }
    if rng.random_ratio(1, 6) {
        let casts = b.legal_unit_casts();
        if let Some((unit, cast)) = casts.choose(rng) {
            let aim = *cast.aims.choose(rng).expect("a legal cast has an aim");
            let mana = rng.random_range(cast.least_mana..=cast.most_mana);
            return BattleCommand::UnitCast {
                unit: *unit,
                spell: cast.spell,
                aim,
                mana,
            };
        }
        let demons: Vec<usize> = b
            .active_units(b.active)
            .filter(|u| b.demon_squares(u.id).is_ok())
            .map(|u| u.id)
            .collect();
        if let Some(&unit) = demons.choose(rng) {
            return BattleCommand::SummonDemon { unit };
        }
    }
    let legal = b.legal_commands();
    if rng.random_ratio(1, 400) {
        return BattleCommand::Flee;
    }
    let strikes: Vec<&BattleCommand> = legal
        .iter()
        .filter(|c| {
            matches!(
                c,
                BattleCommand::Attack { .. }
                    | BattleCommand::Shoot { .. }
                    | BattleCommand::AttackWall { .. }
                    | BattleCommand::ShootWall { .. }
            )
        })
        .collect();
    if !strikes.is_empty() && rng.random_ratio(3, 4) {
        return (*strikes.choose(rng).expect("not empty")).clone();
    }
    let moves: Vec<&BattleCommand> = legal
        .iter()
        .filter(|c| matches!(c, BattleCommand::Move { .. }))
        .collect();
    if !moves.is_empty() && rng.random_ratio(2, 3) {
        if rng.random_ratio(3, 4) {
            let enemies: Vec<_> = b.active_units(b.active.other()).map(|u| u.cell).collect();
            let near = |c: &&BattleCommand| match *c {
                BattleCommand::Move { to, .. } => {
                    enemies.iter().map(|&e| distance(*to, e)).min().unwrap_or(0)
                }
                _ => u32::MAX,
            };
            if let Some(best) = moves.iter().copied().min_by_key(near) {
                return best.clone();
            }
        }
        return (*moves.choose(rng).expect("not empty")).clone();
    }
    let rest: Vec<&BattleCommand> = legal
        .iter()
        .filter(|c| !matches!(c, BattleCommand::Flee))
        .collect();
    if rng.random_ratio(1, 3) || rest.len() <= 1 {
        return BattleCommand::EndTurn;
    }
    (*rest.choose(rng).expect("not empty")).clone()
}

pub fn scripted(
    b: &mut Battle,
    world: &StubWorld,
    commands: &[BattleCommand],
) -> Vec<Result<Vec<BattleEvent>, BattleError>> {
    world.install(b);
    commands.iter().map(|c| act(b, world, c.clone())).collect()
}

pub fn end_turns(b: &mut Battle, n: usize) -> Vec<BattleEvent> {
    let mut all = Vec::new();
    for _ in 0..n {
        all.extend(
            b.apply(BattleCommand::EndTurn)
                .expect("a battle that is on ends a turn"),
        );
    }
    all
}

pub fn battle_policy(battle: &Battle) -> Option<BattleCommand> {
    use crate::battle::RangedKind;
    let side = battle.active;
    for unit in battle.active_units(side) {
        if unit.moves_left == 0 {
            continue;
        }
        let Some(enemy) = battle
            .active_units(side.other())
            .filter(|e| battle.seen_by(side, e.id))
            .min_by_key(|e| (distance(unit.cell, e.cell), e.id))
        else {
            return Some(BattleCommand::EndTurn);
        };
        if unit.can_attack() {
            if distance(unit.cell, enemy.cell) == 1 {
                return Some(BattleCommand::Attack {
                    unit: unit.id,
                    target: enemy.id,
                });
            }
            let shoots = matches!(unit.ranged_kind, RangedKind::Missile | RangedKind::Magic)
                && unit.own_ranged > 0
                && unit.ammo > 0;
            if shoots && !battle.blocked_by_darkness(unit.id, enemy.id) {
                return Some(BattleCommand::Shoot {
                    unit: unit.id,
                    target: enemy.id,
                });
            }
        }
        if unit.moves_left > 0 {
            let here = distance(unit.cell, enemy.cell);
            let best = battle
                .reachable(unit.id)
                .into_iter()
                .min_by_key(|&(p, cost)| (distance(p, enemy.cell), cost, p));
            if let Some((to, _)) = best {
                if distance(to, enemy.cell) < here {
                    return Some(BattleCommand::Move { unit: unit.id, to });
                }
            }
        }
        return Some(BattleCommand::Done { unit: unit.id });
    }
    Some(BattleCommand::EndTurn)
}
