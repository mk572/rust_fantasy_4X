//! The one test of the values of the AI's levers: they are inside `content/limits.ron`. What the AI
//! does with a lever is tested where it does it.

use f4x_ai::setting;
use f4x_def::load::limit::each_number;
use f4x_def::testdir::{mods_dir, shipped_dir, TestResult};
use std::collections::HashSet;

#[test]
fn every_lever_is_inside_its_limits_and_every_limit_is_about_a_lever() -> TestResult {
    let limits = setting::limits();
    let mut all = vec![setting::shipped().clone()];
    for m in std::fs::read_dir(mods_dir())? {
        let dir = m?.path();
        if dir.join("ai").is_dir() {
            let layers = [dir.join("content"), shipped_dir()];
            let layers: Vec<_> = layers.iter().map(|d| d.as_path()).collect();
            let content = setting::load_game(&layers, &[&dir.join("ai")])?;
            all.push(setting::of(&content).clone());
        }
    }
    let mut levers = HashSet::new();
    for setting::AiSettings { strategy, battle } in &all {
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
