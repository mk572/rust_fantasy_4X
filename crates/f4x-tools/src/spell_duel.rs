//! `f4x-tools duel spells`: how much a spell changes a fight against each unit, to find outliers
//! (`docs/combat.md` 11).

use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::ladder::battle_events;
use f4x_ai::battle::cast::next_command;
use f4x_battle::battle::BattleCommand;
use f4x_battle::battle::BattleEvent;
use f4x_battle::battlemagic::caster::SpellAim;
use f4x_battle::map::BattleMap;
use f4x_battle::Side;
use f4x_core::battle::world::play_battle;
use f4x_core::player::PlayerId;
use f4x_core::world::FIRST_ROUND;
use f4x_core::world::{Command, Event, World};
use f4x_def::content::Content;
use f4x_def::rules::{CastContext, SpellId, SpellTarget};

use crate::ladder::base_game;

pub const USAGE: &str = "usage: f4x-tools duel spells [--unit N (default 47)] [--level 1-6 (default 1) | --balance] [--against N,N,..] [--hurt PERCENT] [--count N] [--spells N,N,.. | --all] [--seeds N (default 20)] [--jobs N] [--out DIR (default duel-out/spells)] [--content DIR]";

const P0: PlayerId = PlayerId(0);
const P1: PlayerId = PlayerId(1);
const MAX_COMMANDS: usize = 3000;
static TRACE: AtomicUsize = AtomicUsize::new(usize::MAX);

static HURT: AtomicU32 = AtomicU32::new(0);

static COUNT: AtomicUsize = AtomicUsize::new(1);

