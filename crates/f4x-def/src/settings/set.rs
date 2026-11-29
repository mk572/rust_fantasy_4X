//! A setting set (a version of the original, a patch, a mod, or one the player saved): the settings
//! it changes, by the ids of the rows (`row.rs`). A game's settings are three layers: the
//! difficulty level, the set on top of it, and the player's own changes on top of that.
//! The sets that ship are `setting_sets` of `rules_settings.ron`; a player's are files in
//! [`SETS_DIR`] with the same format.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::row::{changed, rebased, rows, Kind, Row};
use super::{GameSettings, SettingsDef};
use crate::issue::{ContentIssue, IssueKind};

/// Where the player's own setting sets are.
pub const SETS_DIR: &str = "settings/sets";

/// One value of a set, as the file writes it: a switch, a number (a half is `2.5`) or the word of
/// a choice.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SetValue {
    Flag(bool),
    Whole(i64),
    Fraction(f64),
    Word(String),
}

impl Eq for SetValue {}

impl SetValue {
    /// The value of `row` as this set writes it.
    fn of(row: &Row, number: i32) -> Self {
        match row.kind {
            Kind::Flag => SetValue::Flag(number != 0),
            Kind::Num { .. } => SetValue::Whole(number.into()),
            Kind::Half { .. } if number % 2 == 0 => SetValue::Whole((number / 2).into()),
            Kind::Half { .. } => SetValue::Fraction(f64::from(number) / 2.0),
            Kind::Choice(words) => SetValue::Word(
                usize::try_from(number)
                    .ok()
                    .and_then(|i| words.ids().nth(i))
                    .map_or_else(String::new, str::to_string),
            ),
        }
    }

    /// The number `row` takes for this value, or what the row allows instead.
    fn number(&self, row: &Row) -> Result<i32, String> {
        let within =
            |n: i64, min: i32, max: i32| i32::try_from(n).ok().filter(|n| (min..=max).contains(n));
        match (row.kind, self) {
            (Kind::Flag, SetValue::Flag(on)) => Ok(i32::from(*on)),
            (Kind::Flag, _) => Err("true or false".into()),
            (Kind::Num { min, max, .. }, SetValue::Whole(n)) => {
                within(*n, min, max).ok_or_else(|| format!("{min} to {max}"))
            }
            (Kind::Num { min, max, .. }, _) => Err(format!("{min} to {max}")),
            (Kind::Half { min, max }, value) => {
                let halves = match value {
                    SetValue::Whole(n) => n.checked_mul(2),
                    SetValue::Fraction(x) if (x * 2.0).fract() == 0.0 => Some((x * 2.0) as i64),
                    _ => None,
                };
                halves
                    .and_then(|n| within(n, min, max))
                    .ok_or_else(|| format!("{} to {} in halves", min / 2, max / 2))
            }
            (Kind::Choice(words), value) => {
                let found = match value {
                    SetValue::Word(w) => words.ids().position(|id| id == w),
                    _ => None,
                };
                found
                    .map(|i| i as i32)
                    .ok_or_else(|| words.ids().collect::<Vec<_>>().join(", "))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SettingSet {
    /// A shipped set's id; a file's set takes the file's name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    /// The name the player gave a set of their own. A shipped set has none: its words are the text
    /// key `custom.set_<id>`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// What the set changes of the difficulty level, by row id.
    #[serde(default)]
    pub changes: BTreeMap<String, SetValue>,
}

impl SettingSet {
    /// The settings of `difficulty` with this set on top.
    pub fn settings(&self, def: &SettingsDef, difficulty: u8) -> GameSettings {
        let mut out = GameSettings::for_difficulty(def, difficulty);
        // In the order of the rows: a row may limit one before it (the original generator caps
        // the land).
        for row in rows() {
            if let Some(Ok(n)) = self.changes.get(row.id).map(|v| v.number(&row)) {
                (row.set)(&mut out, n);
            }
        }
        out
    }

    /// `work` brought under this set: what `work` changes of its plain difficulty level stays.
    pub fn applied_to(&self, work: &GameSettings, def: &SettingsDef) -> GameSettings {
        let d = work.basic.difficulty;
        let level = GameSettings::for_difficulty(def, d);
        rebased(work, &level, self.settings(def, d))
    }

    /// The set `name` that gives `work`: what it differs in from the first shipped set at its
    /// difficulty.
    pub fn from_settings(name: &str, work: &GameSettings, def: &SettingsDef) -> Self {
        let base = def.base_set().settings(def, work.basic.difficulty);
        let own = changed(work, &base);
        // The first set's own changes are part of what the new one gives.
        let mut changes = def.base_set().changes.clone();
        for row in rows() {
            if own.contains(&row.id) {
                changes.insert(row.id.to_string(), SetValue::of(&row, (row.get)(work)));
            }
        }
        Self {
            id: file_stem(name),
            name: name.to_string(),
            changes,
        }
    }

    /// Every change that names no setting or gives one a value it cannot have. The caller gives
    /// the issues their file.
    pub fn validate(&self) -> Vec<ContentIssue> {
        let rows = rows();
        self.changes
            .iter()
            .filter_map(|(key, value)| match rows.iter().find(|r| r.id == key) {
                None => Some(
                    ContentIssue::new("", key.clone(), IssueKind::UnknownKey).with([key.clone()]),
                ),
                Some(row) => value.number(row).err().map(|allowed| {
                    ContentIssue::new("", key.clone(), IssueKind::OutOfRange).with([
                        key.clone(),
                        format!("{value:?}"),
                        allowed,
                    ])
                }),
            })
            .collect()
    }

    /// The set of the file at `path`; it must name only settings there are, with values they can
    /// have. The error says what is wrong.
    pub fn load(path: &Path) -> Result<Self, String> {
        let failed = |why: String| format!("{}: {why}", path.display());
        let text = std::fs::read_to_string(path).map_err(|e| failed(e.to_string()))?;
        let mut set: Self = ron::from_str(&text).map_err(|e| failed(e.to_string()))?;
        if let Some(issue) = set.validate().first() {
            return Err(failed(format!("{}: {}", issue.at, issue.detail.join(", "))));
        }
        set.id = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default();
        if set.name.is_empty() {
            set.name = set.id.clone();
        }
        Ok(set)
    }

    /// The file a set of this name is saved in.
    pub fn path(dir: &Path, name: &str) -> PathBuf {
        dir.join(format!("{}.ron", file_stem(name)))
    }

    /// Write the set to its file in `dir`, replacing one of the same name.
    pub fn save(&self, dir: &Path) -> Result<(), String> {
        let path = Self::path(dir, &self.name);
        let failed = |e: std::io::Error| format!("{}: {e}", path.display());
        std::fs::create_dir_all(dir).map_err(failed)?;
        let file = Self {
            id: String::new(),
            ..self.clone()
        };
        let text = ron::ser::to_string_pretty(&file, ron::ser::PrettyConfig::default())
            .map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(failed)
    }

    /// The set files of `dir`, by name; none when there is no folder.
    pub fn files(dir: &Path) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| p.is_file() && p.extension().is_some_and(|e| e == "ron"))
            .collect();
        out.sort();
        out
    }
}

/// A set's name as a file name: letters and digits in lower case, everything else an underscore.
fn file_stem(name: &str) -> String {
    let stem: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_lowercase().next().unwrap_or(c)
            } else {
                '_'
            }
        })
        .collect();
    if stem.is_empty() {
        "set".to_string()
    } else {
        stem
    }
}
