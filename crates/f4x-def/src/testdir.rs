//! Test support: temp folders, content, sweeps.

pub mod pin;

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

pub type TestResult = Result<(), Box<dyn std::error::Error>>;

pub fn shipped_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("content")
}

pub fn mods_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mods")
}

pub fn small_mod_dir() -> PathBuf {
    mods_dir().join("half_upkeep")
}

pub fn shipped_version_dir() -> PathBuf {
    mods_dir().join("original_1_3").join("content")
}

/// The content of the test mod named in `F4X_TEST_MOD`, a folder of `tests/mods`: the whole suite then plays the
/// shipped game with its numbers changed (`scripts/test_modded.py`).
pub fn test_mod() -> Option<(String, PathBuf)> {
    let name = std::env::var("F4X_TEST_MOD")
        .ok()
        .filter(|n| !n.is_empty())?;
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/mods")
        .join(&name)
        .join("content");
    assert!(dir.is_dir(), "no test mod at {}", dir.display());
    Some((name, dir))
}

/// The content folders of [`shipped`], the topmost first.
pub fn shipped_layers() -> Vec<PathBuf> {
    let test = test_mod().map(|(_, dir)| dir);
    (test.into_iter())
        .chain([shipped_version_dir(), shipped_dir()])
        .collect()
}

/// The game most tests play: the original's version mod on the base, under the test mod if one is on.
pub fn shipped() -> &'static std::sync::Arc<crate::content::Content> {
    static SHIPPED: std::sync::OnceLock<std::sync::Arc<crate::content::Content>> =
        std::sync::OnceLock::new();
    SHIPPED.get_or_init(|| {
        let dirs = shipped_layers();
        let layers: Vec<&Path> = dirs.iter().map(PathBuf::as_path).collect();
        std::sync::Arc::new(
            crate::load::load_content_layers(&layers).expect("the shipped content loads"),
        )
    })
}

pub fn shipped_base() -> &'static std::sync::Arc<crate::content::Content> {
    static BASE: std::sync::OnceLock<std::sync::Arc<crate::content::Content>> =
        std::sync::OnceLock::new();
    BASE.get_or_init(|| {
        std::sync::Arc::new(
            crate::load::load_content(&shipped_dir()).expect("the base content loads"),
        )
    })
}

/// The folder of a shipped mod after those of the mods it requires: the least that can be switched on with it.
pub fn with_required(dir: &Path) -> Vec<PathBuf> {
    let text = std::fs::read_to_string(dir.join("mod.ron")).expect("a manifest");
    let manifest: crate::modding::ModManifest = ron::from_str(&text).expect("it reads");
    let mut dirs: Vec<PathBuf> = Vec::new();
    for (id, _) in &manifest.requires {
        for needed in with_required(&mods_dir().join(id)) {
            if !dirs.contains(&needed) {
                dirs.push(needed);
            }
        }
    }
    dirs.push(dir.to_path_buf());
    dirs
}

/// The content folders of a shipped mod over the base content, the topmost first (`load_content_layers`).
pub fn content_layers_of(dir: &Path) -> Vec<PathBuf> {
    let mut layers: Vec<PathBuf> = (with_required(dir).iter().rev())
        .map(|d| d.join("content"))
        .filter(|d| d.is_dir())
        .collect();
    layers.push(shipped_dir());
    layers
}

/// The shipped game under a mod of `mods/`, read once a process. A test that changes it takes `copy_to_change()`.
pub fn modded(name: &str) -> std::sync::Arc<crate::content::Content> {
    use crate::modding::{ModList, Part, GAME_VERSION};
    type Kept = std::collections::BTreeMap<String, std::sync::Arc<crate::content::Content>>;
    static KEPT: std::sync::Mutex<Kept> = std::sync::Mutex::new(Kept::new());
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    let read = || {
        let list = ModList::load(&with_required(&mods_dir().join(name)), GAME_VERSION)
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        let layers = list.layers(Part::Content);
        let shipped = shipped_dir();
        let all: Vec<&Path> = (layers.iter().map(PathBuf::as_path))
            .chain([shipped.as_path()])
            .collect();
        let content = crate::load::load_content_layers(&all);
        std::sync::Arc::new(content.unwrap_or_else(|e| panic!("{name}: {e}")))
    };
    kept.entry(name.to_string()).or_insert_with(read).clone()
}

