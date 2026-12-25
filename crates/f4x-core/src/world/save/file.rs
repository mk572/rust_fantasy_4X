//! A world in a file: crash-safe write, checksum on read.

use std::fmt;
use std::path::Path;

use crate::world::save::{ContentCheck, Integrity, LoadError, Snapshot};
use crate::world::World;
use f4x_def::content::Content;

#[derive(Debug)]
pub enum SaveError {
    Io(String),
    Load(LoadError),
}

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SaveError::Io(m) => write!(f, "save file problem: {m}"),
            SaveError::Load(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for SaveError {}

pub fn save_game(path: &Path, world: &World) -> Result<(), SaveError> {
    let text = world.snapshot().to_text().map_err(SaveError::Load)?;
    write_text(path, &text)
}

pub fn write_text(path: &Path, text: &str) -> Result<(), SaveError> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)
            .map_err(|e| SaveError::Io(format!("{}: {e}", dir.display())))?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp);
    std::fs::write(&tmp, text).map_err(|e| SaveError::Io(format!("{}: {e}", tmp.display())))?;
    std::fs::rename(&tmp, path).map_err(|e| SaveError::Io(format!("{}: {e}", path.display())))
}

pub fn read_text(path: &Path) -> Result<String, SaveError> {
    std::fs::read_to_string(path).map_err(|e| SaveError::Io(format!("{}: {e}", path.display())))
}

pub fn with_content_fallback<T>(
    content: &Content,
    read: impl FnOnce() -> Result<T, LoadError>,
) -> Result<T, SaveError> {
    match content.settings.default_game() {
        Some(f) if !f4x_def::settings::has_fallback() => f4x_def::settings::with_fallback(f, read),
        _ => read(),
    }
    .map_err(SaveError::Load)
}

pub fn load_game(
    path: &Path,
    content: impl Into<std::sync::Arc<Content>>,
) -> Result<(World, Integrity), SaveError> {
    let text = read_text(path)?;
    let content = content.into();
    let world = with_content_fallback(&content, || {
        Snapshot::from_text(&text)?
            .restore_with(content.clone(), ContentCheck::Strict)
            .map(|(world, _)| world)
    })?;
    Ok((world, Snapshot::integrity(&text)))
}
