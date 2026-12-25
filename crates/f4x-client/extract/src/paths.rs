//! Where the game finds its files (`docs/installer-design.md` 3.5).

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const MARKER: &str = "crates/f4x-def/content";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roots {
    pub game: PathBuf,
    pub data: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Mac,
    Windows,
    Linux,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

pub struct Inputs<'a> {
    pub os: Os,
    pub cwd: &'a Path,
    pub exe: &'a Path,
    pub env: &'a dyn Fn(&str) -> Option<String>,
    pub data_override: Option<&'a Path>,
}

pub fn user_data_dir(os: Os, env: &dyn Fn(&str) -> Option<String>) -> Option<PathBuf> {
    let var = |name: &str| env(name).filter(|v| !v.is_empty());
    match os {
        Os::Mac => Some(PathBuf::from(var("HOME")?).join("Library/Application Support/Fantasy4X")),
        Os::Windows => Some(PathBuf::from(var("APPDATA")?).join("Fantasy4X")),
        Os::Linux => match var("XDG_DATA_HOME") {
            Some(x) => Some(PathBuf::from(x).join("fantasy4x")),
            None => Some(PathBuf::from(var("HOME")?).join(".local/share/fantasy4x")),
        },
    }
}

fn game_candidates(os: Os, exe: &Path) -> Vec<PathBuf> {
    let Some(dir) = exe.parent() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    if os == Os::Mac {
        found.push(dir.join("../Resources"));
    }
    found.push(dir.to_path_buf());
    found.push(dir.join("../share/fantasy4x"));
    found
}

pub fn locate(inputs: &Inputs) -> Result<Roots, String> {
    let has_game = |dir: &Path| dir.join(MARKER).is_dir();
    if has_game(inputs.cwd) {
        let data = inputs
            .data_override
            .map_or_else(|| inputs.cwd.to_path_buf(), Path::to_path_buf);
        return Ok(Roots {
            game: inputs.cwd.to_path_buf(),
            data,
        });
    }
    let game = game_candidates(inputs.os, inputs.exe)
        .into_iter()
        .find(|d| has_game(d))
        .ok_or_else(|| {
            format!(
                "the game's own files ({MARKER}) are not beside the program ({}) or in the current folder",
                inputs.exe.display()
            )
        })?;
    let data = match inputs.data_override {
        Some(d) => d.to_path_buf(),
        None => user_data_dir(inputs.os, inputs.env)
            .ok_or("the folder for your saves and pictures is unknown: set HOME (or APPDATA on Windows), or give --data DIR")?,
    };
    Ok(Roots { game, data })
}

static GAME: OnceLock<PathBuf> = OnceLock::new();

/// The first folder set stays for the life of the program.
pub fn set_game_dir(game: PathBuf) {
    GAME.get_or_init(|| game);
}

