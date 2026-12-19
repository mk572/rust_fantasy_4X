//! The pictures of each race (`crates/f4x-client/content/race_art.ron`): its townsfolk in a city, its citizens on the score screen and its pictures as a neutral player. The rules do not
//! know pictures; `asset_check` checks the table against them.

use std::collections::BTreeSet;
use std::path::Path;

use serde::Deserialize;

/// The pictures of one race. `portrait`, `gem` and `hall` are files under the asset root without
/// their `_NN.png`, or one the client carries (`neutral_art.rs`).
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct RaceArt {
    /// The race's number (`races.ron`).
    pub num: u16,
    /// The set of the city's townsfolk (`backgrnd.lbx`).
    pub townsfolk: u8,
    /// The race's own townsfolk, in place of the set above: a file under the asset root without
    /// `_farmer_00.png`, `_worker_00.png` and `_rebel_00.png` (the pictures of Warlord's races).
    #[serde(default)]
    pub citizens: Option<String>,
    /// The race's citizens on the score screen (`halofam.lbx`).
    #[serde(default)]
    pub score_icon: Option<usize>,
    /// 109x109, for the diplomacy screen.
    #[serde(default)]
    pub portrait: Option<String>,
    /// 41x43, for lists.
    #[serde(default)]
    pub gem: Option<String>,
    /// 30x32, for the hall of fame.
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

/// Read `race_art.ron` from every one of `dirs`: a row replaces the row of the same number, a new one
/// is added.
pub fn load_race_art(dirs: &[&Path]) -> Result<Vec<RaceArt>, String> {
    let mut races = Vec::new();
    for (path, text) in f4x_extract::layer::read_needed(dirs, "race_art.ron")? {
        let rows = parse_race_art(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        f4x_extract::layer::upsert(&mut races, rows, |r| r.num);
    }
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
