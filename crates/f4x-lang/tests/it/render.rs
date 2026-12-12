//! Class 5 of `docs/f4x-client-test-design.md`: every shipped message renders. Each key of each shipped
//! language is rendered with values for every argument it names, over the counts, genders and plural tags
//! its choices read, and the result must hold no placeholder, no brace and no key.

use std::path::Path;

use f4x_def::text::Gender;
use f4x_lang::text::{load_texts, plural, Args, Entry, Plural, Term, Texts};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The counts that tell the plural rules of the languages apart.
const COUNTS: [i64; 9] = [0, 1, 2, 5, 11, 21, 22, 100, 101];

fn content() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/content"))
}

fn languages() -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut found = Vec::new();
    for dir in std::fs::read_dir(content().join("text"))? {
        let dir = dir?;
        if dir.path().is_dir() {
            found.push(dir.file_name().to_string_lossy().into_owned());
        }
    }
    found.sort();
    assert!(found.len() >= 2, "expected English and German: {found:?}");
    Ok(found)
}

fn texts(lang: &str) -> Result<Texts, Box<dyn std::error::Error>> {
    Ok(load_texts(&[content()], lang)?)
}

fn leaves(e: &Entry, out: &mut Vec<String>) {
    match e {
        Entry::Text(t) => out.push(t.clone()),
        Entry::Count {
            zero,
            one,
            few,
            many,
            other,
            ..
        } => {
            for f in [zero, one, few, many].into_iter().flatten() {
                leaves(f, out);
            }
            leaves(other, out);
        }
        Entry::Pick { lines, .. } => lines.iter().for_each(|l| leaves(l, out)),
        Entry::Number {
            singular, plural, ..
        } => {
            leaves(singular, out);
            leaves(plural, out);
        }
        Entry::Gender {
            masculine,
            feminine,
            neuter,
            ..
        } => {
            for f in [masculine, feminine, neuter] {
                leaves(f, out);
            }
        }
    }
}

/// Every combination of the values the entry's choices read, as the arguments to render it with.
fn combinations(e: &Entry) -> Vec<Args> {
    let k = e.reads();
    let mut all = vec![Args::new()];
    // A name only a text puts in is plain text; a name a choice reads is given as what the choice reads.
    for name in &k.in_text {
        if k.counts.contains(name) || k.genders.contains(name) || k.terms.contains(name) {
            continue;
        }
        let name: &'static str = Box::leak(name.clone().into_boxed_str());
        all = all.into_iter().map(|a| a.text(name, "Sample")).collect();
    }
    for name in &k.counts {
        let name: &'static str = Box::leak(name.clone().into_boxed_str());
        all = all
            .into_iter()
            .flat_map(|a| COUNTS.iter().map(move |n| a.clone().count(name, *n)))
            .collect();
    }
    for name in &k.genders {
        let name: &'static str = Box::leak(name.clone().into_boxed_str());
        all = all
            .into_iter()
            .flat_map(|a| {
                [Gender::Masculine, Gender::Feminine, Gender::Neuter]
                    .into_iter()
                    .map(move |g| a.clone().named(name, "Sample", g))
            })
            .collect();
    }
    for name in &k.terms {
        let name: &'static str = Box::leak(name.clone().into_boxed_str());
        all = all
            .into_iter()
            .flat_map(|a| {
                [false, true].into_iter().map(move |plural| {
                    let mut t = Term::plain("Sample");
                    t.plural = plural;
                    a.clone().term(name, t)
                })
            })
            .collect();
    }
    all
}

#[test]
fn every_message_of_every_language_renders_without_a_placeholder_left() -> TestResult {
    let mut problems = Vec::new();
    let mut rendered = 0;
    for lang in languages()? {
        let t = texts(&lang)?;
        let mut keys: Vec<&str> = t.own_keys().collect();
        keys.sort();
        assert!(!keys.is_empty(), "{lang} has no messages");
        for key in keys {
            let entry = t.own_entry(key).expect("a key of the language");
            for args in combinations(entry) {
                let out = t.get(key, &args);
                rendered += 1;
                let bad = if out == key {
                    Some("prints its own key")
                } else if out.contains('{') || out.contains('}') {
                    Some("leaves a brace")
                } else {
                    None
                };
                if let Some(why) = bad {
                    problems.push(format!("{lang} {key}: {why}: {out:?}"));
                    break;
                }
            }
        }
    }
    assert!(rendered > 1000, "only {rendered} renderings");
    assert!(
        problems.is_empty(),
        "{} problems:\n{}",
        problems.len(),
        problems.join("\n")
    );
    Ok(())
}

#[test]
fn no_message_is_empty_unless_its_entry_says_nothing_on_purpose() -> TestResult {
    // A text that is empty for one form of a choice is allowed (a plural that adds nothing); a message whose
    // every form is empty is not a message.
    let mut problems = Vec::new();
    for lang in languages()? {
        let t = texts(&lang)?;
        for key in t.own_keys() {
            let mut all = Vec::new();
            leaves(t.own_entry(key).expect("a key"), &mut all);
            if all.iter().all(|s| s.trim().is_empty()) {
                problems.push(format!("{lang} {key}: every form is empty"));
            }
        }
    }
    problems.sort();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}

/// The plural forms a choice may name, by what the language ever picks.
fn forms_of(e: &Entry, out: &mut Vec<(String, bool, bool)>) {
    match e {
        Entry::Count {
            by,
            zero,
            one,
            few,
            many,
            other,
        } => {
            out.push((by.clone(), few.is_some(), many.is_some()));
            for f in [zero, one, few, many].into_iter().flatten() {
                forms_of(f, out);
            }
            forms_of(other, out);
        }
        Entry::Pick { lines, .. } => lines.iter().for_each(|l| forms_of(l, out)),
        Entry::Number {
            singular, plural, ..
        } => {
            forms_of(singular, out);
            forms_of(plural, out);
        }
        Entry::Gender {
            masculine,
            feminine,
            neuter,
            ..
        } => {
            for f in [masculine, feminine, neuter] {
                forms_of(f, out);
            }
        }
        Entry::Text(_) => {}
    }
}

#[test]
fn a_count_has_only_the_forms_its_language_ever_picks() -> TestResult {
    let mut problems = Vec::new();
    for lang in languages()? {
        let t = texts(&lang)?;
        let picks = |p: Plural| (0..2000).any(|n| plural(&lang, n) == p);
        let (has_few, has_many) = (picks(Plural::Few), picks(Plural::Many));
        for key in t.own_keys() {
            let mut forms = Vec::new();
            forms_of(t.own_entry(key).expect("a key"), &mut forms);
            for (by, few, many) in forms {
                if few && !has_few {
                    problems.push(format!(
                        "{lang} {key}: {by} has a `few` this language never picks"
                    ));
                }
                if many && !has_many {
                    problems.push(format!(
                        "{lang} {key}: {by} has a `many` this language never picks"
                    ));
                }
            }
        }
    }
    problems.sort();
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    Ok(())
}
