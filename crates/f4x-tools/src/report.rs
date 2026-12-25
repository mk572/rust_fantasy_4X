//! The summary printed after every kind of soak.

use std::path::Path;

use f4x_core::player::PlayerId;
use f4x_def::content::Content;

use crate::contestant::Version;
use crate::metrics::{
    add_casts, add_failures, add_spell_rows, add_unmet, casts_line, failure_lines,
    known_never_cast, never_cast, never_cast_in, spell_table, unmet_line, Metrics, Standing,
};
use crate::soak::{GameResult, Options};

pub struct Played<'a> {
    pub seed: u64,
    pub label: &'a str,
    pub versions: &'a [Version],
    pub result: &'a GameResult,
}

impl Played<'_> {
    fn version_of(&self, player: PlayerId) -> Version {
        self.versions
            .get(usize::from(player.0))
            .copied()
            .unwrap_or(Version::New)
    }

    fn pure(&self) -> Option<Version> {
        let first = *self.versions.first()?;
        self.versions.iter().all(|&v| v == first).then_some(first)
    }
}

fn version_name(version: Version) -> &'static str {
    match version {
        Version::New => "new",
        Version::Reference => "ref",
    }
}

#[derive(Default)]
struct Column {
    wizards: usize,
    metrics: Metrics,
    standing: [i64; 9],
}

impl Column {
    fn add(&mut self, game: &GameResult, seats: impl Fn(PlayerId) -> bool) {
        for (player, standing) in &game.standing {
            if !seats(*player) {
                continue;
            }
            self.wizards += 1;
            self.metrics += game.tally.of(*player);
            for (slot, (_, value)) in self.standing.iter_mut().zip(standing.rows()) {
                *slot += value;
            }
        }
    }

    fn per_wizard(&self, total: i64) -> String {
        if self.wizards == 0 {
            return "-".into();
        }
        format!("{:.1}", total as f64 / self.wizards as f64)
    }
}

fn columns(played: &[Played]) -> Vec<(String, Column)> {
    type Found = Vec<(u8, String, Column)>;
    fn column(found: &mut Found, rank: u8, name: String) -> usize {
        match found.iter().position(|(r, n, _)| *r == rank && *n == name) {
            Some(i) => i,
            None => {
                found.push((rank, name, Column::default()));
                found.len() - 1
            }
        }
    }
    let mut found = Found::new();
    for game in played {
        match game.pure() {
            Some(version) => {
                let rank = if version == Version::Reference { 0 } else { 3 };
                let name = if game.label.is_empty() {
                    "all"
                } else {
                    game.label
                };
                let i = column(&mut found, rank, name.to_string());
                found[i].2.add(game.result, |_| true);
            }
            None => {
                for version in [Version::Reference, Version::New] {
                    let rank = if version == Version::Reference { 1 } else { 2 };
                    let i = column(
                        &mut found,
                        rank,
                        format!("mixed: {}", version_name(version)),
                    );
                    found[i]
                        .2
                        .add(game.result, |p| game.version_of(p) == version);
                }
            }
        }
    }
    found.sort_by_key(|(rank, _, _)| *rank);
    found.into_iter().map(|(_, n, c)| (n, c)).collect()
}

fn first_difference(a: &GameResult, b: &GameResult) -> Option<u32> {
    a.fingerprints
        .iter()
        .zip(&b.fingerprints)
        .find(|((_, x), (_, y))| x != y)
        .map(|((turn, _), _)| *turn)
}

pub fn print_log(result: &GameResult) {
    for line in &result.log {
        println!("{line}");
    }
}

pub fn print(opts: &Options, content: &Content, title: &str, played: &[Played]) {
    let mut seeds: Vec<u64> = played.iter().map(|g| g.seed).collect();
    seeds.dedup();
    println!();
    println!(
        "== {title}: {} seeds, {} players, {} games ==",
        seeds.len(),
        opts.players,
        played.len()
    );
    let ended = played.iter().filter(|g| g.result.over.is_some()).count();
    println!("{ended} of {} games ended with a winner", played.len());
    print_wins(played);
    print_paired(&seeds, played);
    print_tables(&seeds, played);
    print_casts(content, played);
    print_divergence(opts, &seeds, played);
}

