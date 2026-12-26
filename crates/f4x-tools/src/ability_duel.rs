//! `f4x-tools duel abilities`: what an ability is worth, for the abilities the ladder's fit never
//! saw (`docs/combat.md` 11). Each unit that has the ability is laddered against units of a like
//! worth, once as it is and once without the ability; the factor is the geometric mean of what the
//! ability multiplies the exchange rate by. An ability no unit has is given to units of the middle
//! of the worth instead.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use f4x_def::content::Content;
use f4x_def::modding::{ModList, Part, GAME_VERSION};
use f4x_def::rules::{Ability, UnitId};

use crate::ladder::{ladder, Kind};

pub const USAGE: &str = "usage: f4x-tools duel abilities --ability N,N,.. [--mod DIR] [--carriers N (default 6)] [--against N (default 8)] [--seeds N (default 20)] [--jobs N]";

#[derive(Debug, Clone, Copy)]
struct Job {
    carrier: u16,
    other: u16,
}

fn load(mod_dir: Option<&Path>) -> Result<Content, String> {
    let shipped = Path::new(f4x_def::SHIPPED_CONTENT);
    let Some(dir) = mod_dir else {
        return f4x_def::load::load_content_layers(&[shipped]).map_err(|e| e.to_string());
    };
    let list = ModList::load(&[dir.to_path_buf()], GAME_VERSION).map_err(|e| e.to_string())?;
    let layers = list.layers(Part::Content);
    let dirs: Vec<&Path> = layers
        .iter()
        .map(PathBuf::as_path)
        .chain([shipped])
        .collect();
    let ai = list.layers(Part::Ai);
    let ai: Vec<&Path> = ai.iter().map(PathBuf::as_path).collect();
    let mut content = f4x_ai::setting::load_game(&dirs, &ai).map_err(|e| e.to_string())?;
    content.mods = list.records();
    Ok(content)
}

fn unit_id(content: &Content, num: u16) -> Result<UnitId, String> {
    content
        .rules
        .units
        .id_numbered(num)
        .ok_or(format!("no unit {num}"))
}

fn has(content: &Content, num: u16, ability: Ability) -> bool {
    unit_id(content, num).is_ok_and(|id| content.rules.units.get(id).abilities.contains(&ability))
}

/// The unit with the ability put on or taken off.
fn with_ability(
    content: &Content,
    num: u16,
    ability: Ability,
    on: bool,
) -> Result<Arc<Content>, String> {
    let mut changed = content.copy_to_change();
    let unit = changed
        .rules
        .units
        .by_num_mut(num)
        .ok_or(format!("no unit {num}"))?;
    unit.abilities.retain(|&a| a != ability);
    if on {
        unit.abilities.push(ability);
    }
    Ok(Arc::new(changed))
}

/// The units in the order of their worth; heroes and units with no worth are left out.
fn by_worth(content: &Content) -> Vec<(u16, f32)> {
    let mut all: Vec<(u16, f32)> = content
        .rules
        .units
        .iter()
        .filter(|(_, u)| u.kind != f4x_def::rules::UnitKind::Hero)
        .filter_map(|(_, u)| Some((u.num, content.rules.estimated_rating(u, 0)?)))
        .filter(|&(_, worth)| worth > 0.0)
        .collect();
    all.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    all
}

/// `n` of the values, evenly spread over the list.
fn spread<T: Copy>(list: &[T], n: usize) -> Vec<T> {
    if list.len() <= n {
        return list.to_vec();
    }
    (0..n).map(|i| list[i * list.len() / n]).collect()
}

fn jobs_for(content: &Content, ability: Ability, carriers: usize, against: usize) -> Vec<Job> {
    let worth = by_worth(content);
    let mut own: Vec<u16> = worth
        .iter()
        .map(|w| w.0)
        .filter(|&n| has(content, n, ability))
        .collect();
    if own.is_empty() {
        let middle = &worth[worth.len() / 4..worth.len() * 3 / 4];
        own = middle.iter().map(|w| w.0).collect();
    }
    let mut jobs = Vec::new();
    for carrier in spread(&own, carriers) {
        let at = worth.iter().position(|w| w.0 == carrier).unwrap_or(0);
        let low = at.saturating_sub(against);
        let near: Vec<u16> = worth[low..(at + against + 1).min(worth.len())]
            .iter()
            .map(|w| w.0)
            .filter(|&n| n != carrier && !has(content, n, ability))
            .collect();
        jobs.extend(
            spread(&near, against)
                .into_iter()
                .map(|other| Job { carrier, other }),
        );
    }
    jobs
}

