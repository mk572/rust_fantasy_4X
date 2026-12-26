//! The least and the greatest value of the numbers in the client's own tables (`content/limits.ron`), read as
//! those of the setting files are (`f4x_def::load::limit`).

use f4x_def::load::limit::Limits;
use serde::Serialize;

/// The limits of the client, built into the program so that no mod changes them.
pub fn shipped() -> &'static Limits {
    static SHIPPED: std::sync::OnceLock<Limits> = std::sync::OnceLock::new();
    #[expect(clippy::expect_used, reason = "the file is built into the program")]
    SHIPPED.get_or_init(|| {
        Limits::parse(include_str!("../content/limits.ron"))
            .expect("crates/f4x-client/content/limits.ron parses")
    })
}

/// Refuses a table with a number outside its limits, or with one that has none, and names each.
pub fn check(file: &str, table: &impl Serialize) -> Result<(), String> {
    let problems = shipped().problems_of(file, table);
    if problems.is_empty() {
        return Ok(());
    }
    let told: Vec<String> = problems.iter().map(ToString::to_string).collect();
    Err(told.join("\n"))
}

/// Whether a number may stand in this place of a table.
pub fn allows(file: &str, field: &str, v: u8) -> bool {
    shipped()
        .of(file, field)
        .is_some_and(|l| l.holds(f64::from(v)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::load::limit::{each_number, way_fits};
    use f4x_def::testdir::{mods_dir, TestResult};
    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    /// The one test of the values in the client's tables. Loading one refuses what is outside its limits.
    #[test]
    fn every_number_is_inside_its_limits_and_every_limit_is_about_a_number() -> TestResult {
        let game = PathBuf::from(crate::test_app::CLIENT_CONTENT);
        let mut layers = vec![vec![game.clone()]];
        for m in std::fs::read_dir(mods_dir())? {
            let own = m?.path().join("client");
            if own.is_dir() {
                layers.push(vec![own, game.clone()]);
            }
        }
        let mut ways = BTreeSet::new();
        for dirs in &layers {
            let dirs: Vec<&Path> = dirs.iter().map(PathBuf::as_path).collect();
            macro_rules! tables {
                ($($file:literal $loaded:expr;)*) => {
                    $(let loaded = $loaded;
                    check($file, &loaded).map_err(|e| format!("{dirs:?}: {e}"))?;
                    each_number(&loaded, &mut |way, _| {
                        ways.insert(($file, way.to_string()));
                    })?;)*
                };
            }
            tables! {
                "client_settings.ron" crate::client_settings::ClientSettings::load(&dirs)?;
                "wizard_art.ron" crate::wizard_art::load_wizard_art(&dirs)?;
                "race_art.ron" crate::race_art::load_race_art(&dirs)?;
                "icon_art.ron" crate::icon_art::load_icon_art(&dirs)?;
                "spell_art.ron" crate::spell_art::load_spell_art(&dirs)?;
                "unit_art.ron" crate::unit_art::load_unit_art(&dirs)?;
                "help_screens.ron" f4x_def::load::load_help(&dirs, "en")?.screens;
            }
        }
        for row in shipped().rows() {
            assert!(row.min <= row.max, "{row:?}");
            for way in &row.fields {
                assert!(
                    ways.iter()
                        .any(|(file, w)| row.files.iter().any(|f| f == file) && way_fits(way, w)),
                    "about no number: {way} of {:?}",
                    row.files
                );
            }
        }
        Ok(())
    }
}
