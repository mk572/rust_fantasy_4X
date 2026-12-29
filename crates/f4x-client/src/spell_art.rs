//! The pictures of each spell by their use (`crates/f4x-client/content/spell_art.ron`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

pub use f4x_extract::spell_art::Role;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Picture {
    pub file: String,
    pub role: Role,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct SpellArt {
    #[serde(default)]
    pub shared: Vec<Picture>,
    #[serde(default)]
    pub spells: BTreeMap<u16, Vec<Picture>>,
    #[serde(default)]
    pub city: Vec<CitySpell>,
    #[serde(default)]
    pub glow: Vec<Glow>,
    #[serde(default)]
    pub curses: Vec<u16>,
    #[serde(default)]
    pub play: BTreeMap<u16, Play>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Play {
    pub motion: Option<Motion>,
    pub side: Option<Struck>,
    pub no_summon_flame: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Motion {
    Bolt(crate::spell_fx::Bolt),
    Lightning,
    Ground,
    Chaos,
    Big,
    Tint,
    Rise(Wall),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Wall {
    Stone,
    Fire,
    Darkness,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Struck {
    Enemies,
    Own,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Show {
    SummoningCircle(usize),
    Fortress(usize),
    Building {
        entry: usize,
        shape: u8,
    },
    /// The spell's own picture (`Role::City`), among the buildings.
    Picture {
        shape: u8,
    },
    Ground {
        frame: usize,
        #[serde(default)]
        flies: bool,
    },
    /// The spell's own picture of the ground (`Role::CityGround`).
    OwnGround,
    Sky {
        arcanus: usize,
        myrror: usize,
    },
    Wall(usize),
    OverReligious(usize),
    Row(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub struct CitySpell {
    pub spell: u16,
    pub show: Show,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Glow {
    pub spell: u16,
    pub realm: String,
}

fn source(p: &Picture) -> (&str, usize) {
    (p.file.as_str(), 0)
}

impl SpellArt {
    pub fn play(&self, spell: u16) -> Play {
        self.play.get(&spell).copied().unwrap_or_default()
    }

    pub fn chaos(&self, outcome: u8) -> Option<(&str, usize)> {
        self.spells
            .keys()
            .find_map(|&spell| self.picture(spell, &Role::Chaos(outcome)))
    }

    pub fn picture(&self, spell: u16, role: &Role) -> Option<(&str, usize)> {
        self.spells
            .get(&spell)?
            .iter()
            .find(|p| p.role == *role)
            .map(source)
    }

    pub fn shared(&self, role: &Role) -> Option<(&str, usize)> {
        self.shared.iter().find(|p| p.role == *role).map(source)
    }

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
                problems.push(format!("spell {id} has {:?} twice", p.role));
            }
        }
    }
    if problems.is_empty() {
        Ok(art)
    } else {
        Err(format!("spell_art.ron: {}", problems.join(", ")))
    }
}

pub fn load_spell_art(dirs: &[&Path]) -> Result<SpellArt, String> {
    let mut art = SpellArt::default();
    for (path, text) in f4x_extract::layer::read_needed(dirs, "spell_art.ron")? {
        let layer = parse_spell_art(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        for p in layer.shared {
            if !art.shared.contains(&p) {
                art.shared.push(p);
            }
        }
        f4x_extract::layer::upsert(&mut art.city, layer.city, |c| c.spell);
        f4x_extract::layer::upsert(&mut art.glow, layer.glow, |g| g.spell);
        art.play.extend(layer.play);
        for spell in layer.curses {
            if !art.curses.contains(&spell) {
                art.curses.push(spell);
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
    crate::limit::check("spell_art.ron", &art)?;
    Ok(art)
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::{TestDir, TestResult};

    #[test]
    fn a_mods_spell_replaces_its_picture_of_a_role_and_a_role_twice_is_reported() -> TestResult {
        assert!(parse_spell_art(
            r#"(spells: {1: [(file: "p", role: Cast), (file: "q", role: Cast)]})"#
        )
        .is_err());
        let game = Path::new(crate::test_app::CLIENT_CONTENT);
        let base = load_spell_art(&[game])?;
        let spell = *base.spells.keys().next().ok_or("no spell art")?;
        let own = TestDir::new("spell_art_mod");
        std::fs::write(
            own.join("spell_art.ron"),
            format!(
                r#"(shared: [(file: "s", role: Cast)], spells: {{{spell}: [(file: "p", role: Cast)]}})"#
            ),
        )?;
        let mixed = load_spell_art(&[own.as_ref(), game])?;
        assert_eq!(mixed.picture(spell, &Role::Cast), Some(("p", 0)));
        assert_eq!(mixed.spells.len(), base.spells.len());
        assert_eq!(mixed.shared.len(), base.shared.len() + 1);
        Ok(())
    }
}
