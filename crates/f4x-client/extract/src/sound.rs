//! Which sounds each spell and unit plays (`crates/f4x-client/content/sound.ron`)
//! (`docs/sound.md`).
use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UnitSound {
    #[serde(default)]
    pub r#move: String,
    #[serde(default)]
    pub melee: String,
}

impl UnitSound {
    pub fn step(&self) -> Option<&str> {
        Some(self.r#move.as_str()).filter(|s| !s.is_empty())
    }

    pub fn blow(&self) -> Option<&str> {
        Some(self.melee.as_str()).filter(|s| !s.is_empty())
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct SoundTable {
    #[serde(default)]
    pub spells: BTreeMap<u16, String>,
    #[serde(default)]
    pub units: BTreeMap<u16, UnitSound>,
    #[serde(default)]
    pub global_music: BTreeMap<u16, String>,
}

pub fn parse_sound(src: &str) -> Result<SoundTable, String> {
    ron::from_str(src).map_err(|e| format!("sound.ron: {e}"))
}

pub fn load_sound(dirs: &[&Path]) -> Result<SoundTable, String> {
    let mut all = SoundTable::default();
    for (path, text) in crate::layer::read(dirs, "sound.ron")? {
        let layer = parse_sound(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        all.spells.extend(layer.spells);
        all.units.extend(layer.units);
        all.global_music.extend(layer.global_music);
    }
    Ok(all)
}

pub fn validate_sound(table: &SoundTable) -> Vec<String> {
    let mut problems = Vec::new();
    let mut check = |at: String, name: &str| {
        let bad = name.is_empty()
            || name.starts_with('/')
            || name.contains('\\')
            || name.split('/').any(|part| part.is_empty() || part == "..")
            || name.rsplit('/').next().is_some_and(|f| f.contains('.'));
        if bad {
            problems.push(format!(
                "sound: {at} names {name:?}, not a path like soundfx/093"
            ));
        }
    };
    for (id, name) in &table.spells {
        check(format!("spell {id}"), name);
    }
    for (id, name) in &table.global_music {
        check(format!("global spell {id}"), name);
    }
    for (id, s) in &table.units {
        for name in s.step().into_iter().chain(s.blow()) {
            check(format!("unit {id}"), name);
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TestResult;

    #[test]
    fn the_table_reads_and_a_name_that_is_no_path_is_reported() -> TestResult {
        let table = parse_sound(
            r#"(spells: {93: "soundfx/093", 5: "mymod/zap"}, units: {0: (move: "soundfx/006")}, global_music: {7: "music/025"})"#,
        )?;
        assert_eq!(table.spells[&5], "mymod/zap");
        assert_eq!(table.units[&0].blow(), None);
        assert!(validate_sound(&table).is_empty());
        for bad in ["soundfx/093.ogg", "../zap", "/zap", "", "a//b"] {
            let t = parse_sound(&format!(r#"(spells: {{1: "{bad}"}})"#))?;
            assert_eq!(validate_sound(&t).len(), 1, "{bad}");
        }
        Ok(())
    }

    #[test]
    fn the_shipped_table_reads() -> TestResult {
        let table = load_sound(&[&crate::testutil::content_dir()])?;
        assert!(validate_sound(&table).is_empty());
        assert!(table.spells.values().all(|v| !v.is_empty()));
        assert!(!table.global_music.is_empty());
        Ok(())
    }
}
