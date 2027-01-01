//! `f4x-tools duel orders`: the battle orders of the live AI against those of the frozen reference.

use f4x_battle::battle::Battle;
use f4x_battle::map::{city_deployment, deployment, BattleMap, Pos};
use f4x_battle::testutil::{battle_of, content};
use f4x_battle::Side;
use f4x_def::map::TerrainClass;
use f4x_def::rng::GameRng;
use f4x_def::rules::battle_ground::Laid;

use crate::battle_speed::fighters;
use crate::contestant::{brains, Version};
use crate::duel::Lcg;

pub const USAGE: &str = "usage: f4x-tools duel orders [--battles N] [--most N] [--seed N]
  the live AI against the frozen reference, built in by `python3 scripts/ai_battle.py duel orders`: --battles pairs of
  fights (default 300) on each kind of field, of 2 to --most units a side (default 9) of about equal worth; the two
  fights of a pair are the same but for who plays which side
  prints, for each field, the pairs the new AI did better and worse in, the fights it won, and the worth it had left
  over the reference's, in hundredths of an army";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Open,
    Hills,
    /// A ridge nobody gets over between the armies, open at one end or both.
    Ridge,
    /// The same of holes, which fliers cross.
    Chasm,
    City,
    Walls,
}

const FIELDS: &[Field] = &[
    Field::Open,
    Field::Hills,
    Field::Ridge,
    Field::Chasm,
    Field::City,
    Field::Walls,
];

/// One of the numbers from the first to the last.
fn draw(rng: &mut Lcg, from: i32, to: i32) -> i32 {
    from + rng.below((to - from + 1).max(1) as usize) as i32
}

fn field(kind: Field, seed: u64, rng: &mut Lcg) -> BattleMap {
    let c = content();
    let rules = &c.rules.battle;
    let mut map = match kind {
        Field::Hills => {
            let mut scenery = GameRng::new(seed);
            return BattleMap::generate(Some(TerrainClass::Hills), rules.movement, &mut scenery);
        }
        Field::City | Field::Walls => {
            return BattleMap::open(rules.movement)
                .with_city(kind == Field::Walls, rules.city_wall);
        }
        Field::Open | Field::Ridge | Field::Chasm => BattleMap::open(rules.movement),
    };
    let laid = match kind {
        Field::Ridge => Laid::Peak,
        Field::Chasm => Laid::Well,
        _ => return map,
    };
    let (x, wide) = (draw(rng, 8, 9), draw(rng, 1, 3));
    let (from, long) = (draw(rng, 2, 9), draw(rng, 7, 13));
    for y in from..from + long {
        for x in x..x + wide {
            map.lay((x, y), Some(laid));
        }
    }
    // Half of them are bays that open towards one of the armies.
    if rng.below(2) == 0 {
        let arm = if rng.below(2) == 0 {
            7..x
        } else {
            x + wide..12
        };
        for x in arm {
            map.lay((x, from), Some(laid));
            map.lay((x, from + long - 1), Some(laid));
        }
    }
    map
}

fn armies(set: &[u16], most: usize, rng: &mut Lcg) -> [Vec<u16>; 2] {
    let rules = &content().rules;
    let worth = |list: &[u16]| -> f32 {
        list.iter()
            .filter_map(|&n| rules.units.id_numbered(n))
            .map(|id| rules.unit_worth(rules.units.get(id), 0))
            .sum()
    };
    loop {
        let mut army = || -> Vec<u16> {
            let count = 2 + rng.below(most - 1);
            (0..count).map(|_| set[rng.below(set.len())]).collect()
        };
        let (a, b) = (army(), army());
        let (wa, wb) = (worth(&a), worth(&b));
        if wa.max(wb) <= wa.min(wb) * 1.25 {
            return [a, b];
        }
    }
}

fn fight(kind: Field, set: &[u16], most: usize, seed: u64) -> Battle {
    let mut rng = Lcg(seed);
    let map = field(kind, seed, &mut rng);
    let [ours, theirs] = armies(set, most, &mut rng);
    let c = content();
    let rules = &c.rules.battle;
    let places = |attacker, count| match kind {
        Field::City | Field::Walls => {
            city_deployment(&rules.deployment, &rules.city_wall, attacker, count, false)
        }
        _ => deployment(&rules.deployment, attacker, count),
    };
    let stand = |list: &[u16], attacker| -> Vec<(u16, Pos)> {
        list.iter()
            .copied()
            .zip(places(attacker, list.len()))
            .collect()
    };
    let mut b = battle_of(&stand(&ours, true), &stand(&theirs, false), seed);
    b.map = map;
    b.settle();
    b
}

