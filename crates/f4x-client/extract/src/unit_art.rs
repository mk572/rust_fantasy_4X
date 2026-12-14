//! Where the original's unit pictures are (`tables/unit_art.ron`): each unit's sprite sheet `(file, entry)`
//! and, for a hero, its portrait entry of `PORTRAIT.LBX`. Only the extractor reads it, to file the
//! pictures under the unit's name; the client has its own table of those files.

use std::collections::BTreeSet;

/// What the placer needs to know of a unit: its number, the folder its pictures are filed in, its art
/// `(file, entry)` and its portrait.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct UnitArt {
    pub num: u16,
    pub folder: String,
    pub art: Option<(String, usize)>,
    pub portrait: Option<usize>,
}

/// Pictures in the original's `PORTRAIT.LBX`.
pub const HERO_PORTRAITS: usize = 40;

pub fn parse_unit_art(src: &str) -> Result<Vec<UnitArt>, String> {
    ron::from_str(src).map_err(|e| format!("unit_art.ron: {e}"))
}

/// The extractor's table (`tables/unit_art.ron`).
pub fn shipped() -> Result<Vec<UnitArt>, String> {
    let units = parse_unit_art(include_str!("../tables/unit_art.ron"))?;
    let problems = validate_unit_art(&units);
    if problems.is_empty() {
        Ok(units)
    } else {
        Err(format!(
            "invalid unit_art.ron:\n  - {}",
            problems.join("\n  - ")
        ))
    }
}

/// Problems with the table by itself: a unit twice, a portrait that is not in `PORTRAIT.LBX`.
pub fn validate_unit_art(units: &[UnitArt]) -> Vec<String> {
    let mut problems = Vec::new();
    let mut seen = BTreeSet::new();
    for u in units {
        if !seen.insert(u.num) {
            problems.push(format!("unit_art: {} twice", u.num));
        }
        if u.portrait.is_some_and(|p| p >= HERO_PORTRAITS) {
            problems.push(format!(
                "unit_art: {}: portrait {:?} is not one of the {HERO_PORTRAITS} hero portraits",
                u.num, u.portrait
            ));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TestResult;

    #[test]
    fn the_shipped_table_reads_and_a_bad_portrait_or_a_repeat_is_reported() -> TestResult {
        let units = shipped()?;
        assert!(units.len() > 190);
        let dwarf = units
            .iter()
            .find(|u| u.num == 0 /* dwarf */)
            .ok_or("no dwarf")?;
        assert_eq!(dwarf.art, Some(("units1".to_string(), 0)));
        assert_eq!(dwarf.portrait, Some(10));
        let bad = parse_unit_art(
            r#"[(num: 1, folder: "a", art: None, portrait: Some(40)), (num: 1, folder: "a", art: None, portrait: None)]"#,
        )?;
        assert_eq!(validate_unit_art(&bad).len(), 2);
        Ok(())
    }
}