fn print_wins(played: &[Played]) {
    let mut labels: Vec<&str> = Vec::new();
    for game in played.iter().filter(|g| g.pure().is_some()) {
        if !labels.contains(&game.label) {
            labels.push(game.label);
        }
    }
    if labels.len() > 1 {
        let by_label: Vec<String> = labels
            .iter()
            .map(|&label| {
                let games: Vec<_> = played
                    .iter()
                    .filter(|g| g.pure().is_some() && g.label == label)
                    .collect();
                let won = games.iter().filter(|g| g.result.over.is_some()).count();
                format!("{label} {won}/{}", games.len())
            })
            .collect();
        println!("games ended with a winner: {}", by_label.join(", "));
    }
    let mixed: Vec<&Played> = played.iter().filter(|g| g.pure().is_none()).collect();
    if mixed.is_empty() {
        return;
    }
    let won_by = |version| {
        mixed
            .iter()
            .filter(|g| {
                g.result
                    .over
                    .is_some_and(|o| g.version_of(o.winner) == version)
            })
            .count()
    };
    let undecided = mixed.iter().filter(|g| g.result.over.is_none()).count();
    println!(
        "mixed games (new in the first half of the seats, then in the second): new won {}, reference won {}, no winner {undecided}",
        won_by(Version::New),
        won_by(Version::Reference),
    );
}

/// What the live AI made of a seat less what the reference made of the same seat of the same seed.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Paired {
    reference: f64,
    new: f64,
    /// The standard error of the difference. Seats of one seed share a world, so the seeds are the sample.
    error: f64,
}

fn paired(
    seeds: &[u64],
    played: &[Played],
    value: impl Fn(&GameResult, PlayerId) -> f64,
) -> Paired {
    let mut each: Vec<(f64, f64)> = Vec::new();
    for &seed in seeds {
        let (mut new, mut reference, mut seats) = (0.0, 0.0, 0.0);
        for game in played
            .iter()
            .filter(|g| g.seed == seed && g.pure().is_none())
        {
            for (player, _) in &game.result.standing {
                let made = value(game.result, *player);
                match game.version_of(*player) {
                    Version::New => new += made,
                    Version::Reference => reference += made,
                }
                seats += 0.5;
            }
        }
        if seats > 0.0 {
            each.push((new / seats, reference / seats));
        }
    }
    let n = each.len().max(1) as f64;
    let mean = |of: &dyn Fn(&(f64, f64)) -> f64| each.iter().map(of).sum::<f64>() / n;
    let gain = mean(&|e| e.0 - e.1);
    let spread = mean(&|e| (e.0 - e.1 - gain).powi(2));
    Paired {
        reference: mean(&|e| e.1),
        new: mean(&|e| e.0),
        error: (spread / (n - 1.0).max(1.0)).sqrt(),
    }
}

fn print_paired(seeds: &[u64], played: &[Played]) {
    if played.iter().all(|g| g.pure().is_some()) {
        return;
    }
    println!();
    println!("Paired: the same seat played by both, a wizard (mean, difference, standard error):");
    let row = |label: &str, p: Paired| {
        println!(
            "{label:<28}{:>10.1}{:>10.1}{:>+10.1} +-{:<8.1}",
            p.reference,
            p.new,
            p.new - p.reference,
            p.error
        );
    };
    println!("{:<28}{:>10}{:>10}{:>10}", "", "ref", "new", "gain");
    let won = |g: &GameResult, p| f64::from(u8::from(g.over.is_some_and(|o| o.winner == p)));
    row(
        "won, percent",
        paired(seeds, played, |g, p| 100.0 * won(g, p)),
    );
    let labels = Standing::default().rows();
    for (i, (label, _)) in labels.iter().enumerate() {
        let value = |g: &GameResult, p| {
            let of = g.standing.iter().find(|(q, _)| *q == p);
            of.map_or(0.0, |(_, s)| s.rows()[i].1 as f64)
        };
        row(label, paired(seeds, played, value));
    }
    for (i, (label, _)) in Metrics::default().rows().iter().enumerate() {
        let value = |g: &GameResult, p| f64::from(g.tally.of(p).rows()[i].1);
        let p = paired(seeds, played, value);
        if (p.new - p.reference).abs() > p.error || label.ends_with(" made") {
            row(label, p);
        }
    }
}

