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

/// `rows` laid over `base`: a row with the number of one in `base` replaces it in place, a new one goes
/// last.
pub fn upsert<T, K: PartialEq>(base: &mut Vec<T>, rows: Vec<T>, id: impl Fn(&T) -> K) {
    for row in rows {
        match base.iter().position(|b| id(b) == id(&row)) {
            Some(at) => base[at] = row,
            None => base.push(row),
        }
    }
}

/// `rows` laid over `base` key by key.
pub fn overlay<K: Ord, V>(base: &mut BTreeMap<K, V>, rows: BTreeMap<K, V>) {
    base.extend(rows);
}

#[cfg(test)]
mod tests {
    use crate::testutil::{content_dir, TestResult};

    #[test]
    fn a_mods_rows_replace_rows_of_the_same_id_and_the_rest_stay() -> TestResult {
        let game = content_dir();
        let own = std::env::temp_dir().join(format!("f4x_client_layers_{}", std::process::id()));
        std::fs::create_dir_all(&own)?;
        let dirs = [own.as_path(), game.as_path()];
        // Sounds: one unit's sounds replaced, the others stay.
        let sounds = crate::sound::load_sound(&[game.as_path()])?;
        let (unit, was) = sounds.units.iter().next().ok_or("no unit sounds")?;
        let others = sounds.units.len();
        std::fs::write(
            own.join("sound.ron"),
            format!(
                r#"(units: {{{unit}: (move: "{}", melee: "mymod/blow"), 60000: (move: "mymod/step")}})"#,
                if was.r#move == "mymod/other" {
                    "mymod/step"
                } else {
                    "mymod/other"
                }
            ),
        )?;
        let mixed = crate::sound::load_sound(&dirs)?;
        assert_ne!(mixed.units[unit], *was);
        assert_eq!(mixed.units.len(), others + 1);
        assert_eq!(mixed.spells, sounds.spells);

        std::fs::remove_dir_all(&own)?;
        Ok(())
    }
}
