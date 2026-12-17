//! Test support, for this crate's tests and (with the `testutil` feature) for every crate above it:
//! a folder of its own for one test. Tests that write files use this instead of a fixed name in
//! the temp folder, so that two test runs at the same time (two `cargo test`, nextest) and two tests
//! of one run never share a folder.

pub mod pin;

use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// What a test returns when it uses `?` instead of `unwrap`: the error is the failure message.
pub type TestResult = Result<(), Box<dyn std::error::Error>>;

/// The game's own content folder (`crates/f4x-def/content`), for a test that loads it in layers or
/// reads a file of it.
pub fn shipped_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("content")
}

/// The mods the game ships (`mods/` at the root of the workspace): one folder for each.
pub fn mods_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mods")
}

/// The example mod (`mods-example/example` at the root of the workspace), which the tests load.
pub fn example_mod_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mods-example/example")
}

/// The folder of the version mod the tests play: the original game, 1.31 (`docs/mod-versions.md`).
/// A game is played with one version mod on, so the content a test reads is the base content with a
/// version mod over it; the base alone is the sandbox with the rows of every version (`shipped_base`).
pub fn shipped_version_dir() -> PathBuf {
    mods_dir().join("original_1_3").join("content")
}

/// The content of a game played as the shipped game is: the base content with one version mod
/// (`shipped_version_dir`), loaded by the real loader (checks, names and messages included), once per
/// test process. Every test in the workspace gets its content here; a test that needs its own copy
/// (a `World` owns its content) clones it.
pub fn shipped() -> &'static crate::content::Content {
    static SHIPPED: std::sync::OnceLock<crate::content::Content> = std::sync::OnceLock::new();
    SHIPPED.get_or_init(|| {
        let base = shipped_dir();
        let version = shipped_version_dir();
        crate::load::load_content_layers(&[version.as_path(), base.as_path()])
            .expect("the shipped content loads")
    })
}

/// The base content alone: the sandbox, every row of every version on. For a test of what the union
/// holds as a whole; a test of one rule reads [`shipped`].
pub fn shipped_base() -> &'static crate::content::Content {
    static BASE: std::sync::OnceLock<crate::content::Content> = std::sync::OnceLock::new();
    BASE.get_or_init(|| crate::load::load_content(&shipped_dir()).expect("the base content loads"))
}

/// The shipped settings with the setting sets of every version mod (`version_of` in a manifest, a
/// `setting_sets` of its `rules_settings.ron`) on offer side by side, as the Version tab lists them:
/// the version with the fewest changes first, the one a new game starts with. The base content has no
/// sets of its own and the version mods are exclusive in a game; a test of what a set does needs the
/// shipped sets together, and reads them from the mods.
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

/// Whether the deep run is on (`F4X_DEEP=1`, `scripts/test_deep.sh`). A normal run, the one after each
/// change, tries the ends of a range and the default; the deep run tries every value, every world, every
/// damage, to find where something breaks. A test that sweeps takes its values from [`spread`] and its
/// size from here.
pub fn deep() -> bool {
    std::env::var_os("F4X_DEEP").is_some_and(|v| v != "0" && !v.is_empty())
}

/// The values of a sweep to try: all of them in the deep run, else the lowest, the default and the
/// highest (each once, in order). `all` is in ascending order.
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

/// At most `most` of `all`, evenly spaced from the first to the last (both kept), in order; all of
/// them when there are no more than `most`. For a sweep whose every value would cost too much even
/// in the deep run.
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

/// How many of `n` things to try: all of them in the deep run, else `normal`.
pub fn sample(n: usize, normal: usize) -> usize {
    if deep() {
        n
    } else {
        normal.min(n)
    }
}

/// `f` of each item, worked out on every core, the results in the order of the items. For a sweep
/// whose cases do not depend on each other (each its own seed, its own world): it gives what the
/// loop gives, sooner. A case that panics does not stop the others; once all are done, the panic of
/// the first such case in the order of the items goes on, so the failure is the one the loop would
/// have stopped at (the messages of later ones are printed too).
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

/// An empty, new folder in the temp folder, removed again when this is dropped. It derefs to
/// its path.
pub struct TestDir(PathBuf);

impl TestDir {
    /// `label` names what the folder is for; the process id and a counter make the name unique.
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

#[cfg(test)]
mod tests {
    use super::evenly;

    #[test]
    fn evenly_keeps_both_ends_and_spaces_the_rest() {
        let all: Vec<u32> = (5..=40).collect();
        assert_eq!(evenly(&all, 10), [5, 8, 12, 16, 20, 24, 28, 32, 36, 40]);
        assert_eq!(evenly(&all, 2), [5, 40]);
        assert_eq!(evenly(&all[..3], 10), [5, 6, 7]);
        assert_eq!(evenly(&all[..1], 2), [5]);
    }
}
