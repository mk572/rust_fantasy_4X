//! The retorts this crate names by number: [`problems`] catches content that renumbered or dropped
//! one, which would otherwise silently mean another retort.

use f4x_core::rules::Rules;

pub const RETORTS: &[(u16, &str)] = &[
    (0, "alchemy"),
    (1, "warlord"),
    (9, "myrran"),
    (16, "charismatic"),
];

pub fn problems(rules: &Rules) -> Vec<String> {
    let mut bad = Vec::new();
    for &(num, alias) in RETORTS {
        // A row a mod switched off still leads to its alias.
        let found = rules.retorts.by_num(num);
        if found.map(|d| d.id.as_str()) != Some(alias) {
            bad.push(format!(
                "the code uses retort {num} as {alias}; the content has {}",
                found.map_or("no such retort", |d| d.id.as_str())
            ));
        }
    }
    bad
}
