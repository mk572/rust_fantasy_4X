//! Class 12: a change moves the battle without being seen. Seeded random plays of a fixed set of cases
//! (every ground, a full stack, the fields) are digested (the saved battle cut at its fields, each
//! hashed) at their start, after a few commands and at their end, and pinned in
//! `tests/pins/battle_drift.txt`. A rule change that moves a battle fails here, naming the plays and the
//! fields that moved; the start's `map` pins the fields the generator makes. The pins are no rule: they
//! record what the battle does today. When a move is meant, regenerate the pins and review the diff:
//!
//! `F4X_REFRESH_PINS=1 cargo test -p f4x-battle --features testutil --test it c12_`

use std::collections::BTreeMap;

use f4x_battle::battle::Battle;
use f4x_battle::battlemagic::field::Field;
use f4x_battle::testutil::{random_play, Case, Ground, StubWorld};
use f4x_battle::Side;
use f4x_def::testdir::pin;

const PINS: &str = "tests/pins/battle_drift.txt";
const REFRESH: &str =
    "F4X_REFRESH_PINS=1 cargo test -p f4x-battle --features testutil --test it c12_";

/// The battle saved as text, cut at its fields, each hashed (FNV-1a): `(field, hash)`.
fn digest(b: &Battle) -> Vec<(String, String)> {
    let text =
        ron::ser::to_string_pretty(b, ron::ser::PrettyConfig::default()).expect("a battle writes");
    let mut fields: Vec<(String, String)> = Vec::new();
    for line in text.lines() {
        let key = line
            .strip_prefix("    ")
            .filter(|rest| !rest.starts_with(' '))
            .and_then(|rest| rest.split_once(':'))
            .map(|(k, _)| k)
            .filter(|k| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'));
        match (key, fields.last_mut()) {
            (Some(k), _) => fields.push((k.to_string(), format!("{line}\n"))),
            (None, Some((_, text))) => {
                text.push_str(line);
                text.push('\n');
            }
            (None, None) => {}
        }
    }
    fields
        .into_iter()
        .map(|(k, text)| {
            let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
            });
            (k, format!("{hash:016x}"))
        })
        .collect()
}

fn line(b: &Battle) -> String {
    let mut parts = vec![
        format!("seed={}", b.rng.seed()),
        format!("draws={}", b.rng.draws()),
    ];
    parts.extend(digest(b).into_iter().map(|(k, v)| format!("{k}={v}")));
    parts.join(" ")
}

/// The pinned cases: every ground with a mixed stack, a full stack, and a field on each side.
fn cases() -> Vec<(String, Case)> {
    let mixed = [
        104, /* high_men_spearmen */
        106, /* high_men_bowmen */
        189, /* great_wyrm */
    ];
    let foes = [
        39,  /* barbarian_spearmen */
        77,  /* dwarven_halberdiers */
        156, /* gargoyles */
    ];
    let mut out: Vec<(String, Case)> = Ground::all()
        .into_iter()
        .map(|g| {
            let name = format!("{g:?}")
                .replace([' ', '{', '}', ':', ','], "")
                .replace("true", "1")
                .replace("false", "0");
            let case = if matches!(g, Ground::Sea) {
                Case::new(&[35 /* trireme */], &[38 /* warship */], 7)
            } else {
                Case::new(&mixed, &foes, 7)
            };
            (name, case.on(g))
        })
        .collect();
    let full = Case::new(
        &[104 /* high_men_spearmen */; 9],
        &[39 /* barbarian_spearmen */; 9],
        8,
    );
    out.push(("full".to_string(), full));
    let mut fields = Case::new(&mixed, &foes, 9);
    fields.fields = vec![
        (Side::Attacker, Field::ManaLeak),
        (Side::Defender, Field::Prayer),
    ];
    out.push(("fields".to_string(), fields));
    out
}

/// Every pinned play, as `case play@checkpoint` and its line.
fn today() -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (name, case) in cases() {
        let (mut b, _) = case.build();
        out.insert(format!("{name} play@start"), line(&b));
        let world = StubWorld::sourced(&b);
        let mut n = 0;
        let mut early = None;
        random_play(&mut b, &world, case.seed, 2000, |_, _, after| {
            n += 1;
            if n == 30 {
                early = Some(line(after));
            }
        });
        if let Some(l) = early {
            out.insert(format!("{name} play@30"), l);
        }
        out.insert(format!("{name} play@end"), line(&b));
    }
    out
}

#[test]
fn the_pinned_plays_go_where_they_went() {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(PINS);
    let header = format!(
        "# Digests of the random plays of tests/it/c12_drift.rs: `case play@checkpoint: field=hash ...`.\n\
         # Regenerate on purpose: {REFRESH}\n"
    );
    pin::check(&file, &header, REFRESH, &today());
}

#[test]
fn the_digest_is_the_same_for_the_same_battle_and_names_what_differs() {
    let (_, case) = cases().remove(0);
    let (b, _) = case.build();
    assert_eq!(line(&b), line(&b.clone()));
    let names: Vec<String> = digest(&b).into_iter().map(|(k, _)| k).collect();
    for wanted in ["units", "map", "rng", "fields"] {
        assert!(
            names.iter().any(|n| n == wanted),
            "the digest has no {wanted}: {names:?}"
        );
    }
    // Other dice: the generator moves, the field does not.
    let other = f4x_battle::testutil::reseeded(&b, 99);
    let (a, o) = (digest(&b), digest(&other));
    let moved: Vec<&String> = a
        .iter()
        .zip(&o)
        .filter(|(x, y)| x.1 != y.1)
        .map(|(x, _)| &x.0)
        .collect();
    assert!(moved.iter().any(|k| *k == "rng"), "{moved:?}");
    assert!(!moved.iter().any(|k| *k == "map"), "{moved:?}");
}
