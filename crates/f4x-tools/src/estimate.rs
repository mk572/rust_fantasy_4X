//! The fit of the unit estimate (`unit_estimate.ron`, task 899, `docs/combat-rating.md`, "The
//! estimate"): every measured level of every rated unit is a row (its inputs,
//! `Rules::estimate_inputs`, and the log of its rating less the factors set by hand), and a ridge
//! regression finds the weights. The hand-kept parts of the file (`shot_cap`, `ignored`,
//! `figure_killers`, `fixed`) stay as they are; `reference_resistance` and `weights` are written.
//! The report says how far off a unit is when the fit has not seen it (all its levels held out).
//!
//! Tests: at the end of this file.

use std::path::Path;

use f4x_def::content::Content;
use f4x_def::rules::unit_estimate::{Term, UnitEstimate, Weight};
use f4x_def::rules::{MovementType, Rules, UnitKind};

use crate::reference::Ratings;

/// The ridge penalty of every input but the bias, on inputs brought to a common size (the stat
/// inputs to a standard deviation of one, the ability inputs to a largest value of one): it keeps
/// an ability that few units have from taking all of their error.
const RIDGE: f64 = 1.0;

/// One measured level of a rated unit.
struct Row {
    unit: u16,
    kind: UnitKind,
    inputs: Vec<(Term, f32)>,
    /// ln(rating) less the log of the factors set by hand.
    target: f64,
}

/// The inputs as columns, brought to a common size.
struct Columns {
    terms: Vec<Term>,
    /// What is taken off a column before it is divided by its scale (the mean of a stat input).
    shift: Vec<f64>,
    scale: Vec<f64>,
}

/// Whether an input is a stat-like one (brought to a standard deviation of one) rather than an
/// ability one (brought to a largest value of one).
fn stat_like(t: Term) -> bool {
    matches!(
        t,
        Term::Base(_) | Term::Product(..) | Term::Hero | Term::PicksByLevel | Term::LogCastingSkill
    )
}

/// The median resistance of the rated units, the reference of the figure-killing input.
fn median_resistance(rules: &Rules, ratings: &Ratings) -> Option<i32> {
    let mut r: Vec<i32> = rated(rules, ratings)
        .map(|u| u.stat(f4x_def::rules::Stat::Resistance) as i32)
        .collect();
    r.sort_unstable();
    r.get(r.len() / 2).copied()
}

/// The units with a measured row that fight on land.
fn rated<'a>(
    rules: &'a Rules,
    ratings: &'a Ratings,
) -> impl Iterator<Item = &'a f4x_def::rules::UnitDef> {
    rules
        .units
        .iter()
        .map(|(_, u)| u)
        .filter(|u| u.movement != MovementType::Sailing && ratings.row_of(u.num, &u.id).is_some())
}

fn rows(rules: &Rules, ratings: &Ratings) -> Vec<Row> {
    let mut out = Vec::new();
    for u in rated(rules, ratings) {
        let Some(row) = ratings.row(u.num) else {
            continue;
        };
        for (level, &value) in row.levels.iter().enumerate() {
            if value <= 0.0 {
                continue;
            }
            let (inputs, fixed) = rules.estimate_inputs(u, level);
            out.push(Row {
                unit: u.num,
                kind: u.kind,
                inputs,
                target: f64::from(value).ln() - f64::from(fixed),
            });
        }
    }
    out
}

