//! The pictures of each race (`crates/f4x-client/content/race_art.ron`): its townsfolk in a city,
//! its citizens on the score screen and its pictures as a neutral player.

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct RaceArt {
    pub num: u16,
    pub townsfolk: u8,
    #[serde(default)]
    pub citizens: Option<String>,
    #[serde(default)]
    pub score_icon: Option<usize>,
    #[serde(default)]
    pub portrait: Option<String>,
    #[serde(default)]
    pub gem: Option<String>,
    #[serde(default)]
    pub hall: Option<String>,
}

pub fn parse_race_art(src: &str) -> Result<Vec<RaceArt>, String> {
    let races: Vec<RaceArt> = ron::from_str(src).map_err(|e| format!("race_art.ron: {e}"))?;
    let mut seen = BTreeSet::new();
    let twice: Vec<_> = races
        .iter()
        .filter(|r| !seen.insert(r.num))
        .map(|r| format!("race {} twice", r.num))
        .collect();
    if twice.is_empty() {
        Ok(races)
    } else {
        Err(format!("race_art.ron: {}", twice.join(", ")))
    }
}

pub fn load_race_art(dirs: &[&Path]) -> Result<Vec<RaceArt>, String> {
    let mut races = Vec::new();
    for (path, text) in f4x_extract::layer::read_needed(dirs, "race_art.ron")? {
        let rows = parse_race_art(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        f4x_extract::layer::upsert(&mut races, rows, |r| r.num);
    }
    crate::limit::check("race_art.ron", &races)?;
    Ok(races)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_reads_and_a_race_twice_is_reported() {
        let row = "(num: 1, townsfolk: 2)";
        assert!(parse_race_art(&format!("[{row}]")).is_ok());
        assert!(parse_race_art(&format!("[{row}, {row}]")).is_err());
    }
}
