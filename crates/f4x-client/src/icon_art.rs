//! The small pictures of game elements (`crates/f4x-client/content/icon_art.ron`): the picture of
//! each prefab item, of each line of the battle information window and of each ability.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct ItemArt {
    pub num: u16,
    pub picture: String,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct IconArt {
    pub items: Vec<ItemArt>,
    pub battle_info: BTreeMap<String, String>,
    #[serde(default)]
    pub battle_lines: Vec<InfoLine>,
    /// The picture of a line of a hero's sheet, by the number of its help entry.
    #[serde(default)]
    pub notes: BTreeMap<u16, String>,
    #[serde(default)]
    pub item_pictures: BTreeMap<u16, String>,
    #[serde(default)]
    pub abilities: BTreeMap<u16, (String, usize)>,
    #[serde(default)]
    pub lines: BTreeMap<String, (String, usize)>,
    #[serde(default)]
    pub buildings: BTreeMap<u16, String>,
    #[serde(default)]
    pub waterfront: Vec<u16>,
    #[serde(default)]
    pub walls: BTreeMap<u16, (String, usize)>,
    #[serde(default)]
    pub missiles: Vec<Missile>,
    #[serde(default)]
    pub minerals: BTreeMap<u16, (String, usize)>,
    #[serde(default)]
    pub sites: BTreeMap<u16, Site>,
}

/// What a line of the battle information window tells of.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
pub enum InfoOf {
    /// A global enchantment in force, a reform its wizard knows, or an enchantment of the city.
    Spell(u16),
    Retort(u16),
    /// A retort that is named with the realm of most of the wizard's books.
    RetortOfRealm(u16),
    Building(u16),
}

/// Where a line stands, and when.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
pub enum InfoWhere {
    /// Under each wizard that has it.
    #[default]
    Side,
    /// Under a wizard whose army is attacked.
    Defender,
    /// Under a wizard whose city is attacked.
    CityDefender,
    /// Under a wizard that attacks a city of its home race or of a race it has a city of.
    Liberator,
    /// Above, for both sides, whichever wizard has it, with how many do.
    Both,
    /// Above, for both sides, where the city has it.
    City,
}

/// A line of the battle information window beside those the game itself knows.
#[derive(Debug, Clone, Deserialize, Serialize, PartialEq, Eq)]
pub struct InfoLine {
    pub of: InfoOf,
    #[serde(default)]
    pub at: InfoWhere,
    #[serde(default)]
    pub picture: Option<String>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
pub struct Missile {
    pub ability: u16,
    pub set: usize,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
pub struct Site {
    pub picture: usize,
    #[serde(default)]
    pub slides: bool,
}

impl IconArt {
    pub fn item(&self, num: u16) -> Option<&str> {
        self.items
            .iter()
            .find(|i| i.num == num)
            .map(|i| i.picture.as_str())
    }

    pub fn item_picture(&self, num: u16) -> Option<&str> {
        self.item_pictures.get(&num).map(String::as_str)
    }

    pub fn battle_info(&self, key: &str) -> Option<&str> {
        self.battle_info.get(key).map(String::as_str)
    }

    pub fn line(&self, key: &str) -> Option<(&str, usize)> {
        self.lines.get(key).map(|(file, at)| (file.as_str(), *at))
    }

    pub fn mineral(&self, num: u16) -> Option<(&str, usize)> {
        self.minerals
            .get(&num)
            .map(|(file, at)| (file.as_str(), *at))
    }

    pub fn ability(&self, num: u16) -> Option<(&str, usize)> {
        self.abilities
            .get(&num)
            .map(|(file, at)| (file.as_str(), *at))
    }
}

pub fn parse_icon_art(src: &str) -> Result<IconArt, String> {
    let art: IconArt = ron::from_str(src).map_err(|e| format!("icon_art.ron: {e}"))?;
    let mut seen = BTreeSet::new();
    let twice: Vec<_> = art
        .items
        .iter()
        .filter(|i| !seen.insert(i.num))
        .map(|i| format!("item {} twice", i.num))
        .collect();
    if twice.is_empty() {
        Ok(art)
    } else {
        Err(format!("icon_art.ron: {}", twice.join(", ")))
    }
}

pub fn load_icon_art(dirs: &[&Path]) -> Result<IconArt, String> {
    let mut all = IconArt::default();
    for (path, text) in f4x_extract::layer::read_needed(dirs, "icon_art.ron")? {
        let layer = parse_icon_art(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        f4x_extract::layer::upsert(&mut all.items, layer.items, |i| i.num);
        f4x_extract::layer::upsert(&mut all.missiles, layer.missiles, |m| m.ability);
        all.walls.extend(layer.walls);
        all.sites.extend(layer.sites);
        all.minerals.extend(layer.minerals);
        for b in layer.waterfront {
            if !all.waterfront.contains(&b) {
                all.waterfront.push(b);
            }
        }
        for line in layer.battle_lines {
            all.battle_lines.retain(|l| l.of != line.of);
            all.battle_lines.push(line);
        }
        all.notes.extend(layer.notes);
        all.battle_info.extend(layer.battle_info);
        all.abilities.extend(layer.abilities);
        all.lines.extend(layer.lines);
        all.item_pictures.extend(layer.item_pictures);
        all.buildings.extend(layer.buildings);
    }
    crate::limit::check("icon_art.ron", &all)?;
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_reads_and_an_item_twice_is_reported() {
        let ok = "(items: [(num: 0, picture: \"p\")], battle_info: {\"k\": \"q\"})";
        let art = parse_icon_art(ok).expect("parses");
        assert_eq!(art.item(0), Some("p"));
        assert_eq!(art.item(1), None);
        assert_eq!(art.battle_info("k"), Some("q"));
        let twice =
            "(items: [(num: 0, picture: \"p\"), (num: 0, picture: \"q\")], battle_info: {})";
        assert!(parse_icon_art(twice).is_err());
    }
}

#[cfg(test)]
mod layer_tests {
    use super::*;
    use f4x_def::testdir::{TestDir, TestResult};

    #[test]
    fn a_mod_replaces_an_item_picture_and_adds_one_after_the_rest() -> TestResult {
        let game = Path::new(crate::test_app::CLIENT_CONTENT);
        let base = load_icon_art(&[game])?;
        let first = base.items[0].num;
        let own = TestDir::new("icon_art_mod");
        std::fs::write(
            own.join("icon_art.ron"),
            format!(
                r#"(items: [(num: {first}, picture: "p"), (num: 60000, picture: "q")], battle_info: {{"a_new_line": "r"}})"#
            ),
        )?;
        let mixed = load_icon_art(&[own.as_ref(), game])?;
        assert_eq!(mixed.items.len(), base.items.len() + 1);
        assert_eq!(mixed.item(first), Some("p"));
        assert_eq!(mixed.items[base.items.len()].num, 60000);
        assert_eq!(mixed.battle_info("a_new_line"), Some("r"));
        assert_eq!(mixed.battle_info.len(), base.battle_info.len() + 1);
        Ok(())
    }
}