fn print_tables(seeds: &[u64], played: &[Played]) {
    let columns = columns(played);
    println!();
    println!("Per wizard and game (average over {} seeds):", seeds.len());
    print_rows(&columns);
}

fn print_rows(columns: &[(String, Column)]) {
    print!("{:<20}", "");
    for (name, _) in columns {
        print!("{name:>12}");
    }
    println!();
    for (i, (label, _)) in Metrics::default().rows().iter().enumerate() {
        print!("{label:<20}");
        for (_, col) in columns {
            print!("{:>12}", col.per_wizard(i64::from(col.metrics.rows()[i].1)));
        }
        println!();
    }
    print!("{:<20}", "first landing turn");
    for (_, col) in columns {
        print!(
            "{:>12}",
            col.metrics
                .first_landing()
                .map_or("-".into(), |t| format!("{t:.1}"))
        );
    }
    println!();
    println!("-- at the end of the game --");
    for (i, (label, _)) in Standing::default().rows().iter().enumerate() {
        print!("{label:<20}");
        for (_, col) in columns {
            print!("{:>12}", col.per_wizard(col.standing[i]));
        }
        println!();
    }
}

fn print_casts(content: &Content, played: &[Played]) {
    let mut labels: Vec<&str> = Vec::new();
    for g in played {
        if !g.label.is_empty() && !labels.contains(&g.label) {
            labels.push(g.label);
        }
    }
    let everyone: Vec<&Played> = played.iter().collect();
    print_casts_of(content, &everyone, "all games");
    for label in labels {
        let group: Vec<&Played> = played.iter().filter(|g| g.label == label).collect();
        print_casts_of(content, &group, label);
    }
}

fn print_casts_of(content: &Content, played: &[&Played], who: &str) {
    let all = add_casts(played.iter().map(|g| g.result.tally.casts()));
    println!("{who}, casts: {}", casts_line(&all));
    println!(
        "{who}, map spells never cast: {}",
        never_cast(&content.rules, &all).join(", ")
    );
    let fought = add_casts(played.iter().map(|g| g.result.tally.battle_casts()));
    println!("{who}, battle casts: {}", casts_line(&fought));
    let known = add_casts(played.iter().map(|g| g.result.tally.known()));
    println!(
        "{who}, map spells known and never cast (wizards that knew them): {}",
        known_never_cast(
            &content.rules,
            &known,
            &all,
            f4x_def::rules::CastContext::Overland
        )
    );
    println!("{who}, spells known (wizards): {}", casts_line(&known));
    let rows = add_spell_rows(played.iter().map(|g| g.result.tally.spell_rows()));
    println!(
        "{who}, spell table (wizards that could research, learned, knew, cast; casts on the map, by wizards in battle, by units; wizard casts per knower):"
    );
    print!("{}", spell_table(&content.rules, &rows));
    let failed = add_failures(played.iter().map(|g| g.result.tally.cast_failures()));
    println!("{who}, failed casts (spell, count: reason):");
    print!("{}", failure_lines(&failed));
    let unmet = add_unmet(played.iter().map(|g| g.result.tally.unmet_wants()));
    println!(
        "{who}, wanted a spell it did not know (kind of spell): {}",
        unmet_line(&unmet)
    );
    let mana: std::collections::BTreeMap<String, u32> = played
        .iter()
        .flat_map(|g| g.result.tally.battle_mana().iter())
        .fold(Default::default(), |mut m, (k, v)| {
            *m.entry(k.clone()).or_default() += (*v).max(0) as u32;
            m
        });
    println!("{who}, battle mana by spell: {}", casts_line(&mana));
    println!(
        "{who}, battle spells never cast: {}",
        never_cast_in(&content.rules, &fought, f4x_def::rules::CastContext::Battle).join(", ")
    );
}

