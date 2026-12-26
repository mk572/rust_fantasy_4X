//! The pictures of each ready-made wizard (`crates/f4x-client/content/wizard_art.ron`).

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

pub const DEFAULT_FACE_AT: (usize, usize) = (4, 5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize, Serialize)]
pub struct Music {
    pub friendly: u16,
    pub angry: u16,
    pub battle: (u16, u16),
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(default)]
pub struct WizardPictures {
    pub portrait: String,
    pub mirror: String,
    pub talk: String,
    pub lab: String,
    pub face: String,
    pub face_at: (usize, usize),
    pub appear: String,
    pub hall: String,
    pub summon: String,
    pub music: Music,
    pub win: String,
    pub hands: String,
    pub lose: String,
    pub sphere: String,
    pub sphere_figure: String,
    pub stand: String,
    pub pieces: String,
    pub seize: String,
    pub parade: String,
    pub parade_rival: String,
}

impl WizardPictures {
    pub fn face_origin(&self) -> (usize, usize) {
        if self.face_at == (0, 0) {
            DEFAULT_FACE_AT
        } else {
            self.face_at
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct WizardArt {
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

pub fn load_wizard_art(dirs: &[&Path]) -> Result<Vec<WizardArt>, String> {
    let mut wizards = Vec::new();
    for (path, text) in f4x_extract::layer::read_needed(dirs, "wizard_art.ron")? {
        let rows = parse_wizard_art(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        f4x_extract::layer::upsert(&mut wizards, rows, |w| w.num);
    }
    crate::limit::check("wizard_art.ron", &wizards)?;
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
