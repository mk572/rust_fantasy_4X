//! The preview of an attack against the attack itself, played many times.

use f4x_battle::battle::{Battle, BattleCommand, BattleEvent};
use f4x_battle::map::Pos;
use f4x_battle::testutil::{content, open_map, reseeded, A, D};
use f4x_battle::{BattleUnit, Side};
use f4x_def::content::Content;
use f4x_def::rules::damage_type::RangedKind;
use f4x_def::rules::unit_flag::UnitFlag;
use f4x_def::rules::Ability;
use f4x_def::testdir::{mods_dir, par_map, TestResult};
use rand::{RngExt, SeedableRng};
use std::sync::Arc;

const GAMES: u64 = 700;

fn duel(content: &Arc<Content>, ours: u16, theirs: u16, gap: i32) -> Option<Battle> {
    let unit = |number, side, cell: Pos| {
        let id = content.rules.units.id_numbered(number)?;
        let mut unit = BattleUnit::from_def(&content.rules, id, side);
        unit.bind(content);
        Some(unit.at(cell))
    };
    let units = vec![
        unit(ours, Side::Attacker, (9, 10))?,
        unit(theirs, Side::Defender, (9 + gap, 10))?,
    ];
    let mut battle = Battle::new(content.clone(), A, D, open_map(), units, 1);
    let _ = battle.start();
    Some(battle)
}

/// Mean and spread of what was seen.
#[derive(Default)]
struct Seen {
    sum: f64,
    squares: f64,
}

impl Seen {
    fn add(&mut self, x: f64) {
        self.sum += x;
        self.squares += x * x;
    }

    fn check(&self, what: &str, said: f32, slack: f64) -> Result<(), String> {
        let n = GAMES as f64;
        let mean = self.sum / n;
        let spread = (self.squares / n - mean * mean).max(0.25 / n).sqrt();
        let off = (mean - f64::from(said)).abs();
        if off <= 5.0 * spread / n.sqrt() + slack * mean.max(1.0) {
            return Ok(());
        }
        Err(format!(
            "{what}: {mean:.3} in the battles, {said:.3} in the preview"
        ))
    }
}

fn compare(start: &Battle, shot: bool) -> Result<(), String> {
    let want = start.attack_preview(&start.units[0], &start.units[1], shot);
    let order = if shot {
        BattleCommand::Shoot { unit: 0, target: 1 }
    } else {
        BattleCommand::Attack { unit: 0, target: 1 }
    };
    let mut seen: [Seen; 6] = Default::default();
    for seed in 0..GAMES {
        let mut b = reseeded(start, seed);
        let events = b.apply(order.clone()).map_err(|e| format!("{e:?}"))?;
        let told = events.iter().find_map(|e| match *e {
            BattleEvent::Attacked {
                dealt,
                dealt_kills,
                taken,
                taken_kills,
                ..
            } => Some([dealt, dealt_kills as i32, taken, taken_kills as i32]),
            BattleEvent::Shot { dealt, kills, .. } => Some([dealt, kills as i32, 0, 0]),
            _ => None,
        });
        let told = told.ok_or("no attack was told of")?;
        for (s, x) in seen.iter_mut().zip(told) {
            s.add(f64::from(x));
        }
        seen[4].add(f64::from(u8::from(!b.units[1].is_active())));
        seen[5].add(f64::from(u8::from(!b.units[0].is_active())));
    }
    // A thief's healing and a gaze before the reply are reckoned by their means.
    let slack = 0.03;
    seen[0].check("dealt", want.dealt.damage, slack)?;
    seen[1].check("figures killed", want.dealt.kills, slack)?;
    seen[2].check("taken", want.taken.damage, slack)?;
    seen[3].check("figures lost", want.taken.kills, slack)?;
    seen[4].check("the target dies", want.dealt.dies, slack)?;
    seen[5].check("the attacker dies", want.taken.dies, slack)
}

type Game = (String, Arc<Content>);

fn games() -> Result<Vec<Game>, Box<dyn std::error::Error>> {
    let mut games = vec![("this game".to_string(), content())];
    for mod_dir in std::fs::read_dir(mods_dir())? {
        let name = mod_dir?.file_name().to_string_lossy().into_owned();
        if mods_dir().join(&name).join("content").is_dir() {
            let content = f4x_def::testdir::modded(&name);
            games.push((name, content));
        }
    }
    Ok(games)
}

/// Units that each bring something of their own to an attack.
fn telling(content: &Content) -> Vec<u16> {
    let mut seen: Vec<Ability> = Vec::new();
    let mut out = Vec::new();
    for (id, def) in content.rules.units.iter() {
        let new: Vec<Ability> = def
            .abilities
            .iter()
            .copied()
            .filter(|a| !seen.contains(a))
            .collect();
        if !new.is_empty() {
            seen.extend(new);
            out.push(id.num());
        }
    }
    out
}