impl Columns {
    /// The inputs that are not 0 in some row, in the order they first appear.
    fn new(rows: &[Row]) -> Self {
        let mut terms: Vec<Term> = Vec::new();
        for r in rows {
            for &(t, v) in &r.inputs {
                if (v != 0.0 || t == Term::Bias) && !terms.contains(&t) {
                    terms.push(t);
                }
            }
        }
        let n = rows.len() as f64;
        let (mut shift, mut scale) = (Vec::new(), Vec::new());
        for &t in &terms {
            let col: Vec<f64> = rows.iter().map(|r| value(r, t)).collect();
            if t == Term::Bias {
                shift.push(0.0);
                scale.push(1.0);
            } else if stat_like(t) {
                let mean = col.iter().sum::<f64>() / n;
                let sd = (col.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt();
                shift.push(mean);
                scale.push(if sd > 0.0 { sd } else { 1.0 });
            } else {
                let most = col.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
                shift.push(0.0);
                scale.push(if most > 0.0 { most } else { 1.0 });
            }
        }
        Columns {
            terms,
            shift,
            scale,
        }
    }

    fn row(&self, r: &Row) -> Vec<f64> {
        self.terms
            .iter()
            .enumerate()
            .map(|(j, &t)| (value(r, t) - self.shift[j]) / self.scale[j])
            .collect()
    }

    /// The weights of the inputs as they are, from those of the scaled columns.
    fn raw(&self, w: &[f64]) -> Vec<Weight> {
        let mut out: Vec<Weight> = Vec::new();
        let mut bias = 0.0;
        for (j, &t) in self.terms.iter().enumerate() {
            if t == Term::Bias {
                bias += w[j];
                continue;
            }
            bias -= w[j] * self.shift[j] / self.scale[j];
            out.push(Weight {
                term: t,
                weight: (w[j] / self.scale[j]) as f32,
            });
        }
        out.insert(
            0,
            Weight {
                term: Term::Bias,
                weight: bias as f32,
            },
        );
        out
    }
}

fn value(r: &Row, t: Term) -> f64 {
    r.inputs
        .iter()
        .find(|(k, _)| *k == t)
        .map_or(0.0, |&(_, v)| f64::from(v))
}

/// Solve `a x = b` (a square, not singular) by elimination with partial pivoting.
fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    let n = b.len();
    for c in 0..n {
        let p = (c..n)
            .max_by(|&i, &j| a[i][c].abs().total_cmp(&a[j][c].abs()))
            .unwrap_or(c);
        a.swap(c, p);
        b.swap(c, p);
        let pivot = a[c][c];
        if pivot.abs() < 1e-12 {
            continue;
        }
        let (top, rest) = a.split_at_mut(c + 1);
        let pivot_row = &top[c];
        for (i, row) in rest.iter_mut().enumerate() {
            let k = row[c] / pivot;
            if k != 0.0 {
                for (x, p) in row[c..].iter_mut().zip(&pivot_row[c..]) {
                    *x -= k * p;
                }
                b[c + 1 + i] -= k * b[c];
            }
        }
    }
    let mut x = vec![0.0; n];
    for c in (0..n).rev() {
        if a[c][c].abs() < 1e-12 {
            continue;
        }
        let s: f64 = (c + 1..n).map(|j| a[c][j] * x[j]).sum();
        x[c] = (b[c] - s) / a[c][c];
    }
    x
}

/// The ridge solution from the sums of the rows' products (`gram`, `cross`).
fn ridge(cols: &Columns, mut gram: Vec<Vec<f64>>, cross: Vec<f64>) -> Vec<f64> {
    for (j, &t) in cols.terms.iter().enumerate() {
        if t != Term::Bias {
            gram[j][j] += RIDGE;
        }
    }
    solve(gram, cross)
}

/// The sums of the products of the rows' columns, and of the columns with the target.
fn sums<'a>(m: usize, rows: impl Iterator<Item = (&'a [f64], f64)>) -> (Vec<Vec<f64>>, Vec<f64>) {
    let mut gram = vec![vec![0.0; m]; m];
    let mut cross = vec![0.0; m];
    for (z, y) in rows {
        for i in 0..m {
            if z[i] == 0.0 {
                continue;
            }
            cross[i] += z[i] * y;
            for j in 0..m {
                gram[i][j] += z[i] * z[j];
            }
        }
    }
    (gram, cross)
}

/// What the fit found: the weights, and how far off each row is when its unit is held out
/// (the log of estimate over rating).
struct Fitted {
    weights: Vec<Weight>,
    held_out: Vec<f64>,
}

fn fit(rows: &[Row]) -> Fitted {
    let cols = Columns::new(rows);
    let m = cols.terms.len();
    let z: Vec<Vec<f64>> = rows.iter().map(|r| cols.row(r)).collect();
    let (gram, cross) = sums(
        m,
        z.iter()
            .map(Vec::as_slice)
            .zip(rows.iter().map(|r| r.target)),
    );
    let mut held_out = vec![0.0; rows.len()];
    let mut units: Vec<u16> = rows.iter().map(|r| r.unit).collect();
    units.dedup();
    for u in units {
        let mine: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].unit == u).collect();
        let (g, c) = sums(m, mine.iter().map(|&i| (z[i].as_slice(), rows[i].target)));
        let g: Vec<Vec<f64>> = gram
            .iter()
            .zip(&g)
            .map(|(a, b)| a.iter().zip(b).map(|(x, y)| x - y).collect())
            .collect();
        let c: Vec<f64> = cross.iter().zip(&c).map(|(x, y)| x - y).collect();
        let w = ridge(&cols, g, c);
        for &i in &mine {
            let est: f64 = z[i].iter().zip(&w).map(|(a, b)| a * b).sum();
            held_out[i] = est - rows[i].target;
        }
    }
    let w = ridge(&cols, gram, cross);
    Fitted {
        weights: cols.raw(&w),
        held_out,
    }
}

