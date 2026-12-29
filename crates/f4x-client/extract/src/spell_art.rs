//! Where the original's spell pictures are (`tables/spell_art.ron`): each picture's source `(lbx,
//! entry)` and what it is used for.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Hash, Deserialize, Serialize)]
pub enum Role {
    Cast,
    Vortex,
    Global,
    /// The scene of a spell book of the realm that was taken from a wizard.
    BookWon(String),
    /// The scene of a retort learned from a wizard's books.
    RetortWon,
    Chaos(u8),
    Realm(String),
    Summon,
    CityScroll,
    Sparkle,
    Learned,
    Fizzle,
    DispelledCity,
    DispelledUnit,
    Mastery(u8),
    Mask(u8),
    Icon,
    Curse,
    CityIcon,
    /// It stands in the city as a building does; the frames of one picture.
    City,
    /// The ground of the city: frame 0 on Arcanus, frame 1 on Myrror.
    CityGround,
    FieldIcon,
    Ward(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Picture {
    pub lbx: String,
    pub entry: usize,
    pub role: Role,
}

pub const SHARED: &str = "_shared";
pub const BOOK: &str = "_book";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct SpellRow {
    pub folder: String,
    pub pictures: Vec<Picture>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct SpellArt {
    #[serde(default)]
    pub shared: Vec<Picture>,
    #[serde(default)]
    pub spells: BTreeMap<u16, SpellRow>,
}

impl SpellArt {
    pub fn picture(&self, spell: u16, role: &Role) -> Option<(&str, usize)> {
        self.spells
            .get(&spell)?
            .pictures
            .iter()
            .find(|p| p.role == *role)
            .map(|p| (p.lbx.as_str(), p.entry))
    }

    pub fn shared(&self, role: &Role) -> Option<(&str, usize)> {
        self.shared
            .iter()
            .find(|p| p.role == *role)
            .map(|p| (p.lbx.as_str(), p.entry))
    }

    pub fn realm(&self, realm: &str) -> Option<(&str, usize)> {
        self.shared(&Role::Realm(realm.to_string()))
    }

    pub fn folders(&self) -> BTreeMap<(String, usize), String> {
        let mut users: BTreeMap<(String, usize), BTreeSet<&str>> = BTreeMap::new();
        for row in self.spells.values() {
            for p in &row.pictures {
                let spells = users.entry((p.lbx.clone(), p.entry)).or_default();
                if !matches!(p.role, Role::Chaos(_)) {
                    spells.insert(row.folder.as_str());
                }
            }
        }
        for p in &self.shared {
            users.entry((p.lbx.clone(), p.entry)).or_default();
        }
        let shared: BTreeSet<_> = self.shared.iter().map(|p| (&p.lbx, p.entry)).collect();
        users
            .into_iter()
            .map(|(key, spells)| {
                let own = match (spells.len(), shared.contains(&(&key.0, key.1))) {
                    (1, false) => spells.into_iter().next().map(str::to_string),
                    _ => None,
                };
                (key, own.unwrap_or_else(|| SHARED.to_string()))
            })
            .collect()
    }
}

pub fn parse_spell_art(src: &str) -> Result<SpellArt, String> {
    ron::from_str(src).map_err(|e| format!("spell_art.ron: {e}"))
}

pub fn shipped() -> Result<SpellArt, String> {
    let art = parse_spell_art(include_str!("../tables/spell_art.ron"))?;
    let problems = validate_spell_art(&art);
    if problems.is_empty() {
        Ok(art)
    } else {
        Err(format!(
            "invalid spell_art.ron:\n  - {}",
            problems.join("\n  - ")
        ))
    }
}

pub fn validate_spell_art(art: &SpellArt) -> Vec<String> {
    let mut problems = Vec::new();
    for row in art.spells.values() {
        let id = &row.folder;
        let mut seen = BTreeSet::new();
        for p in &row.pictures {
            if !seen.insert(format!("{:?}", p.role)) {
                problems.push(format!("spell_art: \"{id}\" has {:?} twice", p.role));
            }
            if matches!(p.role, Role::Chaos(n) if !(1..=7).contains(&n)) {
                problems.push(format!("spell_art: \"{id}\" has {:?}", p.role));
            }
        }
        if row.pictures.is_empty() {
            problems.push(format!("spell_art: \"{id}\" has no picture"));
        }
    }
    let mut seen = BTreeSet::new();
    for p in &art.shared {
        if !seen.insert(format!("{:?}", p.role)) {
            problems.push(format!("spell_art: shared {:?} twice", p.role));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TestResult;

    fn picture(lbx: &str, entry: usize, role: Role) -> Picture {
        Picture {
            lbx: lbx.into(),
            entry,
            role,
        }
    }

    #[test]
    fn a_picture_of_one_spell_goes_to_its_folder_and_one_of_several_is_shared() -> TestResult {
        let art = parse_spell_art(
            r#"(
                shared: [(lbx: "specfx", entry: 49, role: Sparkle)],
                spells: {
                    1: (folder: "fire_bolt", pictures: [(lbx: "cmbtfx", entry: 0, role: Cast)]),
                    2: (folder: "petrify", pictures: [(lbx: "specfx", entry: 12, role: Cast)]),
                    3: (folder: "call_the_void", pictures: [(lbx: "specfx", entry: 12, role: Cast)]),
                },
            )"#,
        )?;
        let folders = art.folders();
        assert_eq!(folders[&("cmbtfx".into(), 0)], "fire_bolt");
        assert_eq!(folders[&("specfx".into(), 12)], SHARED);
        assert_eq!(folders[&("specfx".into(), 49)], SHARED);
        assert_eq!(art.picture(2, &Role::Cast), Some(("specfx", 12)));
        assert_eq!(art.shared(&Role::Sparkle), Some(("specfx", 49)));
        Ok(())
    }

    #[test]
    fn call_chaos_reads_the_pictures_it_borrows_from_the_folders_of_their_spells() -> TestResult {
        let art = parse_spell_art(
            r#"(
                spells: {
                    4: (folder: "warp_lightning", pictures: [(lbx: "cmbtfx", entry: 3, role: Cast)]),
                    5: (folder: "call_chaos", pictures: [
                        (lbx: "cmbtfx", entry: 3, role: Chaos(5)),
                        (lbx: "cmbtfx", entry: 3, role: Chaos(6)),
                    ]),
                },
            )"#,
        )?;
        assert_eq!(art.folders()[&("cmbtfx".into(), 3)], "warp_lightning");
        assert_eq!(art.picture(5, &Role::Chaos(6)), Some(("cmbtfx", 3)));
        Ok(())
    }

    #[test]
    fn a_picture_listed_as_shared_stays_shared_when_one_spell_uses_it() -> TestResult {
        let art = parse_spell_art(
            r#"(
                shared: [(lbx: "specfx", entry: 3, role: Realm("life"))],
                spells: {6: (folder: "chaos_channels", pictures: [(lbx: "specfx", entry: 3, role: Chaos(1))])},
            )"#,
        )?;
        assert_eq!(art.folders()[&("specfx".into(), 3)], SHARED);
        assert_eq!(art.realm("life"), Some(("specfx", 3)));
        Ok(())
    }

    #[test]
    fn the_committed_table_reads_and_has_a_picture_for_each_realm() -> TestResult {
        let art = shipped()?;
        for realm in ["nature", "sorcery", "chaos", "life", "death", "arcane"] {
            assert!(art.realm(realm).is_some(), "no picture for {realm}");
        }
        let folders = art.folders();
        for row in art.spells.values() {
            let id = &row.folder;
            for p in &row.pictures {
                let folder = &folders[&(p.lbx.clone(), p.entry)];
                let borrowed = matches!(p.role, Role::Chaos(_));
                assert!(
                    folder == id || folder == SHARED || borrowed,
                    "{id}: {folder}"
                );
            }
        }
        Ok(())
    }

    #[test]
    fn a_table_with_a_repeated_role_is_refused() -> TestResult {
        let art = SpellArt {
            shared: vec![],
            spells: BTreeMap::from([(
                1,
                SpellRow {
                    folder: "fire_bolt".into(),
                    pictures: vec![
                        picture("cmbtfx", 0, Role::Cast),
                        picture("cmbtfx", 1, Role::Cast),
                    ],
                },
            )]),
        };
        let problems = validate_spell_art(&art);
        assert_eq!(problems.len(), 1, "{problems:?}");
        Ok(())
    }
}
