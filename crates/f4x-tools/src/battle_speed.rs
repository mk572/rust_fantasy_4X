//! `f4x-tools duel speed`: how long the battle AI and the battle rules take as the sides grow.

use std::time::Instant;

use f4x_ai::battle::order::next_command;
use f4x_battle::battle::{Battle, BattleCommand};
use f4x_battle::battlemagic::wizard_cast::KnownSpell;
use f4x_battle::map::{BattleMap, Pos};
use f4x_battle::testutil::{battle_of, battle_spells, content, stub::StubWorld};
use f4x_battle::Side;
use f4x_core::rules::MovementType;

pub const USAGE: &str = "usage: f4x-tools duel speed [--sizes N,N,...] [--battles N] [--turns N]
  battles of N units a side (default 9,18,36,60) in the open, at a walled city, and with wizards who know every
  battle spell; --battles of each (default 4), each for at most --turns turns (default 12)
  prints the time and orders of each kind, and a number that changes when any battle goes another way";

/// One price for all, so that no spell is left out of the choice.
const SPELL_COST: i32 = 20;
const COLUMNS: usize = 4;
const WEST: i32 = 1;
const EAST: i32 = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Open,
    Walls,
    Wizards,
}

/// Both sides get the same ones, so that neither flees at once. Units that fight and walk or fly, spread over the content's list so that every kind takes part.
pub(crate) fn fighters() -> Vec<u16> {
    let content = content();
    let units = content.rules.units.iter();
    let mut set: Vec<u16> = units
        .filter(|(id, u)| {
            u.movement != MovementType::Sailing
                && u.kind != f4x_def::rules::UnitKind::Hero
                && content.rules.combat_rating(content.rules.units.get(*id), 0) > Some(0.0)
        })
        .map(|(_, u)| u.num)
        .collect();
    set.sort_unstable();
    set
}

fn side(set: &[u16], count: usize, start: usize, west: i32) -> Vec<(u16, Pos)> {
    (0..count)
        .map(|i| {
            let number = set[(start + i * 37) % set.len()];
            let cell = ((i % COLUMNS) as i32, (i / COLUMNS) as i32);
            (number, (west + cell.0, 4 + cell.1))
        })
        .collect()
}

fn battle(set: &[u16], place: Place, count: usize, n: usize) -> Battle {
    let ours = side(set, count, n * 11, WEST);
    let theirs = side(set, count, n * 11, EAST);
    let mut b = battle_of(&ours, &theirs, n as u64 + 1);
    match place {
        Place::Open => {}
        Place::Walls => {
            let rules = &b.content.rules.battle;
            b.map = BattleMap::open(rules.movement).with_city(true, rules.city_wall);
        }
        Place::Wizards => {
            for magic in &mut b.magic {
                magic.spells = battle_spells()
                    .into_iter()
                    .map(|spell| KnownSpell {
                        spell,
                        cost: SPELL_COST,
                        cut: 0,
                    })
                    .collect();
            }
            StubWorld::sourced(&b).install(&mut b);
        }
    }
    b
}

/// The orders given, and a number made of where everyone ended.
fn play(b: &mut Battle, turns: u32) -> (u32, u64) {
    let mut orders = 0;
    while b.winner.is_none() && b.turn <= turns {
        let command = f4x_ai::battle::cast::next_command(b).unwrap_or(BattleCommand::EndTurn);
        orders += 1;
        // A spell that only a whole game can cast is refused: the plain order takes its place.
        if b.apply(command.clone()).is_err() {
            if let BattleCommand::Cast { spell, .. } = command {
                let side = b.active.index();
                b.magic[side].spells.retain(|k| k.spell != spell);
            } else if b.apply(next_command(b)).is_err() {
                break;
            }
        }
    }
    let mut sum = u64::from(b.winner == Some(Side::Attacker));
    for u in &b.units {
        for part in [u.cell.0, u.cell.1, u.hit_points()] {
            sum = sum.wrapping_mul(1_000_003).wrapping_add(part as u64);
        }
    }
    (orders, sum)
}

pub fn run(args: &[String]) -> Result<(), String> {
    let (mut sizes, mut battles, mut turns) = (vec![9usize, 18, 36, 60], 4usize, 12u32);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let value = it.next().ok_or(USAGE)?;
        let number = |s: &str| s.trim().parse::<usize>().map_err(|_| format!("bad {a}"));
        match a.as_str() {
            "--sizes" => sizes = value.split(',').map(number).collect::<Result<_, _>>()?,
            "--battles" => battles = number(value)?,
            "--turns" => turns = number(value)? as u32,
            _ => return Err(USAGE.to_string()),
        }
    }
    let set = fighters();
    if set.is_empty() {
        return Err("no unit that fights".to_string());
    }
    println!("place    a side  ms a battle  orders  us an order  result");
    for place in [Place::Open, Place::Walls, Place::Wizards] {
        for &count in &sizes {
            let mut played: Vec<Battle> = (0..battles)
                .map(|n| battle(&set, place, count, n))
                .collect();
            let begun = Instant::now();
            let (mut orders, mut result) = (0, 0u64);
            for b in &mut played {
                let (given, sum) = play(b, turns);
                orders += given;
                result = result.wrapping_mul(31).wrapping_add(sum);
            }
            let ms = begun.elapsed().as_secs_f64() * 1000.0;
            println!(
                "{:<8} {count:>6}  {:>11.1}  {orders:>6}  {:>11.1}  {result:016x}",
                format!("{place:?}").to_lowercase(),
                ms / battles.max(1) as f64,
                ms * 1000.0 / f64::from(orders.max(1)),
            );
        }
    }
    Ok(())
}