/// What the attacker has left over the defender, of what each side came with; and the winner, and whether time ran out.
struct Outcome {
    lead: f32,
    won: Option<Side>,
    late: bool,
}

fn play(mut b: Battle, versions: [Version; 2]) -> Result<Outcome, String> {
    let worth = |b: &Battle, side| -> f32 { b.active_units(side).map(|u| b.unit_worth(u)).sum() };
    let before = [worth(&b, Side::Attacker), worth(&b, Side::Defender)];
    let mut brains = brains(&versions, Version::New);
    while b.winner.is_none() {
        let Some(command) = brains.plain_command(&b) else {
            break;
        };
        b.apply(command.clone())
            .map_err(|e| format!("{command:?} refused: {e:?}"))?;
    }
    Ok(Outcome {
        lead: worth(&b, Side::Attacker) / before[0].max(f32::MIN_POSITIVE)
            - worth(&b, Side::Defender) / before[1].max(f32::MIN_POSITIVE),
        won: b.winner,
        late: b.turn > b.rules().turn_limit,
    })
}

#[derive(Default)]
struct Tally {
    better: u32,
    worse: u32,
    won: u32,
    /// Fights that ran out of time with the new AI attacking, and with the reference.
    late: [u32; 2],
    lead: f32,
    squares: f32,
}

pub fn run(args: &[String]) -> Result<(), String> {
    if !cfg!(feature = "reference") {
        return Err(format!("the reference AI is not built in\n{USAGE}"));
    }
    let (mut battles, mut most, mut seed) = (300u64, 9u64, 1u64);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let value = it.next().ok_or(USAGE)?;
        let value = value.parse::<u64>().map_err(|_| format!("bad {a}"))?;
        match a.as_str() {
            "--battles" => battles = value,
            "--most" => most = value.max(2),
            "--seed" => seed = value,
            // `ai_battle.py` adds it; the fights take every core.
            "--jobs" => {}
            _ => return Err(USAGE.to_string()),
        }
    }
    let set = fighters();
    println!("field    pairs better:worse  fights won  of  lead (+- 2 se)  out of time as attacker (new:reference)");
    for &kind in FIELDS {
        let seeds: Vec<u64> = (0..battles)
            .map(|n| seed.wrapping_mul(1_000_003).wrapping_add(n))
            .collect();
        let played = f4x_def::testdir::par_map(&seeds, |&s| {
            let b = fight(kind, &set, most as usize, s);
            let first = play(b.clone(), [Version::New, Version::Reference])?;
            let second = play(b, [Version::Reference, Version::New])?;
            Ok::<_, String>((first, second))
        });
        let mut t = Tally::default();
        for pair in played {
            let (first, second) = pair?;
            let lead = (first.lead - second.lead) / 2.0;
            t.better += u32::from(lead > 0.0);
            t.worse += u32::from(lead < 0.0);
            t.won += u32::from(first.won == Some(Side::Attacker));
            t.won += u32::from(second.won == Some(Side::Defender));
            t.late[0] += u32::from(first.late);
            t.late[1] += u32::from(second.late);
            t.lead += lead;
            t.squares += lead * lead;
        }
        let n = battles.max(1) as f32;
        let mean = t.lead / n;
        let error = ((t.squares / n - mean * mean).max(0.0) / n).sqrt();
        println!(
            "{:<8} {:>12}:{:<6} {:>10}  {:<4} {:>6.1} +-{:<5.1} {:>8}:{}",
            format!("{kind:?}").to_lowercase(),
            t.better,
            t.worse,
            t.won,
            battles * 2,
            mean * 100.0,
            error * 200.0,
            t.late[0],
            t.late[1],
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fight_of_every_field_is_repeatable_and_ends() {
        let set = fighters();
        for &kind in FIELDS {
            let once = || {
                let b = fight(kind, &set, 4, 5);
                play(b, [Version::New, Version::New]).expect("no order is refused")
            };
            let (a, b) = (once(), once());
            assert!(a.won.is_some(), "{kind:?}");
            assert_eq!((a.won, a.lead), (b.won, b.lead), "{kind:?}");
        }
    }
}
