//! Class 6: a game is played at each value of each rule setting. Values are read from the game,
//! not named here.

use crate::support::{busy_round, content, state, text, worlds};
use f4x_core::check::world_problems;
use f4x_core::world::save::Snapshot;
use f4x_core::world::testutil::sweep::commands;
use f4x_core::world::testutil::Table;
use f4x_core::world::Event;
use f4x_def::settings::GameSettings;
use f4x_def::testdir::{deep, evenly, sample};
use f4x_master::Game;

const DEEP_VALUES: usize = 10;

fn rule_pairs(full: &str) -> (String, Vec<(String, String)>) {
    let line = full
        .lines()
        .find(|l| l.trim().starts_with("rules: ("))
        .expect("the rule settings");
    let inner = line
        .trim()
        .strip_prefix("rules: (")
        .and_then(|l| l.strip_suffix("),"))
        .expect("a line of pairs");
    let (mut depth, mut start) = (0, 0);
    let mut parts = Vec::new();
    for (i, c) in inner.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(&inner[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    parts.push(&inner[start..]);
    let pairs = parts
        .into_iter()
        .map(|p| {
            let (k, v) = p.trim().split_once(": ").expect("name: value");
            (k.to_string(), v.to_string())
        })
        .collect();
    (line.to_string(), pairs)
}

fn choices() -> Vec<Vec<String>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../f4x-def/src/settings.rs");
    let source = std::fs::read_to_string(path).expect("the settings source");
    let mut out = Vec::new();
    for name in ["MeleeVsFliers", "SpellAccess"] {
        let body = source
            .split(&format!("pub enum {name} {{"))
            .nth(1)
            .unwrap_or_else(|| panic!("{name} is not in the settings"));
        let variants: Vec<String> = body
            .lines()
            .take_while(|l| !l.starts_with('}'))
            .filter(|l| l.starts_with("    ") && !l.starts_with("     "))
            .filter_map(|l| {
                let word: String = l
                    .trim()
                    .chars()
                    .take_while(|c| c.is_alphanumeric())
                    .collect();
                word.chars()
                    .next()
                    .filter(|c| c.is_uppercase())
                    .map(|_| word)
            })
            .map(|w| {
                let mut s = String::new();
                for (i, c) in w.chars().enumerate() {
                    if c.is_uppercase() && i > 0 {
                        s.push('_');
                    }
                    s.push(c.to_ascii_lowercase());
                }
                s
            })
            .collect();
        assert!(variants.len() >= 2, "{name}: {variants:?}");
        out.push(variants);
    }
    out
}

fn others(value: &str, choices: &[Vec<String>]) -> Vec<String> {
    match value {
        "true" => vec!["false".into()],
        "false" => vec!["true".into()],
        v if v.starts_with("(human: ") => [
            "(human: true, ai: true)",
            "(human: false, ai: false)",
            "(human: true, ai: false)",
            "(human: false, ai: true)",
        ]
        .iter()
        .filter(|c| **c != v)
        .map(|c| c.to_string())
        .collect(),
        v => choices
            .iter()
            .find(|c| c.iter().any(|x| x == v))
            .map(|c| c.iter().filter(|x| *x != v).cloned().collect())
            .unwrap_or_default(),
    }
}

/// Whole numbers the game takes for the setting, the two ends first tried from its limits; where the loader asks for
/// less than the limits, the end is searched for between them and the value in use.
fn numbers(name: &str, value: i64, loads: impl Fn(&str) -> bool) -> Vec<String> {
    let range = GameSettings::range_of::<i32>(&format!("rules.{name}"));
    let end = |far: i64| {
        let (mut good, mut bad) = (value, far);
        if loads(&far.to_string()) {
            return far;
        }
        while (good - bad).abs() > 1 {
            let middle = (good + bad) / 2;
            if loads(&middle.to_string()) {
                good = middle;
            } else {
                bad = middle;
            }
        }
        good
    };
    let least = end(i64::from(*range.start()));
    let most = end(i64::from(*range.end()));
    let all: Vec<String> = (least..=most)
        .filter(|&n| n != value)
        .map(|n| n.to_string())
        .collect();
    evenly(&all, if deep() { DEEP_VALUES } else { 2 })
}

fn refused(events: &[Event]) -> bool {
    events.iter().any(|e| matches!(e, Event::Rejected(_)))
}

fn play(w: Table, at: &str) {
    let mut w = Game::from(w);
    // A game made under the setting has no city above the cap; this one was made under another.
    let cap = w.economy().max_city_size();
    for (city, _, _) in w.economy().cities() {
        let size = w.city_population(city).figures;
        if size > cap {
            w.scenario_set_citizens(city, cap);
        }
    }
    for round in 0..sample(4, 2) {
        busy_round(&mut w, 6);
        let bad = world_problems(&w);
        assert!(bad.is_empty(), "{at}, after round {round}: {bad:#?}");
    }
    // The state after a refusal is the one before the next command.
    let mut known = None;
    for command in commands(&w)
        .into_iter()
        .step_by(if deep() { 2 } else { 25 })
    {
        let label: String = format!("{command:?}").chars().take(100).collect();
        let before = known.take().unwrap_or_else(|| state(&w));
        let events = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| w.command(command)))
            .unwrap_or_else(|_| panic!("{at}: {label} panicked"));
        if refused(&events) {
            let after = state(&w);
            if after != before {
                let (was, is) = (before.save().to_text(), after.save().to_text());
                let (was, is) = (was.expect("writes"), is.expect("writes"));
                for (x, y) in was.lines().zip(is.lines()).filter(|(x, y)| x != y).take(8) {
                    println!("DIFF\n- {x}\n+ {y}");
                }
                println!("EVENTS {events:?}");
            }
            assert!(
                after == before,
                "{at}: {label} was refused and changed the game"
            );
            known = Some(after);
        }
    }
    let bad = world_problems(&w);
    assert!(bad.is_empty(), "{at}, after the commands: {bad:#?}");
    let back = Snapshot::from_text(&text(&w))
        .expect("reads")
        .restore(content())
        .unwrap_or_else(|e| panic!("{at}: the game does not load again: {e}"));
    assert_eq!(text(&back), text(&w), "{at}: a loaded game differs");
}

