//! The small pictures of game elements (`crates/f4x-client/content/icon_art.ron`): the picture of
//! each prefab item, of each line of the battle information window and of each ability. The rules do not know
//! pictures; `asset_check` checks the table against them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;

/// The picture of one prefab item.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct ItemArt {
    /// The item's number (`items.ron`).
    pub num: u16,
    /// The file of its picture under the asset root, without `_NN.png`.
    pub picture: String,
}

/// The table.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct IconArt {
    pub items: Vec<ItemArt>,
    /// The file of a line's picture by the key of the line's name.
    pub battle_info: BTreeMap<String, String>,
    /// The files of the pictures of item types by their number, which a made item carries.
    #[serde(default)]
    pub item_pictures: BTreeMap<u16, String>,
    /// The picture of an ability by its number: the file under the asset root, and the position in it.
    #[serde(default)]
    pub abilities: BTreeMap<u16, (String, usize)>,
    /// The picture of a line of a unit's list that is no ability or spell, or of an empty item
    /// slot, by the line's key: the file and the position in it.
    #[serde(default)]
    pub lines: BTreeMap<String, (String, usize)>,
    /// The picture of a building by its number: the file under the asset root; its frames animate.
    #[serde(default)]
    pub buildings: BTreeMap<u16, String>,
    /// The abilities a unit's list shows, in the order it shows them (a mod's come after).
    #[serde(default)]
    pub sheet_abilities: Vec<u16>,
    /// The buildings that stand by the water in the city picture, the lowest first.
    #[serde(default)]
    pub waterfront: Vec<u16>,
    /// The buildings drawn as walls in front of the city picture: the entry of `cityscap.lbx`.
    #[serde(default)]
    pub walls: BTreeMap<u16, usize>,
    /// The missile a ranged ability throws; the first row whose ability a unit has counts.
    #[serde(default)]
    pub missiles: Vec<Missile>,
    /// The picture of a mineral on the map, by the feature's number (`features.ron`): the file
    /// and position, as for an ability.
    #[serde(default)]
    pub minerals: BTreeMap<u16, (String, usize)>,
    /// The boxes about a site, by the feature's number (`features.ron`).
    #[serde(default)]
    pub sites: BTreeMap<u16, Site>,
}

/// The missile set (eight pictures of `cmbmagic.lbx`) of a ranged ability.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
pub struct Missile {
    pub ability: u16,
    pub set: usize,
}

/// A site's box.
#[derive(Debug, Clone, Copy, Deserialize, PartialEq, Eq)]
pub struct Site {
    /// The entry of `reload.lbx`.
    pub picture: usize,
    /// Whether the picture's colours slide.
    #[serde(default)]
    pub slides: bool,
}

impl IconArt {
    /// The picture of the prefab item with this number, if the table has it.
    pub fn item(&self, num: u16) -> Option<&str> {
        self.items
            .iter()
            .find(|i| i.num == num)
            .map(|i| i.picture.as_str())
    }

    /// The picture of an item type's number.
    pub fn item_picture(&self, num: u16) -> Option<&str> {
        self.item_pictures.get(&num).map(String::as_str)
    }

    /// The picture of a line of the battle information window.
    pub fn battle_info(&self, key: &str) -> Option<&str> {
        self.battle_info.get(key).map(String::as_str)
    }

    /// The file and position of a list line's picture.
    pub fn line(&self, key: &str) -> Option<(&str, usize)> {
        self.lines.get(key).map(|(file, at)| (file.as_str(), *at))
    }

    /// The file and position of a mineral's map picture.
    pub fn mineral(&self, num: u16) -> Option<(&str, usize)> {
        self.minerals
            .get(&num)
            .map(|(file, at)| (file.as_str(), *at))
    }

    /// The file and position of an ability's picture.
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

/// Read `icon_art.ron` from every one of `dirs`: an item row replaces the row of the same number or is
/// added last, a missile row the row of the same ability, and any other entry the one of the same
/// key. A mod's `waterfront` buildings stand above the ones below.
pub fn load_icon_art(dirs: &[&Path]) -> Result<IconArt, String> {
    let mut all = IconArt::default();
    for (path, text) in f4x_extract::layer::read_needed(dirs, "icon_art.ron")? {
        let layer = parse_icon_art(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        f4x_extract::layer::upsert(&mut all.items, layer.items, |i| i.num);
        f4x_extract::layer::upsert(&mut all.missiles, layer.missiles, |m| m.ability);
        all.walls.extend(layer.walls);
        all.sites.extend(layer.sites);
        all.minerals.extend(layer.minerals);
        for a in layer.sheet_abilities {
            if !all.sheet_abilities.contains(&a) {
                all.sheet_abilities.push(a);
            }
        }
        for b in layer.waterfront {
            if !all.waterfront.contains(&b) {
                all.waterfront.push(b);
            }
        }
        all.battle_info.extend(layer.battle_info);
        all.abilities.extend(layer.abilities);
        all.lines.extend(layer.lines);
        all.item_pictures.extend(layer.item_pictures);
        all.buildings.extend(layer.buildings);
    }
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