/// The share `q` (0 to 1) of the sorted numbers.
fn quantile(sorted: &[f64], q: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * q).round() as usize]
}

/// The held-out accuracy as text: the factor a unit is off by at the median, 75%, 90% and worst.
fn accuracy(errors: &[f64]) -> String {
    let mut a: Vec<f64> = errors.iter().map(|e| e.abs()).collect();
    a.sort_by(f64::total_cmp);
    if a.is_empty() {
        return "no rows".into();
    }
    format!(
        "median x{:.2}, 75% x{:.2}, 90% x{:.2}, worst x{:.1}",
        quantile(&a, 0.5).exp(),
        quantile(&a, 0.75).exp(),
        quantile(&a, 0.9).exp(),
        quantile(&a, 1.0).exp()
    )
}

/// Fit the estimate of the units of `content` to the measured `ratings` and write it to `path`.
pub fn write_estimate(content: &Content, ratings: &Ratings, path: &Path) -> Result<(), String> {
    let mut rules = content.rules.clone();
    rules.estimate.reference_resistance =
        median_resistance(&rules, ratings).ok_or("no rated unit to fit the estimate to")?;
    let rows = rows(&rules, ratings);
    if rows.is_empty() {
        return Err("no rated unit to fit the estimate to".into());
    }
    let fitted = fit(&rows);
    let all = accuracy(&fitted.held_out);
    println!(
        "the estimate, held out by unit ({} rows of {} units): {all}",
        rows.len(),
        rated(&rules, ratings).count()
    );
    for (name, kind) in [
        ("normal", Some(UnitKind::Normal)),
        ("hero", Some(UnitKind::Hero)),
        ("creature", None),
    ] {
        let errs: Vec<f64> = rows
            .iter()
            .zip(&fitted.held_out)
            .filter(|(r, _)| match kind {
                Some(k) => r.kind == k,
                None => !matches!(r.kind, UnitKind::Normal | UnitKind::Hero),
            })
            .map(|(_, &e)| e)
            .collect();
        println!("  {name}: {}", accuracy(&errs));
    }
    let mut per_unit: Vec<(u16, f64)> = Vec::new();
    for (r, &e) in rows.iter().zip(&fitted.held_out) {
        match per_unit.iter_mut().find(|(u, _)| *u == r.unit) {
            Some(p) => p.1 += e,
            None => per_unit.push((r.unit, e)),
        }
    }
    for p in &mut per_unit {
        p.1 /= rows.iter().filter(|r| r.unit == p.0).count() as f64;
    }
    per_unit.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
    let name = |num: u16| {
        rules
            .units
            .iter()
            .find(|(_, u)| u.num == num)
            .map_or(String::new(), |(_, u)| u.id.clone())
    };
    println!(
        "  furthest off (estimate over rating, average over the levels): {}",
        per_unit
            .iter()
            .take(10)
            .map(|&(u, e)| format!("{} x{:.2}", name(u), e.exp()))
            .collect::<Vec<_>>()
            .join(", ")
    );
    rules.estimate.weights = fitted.weights;
    let text = ron_text(&rules, &all);
    // What is written must give the estimate the fit found.
    let back: UnitEstimate = ron::from_str(&text).map_err(|e| e.to_string())?;
    if back != rules.estimate {
        return Err("the written estimate does not read back the same".into());
    }
    std::fs::write(path, text).map_err(|e| e.to_string())?;
    println!("the estimate: {}", path.display());
    Ok(())
}

/// The name of an ability, for the comments of the file.
fn ability_name(rules: &Rules, a: f4x_def::rules::Ability) -> String {
    rules
        .abilities
        .try_get(a)
        .map_or_else(|| "?".into(), |d| d.id.clone())
}

fn term_text(t: Term) -> String {
    match t {
        Term::Base(b) => format!("Base({b:?})"),
        Term::Product(a, b) => format!("Product({a:?}, {b:?})"),
        Term::Ability(a) => format!("Ability({})", a.num()),
        Term::RangedKind(k) => format!("RangedKind({k:?})"),
        Term::Thrown => "Thrown".to_string(),
        Term::AttackType(d) => format!("AttackType({d:?})"),
        Term::Immune(d) => format!("Immune({d:?})"),
        Term::SeesThrough(d) => format!("SeesThrough({d:?})"),
        other => format!("{other:?}"),
    }
}

