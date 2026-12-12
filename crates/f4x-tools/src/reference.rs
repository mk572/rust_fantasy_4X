//! The ratings the ladder measured (`crates/f4x-tools/reference/unit_ratings.ron`): what each unit is
//! worth in a fight in High Men spearmen, per experience level. They are the tool's reference, not game
//! content: the game rates every unit by the estimate (`unit_estimate.ron`), which `duel ladder
//! --estimate FILE` fits to these rows, and `duel ladder --efficiency FILE` works the rating per resource
//! out of them. Written by `duel ladder --combine LO-HI --ratings FILE`.
//!
//! Tests: at the end of this file.

use serde::Deserialize;
use std::path::Path;

/// Where the measured ratings are kept, from the root of the repository.
pub const RATINGS: &str = "crates/f4x-tools/reference/unit_ratings.ron";

/// The measured ratings.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ratings {
    /// One row per unit, in the order of the unit numbers.
    pub units: Vec<Rating>,
}

/// The rating of one unit at its experience levels.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rating {
    /// The unit's number.
    pub num: u16,
    /// The alias for human editing.
    pub id: String,
    /// The worth at experience level 1, 2, ... (a unit that does not level up has one number).
    pub levels: Vec<f32>,
}

impl Ratings {
    pub fn load(path: &Path) -> Result<Ratings, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        ron::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// The row of the unit with this number.
    pub fn row(&self, num: u16) -> Option<&Rating> {
        self.units
            .binary_search_by_key(&num, |r| r.num)
            .ok()
            .map(|i| &self.units[i])
    }

    /// The row of this unit, when the row is for a unit of this `id` (a number a mod gives to another
    /// unit has no row).
    pub fn row_of(&self, num: u16, id: &str) -> Option<&Rating> {
        self.row(num).filter(|r| r.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped() -> Ratings {
        Ratings::load(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("reference/unit_ratings.ron")
                .as_path(),
        )
        .expect("the reference ratings load")
    }

    #[test]
    fn the_reference_rows_are_in_order_and_for_units_of_the_game_with_their_ids() {
        let ratings = shipped();
        let content = crate::testutil::shipped();
        for w in ratings.units.windows(2) {
            assert!(w[0].num < w[1].num, "row {} is out of order", w[1].num);
        }
        for row in &ratings.units {
            let unit = content.rules.units.by_num(row.num);
            assert_eq!(
                unit.map(|u| u.id.as_str()),
                Some(row.id.as_str()),
                "row {}",
                row.num
            );
            assert!(!row.levels.is_empty());
            assert!(
                row.levels.iter().all(|v| v.is_finite() && *v > 0.0),
                "row {}",
                row.num
            );
        }
    }

    #[test]
    fn the_ron_files_are_the_recorded_ones() {
        f4x_def::content_hash::assert_unchanged(Path::new(env!("CARGO_MANIFEST_DIR")));
    }

    #[test]
    fn a_row_of_another_unit_under_the_same_number_is_no_row() {
        let ratings = shipped();
        let first = &ratings.units[0];
        assert!(ratings.row_of(first.num, &first.id).is_some());
        assert!(ratings.row_of(first.num, "another_unit").is_none());
    }
}