#[derive(Debug, Clone, Copy)]
struct Pairing {
    reference: u16,
    level: usize,
    other: u16,
    spell: SpellId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Variant {
    Base,
    Ours,
    Theirs,
}

#[derive(Debug, Default, Clone, Copy)]
struct Wins {
    won: u32,
    lost: u32,
    drawn: u32,
    missed: u32,
}

fn for_own(def: &f4x_def::rules::SpellDef) -> bool {
    matches!(def.target, SpellTarget::OwnUnit)
}

fn unit_spell(def: &f4x_def::rules::SpellDef) -> bool {
    matches!(
        def.target,
        SpellTarget::OwnUnit | SpellTarget::EnemyUnit | SpellTarget::AnyUnit
    )
}

fn fight(
    content: &Arc<Content>,
    pairing: Pairing,
    variant: Variant,
    reference_attacks: bool,
    seed: u64,
) -> Result<(Option<bool>, bool), String> {
    let Pairing {
        reference,
        level,
        other,
        spell,
    } = pairing;
    let def = content.rules.spells.get(spell);
    let own = for_own(def);
    let (mut world, mut rng) = base_game(content, seed)?;
    let (ref_owner, other_owner) = if reference_attacks {
        (P0, P1)
    } else {
        (P1, P0)
    };
    let spawn = |world: &mut World, owner: PlayerId, x: u32, num: u16| -> Result<_, String> {
        let id = content
            .rules
            .units
            .id_numbered(num)
            .ok_or(format!("no unit {num}"))?;
        Ok(world.spawn_unit(
            owner,
            f4x_core::map::Position {
                plane: f4x_core::map::Plane::Arcanus,
                x,
                y: 4,
            },
            id,
        ))
    };
    let (rx, ox) = if reference_attacks { (4, 5) } else { (5, 4) };
    let count = COUNT.load(Ordering::Relaxed).max(1);
    let mut r_units = Vec::new();
    let mut o_units = Vec::new();
    for _ in 0..count {
        r_units.push(spawn(&mut world, ref_owner, rx, reference)?);
        o_units.push(spawn(&mut world, other_owner, ox, other)?);
    }
    let (r_unit, o_unit) = (r_units[0], o_units[0]);
    for &unit in &r_units {
        crate::ladder::give_level(&mut world, content, unit, ref_owner, reference, level);
    }
    let hurt = HURT.load(Ordering::Relaxed);
    if hurt > 0 {
        for (unit, num) in r_units
            .iter()
            .map(|&u| (u, reference))
            .chain(o_units.iter().map(|&u| (u, other)))
        {
            let points = content
                .rules
                .units
                .iter()
                .find(|(_, d)| d.num == num)
                .map_or(0, |(_, d)| {
                    let stat = |s: f4x_def::rules::Stat| d.stats.get(&s).map_or(0, |v| v.floor());
                    stat(f4x_def::rules::Stat::MaxHp) * stat(f4x_def::rules::Stat::Figures).max(1)
                });
            world.scenario_set_hurt(unit, u32::try_from(points).unwrap_or(0) * hurt / 100);
        }
    }
    let (gainer, gainer_owner, caster_owner) = match variant {
        Variant::Base => (None, ref_owner, ref_owner),
        Variant::Ours => (Some(r_unit), ref_owner, ref_owner),
        Variant::Theirs => (Some(o_unit), other_owner, other_owner),
    };
    let mut pending = None;
    let mut healer = None;
    if let Some(gain) = gainer {
        if own && def.duration == f4x_def::rules::Duration::Instant {
            world.cheat_learn_spell(gainer_owner, spell);
            healer = Some(gainer_owner);
        } else if own {
            world.scenario_enchant_unit(gain, spell, gainer_owner);
        } else {
            let target = if gain == r_unit { o_unit } else { r_unit };
            pending = Some((caster_owner, target));
            world.cheat_learn_spell(caster_owner, spell);
        }
    }
    let (attackers, defenders) = if reference_attacks {
        (r_units, o_units)
    } else {
        (o_units, r_units)
    };
    let mut slot = None;
    world.apply_in(
        &mut slot,
        Command::BeginBattle {
            attackers,
            defenders,
        },
        FIRST_ROUND,
        &mut rng,
    );
    let Some(active) = slot.as_mut() else {
        return Err("no battle began".into());
    };
    active.battle.map = BattleMap::open(*active.battle.map.movement());
    if let Some(owner) = healer {
        let side = if owner == P0 {
            Side::Attacker
        } else {
            Side::Defender
        };
        give_mana(&mut slot, side);
    }
    let mut missed = false;
    let mut exhausted = false;
    for _ in 0..MAX_COMMANDS {
        let Some(battle) = slot.as_ref().map(|a| &a.battle) else {
            break;
        };
        if let Some((owner, target)) = pending {
            let side = if owner == P0 {
                Side::Attacker
            } else {
                Side::Defender
            };
            if battle.active == side {
                pending = None;
                let target_side = side.other();
                let index = battle
                    .units
                    .iter()
                    .position(|u| u.side == target_side)
                    .ok_or("no target in the battle")?;
                let _ = target;
                give_mana(&mut slot, side);
                let cast = BattleCommand::Cast {
                    spell,
                    aim: SpellAim::Unit(index),
                    mana: 0,
                };
                let events =
                    battle_events(play_battle(&mut world, &mut slot, cast, false, &mut rng));
                if events.iter().any(|e| matches!(e, Event::Rejected(_))) {
                    missed = true;
                }
                continue;
            }
        }
        let Some(active) = slot.as_ref() else { break };
        let Some(command) = next_command(&active.battle) else {
            break;
        };
        let events = battle_events(play_battle(
            &mut world,
            &mut slot,
            command.clone(),
            false,
            &mut rng,
        ));
        if TRACE.load(Ordering::Relaxed) == usize::from(other) {
            println!("{command:?} -> {events:?}");
        }
        for event in &events {
            match event {
                Event::Rejected(why) => return Err(format!("{command:?} refused: {why:?}")),
                Event::Battle(BattleEvent::Exhausted) => exhausted = true,
                Event::BattleEnded { winner, .. } => {
                    let outcome = if exhausted {
                        None
                    } else {
                        Some(*winner == ref_owner)
                    };
                    return Ok((outcome, missed));
                }
                _ => {}
            }
        }
    }
    Err("never ended".into())
}

fn seed_of(parts: &[u64]) -> u64 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for p in parts {
        h = (h ^ p).wrapping_mul(0x0100_0000_01b3).rotate_left(17);
    }
    h
}

fn series(
    content: &Arc<Content>,
    pairing: Pairing,
    variant: Variant,
    seeds: u64,
    errors: &mut Vec<String>,
) -> Wins {
    let Pairing {
        reference,
        level,
        other,
        ..
    } = pairing;
    let mut w = Wins::default();
    for i in 0..seeds {
        let seed = seed_of(&[u64::from(reference), level as u64, u64::from(other), i]);
        match fight(content, pairing, variant, i % 2 == 0, seed) {
            Ok((Some(true), m)) => {
                w.won += 1;
                w.missed += u32::from(m);
            }
            Ok((Some(false), m)) => {
                w.lost += 1;
                w.missed += u32::from(m);
            }
            Ok((None, m)) => {
                w.drawn += 1;
                w.missed += u32::from(m);
            }
            Err(e) => errors.push(format!(
                "{reference} v {other} {variant:?} seed {seed}: {e}"
            )),
        }
    }
    w
}