#[test]
fn the_preview_is_what_attacks_do_on_average_in_every_game() -> TestResult {
    let games = games()?;
    let mut duels = Vec::new();
    for (name, content) in &games {
        let units = telling(content);
        let mut rng = rand_pcg::Pcg64Mcg::seed_from_u64(units.len() as u64);
        for &ours in &units {
            let theirs = units[rng.random_range(0..units.len())];
            duels.push((name, content, ours, theirs));
        }
    }
    let wrong: Vec<String> = par_map(&duels, |&(name, content, ours, theirs)| {
        let mut wrong = Vec::new();
        for (shot, gap) in [(false, 1), (true, 4)] {
            let Some(start) = duel(content, ours, theirs, gap) else {
                continue;
            };
            let u = &start.units[0];
            let shoots = matches!(u.ranged_kind, RangedKind::Missile | RangedKind::Magic);
            let able = u.can_attack() && start.check_target(0, 1).is_ok();
            if start.winner.is_some() || !able || shot && !(shoots && u.ammo > 0) {
                continue;
            }
            if let Err(why) = compare(&start, shot) {
                wrong.push(format!("{name}: {ours} on {theirs}, shot {shot}: {why}"));
            }
        }
        wrong
    })
    .concat();
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    Ok(())
}
/// Hasted, first striking, frightening, wounded, unlucky: what the shipped units do not bring
/// together by themselves.
#[test]
fn the_preview_follows_haste_fear_wounds_and_the_order_of_the_blows() -> TestResult {
    let pairs = [
        (181 /* cockatrices */, 104 /* high_men_spearmen */),
        (186 /* gorgons */, 113 /* high_men_paladins */),
        (167 /* night_stalker */, 104),
        (14 /* assassin */, 113),
        (170 /* wraiths */, 104),
        (177 /* angel */, 155 /* hell_hounds */),
        (161 /* doom_bat */, 104),
        (104, 104),
        (113, 170),
        (104, 181),
    ];
    let give = |b: &mut Battle, unit: usize, what: u16| {
        b.units[unit].grant(Ability::new(what));
    };
    let games = games()?;
    let mut fights = Vec::new();
    for (name, content) in &games {
        for (ours, theirs) in pairs {
            fights.extend((0..7).map(|change| (name, content, ours, theirs, change)));
        }
    }
    let wrong: Vec<String> = par_map(&fights, |&(name, content, ours, theirs, change)| {
        let mut b = duel(content, ours, theirs, 1)?;
        match change {
            0 => {}
            1 => b.units[0].put_flag(UnitFlag::Hasted),
            2 => b.units[1].put_flag(UnitFlag::Hasted),
            3 => {
                give(&mut b, 0, 7 /* cause_fear */);
                give(&mut b, 1, 31 /* immolation */);
            }
            4 => {
                b.units[0].put_flag(UnitFlag::Hasted);
                b.units[0].put_flag(UnitFlag::FirstStrike);
                give(&mut b, 1, 7 /* cause_fear */);
            }
            5 => {
                // Healing past full health makes every figure of a weak unit tougher.
                give(&mut b, 0, 34 /* life_steal */);
                give(&mut b, 1, 34 /* life_steal */);
            }
            _ => {
                for unit in &mut b.units {
                    let left = unit.hit_points() - unit.hit_points() / 3;
                    unit.set_hit_points(left);
                }
                give(&mut b, 0, 52 /* poison_touch */);
            }
        }
        if b.winner.is_some() || !b.units[0].can_attack() || b.check_target(0, 1).is_err() {
            return None;
        }
        let why = compare(&b, false).err()?;
        Some(format!(
            "{name}: {ours} on {theirs}, change {change}: {why}"
        ))
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    Ok(())
}

#[test]
fn the_chance_of_an_effect_is_the_share_of_attacks_it_takes_hold_in() -> TestResult {
    use f4x_battle::attack::{melee_exchange, Exchange};
    type Told = fn(&Exchange) -> bool;
    let turned: Told = |x| x.dealt.gone > 0;
    let cases: [(u16, u16, Told); 6] = [
        (
            181, /* cockatrices */
            65,  /* stoning_touch */
            turned,
        ),
        (186 /* gorgons */, 63 /* stoning_gaze */, turned),
        (
            104, /* high_men_spearmen */
            99,  /* destruction */
            turned,
        ),
        (
            170, /* wraiths */
            34,  /* life_steal */
            |x| x.dealt.drained > 0,
        ),
        (104, 101 /* power_drain */, |x| x.dealt.mana_lost > 0),
        (104, 65, turned),
    ];
    for (ours, ability, told) in cases {
        let mut b = duel(&content(), ours, 105 /* high_men_swordsmen */, 1).ok_or("no duel")?;
        let ability = Ability::new(ability);
        if !b.units[0].has(ability) {
            b.units[0].grant(ability);
        }
        b.units[0].put_flag(UnitFlag::Hasted);
        let effects = b.attack_effects(&b.units[0], &b.units[1], false);
        let mine = |e: &&f4x_battle::odds::EffectOdds| e.ability == ability && e.on_target;
        let said = effects
            .iter()
            .find(mine)
            .ok_or(format!("{ability:?} is not told of"))?;
        let mut seen = Seen::default();
        for seed in 0..GAMES {
            let (mut a, mut d) = b.melee_fighters(0, 1);
            let mut rng = rand_pcg::Pcg64Mcg::seed_from_u64(seed);
            let out = melee_exchange(&b.content.rules.battle, &mut a, &mut d, &mut rng);
            seen.add(f64::from(u8::from(told(&out))));
        }
        seen.check(&format!("{ours} with {ability:?}"), said.chance, 0.02)?;
    }
    Ok(())
}
