//! The pictures of each ready-made wizard (`crates/f4x-client/content/wizard_art.ron`). A row is found by the
//! wizard's number, which the game keeps as the wizard's portrait. The rules do
//! not know this table; `asset_check` checks its numbers against them.

use std::collections::BTreeSet;
use std::path::Path;

use serde::Deserialize;

/// Where a wizard's portrait sits in its gem when the table says nothing (pixels from the gem's
/// top left corner; the gem is 41 x 43, the portrait 33 x 35).
pub const DEFAULT_FACE_AT: (usize, usize) = (4, 5);

/// A wizard's own pieces of music, entries of the original's `MUSIC.LBX`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
pub struct Music {
    pub friendly: u16,
    pub angry: u16,
    /// The two that play in a battle against the wizard.
    pub battle: (u16, u16),
}

/// The files of one wizard's pictures, each under the asset root and without its `_NN.png`; an
/// empty one is not drawn.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct WizardPictures {
    /// The new-game picker.
    pub portrait: String,
    /// The diplomacy room and the spell animations.
    pub mirror: String,
    /// The wizard talking.
    pub talk: String,
    /// The wizard in the lab.
    pub lab: String,
    /// The portrait of the wizard's gem (33 x 35, rounded corners), which the client puts on the
    /// diamond of the wizard's banner colour (`gem.rs`).
    pub face: String,
    /// Where the portrait sits in the gem: pixels from its left and top edge. (0, 0), which no gem
    /// has, means "not given" (see [`WizardPictures::face_origin`]).
    pub face_at: (usize, usize),
    /// The wizard fading into the mirror (five frames).
    pub appear: String,
    /// The hall of fame.
    pub hall: String,
    /// The summon scene.
    pub summon: String,
    pub music: Music,
    /// The arms rising.
    pub win: String,
    /// The hands held up.
    pub hands: String,
    /// The fall into limbo.
    pub lose: String,
    /// The sphere and the wizard in it.
    pub sphere: String,
    pub sphere_figure: String,
    /// The wizard standing, its pieces coming back, and seizing the other.
    pub stand: String,
    pub pieces: String,
    pub seize: String,
    /// The parade, the wizard and a rival passing by.
    pub parade: String,
    pub parade_rival: String,
}

impl WizardPictures {
    /// Where the wizard's portrait sits in its gem: the table's place, or the default for a wizard
    /// that gives none (a custom one).
    pub fn face_origin(&self) -> (usize, usize) {
        if self.face_at == (0, 0) {
            DEFAULT_FACE_AT
        } else {
            self.face_at
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WizardArt {
    /// The wizard's number (`wizards.ron`), which is also what the game keeps as its portrait.
    pub num: u16,
    pub pictures: WizardPictures,
}

pub fn parse_wizard_art(src: &str) -> Result<Vec<WizardArt>, String> {
    let wizards: Vec<WizardArt> = ron::from_str(src).map_err(|e| format!("wizard_art.ron: {e}"))?;
    let mut seen = BTreeSet::new();
    let twice: Vec<_> = wizards
        .iter()
        .filter(|w| !seen.insert(w.num))
        .map(|w| format!("wizard {} twice", w.num))
        .collect();
    if twice.is_empty() {
        Ok(wizards)
    } else {
        Err(format!("wizard_art.ron: {}", twice.join(", ")))
    }
}

/// Read `wizard_art.ron` from every one of `dirs`: a row replaces the row of the same number, a new one
/// is added last.
pub fn load_wizard_art(dirs: &[&Path]) -> Result<Vec<WizardArt>, String> {
    let mut wizards = Vec::new();
    for (path, text) in f4x_extract::layer::read_needed(dirs, "wizard_art.ron")? {
        let rows = parse_wizard_art(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        f4x_extract::layer::upsert(&mut wizards, rows, |w| w.num);
    }
    Ok(wizards)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wizard_twice_is_reported_and_a_face_without_a_place_gets_the_default() {
        let twice = r#"[(num: 1, pictures: ()), (num: 1, pictures: ())]"#;
        assert!(parse_wizard_art(twice).is_err());
        assert_eq!(WizardPictures::default().face_origin(), DEFAULT_FACE_AT);
    }
}