/// The file as text, with the ability names as comments.
fn ron_text(rules: &Rules, accuracy: &str) -> String {
    let e = &rules.estimate;
    let list = |v: &[f4x_def::rules::Ability]| {
        v.iter()
            .map(|&a| format!("        {}, // {}\n", a.num(), ability_name(rules, a)))
            .collect::<String>()
    };
    let mut s = String::from(
        "// The estimate of a unit's combat rating from its stats and abilities, for every unit (the game\n\
         // rates no unit by a table of its own, so a mod's units are rated like the shipped ones): the log of\n\
         // the rating is the sum of the weights times the inputs (`Rules::estimate_inputs`,\n\
         // `docs/combat-rating.md`, section The estimate, task 899).\n\
         // `weights` and `reference_resistance` are written by `f4x-tools duel ladder --estimate FILE` from the\n\
         // measured ratings (`crates/f4x-tools/reference/unit_ratings.ron`); the rest is kept by hand and the\n\
         // fit works around it.\n",
    );
    s += &format!("// Held out by unit when it was fitted: {accuracy}.\n(\n");
    s += "    // What a hero is worth beyond its estimate (the ladder fought heroes with the abilities and spells\n    // the game rolls for one, no items).\n";
    s += &format!("    hero_factor: {:?},\n", e.hero_factor);
    s += "    // Placeholders until measured: what each item a hero carries (task 724), each lasting spell of the\n    // unit's own side and each curse of another side (task 870) add to or take from a unit's worth, as\n    // shares of its rating.\n";
    s += &format!(
        "    item_share: {:?},\n    spell_share: {:?},\n    curse_share: {:?},\n",
        e.item_share, e.spell_share, e.curse_share
    );
    s += "    // The most shots of a ranged attack that count.\n";
    s += &format!("    shot_cap: {},\n", e.shot_cap);
    s += "    // The resistance the kill chance of a figure-killing ability is worked out against.\n";
    s += &format!("    reference_resistance: {},\n", e.reference_resistance);
    s += "    // No input: what acts only on the map, in one kind of battle (walls), or for the other units of\n    // the side (the ladder fights one against one, task 900; the bearer's own share is in its stats).\n";
    s += &format!("    ignored: [\n{}    ],\n", list(&e.ignored));
    s += "    // Kill whole figures on a failed resistance roll: one input, the kill chance.\n";
    s += &format!("    figure_killers: [\n{}    ],\n", list(&e.figure_killers));
    s += "    // Set by hand: too few units have them to measure what they are worth.\n    fixed: [\n";
    for f in &e.fixed {
        s += &format!(
            "        (ability: {}, factor: {}), // {}\n",
            f.ability.num(),
            f.factor,
            ability_name(rules, f.ability)
        );
    }
    s += "    ],\n    weights: [\n";
    for w in &e.weights {
        let note = match w.term {
            Term::Ability(a) => format!(" // {}", ability_name(rules, a)),
            _ => String::new(),
        };
        s += &format!(
            "        (term: {}, weight: {:?}),{note}\n",
            term_text(w.term),
            w.weight
        );
    }
    s += "    ],\n)\n";
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_solver_solves_a_system_that_needs_a_row_swap() {
        let a = vec![
            vec![0.0, 2.0, 1.0],
            vec![1.0, 1.0, 0.0],
            vec![3.0, 0.0, 1.0],
        ];
        let x = [1.0, -2.0, 4.0];
        let b: Vec<f64> = a
            .iter()
            .map(|r| r.iter().zip(&x).map(|(p, q)| p * q).sum())
            .collect();
        let got = solve(a, b);
        for (g, w) in got.iter().zip(&x) {
            assert!((g - w).abs() < 1e-9, "{got:?}");
        }
    }

    #[test]
    fn the_written_estimate_reads_back_and_gives_the_fitted_numbers() {
        let content = crate::testutil::shipped();
        let rules = &content.rules;
        let mut fitted_rules = rules.clone();
        let ratings = Ratings::load(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("reference/unit_ratings.ron"),
        )
        .unwrap();
        fitted_rules.estimate.reference_resistance = median_resistance(rules, &ratings).unwrap();
        let rows = rows(&fitted_rules, &ratings);
        let fitted = fit(&rows);
        assert!(fitted.weights.iter().all(|w| w.weight.is_finite()));
        fitted_rules.estimate.weights = fitted.weights;
        let back: UnitEstimate = ron::from_str(&ron_text(&fitted_rules, "test")).unwrap();
        assert_eq!(back, fitted_rules.estimate);
        // A rated unit read through the estimate is a positive number.
        let (_, spearmen) = rules
            .units
            .iter()
            .find(|(_, u)| ratings.row_of(u.num, &u.id).is_some())
            .unwrap();
        fitted_rules.estimate = back;
        let est = fitted_rules.estimated_rating(spearmen, 0).unwrap();
        assert!(est.is_finite() && est > 0.0, "{est}");
    }
}
