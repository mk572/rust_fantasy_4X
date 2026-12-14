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
    /// The pictures of each spell, by its number (`spells.ron`).
    #[serde(default)]
    pub spells: BTreeMap<u16, Vec<Picture>>,
    /// What spells on a city change in the city picture, in the order of precedence.
    #[serde(default)]
    pub city: Vec<CitySpell>,
    /// The glow round an enchanted unit: the realm of the first of these spells it has.
    #[serde(default)]
    pub glow: Vec<Glow>,
    /// The curses that animate over a unit, the one that shows first when it has several.
    #[serde(default)]
    pub curses: Vec<u16>,
    /// How a spell's cast plays in a battle, by the spell's number.
    #[serde(default)]
    pub play: BTreeMap<u16, Play>,
}

/// How a spell's cast plays in a battle.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Play {
    pub motion: Option<Motion>,
    /// The side all of whose units it strikes.
    pub side: Option<Struck>,
    /// A summoning that does not play the summon flame.
    pub no_summon_flame: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Motion {
    /// The picture flies in and bursts on the target.
    Bolt(crate::spell_fx::Bolt),
    /// A stroke of Call Lightning's picture down onto the square.
    Lightning,
    /// The picture plays slowly on the ground of the square.
    Ground,
    /// Each unit struck gets one of the outcomes of Call Chaos, by luck.
    Chaos,
    /// A big picture (60 by 54), centred on the square.
    Big,
    /// The screen is tinted in the realm's colour and back.
    Tint,
    /// A wall goes up where it will stand.
    Rise(Wall),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Wall {
    Stone,
    Fire,
    Darkness,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Struck {
    Enemies,
    Own,
}

/// What a spell changes in the city picture (entries of the original's `cityscap.lbx`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Show {
    /// The summoning circle, which stands in a footprint of two by three.
    SummoningCircle(usize),
    /// The wizard's fortress, in its fixed place.
    Fortress(usize),
    /// A building in a footprint of the shape (as a building's `shape` in `buildings.ron`).
    Building { entry: usize, shape: u8 },
    /// The ground of the city, which `flies` takes off the land behind it.
    Ground {
        frame: usize,
        #[serde(default)]
        flies: bool,
    },
    /// The sky behind the city, one picture for each plane.
    Sky { arcanus: usize, myrror: usize },
    /// A wall of magic along the front.
    Wall(usize),
    /// Drawn over the religious buildings.
    OverReligious(usize),
    /// Its small picture in the row along the bottom, this far from the left.
    Row(u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct CitySpell {
    pub spell: u16,
    pub show: Show,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Glow {
    pub spell: u16,
    /// The realm's name (`Realm`).
    pub realm: String,
}

/// A table's picture as the drawing functions take it: the file, and no entry of it.
fn source(p: &Picture) -> (&str, usize) {
    (p.file.as_str(), 0)
}

impl SpellArt {
    /// How a spell's cast plays.
    pub fn play(&self, spell: u16) -> Play {
        self.play.get(&spell).copied().unwrap_or_default()
    }

    /// The picture of an outcome of Call Chaos: of the first spell that has one.
    pub fn chaos(&self, outcome: u8) -> Option<(&str, usize)> {
        self.spells
            .keys()
            .find_map(|&spell| self.picture(spell, &Role::Chaos(outcome)))
    }

    /// A spell's picture for `role`.
    pub fn picture(&self, spell: u16, role: &Role) -> Option<(&str, usize)> {
        self.spells
            .get(&spell)?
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

/// Read `spell_art.ron` from every one of `dirs`: a picture a mod lists for a spell replaces that
/// spell's picture of the same role, the shared pictures a mod lists are added, and a `city` or
/// `glow` row replaces the spell's row.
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
