//! The pictures of each unit (`crates/f4x-client/content/unit_art.ron`): the files of its picture on
//! the map, of its combat figure and, for a hero, of its portrait. The rules do not know pictures;
//! `asset_check` checks the table against them.

use std::collections::BTreeSet;
use std::path::Path;

use serde::Deserialize;

/// The files of one unit, each under the asset root and without its `_NN.png`.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct UnitArt {
    pub id: String,
    /// The picture on the map and in the windows.
    pub picture: Option<String>,
    /// The combat figure: `<figure>_<direction>_<frame>.png`.
    pub figure: Option<String>,
    pub portrait: Option<String>,
}

pub fn parse_unit_art(src: &str) -> Result<Vec<UnitArt>, String> {
    let units: Vec<UnitArt> = ron::from_str(src).map_err(|e| format!("unit_art.ron: {e}"))?;
    let mut seen = BTreeSet::new();
    let twice: Vec<_> = units
        .iter()
        .filter(|u| !seen.insert(&u.id))
        .map(|u| format!("\"{}\" twice", u.id))
        .collect();
    if twice.is_empty() {
        Ok(units)
    } else {
        Err(format!("unit_art.ron: {}", twice.join(", ")))
    }
}

/// Read `unit_art.ron` from every one of `dirs`: a row of a mod replaces the row of the same id, a
/// new one is added.
pub fn load_unit_art(dirs: &[&Path]) -> Result<Vec<UnitArt>, String> {
    let mut units = Vec::new();
    for (path, text) in f4x_extract::layer::read_needed(dirs, "unit_art.ron")? {
        let rows = parse_unit_art(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        f4x_extract::layer::upsert(&mut units, rows, |u| &u.id);
    }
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
        let first = &base[0].id;
        let own = TestDir::new("unit_art_mod");
        let row = |id: &str| {
            format!("(id: \"{id}\", picture: Some(\"p\"), figure: None, portrait: None)")
        };
        std::fs::write(
            own.join("unit_art.ron"),
            format!("[{}, {}]", row(first), row("a_new_unit")),
        )?;
        let mixed = load_unit_art(&[own.as_ref(), game])?;
        assert_eq!(mixed.len(), base.len() + 1);
        assert_eq!(mixed[0].picture.as_deref(), Some("p"));
        assert_eq!(mixed[1..base.len()], base[1..], "the others stay in place");
        assert_eq!(mixed[base.len()].id, "a_new_unit");
        Ok(())
    }

    #[test]
    fn a_table_reads_and_a_unit_twice_is_reported() -> TestResult {
        let row = "(id: \"a\", picture: Some(\"p\"), figure: None, portrait: None)";
        assert_eq!(
            parse_unit_art(&format!("[{row}]"))?[0].picture.as_deref(),
            Some("p")
        );
        assert!(parse_unit_art(&format!("[{row}, {row}]")).is_err());
        Ok(())
    }
}
