//! The small pictures of game elements (`crates/f4x-client/content/icon_art.ron`): the picture of
//! each prefab item and of each line of the battle information window. The rules do not know
//! pictures; `asset_check` checks the table against them.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde::Deserialize;

/// The picture of one prefab item.
#[derive(Debug, Clone, Deserialize, PartialEq, Eq)]
pub struct ItemArt {
    pub id: String,
    /// An entry of the original's `ITEMS.LBX`.
    pub icon: u16,
}

/// The table.
#[derive(Debug, Clone, Default, Deserialize, PartialEq, Eq)]
pub struct IconArt {
    /// In the order of the rules' items, so an item's number finds its row.
    pub items: Vec<ItemArt>,
    /// An entry of `COMPIX.LBX` by the key of the line's name.
    pub battle_info: BTreeMap<String, usize>,
}

impl IconArt {
    /// The picture of the prefab item with this number, if the table has it.
    pub fn item(&self, num: u16) -> Option<u16> {
        self.items.get(usize::from(num)).map(|i| i.icon)
    }

    /// The `COMPIX.LBX` entry of a line of the battle information window.
    pub fn battle_info(&self, key: &str) -> Option<usize> {
        self.battle_info.get(key).copied()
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
/// and a `battle_info` line replaces the line of the same key.
pub fn load_icon_art(dirs: &[&Path]) -> Result<IconArt, String> {
    let mut all = IconArt::default();
    for (path, text) in f4x_extract::layer::read_needed(dirs, "icon_art.ron")? {
        let layer = parse_icon_art(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        f4x_extract::layer::upsert(&mut all.items, layer.items, |i| &i.id);
        all.battle_info.extend(layer.battle_info);
    }
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_reads_and_an_item_twice_is_reported() {
        let ok = "(items: [(id: \"a\", icon: 3)], battle_info: {\"k\": 44})";
        let art = parse_icon_art(ok).expect("parses");
        assert_eq!(art.item(0), Some(3));
        assert_eq!(art.item(1), None);
        assert_eq!(art.battle_info("k"), Some(44));
        let twice = "(items: [(id: \"a\", icon: 3), (id: \"a\", icon: 4)], battle_info: {})";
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
                r#"(items: [(id: "{first}", icon: 5), (id: "a_new_item", icon: 6)], battle_info: {{"a_new_line": 7}})"#
            ),
        )?;
        let mixed = load_icon_art(&[own.as_ref(), game])?;
        assert_eq!(mixed.items.len(), base.items.len() + 1);
        assert_eq!(mixed.item(0), Some(5));
        assert_eq!(mixed.items[base.items.len()].id, "a_new_item");
        assert_eq!(mixed.battle_info("a_new_line"), Some(7));
        assert_eq!(mixed.battle_info.len(), base.battle_info.len() + 1);
        Ok(())
    }
}
