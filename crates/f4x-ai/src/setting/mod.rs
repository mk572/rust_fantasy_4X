//! The AI's own settings: its levers (`content/ai_strategy.ron`, `content/ai_battle.ron`) and how far each may go
//! (`content/limits.ron`). They are no rules of the game. The game's files are built into the program; a mod changes
//! them in its folder `ai/` (`docs/modding-reference.md`, "The AI's files"). A loaded content carries them as an
//! attachment, which `f4x-def` knows nothing about.

pub mod battle;
pub mod lever;
pub mod strategy;

use battle::BattleAiRules;
use f4x_def::content::Content;
use f4x_def::issue::{ContentError, Issues};
use f4x_def::load::limit::Limits;
use f4x_def::load::{load_content_layers, read_over};
use std::path::Path;
use std::sync::OnceLock;
use strategy::StrategyAiRules;

pub const STRATEGY: &str = "ai_strategy.ron";
pub const BATTLE: &str = "ai_battle.ron";
const SHIPPED_STRATEGY: &str = include_str!("../../content/ai_strategy.ron");
const SHIPPED_BATTLE: &str = include_str!("../../content/ai_battle.ron");

#[derive(Debug, Clone, PartialEq)]
pub struct AiSettings {
    pub strategy: StrategyAiRules,
    pub battle: BattleAiRules,
}

/// The settings a content carries; for one that carries none, a game without mods, the game's own.
pub fn of(content: &Content) -> &AiSettings {
    content.attached().unwrap_or_else(|| {
        debug_assert!(
            content.mods.is_empty(),
            "a content with mods was loaded without the AI's settings: use f4x_ai::setting::load_game"
        );
        shipped()
    })
}

/// The settings of the game without mods.
pub fn shipped() -> &'static AiSettings {
    static SHIPPED: OnceLock<AiSettings> = OnceLock::new();
    #[expect(clippy::expect_used, reason = "the files are built into the program")]
    SHIPPED.get_or_init(|| AiSettings {
        strategy: ron::from_str(SHIPPED_STRATEGY)
            .expect("crates/f4x-ai/content/ai_strategy.ron parses"),
        battle: ron::from_str(SHIPPED_BATTLE).expect("crates/f4x-ai/content/ai_battle.ron parses"),
    })
}

/// How far each lever may go, built into the program so that no mod changes it.
pub fn limits() -> &'static Limits {
    static LIMITS: OnceLock<Limits> = OnceLock::new();
    #[expect(clippy::expect_used, reason = "the file is built into the program")]
    LIMITS.get_or_init(|| {
        Limits::parse(include_str!("../../content/limits.ron"))
            .expect("crates/f4x-ai/content/limits.ron parses")
    })
}

/// Loads a game: the content from its folders and the AI's settings from theirs (`Part::Ai` of the mods), the first
/// folder of each on top.
pub fn load_game(content: &[&Path], ai: &[&Path]) -> Result<Content, ContentError> {
    let mut misplaced = Issues::new();
    for dir in content.iter().filter(|d| !ai.contains(d)) {
        for file in [STRATEGY, BATTLE].map(|f| dir.join(f)) {
            if file.exists() {
                let file = file.display().to_string();
                misplaced.conflict(&file, "", "the AI's files belong in the mod's folder ai/");
            }
        }
    }
    misplaced.into_result(())?;
    let mut content = load_content_layers(content)?;
    attach(&mut content, ai)?;
    Ok(content)
}

/// Reads the AI's settings with the layers of mods over them, checks them against the content and puts them on it.
pub fn attach(content: &mut Content, dirs: &[&Path]) -> Result<(), ContentError> {
    let mut issues = Issues::new();
    let mut notes = Vec::new();
    let strategy = read_over::<StrategyAiRules>(SHIPPED_STRATEGY, dirs, STRATEGY, &mut notes);
    let battle = read_over::<BattleAiRules>(SHIPPED_BATTLE, dirs, BATTLE, &mut notes);
    let (mut strategy, battle) = match (strategy, battle) {
        (Ok(strategy), Ok(battle)) => (strategy, battle),
        (strategy, battle) => {
            for e in [strategy.err(), battle.err()].into_iter().flatten() {
                issues.extend_error(e);
            }
            return Err(ContentError::new(issues.into_vec()));
        }
    };
    let rules = &content.rules;
    strategy.forget_spells(|n| rules.spells.is_off(n));
    strategy.check_names(rules, &mut issues);
    for i in limits().problems_of(STRATEGY, &strategy) {
        issues.push(i);
    }
    for i in limits().problems_of(BATTLE, &battle) {
        issues.push(i);
    }
    issues.into_result(())?;
    content.notes.extend(notes);
    content.attach(AiSettings { strategy, battle });
    Ok(())
}
