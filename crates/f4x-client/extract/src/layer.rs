//! The client's data files over several folders: the game's, then each mod's `client/` folder
//! (`docs/modding.md` "Client data"). A mod's file lists the rows it adds or replaces; a row it does
//! not name stays as the layer below has it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The text of `file` in each of `dirs` (the winner first) that has it, the lowest layer first.
pub fn read(dirs: &[&Path], file: &str) -> Result<Vec<(PathBuf, String)>, String> {
    let mut out = Vec::new();
    for dir in dirs.iter().rev() {
        let path = dir.join(file);
        if !path.exists() {
            continue;
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        out.push((path, text));
    }
    Ok(out)
}

/// Like [`read`], and a file no layer has is an error.
pub fn read_needed(dirs: &[&Path], file: &str) -> Result<Vec<(PathBuf, String)>, String> {
    let all = read(dirs, file)?;
    if all.is_empty() {
        Err(format!("{file}: not found"))
    } else {
        Ok(all)
    }
}

/// `rows` laid over `base`: a row with the id of one in `base` replaces it in place, a new one goes
/// last.
pub fn upsert<T>(base: &mut Vec<T>, rows: Vec<T>, id: impl Fn(&T) -> &str) {
    for row in rows {
        match base.iter().position(|b| id(b) == id(&row)) {
            Some(at) => base[at] = row,
            None => base.push(row),
        }
    }
}

/// `rows` laid over `base` key by key.
pub fn overlay<V>(base: &mut BTreeMap<String, V>, rows: BTreeMap<String, V>) {
    base.extend(rows);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testutil::{content_dir, TestResult};

    #[test]
    fn a_mods_rows_replace_rows_of_the_same_id_and_the_rest_stay() -> TestResult {
        let game = content_dir();
        let own = std::env::temp_dir().join(format!("f4x_client_layers_{}", std::process::id()));
        std::fs::create_dir_all(&own)?;
        let dirs = [own.as_path(), game.as_path()];
        let base = crate::unit_art::load_unit_art(&[game.as_path()])?;
        let first = &base[0];

        // Units: the first is given another portrait, a new one is added.
        std::fs::write(
            own.join("unit_art.ron"),
            format!(
                r#"[(id: "{}", art: None, portrait: Some(3)), (id: "a_new_unit", art: Some(("units2", 1)), portrait: None)]"#,
                first.id
            ),
        )?;
        let units = crate::unit_art::load_unit_art(&dirs)?;
        assert_eq!(units.len(), base.len() + 1);
        assert_eq!(units[0].portrait, Some(3));
        assert_eq!(units[0].art, None);
        assert_eq!(units[1..base.len()], base[1..], "the others stay in place");
        assert_eq!(units[base.len()].id, "a_new_unit");

        // Sounds: one unit's sounds replaced, the others stay.
        let sounds = crate::sound::load_sound(&[game.as_path()])?;
        let (unit, was) = sounds.units.iter().next().ok_or("no unit sounds")?;
        let others = sounds.units.len();
        std::fs::write(
            own.join("sound.ron"),
            format!(
                r#"(units: {{"{unit}": (move: {}, melee: 1), "a_new_unit": (move: 1, melee: 1)}})"#,
                u8::from(was.r#move == 0)
            ),
        )?;
        let mixed = crate::sound::load_sound(&dirs)?;
        assert_ne!(mixed.units[unit], *was);
        assert_eq!(mixed.units.len(), others + 1);
        assert_eq!(mixed.spells, sounds.spells);

        // Spells: a spell's pictures replaced whole, a shared picture added.
        let art = crate::spell_art::load_spell_art(&[game.as_path()])?;
        let spell = art.spells.keys().next().ok_or("no spell art")?.clone();
        std::fs::write(
            own.join("spell_art.ron"),
            format!(
                r#"(shared: [(lbx: "specfx", entry: 99, role: Cast)], spells: {{"{spell}": [(lbx: "specfx", entry: 98, role: Cast)]}})"#
            ),
        )?;
        let mixed = crate::spell_art::load_spell_art(&dirs)?;
        assert_eq!(mixed.spells[&spell].len(), 1);
        assert_eq!(mixed.spells.len(), art.spells.len());
        assert_eq!(mixed.shared.len(), art.shared.len() + 1);

        std::fs::remove_dir_all(&own)?;
        Ok(())
    }
}
