//! The pictures of each unit (`crates/f4x-client/content/unit_art.ron`): the files of its picture
//! on the map, of its combat figure and, for a hero, of its portrait.

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct UnitArt {
    pub num: u16,
    pub picture: Option<String>,
    pub figure: Option<String>,
    pub portrait: Option<String>,
    #[serde(default)]
    pub summon: Option<usize>,
}

pub fn parse_unit_art(src: &str) -> Result<Vec<UnitArt>, String> {
    let units: Vec<UnitArt> = ron::from_str(src).map_err(|e| format!("unit_art.ron: {e}"))?;
    let mut seen = BTreeSet::new();
    let twice: Vec<_> = units
        .iter()
        .filter(|u| !seen.insert(u.num))
        .map(|u| format!("unit {} twice", u.num))
        .collect();
    if twice.is_empty() {
        Ok(units)
    } else {
        Err(format!("unit_art.ron: {}", twice.join(", ")))
    }
}

pub fn load_unit_art(dirs: &[&Path]) -> Result<Vec<UnitArt>, String> {
    let mut units = Vec::new();
    for (path, text) in f4x_extract::layer::read_needed(dirs, "unit_art.ron")? {
        let rows = parse_unit_art(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        f4x_extract::layer::upsert(&mut units, rows, |u| u.num);
    }
    crate::limit::check("unit_art.ron", &units)?;
    Ok(units)
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::{TestDir, TestResult};

    #[test]
    fn a_mods_row_replaces_a_unit_and_adds_one_after_the_rest() -> TestResult {
        let game = Path::new(crate::test_app::CLIENT_CONTENT);
        let base = load_unit_art(&[game])?;
        let first = base[0].num;
        let free = (0..u16::MAX)
            .find(|n| base.iter().all(|u| u.num != *n))
            .ok_or("no number is free")?;
        let own = TestDir::new("unit_art_mod");
        let row =
            |num: u16| format!("(num: {num}, picture: Some(\"p\"), figure: None, portrait: None)");
        std::fs::write(
            own.join("unit_art.ron"),
            format!("[{}, {}]", row(first), row(free)),
        )?;
        let mixed = load_unit_art(&[own.as_ref(), game])?;
        assert_eq!(mixed.len(), base.len() + 1);
        assert_eq!(mixed[0].picture.as_deref(), Some("p"));
        assert_eq!(mixed[1..base.len()], base[1..], "the others stay in place");
        assert_eq!(mixed[base.len()].num, free);
        Ok(())
    }

    #[test]
    fn a_table_reads_and_a_unit_twice_is_reported() -> TestResult {
        let row = "(num: 1, picture: Some(\"p\"), figure: None, portrait: None)";
        assert_eq!(
            parse_unit_art(&format!("[{row}]"))?[0].picture.as_deref(),
            Some("p")
        );
        assert!(parse_unit_art(&format!("[{row}, {row}]")).is_err());
        Ok(())
    }
}
