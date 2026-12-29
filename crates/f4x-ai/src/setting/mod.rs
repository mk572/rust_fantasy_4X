//! The AI's own settings: its levers (`content/ai_strategy.ron`, `content/ai_battle.ron`) and how far each may go
//! (`content/limits.ron`), and what the mods of the game change of them (`mods/<mod id>/`). They are no rules of the
//! game. All of it is built into this crate, so a frozen copy of the crate plays with its own. A mod from elsewhere
//! brings its files in its folder `ai/` (`docs/modding-reference.md`, "The AI's files"). A loaded content carries the
//! settings as an attachment, which `f4x-def` knows nothing about.

pub mod battle;
pub mod lever;
pub mod strategy;

use battle::BattleAiRules;
use f4x_def::content::Content;
use f4x_def::issue::{ContentError, Issues};
use f4x_def::load::limit::Limits;
use f4x_def::load::{load_content_layers, read_over, RecordLayer};
use f4x_def::modding::{ModList, Part};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use strategy::StrategyAiRules;

pub const STRATEGY: &str = "ai_strategy.ron";
pub const BATTLE: &str = "ai_battle.ron";
const SHIPPED_STRATEGY: &str = include_str!("../../content/ai_strategy.ron");
const SHIPPED_BATTLE: &str = include_str!("../../content/ai_battle.ron");

/// The files of the mods of the game: the mod's id, the file's name, its text (`build.rs`).
const OF_MODS: &[(&str, &str, &str)] = include!(concat!(env!("OUT_DIR"), "/mods.rs"));

/// What lies over the game's own settings.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Layer {
    /// The settings this crate has for a mod of the game, by the mod's id; none if it has none.
    Own(String),
    /// A folder with files of the AI.
    Folder(PathBuf),
}

impl Layer {
    pub fn folder(dir: impl AsRef<Path>) -> Layer {
        Layer::Folder(dir.as_ref().to_path_buf())
    }

    fn record(&self, name: &str) -> Option<RecordLayer<'_>> {
        match self {
            Layer::Folder(dir) => Some(RecordLayer::Folder(dir)),
            Layer::Own(id) => OF_MODS
                .iter()
                .find(|(of, file, _)| of == id && *file == name)
                .map(|(_, _, text)| {
                    let file = ["crates", env!("CARGO_PKG_NAME"), "mods", id, name];
                    RecordLayer::BuiltIn(file.iter().collect(), text)
                }),
        }
    }
}

/// The ids of the mods this crate has settings for.
pub fn mods() -> Vec<&'static str> {
    let mut ids: Vec<&str> = OF_MODS.iter().map(|(id, ..)| *id).collect();
    ids.dedup();
    ids
}

/// The AI's settings that go with the active mods, the last mod on top.
pub fn layers(list: &ModList) -> Vec<Layer> {
    list.mods()
        .iter()
        .rev()
        .flat_map(|m| {
            let brought = m.part_dirs(Part::Ai).filter(|d| d.is_dir());
            brought
                .map(Layer::Folder)
                .chain([Layer::Own(m.id().to_string())])
                .collect::<Vec<_>>()
        })
        .collect()
}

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

/// Loads a game: the content from its folders and the AI's settings from their layers ([`layers`]), the first of each
/// on top.
pub fn load_game(content: &[&Path], ai: &[Layer]) -> Result<Content, ContentError> {
    let mut misplaced = Issues::new();
    for dir in content.iter().filter(|d| !ai.contains(&Layer::folder(d))) {
        for file in [STRATEGY, BATTLE].map(|f| dir.join(f)) {
            if file.exists() {
                let file = file.display().to_string();
                misplaced.conflict(&file, "", "the AI's files belong in the mod's folder ai/, those of a mod of the game in crates/f4x-ai/mods/");
            }
        }
    }
    misplaced.into_result(())?;
    let mut content = load_content_layers(content)?;
    attach(&mut content, ai)?;
    Ok(content)
}

/// Reads the AI's settings with the layers of mods over them, checks them against the content and puts them on it.
pub fn attach(content: &mut Content, layers: &[Layer]) -> Result<(), ContentError> {
    let mut issues = Issues::new();
    let mut notes = Vec::new();
    let over = |name| {
        layers
            .iter()
            .filter_map(|l| l.record(name))
            .collect::<Vec<_>>()
    };
    let strategy =
        read_over::<StrategyAiRules>(SHIPPED_STRATEGY, &over(STRATEGY), STRATEGY, &mut notes);
    let battle = read_over::<BattleAiRules>(SHIPPED_BATTLE, &over(BATTLE), BATTLE, &mut notes);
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
    strategy.forget_buildings(|n| rules.buildings.is_off(n));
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