pub fn version_settings() -> &'static crate::settings::SettingsDef {
    static CELL: std::sync::OnceLock<crate::settings::SettingsDef> = std::sync::OnceLock::new();
    CELL.get_or_init(|| {
        let base = shipped_dir();
        let mut def = crate::load::load_settings(&[base.as_path()]).expect("the shipped settings");
        let mut sets = Vec::new();
        for entry in std::fs::read_dir(mods_dir()).expect("the mods folder") {
            let dir = entry.expect("an entry").path();
            let text = std::fs::read_to_string(dir.join("mod.ron")).expect("a manifest");
            let manifest: crate::modding::ModManifest = ron::from_str(&text).expect("it reads");
            let content = dir.join("content");
            if manifest.version_of.is_none() || !content.join("rules_settings.ron").is_file() {
                continue;
            }
            let with = crate::load::load_settings(&[content.as_path(), base.as_path()])
                .expect("the settings load with the mod");
            sets.extend(with.setting_sets);
        }
        sets.sort_by(|a, b| (a.changes.len(), &a.id).cmp(&(b.changes.len(), &b.id)));
        def.setting_sets = sets;
        def
    })
}

pub fn deep() -> bool {
    std::env::var_os("F4X_DEEP").is_some_and(|v| v != "0" && !v.is_empty())
}

pub fn spread<T: Clone + PartialEq>(all: impl IntoIterator<Item = T>, default: &T) -> Vec<T> {
    let all: Vec<T> = all.into_iter().collect();
    if deep() {
        return all;
    }
    let mut out: Vec<T> = Vec::new();
    for v in all
        .first()
        .into_iter()
        .chain(Some(default))
        .chain(all.last())
    {
        if !out.contains(v) {
            out.push(v.clone());
        }
    }
    out
}

pub fn evenly<T: Clone>(all: &[T], most: usize) -> Vec<T> {
    if all.len() <= most {
        return all.to_vec();
    }
    if most < 2 {
        return all.iter().take(most).cloned().collect();
    }
    let last = all.len() - 1;
    let mut picked: Vec<usize> = (0..most).map(|k| k * last / (most - 1)).collect();
    picked.dedup();
    picked.into_iter().map(|i| all[i].clone()).collect()
}

pub fn sample(n: usize, normal: usize) -> usize {
    if deep() {
        n
    } else {
        normal.min(n)
    }
}

pub fn par_map<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let workers = std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .min(items.len());
    if workers <= 1 {
        return items.iter().map(f).collect();
    }
    let next = std::sync::atomic::AtomicUsize::new(0);
    let mut done: Vec<(usize, std::thread::Result<R>)> = std::thread::scope(|s| {
        let threads: Vec<_> = (0..workers)
            .map(|_| {
                s.spawn(|| {
                    let mut mine = Vec::new();
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        let Some(item) = items.get(i) else {
                            return mine;
                        };
                        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f(item)));
                        mine.push((i, r));
                    }
                })
            })
            .collect();
        threads
            .into_iter()
            .flat_map(|t| t.join().expect("a worker catches its cases' panics"))
            .collect()
    });
    done.sort_by_key(|(i, _)| *i);
    done.into_iter()
        .map(|(_, r)| r.unwrap_or_else(|p| std::panic::resume_unwind(p)))
        .collect()
}

static COUNTER: AtomicU32 = AtomicU32::new(0);

pub struct TestDir(PathBuf);

impl TestDir {
    pub fn new(label: &str) -> TestDir {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("f4x-{label}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("the temp folder can be written");
        TestDir(path)
    }
}

impl Deref for TestDir {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}

impl AsRef<Path> for TestDir {
    fn as_ref(&self) -> &Path {
        &self.0
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