#[test]
fn the_game_holds_under_every_value_of_every_rule_setting() {
    let (_, w) = worlds().remove(0);
    let full = text(&w);
    let (line, pairs) = rule_pairs(&full);
    assert!(pairs.len() > 30, "only {} settings were read", pairs.len());
    let choices = choices();
    let edit = |name: &str, other: &str| {
        let value = &pairs.iter().find(|(n, _)| n == name).expect("a setting").1;
        let edited_line =
            line.replacen(&format!("{name}: {value}"), &format!("{name}: {other}"), 1);
        full.replacen(&line, &edited_line, 1)
    };
    let load = |name: &str, other: &str| {
        let edited = edit(name, other);
        std::panic::catch_unwind(|| Snapshot::from_text(&edited).and_then(|s| s.restore(content())))
            .unwrap_or_else(|_| panic!("loading panicked with {name}: {other}"))
    };
    let tried = f4x_def::testdir::par_map(&pairs, |(name, value)| {
        let loads = |other: &str| load(name, other).is_ok();
        if let Ok(number) = value.parse::<i64>() {
            let found = numbers(name, number, loads);
            for other in &found {
                assert!(
                    loads(other),
                    "{name}: {other} is refused between two values that load"
                );
            }
            return found;
        }
        let ok: Vec<String> = (others(value, &choices).into_iter())
            .filter(|other| loads(other))
            .collect();
        evenly(&ok, if deep() { DEEP_VALUES } else { 2 })
    });
    let mut without_value = Vec::new();
    let mut to_play = Vec::new();
    for ((name, _), others) in pairs.iter().zip(tried) {
        if others.is_empty() {
            without_value.push(name.clone());
        }
        to_play.extend(others.into_iter().map(|other| (name.clone(), other)));
    }
    let played = to_play.len();
    f4x_def::testdir::par_map(&to_play, |(name, other)| {
        let world = load(name, other).expect("it loaded before");
        play(
            Table::new(world, w.rng.clone()),
            &format!("{name}: {other} (F4X_DEEP=1 tries every value, to find where it breaks)"),
        );
    });
    assert!(played >= pairs.len(), "only {played} settings were played");
    assert!(
        without_value.is_empty(),
        "the game accepts no other value of {without_value:?}"
    );
}