/// Deletes the file. One that is not there is no failure; one that stays is.
pub fn remove_file_if_there(path: &Path) -> Result<(), String> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Deletes the folder and all in it. One that is not there is no failure; one that stays is.
pub fn remove_dir_if_there(path: &Path) -> Result<(), String> {
    match std::fs::remove_dir_all(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Deletes the folder if it is empty. No failure counts: a folder that stays holds something, or
/// is empty and harms nothing.
pub fn tidy_dir(path: &Path) {
    match std::fs::remove_dir(path) {
        Ok(()) | Err(_) => {}
    }
}

pub fn game_file(relative: &str) -> PathBuf {
    GAME.get()
        .map_or_else(|| PathBuf::from(relative), |g| g.join(relative))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn env_of<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |k| {
            pairs
                .iter()
                .find(|(n, _)| *n == k)
                .map(|(_, v)| v.to_string())
        }
    }

    fn game_dir(root: &Path) {
        fs::create_dir_all(root.join(MARKER)).unwrap();
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("f4x_paths_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn deleting_what_is_not_there_is_fine_and_what_stays_is_an_error() {
        let dir = std::env::temp_dir().join(format!("f4x-remove-{}", std::process::id()));
        fs::create_dir_all(dir.join("full")).expect("a folder");
        let file = dir.join("full/file");
        fs::write(&file, b"x").expect("a file");
        assert!(remove_file_if_there(&dir).is_err(), "a folder is no file");
        tidy_dir(&dir.join("full"));
        assert!(file.exists(), "a folder that holds something stays");
        assert_eq!(remove_file_if_there(&file), Ok(()));
        assert_eq!(remove_file_if_there(&file), Ok(()));
        tidy_dir(&dir.join("full"));
        assert!(!dir.join("full").exists());
        assert_eq!(remove_dir_if_there(&dir), Ok(()));
        assert_eq!(remove_dir_if_there(&dir), Ok(()));
    }

    #[test]
    fn per_user_folders_of_each_system() {
        let mac = env_of(&[("HOME", "/Users/a")]);
        assert_eq!(
            user_data_dir(Os::Mac, &mac),
            Some(PathBuf::from(
                "/Users/a/Library/Application Support/Fantasy4X"
            ))
        );
        let win = env_of(&[("APPDATA", "C:/Users/a/AppData/Roaming")]);
        assert_eq!(
            user_data_dir(Os::Windows, &win),
            Some(PathBuf::from("C:/Users/a/AppData/Roaming/Fantasy4X"))
        );
        let xdg = env_of(&[("HOME", "/home/a"), ("XDG_DATA_HOME", "/data")]);
        assert_eq!(
            user_data_dir(Os::Linux, &xdg),
            Some(PathBuf::from("/data/fantasy4x"))
        );
        let home = env_of(&[("HOME", "/home/a")]);
        assert_eq!(
            user_data_dir(Os::Linux, &home),
            Some(PathBuf::from("/home/a/.local/share/fantasy4x"))
        );
        assert_eq!(user_data_dir(Os::Mac, &env_of(&[])), None);
        assert_eq!(user_data_dir(Os::Mac, &env_of(&[("HOME", "")])), None);
    }

    #[test]
    fn a_checkout_keeps_the_working_directory() {
        let cwd = temp("checkout");
        game_dir(&cwd);
        let env = env_of(&[("HOME", "/Users/a")]);
        let roots = locate(&Inputs {
            os: Os::Mac,
            cwd: &cwd,
            exe: Path::new("/elsewhere/f4x-client"),
            env: &env,
            data_override: None,
        })
        .unwrap();
        assert_eq!(
            roots,
            Roots {
                game: cwd.clone(),
                data: cwd.clone()
            }
        );
        let moved = locate(&Inputs {
            os: Os::Mac,
            cwd: &cwd,
            exe: Path::new("/elsewhere/f4x-client"),
            env: &env,
            data_override: Some(Path::new("/tmp/mydata")),
        })
        .unwrap();
        assert_eq!(moved.game, cwd);
        assert_eq!(moved.data, PathBuf::from("/tmp/mydata"));
    }

    #[test]
    fn an_app_bundle_uses_resources_and_the_user_folder() {
        let app = temp("bundle").join("Fantasy4X.app/Contents");
        game_dir(&app.join("Resources"));
        fs::create_dir_all(app.join("MacOS")).unwrap();
        let env = env_of(&[("HOME", "/Users/a")]);
        let roots = locate(&Inputs {
            os: Os::Mac,
            cwd: Path::new("/"),
            exe: &app.join("MacOS/f4x-client"),
            env: &env,
            data_override: None,
        })
        .unwrap();
        assert!(
            roots.game.ends_with("MacOS/../Resources"),
            "{:?}",
            roots.game
        );
        assert_eq!(
            roots.data,
            PathBuf::from("/Users/a/Library/Application Support/Fantasy4X")
        );
    }

    #[test]
    fn a_program_folder_is_the_game_folder_on_windows_and_linux() {
        let dir = temp("beside");
        game_dir(&dir);
        let env = env_of(&[("APPDATA", "C:/a")]);
        let roots = locate(&Inputs {
            os: Os::Windows,
            cwd: Path::new("/"),
            exe: &dir.join("f4x-client.exe"),
            env: &env,
            data_override: Some(Path::new("D:/saves")),
        })
        .unwrap();
        assert_eq!(roots.game, dir);
        assert_eq!(roots.data, PathBuf::from("D:/saves"));
    }

    #[test]
    fn missing_game_files_and_missing_home_say_what_is_wrong() {
        let empty = temp("empty");
        let env = env_of(&[("HOME", "/Users/a")]);
        let err = locate(&Inputs {
            os: Os::Linux,
            cwd: &empty,
            exe: &empty.join("f4x-client"),
            env: &env,
            data_override: None,
        })
        .unwrap_err();
        assert!(err.contains("crates/f4x-def/content"), "{err}");
        let dir = temp("nohome");
        game_dir(&dir);
        let err = locate(&Inputs {
            os: Os::Linux,
            cwd: Path::new("/"),
            exe: &dir.join("f4x-client"),
            env: &env_of(&[]),
            data_override: None,
        })
        .unwrap_err();
        assert!(err.contains("--data"), "{err}");
    }
}
