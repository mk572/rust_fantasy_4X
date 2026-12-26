//! The one test of the values of the AI's levers: they are inside `crates/f4x-def/content/limits_ai.ron`. What the AI
//! does with a lever is tested where it does it.

use f4x_def::load::limit::{each_number, Limits};
use f4x_def::load::load_content_layers;
use f4x_def::testdir::{mods_dir, shipped, shipped_base, shipped_dir, TestResult};
use std::collections::HashSet;

#[test]
fn every_lever_is_inside_its_limits_and_every_limit_is_about_a_lever() -> TestResult {
    let limits = Limits::of_ai();
    let mut contents = vec![(*shipped()).clone(), (*shipped_base()).clone()];
    for m in std::fs::read_dir(mods_dir())? {
        let own = m?.path().join("content");
        if own.is_dir() {
            contents.push(load_content_layers(&[&own, &shipped_dir()])?.into());
        }
    }
    let mut levers = HashSet::new();
    for c in &contents {
        let (strategy, battle) = (&c.rules.ai_strategy, &c.rules.ai_battle);
        assert_eq!(limits.problems_of("ai_strategy.ron", strategy), []);
        assert_eq!(limits.problems_of("ai_battle.ron", battle), []);
        each_number(strategy, &mut |way, _| {
            levers.insert(("ai_strategy.ron", way.to_string()));
        })?;
        each_number(battle, &mut |way, _| {
            levers.insert(("ai_battle.ron", way.to_string()));
        })?;
    }
    assert_eq!(limits.idle(&levers), [] as [String; 0]);
    Ok(())
}