/// What the ability multiplies the carrier's exchange rate against the other by, as a logarithm;
/// `None` when either fight is one-sided or never decided.
fn measure(
    content: &Content,
    ability: Ability,
    job: Job,
    seeds: u64,
    errors: &mut Vec<String>,
) -> Result<Option<f64>, String> {
    let mut rate = |on: bool| -> Result<Option<f64>, String> {
        let content = with_ability(content, job.carrier, ability, on)?;
        let pair = ladder(
            &content,
            job.carrier,
            job.other,
            (0, 0),
            seeds,
            None,
            errors,
        );
        Ok(matches!(pair.kind, Kind::Flip | Kind::Even)
            .then(|| pair.log_ratio())
            .flatten())
    };
    Ok(match (rate(true)?, rate(false)?) {
        (Some(with), Some(without)) => Some(with - without),
        _ => None,
    })
}

pub fn run(args: &[String]) -> Result<(), String> {
    let (mut abilities, mut mod_dir) = (Vec::<u16>::new(), None::<PathBuf>);
    let (mut carriers, mut against, mut seeds) = (6usize, 8usize, 20u64);
    let mut threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut args = args.iter();
    let number = |text: &String, name: &str| -> Result<u64, String> {
        text.parse().map_err(|_| format!("{name}: not a number"))
    };
    while let Some(arg) = args.next() {
        let value = args.next().ok_or(USAGE)?;
        match arg.as_str() {
            "--ability" => {
                for n in value.split(',') {
                    abilities.push(n.parse().map_err(|_| "--ability: not a number")?);
                }
            }
            "--mod" => mod_dir = Some(value.into()),
            "--carriers" => carriers = number(value, "--carriers")? as usize,
            "--against" => against = number(value, "--against")? as usize,
            "--seeds" => seeds = number(value, "--seeds")?,
            "--jobs" => threads = number(value, "--jobs")? as usize,
            _ => return Err(USAGE.into()),
        }
    }
    if abilities.is_empty() {
        return Err(USAGE.into());
    }
    let content = load(mod_dir.as_deref())?;
    for num in abilities {
        let ability = Ability::new(num);
        let id = content
            .rules
            .abilities
            .iter()
            .find(|(_, a)| a.num == num)
            .map(|(_, a)| a.id.clone())
            .ok_or(format!("no ability {num}"))?;
        let jobs = jobs_for(&content, ability, carriers, against);
        let next = AtomicUsize::new(0);
        let found = Mutex::new((Vec::new(), Vec::new()));
        std::thread::scope(|scope| {
            for _ in 0..threads.max(1) {
                scope.spawn(|| {
                    while let Some(&job) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
                        let mut errors = Vec::new();
                        let gain = measure(&content, ability, job, seeds, &mut errors);
                        let mut found = found.lock().unwrap_or_else(|e| e.into_inner());
                        match gain {
                            Ok(Some(gain)) => found.0.push(gain),
                            Ok(None) => {}
                            Err(e) => errors.push(e),
                        }
                        found.1.append(&mut errors);
                    }
                });
            }
        });
        let (gains, errors) = found.into_inner().unwrap_or_else(|e| e.into_inner());
        let n = gains.len().max(1) as f64;
        let mean = gains.iter().sum::<f64>() / n;
        let spread = (gains.iter().map(|g| (g - mean).powi(2)).sum::<f64>() / n / n).sqrt();
        println!(
            "{num} {id}: factor {:.3} (log {mean:.3} +- {spread:.3}) from {} of {} pairs, {} errors",
            mean.exp(),
            gains.len(),
            jobs.len(),
            errors.len()
        );
        for e in errors.iter().take(3) {
            println!("    {e}");
        }
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testutil::shipped;

    #[test]
    fn the_carriers_have_the_ability_and_those_they_fight_do_not() {
        let content = shipped();
        let ability = Ability::new(22 /* first_strike */);
        let jobs = jobs_for(content, ability, 3, 4);
        assert!(!jobs.is_empty());
        for job in jobs {
            assert!(has(content, job.carrier, ability), "{job:?}");
            assert!(!has(content, job.other, ability), "{job:?}");
            let without =
                with_ability(content, job.carrier, ability, false).expect("the unit is there");
            assert!(!has(&without, job.carrier, ability));
        }
    }
}
