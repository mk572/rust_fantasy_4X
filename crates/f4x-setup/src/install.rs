use std::fs;
use std::path::{Path, PathBuf};

use f4x_extract::{art, mod_art, pack_build, paths, spell_art, unit_art, wizard_art};
use f4x_lang::text::Args;

use crate::say::Say;

pub const ASSETS: &str = "assets-local";
/// The staging folder replaces the old pictures only when all is done.
const STAGING: &str = ".assets-local.new";
const STAGING_MODS: &str = ".mods.new";
const PARTS: [&str; 4] = ["art", "screens", "index.tsv", "packs.tsv"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Read,
    Pack,
    Place,
}

impl Stage {
    pub fn key(self) -> &'static str {
        match self {
            Stage::Read => "setup.stage_read",
            Stage::Pack => "setup.stage_pack",
            Stage::Place => "setup.stage_place",
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum InstallError {
    Link { folder: PathBuf, target: PathBuf },
    Failed(String),
}

impl InstallError {
    pub fn explain(&self, say: &Say) -> String {
        match self {
            InstallError::Link { folder, target } => say.get(
                "setup.err_link",
                &Args::new()
                    .text("folder", folder.display().to_string())
                    .text("target", target.display().to_string()),
            ),
            InstallError::Failed(why) => {
                say.get("setup.err_failed", &Args::new().text("why", why.clone()))
            }
        }
    }
}

impl From<String> for InstallError {
    fn from(why: String) -> Self {
        InstallError::Failed(why)
    }
}

#[derive(Debug)]
pub struct Summary {
    pub pictures: usize,
    pub packs: usize,
    pub folder: PathBuf,
}

/// Refuses a link: the work would end up somewhere else.
pub fn checked_assets(data: &Path) -> Result<PathBuf, InstallError> {
    let assets = data.join(ASSETS);
    if fs::symlink_metadata(&assets).is_ok_and(|m| m.file_type().is_symlink()) {
        let target = fs::read_link(&assets).unwrap_or_default();
        return Err(InstallError::Link {
            folder: assets,
            target,
        });
    }
    Ok(assets)
}

/// `game` is the folder with the game's own files (`crates/...`).
/// Deletes the working folder once all is in place. What stays is no failure: the next run starts by
/// deleting it.
pub(crate) fn clear_up(staging: &Path) {
    match fs::remove_dir_all(staging) {
        Ok(()) | Err(_) => {}
    }
}

pub fn install_art(
    original: &Path,
    data: &Path,
    game: &Path,
    stage: &mut dyn FnMut(Stage),
) -> Result<Summary, InstallError> {
    let assets = checked_assets(data)?;
    paths::set_game_dir(game.to_path_buf());
    let units = unit_art::shipped()?;
    let spells = spell_art::shipped()?;
    let wizards = wizard_art::shipped()?;

    let staging = data.join(STAGING);
    if staging.exists() {
        fs::remove_dir_all(&staging).map_err(|e| format!("{}: {e}", staging.display()))?;
    }
    fs::create_dir_all(staging.join("art")).map_err(|e| format!("{}: {e}", staging.display()))?;

    stage(Stage::Read);
    art::extract_with(
        original,
        &staging.join("art"),
        &units,
        &spells,
        &wizards,
        true,
    )?;

    stage(Stage::Pack);
    let packed = pack_build::pack_tree(&staging, &game.join("crates/f4x-def/content"), false)?;

    paths::remove_file_if_there(&staging.join("art/manifest.tsv"))?;
    paths::remove_dir_if_there(&staging.join("art/fonts"))?;

    stage(Stage::Place);
    fs::create_dir_all(&assets).map_err(|e| format!("{}: {e}", assets.display()))?;
    for part in PARTS {
        let old = assets.join(part);
        if old.is_dir() {
            fs::remove_dir_all(&old).map_err(|e| format!("{}: {e}", old.display()))?;
        } else if old.exists() {
            fs::remove_file(&old).map_err(|e| format!("{}: {e}", old.display()))?;
        }
        let new = staging.join(part);
        if new.exists() {
            fs::rename(&new, &old).map_err(|e| format!("{}: {e}", old.display()))?;
        }
    }
    clear_up(&staging);
    Ok(Summary {
        pictures: packed.pictures,
        packs: packed.packs,
        folder: assets,
    })
}

/// What the mods bring, into a folder for each mod. That of an earlier run stays where the copies have none.
pub fn install_mod_art(
    copies: &mod_art::Copies,
    original: &Path,
    data: &Path,
) -> Result<usize, InstallError> {
    let mods = checked_assets(data)?.join("mods");
    let home = |of_mod: &str| mods.join(of_mod);
    let staging = data.join(STAGING_MODS);
    Ok(mod_art::import(copies, Some(original), &staging, &home)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_refuses_to_write_through_a_link() {
        let data = std::env::temp_dir().join(format!("f4x_setup_link_{}", std::process::id()));
        let _ = fs::remove_dir_all(&data);
        fs::create_dir_all(data.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(data.join("elsewhere"), data.join(ASSETS)).unwrap();
        let err = install_art(
            Path::new("/nowhere"),
            &data,
            Path::new("/nowhere"),
            &mut |_| {},
        )
        .unwrap_err();
        assert!(matches!(err, InstallError::Link { .. }), "{err:?}");
        let text = err.explain(&crate::say::test_say());
        assert!(text.contains("is a link to"), "{text}");
        assert!(text.contains("will not write through it"), "{text}");
        assert!(data.join("elsewhere").read_dir().unwrap().next().is_none());
    }
}