fn features(content: &Content, num: u16) -> String {
    let Some((_, d)) = content.rules.units.iter().find(|(_, d)| d.num == num) else {
        return String::new();
    };
    let stat = |s: f4x_def::rules::Stat| d.stats.get(&s).map_or(0, |v| v.floor());
    let abilities: Vec<String> = d.abilities.iter().map(|a| a.num().to_string()).collect();
    format!(
        "{:?},{},{},{},{},{},{},{},{},{}",
        d.kind,
        d.realm.map_or(-1, |r| i32::from(r.num())),
        i32::from(d.movement == f4x_def::rules::MovementType::Flying),
        stat(f4x_def::rules::Stat::Melee),
        stat(f4x_def::rules::Stat::Ranged),
        stat(f4x_def::rules::Stat::Defense),
        stat(f4x_def::rules::Stat::Resistance),
        stat(f4x_def::rules::Stat::MaxHp),
        stat(f4x_def::rules::Stat::Figures),
        abilities.join("+"),
    )
}

pub fn run(args: &[String]) -> Result<(), String> {
    let (mut reference, mut spells, mut all, mut seeds, mut jobs) =
        (47u16, Vec::<u16>::new(), false, 20u64, 4usize);
    let (mut level, mut balance) = (1usize, false);
    let mut against = Vec::<u16>::new();
    let mut out = PathBuf::from("duel-out/spells");
    let mut dir = PathBuf::from(f4x_def::SHIPPED_CONTENT);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = |n: &str| it.next().cloned().ok_or(format!("{n} needs a value"));
        match a.as_str() {
            "--unit" => reference = value("--unit")?.parse().map_err(|_| "bad unit")?,
            "--spells" => {
                for n in value("--spells")?.split(',') {
                    spells.push(n.trim().parse().map_err(|_| "bad spell number")?);
                }
            }
            "--all" => all = true,
            "--level" => level = value("--level")?.parse().map_err(|_| "bad level")?,
            "--balance" => balance = true,
            "--count" => {
                COUNT.store(
                    value("--count")?.parse().map_err(|_| "bad count")?,
                    Ordering::Relaxed,
                );
            }
            "--hurt" => {
                HURT.store(
                    value("--hurt")?.parse().map_err(|_| "bad percent")?,
                    Ordering::Relaxed,
                );
            }
            "--against" => {
                for n in value("--against")?.split(',') {
                    against.push(n.trim().parse().map_err(|_| "bad unit number")?);
                }
            }
            "--trace" => {
                TRACE.store(
                    value("--trace")?.parse().map_err(|_| "bad unit")?,
                    Ordering::Relaxed,
                );
                seeds = 1;
                jobs = 1;
            }
            "--seeds" => seeds = value("--seeds")?.parse().map_err(|_| "bad seeds")?,
            "--jobs" => jobs = value("--jobs")?.parse().map_err(|_| "bad jobs")?,
            "--out" => out = value("--out")?.into(),
            "--content" => dir = value("--content")?.into(),
            other => return Err(format!("unknown option {other:?}\n{USAGE}")),
        }
    }
    let content = Arc::new(
        f4x_def::load::load_content_layers(&[&dir, std::path::Path::new(f4x_def::SHIPPED_CONTENT)])
            .map_err(|e| e.to_string())?,
    );
    if all {
        spells = content
            .rules
            .spells
            .iter()
            .filter(|(_, d)| {
                unit_spell(d)
                    && (d.contexts.contains(&CastContext::Battle)
                        || d.contexts.contains(&CastContext::Overland))
            })
            .map(|(_, d)| d.num)
            .collect();
    }
    if spells.is_empty() {
        return Err(format!("no spell given\n{USAGE}"));
    }
    let opponents: Vec<u16> = content
        .rules
        .units
        .iter()
        .filter(|(_, d)| d.is_fighter())
        .map(|(_, d)| d.num)
        .filter(|n| against.is_empty() || against.contains(n))
        .collect();
    std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
    for spell_num in spells {
        let Some(spell) = content.rules.spells.id_numbered(spell_num) else {
            return Err(format!("no spell {spell_num}"));
        };
        let spell_def = content.rules.spells.get(spell);
        let rows = Mutex::new(Vec::<(u16, usize, Wins, Wins, Wins)>::new());
        let errors = Mutex::new(Vec::<String>::new());
        let next = AtomicUsize::new(0);
        std::thread::scope(|s| {
            for _ in 0..jobs.max(1) {
                s.spawn(|| loop {
                    let i = next.fetch_add(1, Ordering::Relaxed);
                    let Some(&other) = opponents.get(i) else {
                        break;
                    };
                    let mut errs = Vec::new();
                    let level = if balance {
                        (1..=6usize)
                            .map(|l| {
                                let pairing = Pairing {
                                    reference,
                                    level: l,
                                    other,
                                    spell,
                                };
                                let w = series(
                                    &content,
                                    pairing,
                                    Variant::Base,
                                    seeds.min(20),
                                    &mut Vec::new(),
                                );
                                let n = f64::from(w.won + w.lost + w.drawn).max(1.0);
                                let share = (f64::from(w.won) + 0.5 * f64::from(w.drawn)) / n;
                                ((share - 0.5).abs(), l)
                            })
                            .min_by(|a, b| a.0.total_cmp(&b.0))
                            .map_or(1, |(_, l)| l)
                    } else {
                        level
                    };
                    let pairing = Pairing {
                        reference,
                        level,
                        other,
                        spell,
                    };
                    let base = series(&content, pairing, Variant::Base, seeds, &mut errs);
                    let ours = series(&content, pairing, Variant::Ours, seeds, &mut errs);
                    let theirs = series(&content, pairing, Variant::Theirs, seeds, &mut errs);
                    if let Ok(mut e) = errors.lock() {
                        e.extend(errs);
                    }
                    if let Ok(mut r) = rows.lock() {
                        r.push((other, level, base, ours, theirs));
                    }
                });
            }
        });
        let mut rows = rows.into_inner().map_err(|e| e.to_string())?;
        rows.sort_by_key(|r| r.0);
        let mut csv = String::from(
            "opponent,id,kind,realm,flies,melee,ranged,defense,resistance,hp,figures,abilities,level,base_won,base_lost,base_drawn,ours_won,ours_lost,ours_drawn,ours_missed,theirs_won,theirs_lost,theirs_drawn,theirs_missed\n",
        );
        for (other, lvl, b, o, t) in &rows {
            let id = content
                .rules
                .units
                .iter()
                .find(|(_, d)| d.num == *other)
                .map_or(String::new(), |(_, d)| d.id.clone());
            csv += &format!(
                "{other},{id},{},{lvl},{},{},{},{},{},{},{},{},{},{},{}\n",
                features(&content, *other),
                b.won,
                b.lost,
                b.drawn,
                o.won,
                o.lost,
                o.drawn,
                o.missed,
                t.won,
                t.lost,
                t.drawn,
                t.missed,
            );
        }
        let path = out.join(format!("spell_{spell_num}_{}.csv", spell_def.id));
        std::fs::write(&path, csv).map_err(|e| e.to_string())?;
        let errs = errors.into_inner().map_err(|e| e.to_string())?;
        let rate = |f: fn(&(u16, usize, Wins, Wins, Wins)) -> Wins| {
            let (mut won, mut all) = (0u32, 0u32);
            for r in &rows {
                let w = f(r);
                won += w.won;
                all += w.won + w.lost + w.drawn;
            }
            f64::from(won) / f64::from(all.max(1))
        };
        println!(
            "spell {spell_num} {}: {} opponents, win rate base {:.3} ours {:.3} theirs {:.3}, {} errors -> {}",
            spell_def.id,
            rows.len(),
            rate(|r| r.2),
            rate(|r| r.3),
            rate(|r| r.4),
            errs.len(),
            path.display()
        );
        for e in errs.iter().take(3) {
            println!("  {e}");
        }
    }
    Ok(())
}

fn give_mana(slot: &mut Option<f4x_core::battle::world::ActiveBattle>, side: Side) {
    if let Some(a) = slot.as_mut() {
        a.battle.set_caster(
            side,
            f4x_battle::battlemagic::caster::BattleCaster::new(1000, 1000, 10),
        );
    }
}
