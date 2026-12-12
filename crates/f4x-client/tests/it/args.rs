//! Class 5 of `docs/f4x-client-test-design.md`: the values the code gives a message are the ones the message
//! reads. A call that names its key and builds its arguments in place (`texts.get("key", &Args::new().text("a", ..))`)
//! is read from the source and compared with the English entry: an argument the entry puts in and the call does
//! not give would print as `{name}` to the player, and a count read as text (or the other way) prints wrong.

use std::collections::BTreeSet;
use std::path::Path;

use f4x_lang::text::load_texts;

use crate::text::{root, sources};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The text after the opening parenthesis up to its closing one, and what follows it.
fn balanced(src: &str) -> Option<(&str, &str)> {
    let mut depth = 1;
    let mut in_str = false;
    let mut escaped = false;
    for (i, c) in src.char_indices() {
        if in_str {
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, '"') => in_str = false,
                _ => {}
            }
            continue;
        }
        match c {
            '"' => in_str = true,
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&src[..i], &src[i + 1..]));
                }
            }
            _ => {}
        }
    }
    None
}

/// The arguments a call builds in place after its key: `(kind, name)` of each `.kind("name", ..)` of an
/// `Args::new()` chain; `None` when the arguments come from somewhere else (a variable, a function).
fn chain(after_key: &str) -> Option<Vec<(String, String)>> {
    let rest = after_key.trim_start().strip_prefix(',')?.trim_start();
    let rest = rest.strip_prefix('&').unwrap_or(rest).trim_start();
    let mut rest = rest.strip_prefix("Args::new()")?;
    let mut given = Vec::new();
    loop {
        let t = rest.trim_start();
        let Some(t) = t.strip_prefix('.') else {
            break;
        };
        let name_end = t.find('(')?;
        let kind = t[..name_end].trim().to_string();
        let (inside, after) = balanced(&t[name_end + 1..])?;
        let first = inside.trim_start().strip_prefix('"')?;
        let arg = first[..first.find('"')?].to_string();
        given.push((kind, arg));
        rest = after;
    }
    Some(given)
}

#[test]
fn a_call_gives_the_message_the_arguments_it_reads() -> TestResult {
    let content = root().join("crates/f4x-lang/content");
    let english = load_texts(&[Path::new(&content)], "en")?;
    let mut files = Vec::new();
    for krate in std::fs::read_dir(root().join("crates"))? {
        let path = krate?.path();
        if path.is_dir() {
            sources(&path.join("src"), &mut files)?;
        }
    }
    let mut checked = 0;
    let mut problems = Vec::new();
    for file in files {
        if file.ends_with("text/tests.rs") || file.components().any(|c| c.as_os_str() == "suite") {
            continue;
        }
        let src = std::fs::read_to_string(&file)?;
        let parts: Vec<&str> = src.split('"').collect();
        let mut offset = 0;
        for (i, part) in parts.iter().enumerate() {
            let start = offset;
            offset += part.len() + 1;
            if i % 2 == 0 {
                continue;
            }
            let Some(entry) = english.own_entry(part) else {
                continue;
            };
            let after = &src[offset.min(src.len())..];
            let Some(given) = chain(after) else {
                continue;
            };
            checked += 1;
            let reads = entry.reads();
            let where_ = format!(
                "{}:{}",
                file.display(),
                src[..start].matches('\n').count() + 1
            );
            let names: BTreeSet<&str> = given.iter().map(|(_, n)| n.as_str()).collect();
            let wanted: BTreeSet<&str> = reads
                .in_text
                .iter()
                .chain(&reads.counts)
                .chain(&reads.genders)
                .chain(&reads.terms)
                .map(String::as_str)
                .collect();
            for missing in wanted.difference(&names) {
                problems.push(format!(
                    "{where_}: {part} reads `{missing}`, the call does not give it"
                ));
            }
            for extra in names.difference(&wanted) {
                problems.push(format!(
                    "{where_}: {part} does not read `{extra}`, the call gives it"
                ));
            }
            for (kind, name) in &given {
                let ok = if reads.counts.contains(name) {
                    kind == "count"
                } else if reads.genders.contains(name) {
                    kind == "named" || kind == "term"
                } else if reads.terms.contains(name) {
                    kind == "term"
                } else {
                    true
                };
                if !ok {
                    problems.push(format!("{where_}: {part} reads `{name}` by a kind the call's `.{kind}` does not give"));
                }
            }
        }
    }
    assert!(
        checked > 50,
        "only {checked} calls were read; the scan is broken"
    );
    problems.sort();
    assert!(
        problems.is_empty(),
        "{} problems of {checked} calls:\n{}",
        problems.len(),
        problems.join("\n")
    );
    Ok(())
}

#[test]
fn the_scan_reads_a_chain_and_skips_what_it_cannot() {
    let got = chain(r#", &Args::new().text("a", x.name()).count("n", f(1, (2))))"#);
    assert_eq!(
        got,
        Some(vec![
            ("text".into(), "a".into()),
            ("count".into(), "n".into())
        ])
    );
    assert_eq!(chain(", &args)"), None);
    assert_eq!(chain(", &Args::new())"), Some(vec![]));
}
