//! Where the original's wizard pictures are (`tables/wizard_art.ron`): each number is an entry of
//! the file that the role names.

use std::collections::BTreeSet;

use serde::Deserialize;

pub const DEFAULT_FACE_AT: (usize, usize) = (4, 5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(default)]
pub struct WizardPictures {
    pub portrait: usize,
    pub mirror: usize,
    pub talk: usize,
    pub lab: usize,
    pub face: usize,
    pub face_at: (usize, usize),
    pub appear: usize,
    pub hall: usize,
    pub summon: usize,
    pub music: u16,
    pub win: usize,
    pub hands: usize,
    pub lose: usize,
    pub sphere: usize,
    pub sphere_figure: usize,
    pub stand: usize,
    pub pieces: usize,
    pub seize: usize,
    pub parade: usize,
    pub parade_rival: usize,
}

impl WizardPictures {
    pub fn face_origin(&self) -> (usize, usize) {
        if self.face_at == (0, 0) {
            DEFAULT_FACE_AT
        } else {
            self.face_at
        }
    }

    pub fn files(&self) -> Vec<(&'static str, usize, String)> {
        vec![
            ("wizards", self.portrait, "portrait".to_string()),
            ("moodwiz", self.mirror, "mirror".to_string()),
            ("diplomac", self.talk, "talk".to_string()),
            ("diplomac", self.appear, "appear".to_string()),
            ("magic", self.face, "face".to_string()),
            ("wizlab", self.lab, "lab".to_string()),
            ("halofam", self.hall, "hall".to_string()),
            ("spellscr", self.summon, "summon".to_string()),
            ("win", self.win, "win".to_string()),
            ("lose", self.lose, "lose".to_string()),
            ("spellose", self.sphere, "sphere".to_string()),
            ("spellose", self.sphere_figure, "sphere_figure".to_string()),
            ("conquest", self.stand, "stand".to_string()),
            ("conquest", self.pieces, "pieces".to_string()),
            ("conquest", self.seize, "seize".to_string()),
            ("splmastr", self.parade, "parade".to_string()),
            ("splmastr", self.parade_rival, "parade_rival".to_string()),
        ]
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WizardArt {
    pub num: u16,
    pub folder: String,
    pub pictures: WizardPictures,
}

pub fn parse_wizard_art(src: &str) -> Result<Vec<WizardArt>, String> {
    ron::from_str(src).map_err(|e| format!("wizard_art.ron: {e}"))
}

pub fn shipped() -> Result<Vec<WizardArt>, String> {
    parse_wizard_art(include_str!("../tables/wizard_art.ron"))
}

pub fn validate_wizard_art(wizards: &[WizardArt]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    wizards
        .iter()
        .filter(|w| !seen.insert(w.num))
        .map(|w| format!("wizard_art: {} twice", w.num))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TestResult;

    #[test]
    fn the_shipped_table_reads_and_a_repeat_is_reported() -> TestResult {
        let wizards = shipped()?;
        assert_eq!(wizards.len(), 14);
        assert_eq!(wizards[0].folder, "merlin");
        assert_eq!(wizards[13].pictures.parade, 27);
        assert_eq!(wizards[1].pictures.hands, 20);
        assert_eq!(wizards[8].folder, "tauron");
        assert_eq!(
            (wizards[8].pictures.face, wizards[10].pictures.face),
            (28, 26)
        );
        assert!(wizards.iter().all(|w| w.pictures.face_at != (0, 0)));
        assert_eq!(WizardPictures::default().face_origin(), DEFAULT_FACE_AT);
        let mut seen = BTreeSet::new();
        for w in &wizards {
            for (lbx, entry, name) in w.pictures.files() {
                assert!(
                    seen.insert((lbx, entry)),
                    "{} {lbx} {entry} ({name}) is used twice",
                    w.folder
                );
            }
        }
        assert_eq!(seen.len(), 14 * 17);
        let twice = parse_wizard_art(
            r#"[(num: 1, folder: "a", pictures: ()), (num: 1, folder: "b", pictures: ())]"#,
        )?;
        assert_eq!(validate_wizard_art(&twice).len(), 1);
        Ok(())
    }
}
