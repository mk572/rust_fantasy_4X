//! The pictures of each spell by their use (`crates/f4x-client/content/spell_art.ron`). The rules do
//! not know pictures; `asset_check` checks the table against them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub use f4x_extract::spell_art::Role;
use serde::Deserialize;

/// One picture: its file under the asset root, without `_NN.png`, and what it is for.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Picture {
    pub file: String,
    pub role: Role,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct SpellArt {
    /// Pictures that belong to no one spell.
    #[serde(default)]
    pub shared: Vec<Picture>,
    /// The pictures of each spell, by its id.
    #[serde(default)]
    pub spells: BTreeMap<String, Vec<Picture>>,
}

/// A table's picture as the drawing functions take it: the file, and no entry of it.
fn source(p: &Picture) -> (&str, usize) {
    (p.file.as_str(), 0)
}

impl SpellArt {
    /// A spell's picture for `role`.
    pub fn picture(&self, spell: &str, role: &Role) -> Option<(&str, usize)> {
        self.spells
            .get(spell)?
            .iter()
            .find(|p| p.role == *role)
            .map(source)
    }

    /// The shared picture for `role`.
    pub fn shared(&self, role: &Role) -> Option<(&str, usize)> {
        self.shared.iter().find(|p| p.role == *role).map(source)
    }

    /// The picture a realm's spells play when they have none of their own.
    pub fn realm(&self, realm: &str) -> Option<(&str, usize)> {
        self.shared(&Role::Realm(realm.to_string()))
    }
}

pub fn parse_spell_art(src: &str) -> Result<SpellArt, String> {
    let art: SpellArt = ron::from_str(src).map_err(|e| format!("spell_art.ron: {e}"))?;
    let mut problems = Vec::new();
    for (id, pictures) in &art.spells {
        let mut seen = BTreeSet::new();
        for p in pictures {
            if !seen.insert(format!("{:?}", p.role)) {
                problems.push(format!("\"{id}\" has {:?} twice", p.role));
            }
        }
    }
    if problems.is_empty() {
        Ok(art)
    } else {
        Err(format!("spell_art.ron: {}", problems.join(", ")))
    }
}

/// Read `spell_art.ron` from every one of `dirs`: a picture a mod lists for a spell replaces that
/// spell's picture of the same role, the shared pictures a mod lists are added.
pub fn load_spell_art(dirs: &[&Path]) -> Result<SpellArt, String> {
    let mut art = SpellArt::default();
    for (path, text) in f4x_extract::layer::read_needed(dirs, "spell_art.ron")? {
        let layer = parse_spell_art(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        for p in layer.shared {
            if !art.shared.contains(&p) {
                art.shared.push(p);
            }
        }
        for (id, pictures) in layer.spells {
            let row = art.spells.entry(id).or_default();
            for p in pictures {
                match row.iter_mut().find(|old| old.role == p.role) {
                    Some(old) => *old = p,
                    None => row.push(p),
                }
            }
        }
    }
    Ok(art)
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::{TestDir, TestResult};

    #[test]
    fn a_mods_spell_replaces_its_picture_of_a_role_and_a_role_twice_is_reported() -> TestResult {
        assert!(parse_spell_art(
            r#"(spells: {"a": [(file: "p", role: Cast), (file: "q", role: Cast)]})"#
        )
        .is_err());
        let game = Path::new(crate::test_app::CLIENT_CONTENT);
        let base = load_spell_art(&[game])?;
        let spell = base.spells.keys().next().ok_or("no spell art")?.clone();
        let own = TestDir::new("spell_art_mod");
        std::fs::write(
            own.join("spell_art.ron"),
            format!(
                r#"(shared: [(file: "s", role: Cast)], spells: {{"{spell}": [(file: "p", role: Cast)]}})"#
            ),
        )?;
        let mixed = load_spell_art(&[own.as_ref(), game])?;
        assert_eq!(mixed.picture(&spell, &Role::Cast), Some(("p", 0)));
        assert_eq!(mixed.spells.len(), base.spells.len());
        assert_eq!(mixed.shared.len(), base.shared.len() + 1);
        Ok(())
    }
}
