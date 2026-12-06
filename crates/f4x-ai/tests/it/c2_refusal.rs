//! Class 2 (`docs/f4x-ai-test-design.md`): the AI sends commands the game refuses. Over the played
//! games of the cut (`support.rs`), with the AIs' refused-order logs kept.

use std::collections::BTreeMap;

use crate::support::played;

/// The refusals the AI may meet: the reason (as the log writes it, without its detail) and why the
/// AI cannot know it before it sends. A refusal that comes from a mistake of the AI is a finding,
/// not an entry: see [`FINDINGS`].
const MAY_MEET: &[(&str, &str)] = &[
    (
        "BadPassenger",
        "a walk to a boarding tile that core stopped (a fight on the next step) leaves the booked unit \
         off its tile with no order: the look over the passengers drops it, and the AI books it \
         again (task 915)",
    ),
    (
        "NoPath(CutOff)",
        "a way planned over squares the player has not explored (a scout's, a voyage's, a walk to a \
         boarding tile) is cut off by water or land it finds on the way",
    ),
    (
        "NoPath(OnlyThroughFullSquares)",
        "the squares on the way were filled by stacks that moved there since the AI looked",
    ),
    (
        "Move(StackFull)",
        "the first step of a walk planned over squares the player cannot see (task 953) meets a \
         stack there that fills the square: the scout gives its target up for a while",
    ),
    (
        "OrderFailed Impassable",
        "a step of a walk planned over squares the player has not explored (a scout's probe, task \
         953) finds water or rock there: the walk stops where it meets it and the scout chooses \
         another target",
    ),
    (
        "OrderFailed StackFull",
        "a step of a standing order finds its square filled by a stack that moved there since",
    ),
    (
        "OrderFailed Treaty",
        "a step of a standing order finds its square held by a stack of a wizard the mover has a \
         treaty with, which moved there since the AI looked or which it cannot make out (the path \
         keeps off foreign-held squares it sees, its last square excepted; task 932)",
    ),
    (
        "Site(NoSite)",
        "the probe of a site whose guards cannot be seen from outside (`assault.rs`): a site with \
         none left refuses, and the stack walks onto it",
    ),
];

/// Refusals that come from mistakes of the AI, found by this class, each with the file that sends
/// it and the task that is to remove it (`docs/f4x-ai-test-design.md`, "Findings"). The test lets
/// them through until their task is done; then the entry goes.
const FINDINGS: &[(&str, &str, u32)] = &[];

/// Whether a refusal is on one of the lists.
fn known(why: &str, source: &str) -> bool {
    MAY_MEET.iter().any(|(w, _)| *w == why)
        || FINDINGS
            .iter()
            .any(|(w, file, _)| *w == why && source.contains(file))
}

/// Every refusal of the played games is one the AI may meet.
#[test]
fn every_refusal_is_one_the_ai_may_meet() {
    let mut unknown: BTreeMap<(String, String), (usize, String)> = BTreeMap::new();
    for game in played() {
        for r in &game.refused {
            if !known(r.why(), &r.source) {
                let e = unknown
                    .entry((r.why().to_string(), r.source.clone()))
                    .or_insert_with(|| (0, format!("{}: {} | {}", game.name, r.command, r.reason)));
                e.0 += 1;
            }
        }
    }
    let lines: Vec<String> = unknown
        .iter()
        .map(|((why, source), (n, example))| format!("{n} x {why} from {source}\n    {example}"))
        .collect();
    assert!(
        lines.is_empty(),
        "refusals the AI should not meet:\n{}",
        lines.join("\n")
    );
}

/// Refusal loops that come from mistakes of the AI, found by this class: the reason, the file that
/// sends it and the task that is to remove it, as [`FINDINGS`].
const LOOP_FINDINGS: &[(&str, &str, u32)] = &[];

/// No refusal loops: the same command from the same line is not refused for the same reason (its
/// detail too) in two rounds running.
#[test]
fn no_command_is_refused_two_rounds_running() {
    let mut loops: BTreeMap<(String, String), (usize, String)> = BTreeMap::new();
    for game in played() {
        let mut last: BTreeMap<(u8, &str, &str, &str), u32> = BTreeMap::new();
        for r in &game.refused {
            let key = (
                r.player.0,
                r.source.as_str(),
                r.command.as_str(),
                r.reason.as_str(),
            );
            let again = last.get(&key).is_some_and(|&round| r.round == round + 1);
            let found = LOOP_FINDINGS
                .iter()
                .any(|(w, file, _)| *w == r.why() && r.source.contains(file));
            if again && !found {
                let e = loops
                    .entry((r.why().to_string(), r.source.clone()))
                    .or_insert_with(|| {
                        let example = format!(
                            "{}, rounds {} and {}: {} | {}",
                            game.name,
                            r.round - 1,
                            r.round,
                            r.command,
                            r.reason
                        );
                        (0, example)
                    });
                e.0 += 1;
            }
            last.insert(key, r.round);
        }
    }
    let lines: Vec<String> = loops
        .iter()
        .map(|((why, source), (n, example))| format!("{n} x {why} from {source}\n    {example}"))
        .collect();
    assert!(
        lines.is_empty(),
        "commands refused two rounds running:\n{}",
        lines.join("\n")
    );
}