fn print_divergence(opts: &Options, seeds: &[u64], played: &[Played]) {
    if opts.snapshots_every == Some(0) || opts.snapshots_every.is_none() {
        return;
    }
    let mut rows = Vec::new();
    for &seed in seeds {
        let games: Vec<&Played> = played.iter().filter(|g| g.seed == seed).collect();
        for game in games.iter().skip(1) {
            rows.push((
                seed,
                game.label,
                first_difference(games[0].result, game.result),
                game.result.over.map(|o| o.turn),
            ));
        }
    }
    if rows.is_empty() {
        return;
    }
    println!();
    println!(
        "First snapshot that differs from the first variant (snapshots in {}/seedN-VARIANT/tNNNN.f4x):",
        opts.out
            .as_deref()
            .unwrap_or(Path::new("soak-out"))
            .display()
    );
    for (seed, name, turn, ended) in rows {
        let ended = ended.map_or(String::new(), |t| format!(", game ended turn {t}"));
        match turn {
            Some(t) => println!("  seed {seed} {name}: turn {t}{ended}"),
            None => println!("  seed {seed} {name}: none{ended}"),
        }
    }
    println!("Compare two of them: f4x-tools soak-diff A B");
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::metrics::Tally;

    fn result(fingerprints: Vec<(u32, u64)>) -> GameResult {
        let (world, _) = f4x_newgame::setup::new_game(
            crate::testutil::shipped(),
            &f4x_newgame::setup::NewGame {
                seed: 3,
                all_ai: true,
                ..f4x_newgame::setup::NewGame::with_wizards(2)
            },
        )
        .expect("a new game");
        GameResult {
            over: None,
            tally: Tally::new(&world),
            standing: Vec::new(),
            fingerprints,
            log: Vec::new(),
        }
    }

    fn played<'a>(
        seed: u64,
        label: &'a str,
        versions: &'a [Version],
        result: &'a GameResult,
    ) -> Played<'a> {
        Played {
            seed,
            label,
            versions,
            result,
        }
    }

    #[test]
    fn a_plain_soak_has_one_column_and_a_versus_has_four_in_a_fixed_order() {
        use Version::{New as N, Reference as R};
        let r = result(Vec::new());
        let soak = [played(1, "", &[N, N], &r)];
        let names: Vec<String> = columns(&soak).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["all"]);
        let (all_ref, first, last, all_new) = ([R, R], [N, R], [R, N], [N, N]);
        let versus = [
            played(1, "new-all", &all_new, &r),
            played(1, "new-first", &first, &r),
            played(1, "new-last", &last, &r),
            played(1, "ref-all", &all_ref, &r),
        ];
        let names: Vec<String> = columns(&versus).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, ["ref-all", "mixed: ref", "mixed: new", "new-all"]);
    }

    #[test]
    fn a_seat_is_compared_with_the_same_seat_played_by_the_other() {
        use Version::{New as N, Reference as R};
        let seats = |a, b| {
            let mut r = result(Vec::new());
            let with = |score| Standing {
                score,
                ..Standing::default()
            };
            r.standing = vec![(PlayerId(0), with(a)), (PlayerId(1), with(b))];
            r
        };
        // The first seat is worth 100 more; the live AI makes 10 more of any.
        let (first, last) = (seats(210, 100), seats(200, 110));
        let games = [
            played(1, "new-first", &[N, R], &first),
            played(1, "new-last", &[R, N], &last),
            played(1, "new-all", &[N, N], &first),
        ];
        let score = |g: &GameResult, p| {
            let of = g.standing.iter().find(|(q, _)| *q == p);
            of.map_or(0.0, |(_, s)| f64::from(s.score))
        };
        let p = paired(&[1], &games, score);
        assert_eq!((p.new, p.reference), (160.0, 150.0));
    }

    #[test]
    fn the_first_difference_is_the_first_snapshot_turn_that_is_not_the_same() {
        let a = result(vec![(50, 1), (100, 2), (150, 3)]);
        let b = result(vec![(50, 1), (100, 9), (150, 8)]);
        assert_eq!(first_difference(&a, &b), Some(100));
        assert_eq!(first_difference(&a, &a), None);
    }
}
