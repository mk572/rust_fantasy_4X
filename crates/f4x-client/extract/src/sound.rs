//! Which of the original's sounds each spell and unit plays (`crates/f4x-client/content/sound.ron`).
//!
//! The numbers are entries of the original's sound files, which the client plays from
//! `assets-local/audio` when they are there (`docs/sound.md`). The file is optional.
use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

/// A unit's two sounds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct UnitSound {
    /// A `SOUNDFX` entry played for each square it walks in a battle; 0 is silent and 13 is
    /// `NEWSOUND` entry 0.
    pub r#move: u8,
    /// A `CMBTSND` entry played when it strikes in melee; 8 is silent.
    pub melee: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct SoundTable {
    /// The cast sound of a spell, by its number: positive is a `SOUNDFX` entry, negative a `NEWSOUND`
    /// entry.
    #[serde(default)]
    pub spells: BTreeMap<u16, i16>,
    #[serde(default)]
    pub units: BTreeMap<u16, UnitSound>,
    /// The `MUSIC` entry of a global enchantment's scene, by the spell's number.
    #[serde(default)]
    pub global_music: BTreeMap<u16, u8>,
}

pub fn parse_sound(src: &str) -> Result<SoundTable, String> {
    ron::from_str(src).map_err(|e| format!("sound.ron: {e}"))
}

/// Read `sound.ron` from every one of `dirs`, entry by entry (a mod's sound for a spell or unit
/// replaces the game's); content without the file is silent. The numbers are checked against the rules
/// by the client (`asset_check`).
pub fn load_sound(dirs: &[&Path]) -> Result<SoundTable, String> {
    let mut all = SoundTable::default();
    for (path, text) in crate::layer::read(dirs, "sound.ron")? {
        let layer = parse_sound(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        all.spells.extend(layer.spells);
        all.units.extend(layer.units);
        all.global_music.extend(layer.global_music);
    }
    Ok(all)
}

/// Problems the table has by itself: a sound number out of range. Whether the ids name real spells and
/// units is checked by the client (`asset_check`).
pub fn validate_sound(table: &SoundTable) -> Vec<String> {
    table
        .units
        .iter()
        .filter(|(_, s)| s.r#move > 13 || s.melee > 8)
        .map(|(id, s)| format!("sound: unit {id} has {s:?}"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::TestResult;

    #[test]
    fn the_table_reads_and_a_sound_out_of_range_is_reported() -> TestResult {
        let table = parse_sound(
            r#"(spells: {93: 93, 5: -20}, units: {0: (move: 6, melee: 6)}, global_music: {7: 25})"#,
        )?;
        assert_eq!(table.spells[&5], -20);
        assert_eq!(
            table.units[&0],
            UnitSound {
                r#move: 6,
                melee: 6
            }
        );
        assert!(validate_sound(&table).is_empty());
        let bad = parse_sound(r#"(units: {0: (move: 20, melee: 6)})"#)?;
        assert_eq!(validate_sound(&bad).len(), 1);
        Ok(())
    }

    #[test]
    fn the_shipped_table_reads() -> TestResult {
        let table = load_sound(&[&crate::testutil::content_dir()])?;
        assert!(validate_sound(&table).is_empty());
        assert_eq!(table.spells[&96 /* fireball */], 93);
        assert_eq!(table.global_music[&80 /* time_stop */], 25);
        Ok(())
    }
}
