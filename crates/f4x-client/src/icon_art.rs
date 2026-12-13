//! The small pictures of game elements (`crates/f4x-client/content/icon_art.ron`): the picture of
//! each prefab item, of each line of the battle information window and of each ability. The rules do not know
//! pictures; `asset_check` checks the table against them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;

/// The picture of one prefab item.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct ItemArt {
    pub id: String,
    /// The file of its picture under the asset root, without `_NN.png`.
    pub picture: String,
}

/// The table.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct IconArt {
    /// In the order of the rules' items, so an item's number finds its row.
    pub items: Vec<ItemArt>,
    /// The file of a line's picture by the key of the line's name.
    pub battle_info: BTreeMap<String, String>,
    /// The files of the pictures of item types by their number, which a made item carries.
    #[serde(default)]
    pub item_pictures: BTreeMap<u16, String>,
    /// The picture of an ability by its id: the file under the asset root, and the position in it.
    #[serde(default)]
    pub abilities: BTreeMap<String, (String, usize)>,
    /// The picture of a line of a unit's list that is no ability or spell, or of an empty item
    /// slot, by the line's key: the file and the position in it.
    #[serde(default)]
    pub lines: BTreeMap<String, (String, usize)>,
    /// The picture of a building by its id: the file under the asset root; its frames animate.
    #[serde(default)]
    pub buildings: BTreeMap<String, String>,
}

impl IconArt {
    /// The picture of the prefab item with this number, if the table has it.
    pub fn item(&self, num: u16) -> Option<&str> {
        self.items.get(usize::from(num)).map(|i| i.picture.as_str())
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

    /// The file and position of an ability's picture.
    pub fn ability(&self, id: &str) -> Option<(&str, usize)> {
        self.abilities
            .get(id)
            .map(|(file, at)| (file.as_str(), *at))
    }
}

pub fn parse_icon_art(src: &str) -> Result<IconArt, String> {
    let art: IconArt = ron::from_str(src).map_err(|e| format!("icon_art.ron: {e}"))?;
    let mut seen = BTreeSet::new();
    let twice: Vec<_> = art
        .items
        .iter()
        .filter(|i| !seen.insert(&i.id))
        .map(|i| format!("item \"{}\" twice", i.id))
        .collect();
    if twice.is_empty() {
        Ok(art)
    } else {
        Err(format!("icon_art.ron: {}", twice.join(", ")))
    }
}

/// Read `icon_art.ron` from every one of `dirs`: an item row replaces the row of the same id or is
/// added last (an item's number is its place, so a mod lists its items in the order of its rows),
/// and a `battle_info` line or an ability's picture replaces the one of the same key.
pub fn load_icon_art(dirs: &[&Path]) -> Result<IconArt, String> {
    let mut all = IconArt::default();
    for (path, text) in f4x_extract::layer::read_needed(dirs, "icon_art.ron")? {
        let layer = parse_icon_art(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        f4x_extract::layer::upsert(&mut all.items, layer.items, |i| &i.id);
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
        let ok = "(items: [(id: \"a\", picture: \"p\")], battle_info: {\"k\": \"q\"})";
        let art = parse_icon_art(ok).expect("parses");
        assert_eq!(art.item(0), Some("p"));
        assert_eq!(art.item(1), None);
        assert_eq!(art.battle_info("k"), Some("q"));
        let twice =
            "(items: [(id: \"a\", picture: \"p\"), (id: \"a\", picture: \"q\")], battle_info: {})";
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
        let first = &base.items[0].id;
        let own = TestDir::new("icon_art_mod");
        std::fs::write(
            own.join("icon_art.ron"),
            format!(
                r#"(items: [(id: "{first}", picture: "p"), (id: "a_new_item", picture: "q")], battle_info: {{"a_new_line": "r"}})"#
            ),
        )?;
        let mixed = load_icon_art(&[own.as_ref(), game])?;
        assert_eq!(mixed.items.len(), base.items.len() + 1);
        assert_eq!(mixed.item(0), Some("p"));
        assert_eq!(mixed.items[base.items.len()].id, "a_new_item");
        assert_eq!(mixed.battle_info("a_new_line"), Some("r"));
        assert_eq!(mixed.battle_info.len(), base.battle_info.len() + 1);
        Ok(())
    }
}
