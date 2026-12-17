//! Mods: a folder with a manifest (`mod.ron`) and the files it lays over the game's own
//! (`docs/modding.md`). This module reads the manifests, checks them against the game and each other
//! and gives the list of active mods in load order; the layers of each kind of file come from it.
//!
//! A mod holds data only: `.ron` files and assets, never code. What a mod's files may change is the
//! business of the loaders that read the layers (tasks 997 to 1002).
//!
//! Tests: `tests/it/c9_modding.rs`.

use crate::issue::{ContentError, Issues};
use serde::Deserialize;
use std::fmt;
use std::path::{Path, PathBuf};

/// The name of the manifest in a mod's folder.
pub const MANIFEST: &str = "mod.ron";

/// The version of the game (`[workspace.package] version` in `Cargo.toml`), what a mod's `game`
/// requirement is checked against.
pub const GAME_VERSION: &str = env!("CARGO_PKG_VERSION");

/// A version `major.minor.patch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
    /// `1.2.3`: three numbers separated by dots, nothing else.
    pub fn parse(text: &str) -> Option<Version> {
        let mut parts = text.trim().split('.');
        let mut next = || -> Option<u32> {
            let p = parts.next()?;
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            p.parse().ok()
        };
        let v = Version(next()?, next()?, next()?);
        parts.next().is_none().then_some(v)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Cmp {
    Ge,
    Gt,
    Le,
    Lt,
    Eq,
}

/// A requirement on a version: comparisons joined by commas, all of which must hold
/// (`>=0.1.0`, `>=1.0.0, <2.0.0`, `=1.2.3`; a bare version means `=`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionReq(Vec<(Cmp, Version)>);

impl VersionReq {
    pub fn parse(text: &str) -> Option<VersionReq> {
        let mut parts = Vec::new();
        for part in text.split(',') {
            let part = part.trim();
            let (cmp, rest) = [
                (">=", Cmp::Ge),
                ("<=", Cmp::Le),
                (">", Cmp::Gt),
                ("<", Cmp::Lt),
                ("=", Cmp::Eq),
            ]
            .into_iter()
            .find_map(|(sign, cmp)| part.strip_prefix(sign).map(|r| (cmp, r)))
            .unwrap_or((Cmp::Eq, part));
            parts.push((cmp, Version::parse(rest)?));
        }
        Some(VersionReq(parts))
    }

    pub fn matches(&self, v: Version) -> bool {
        self.0.iter().all(|&(cmp, w)| match cmp {
            Cmp::Ge => v >= w,
            Cmp::Gt => v > w,
            Cmp::Le => v <= w,
            Cmp::Lt => v < w,
            Cmp::Eq => v == w,
        })
    }
}

/// `mod.ron` as written. Optional: the author, the description, `requires` and `compatible`
/// (absent means empty).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModManifest {
    /// `[a-z0-9_]`, the name of the mod's folder.
    pub id: String,
    pub name: String,
    pub version: String,
    /// The versions of the game the mod was made for (`>=0.1.0`).
    pub game: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    /// Mods (id, version requirement) that must be active and load before this one.
    #[serde(default)]
    pub requires: Vec<(String, String)>,
    /// Ids of mods this one is written to work with. Two mods go together when either lists the
    /// other here or requires it; any other two are refused unless the player accepts them.
    #[serde(default)]
    pub compatible: Vec<String>,
    /// The reference version of the original game this mod makes the game (`"Master of Magic 1.31"`):
    /// the base holds everything the versions have and such a mod switches off what its version lacks
    /// (`docs/mod-versions.md`). At most one active mod has it; another one is refused with it, and
    /// the player is not asked to accept the pair.
    #[serde(default)]
    pub version_of: Option<String>,
}

/// The kinds of file a mod brings, each in a folder of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// Patches of the game's content (`content/`).
    Content,
    /// The client's data files (`client/`).
    Client,
    /// Player-facing text and names (`text/`).
    Text,
    /// Art and audio: the mod's own (`assets/`, in the repository) and what a script imported from
    /// the player's copy of a game (`assets-local/`, never in it).
    Assets,
}

impl Part {
    /// The folders of this kind of file, the one that wins first: a mod's own art over imported art.
    pub fn folders(self) -> &'static [&'static str] {
        match self {
            Part::Content => &["content"],
            Part::Client => &["client"],
            Part::Text => &["text"],
            Part::Assets => &["assets", "assets-local"],
        }
    }
}

/// A mod that passed its own checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mod {
    pub manifest: ModManifest,
    pub version: Version,
    /// The mod's folder, as it was given.
    pub dir: PathBuf,
}

impl Mod {
    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    /// The folders of one kind of file, the one that wins first (they may not exist: a mod need not
    /// bring every kind).
    pub fn part_dirs(&self, part: Part) -> impl Iterator<Item = PathBuf> + '_ {
        part.folders().iter().map(|f| self.dir.join(f))
    }
}

/// Two mods, by id, the lesser first: a pair the player accepted to play together.
pub type Pair = (String, String);

/// The pair of `a` and `b`, however they are ordered.
pub fn pair(a: &str, b: &str) -> Pair {
    let (a, b) = if a <= b { (a, b) } else { (b, a) };
    (a.to_string(), b.to_string())
}

/// Every pair of `ids`.
pub fn pairs(ids: &[String]) -> Vec<Pair> {
    (ids.iter().enumerate())
        .flat_map(|(i, a)| ids[i + 1..].iter().map(move |b| pair(a, b)))
        .collect()
}

/// Whether either of the two says it works with the other.
fn go_together(a: &ModManifest, b: &ModManifest) -> bool {
    let says = |x: &ModManifest, y: &str| {
        x.compatible.iter().any(|c| c == y) || x.requires.iter().any(|(r, _)| r == y)
    };
    says(a, &b.id) || says(b, &a.id)
}

/// The pairs of the mods in `dirs` that are not written to work together. A manifest that does not
/// read is left out: [`ModList::load`] reports it.
pub fn untested(dirs: &[PathBuf]) -> Vec<Pair> {
    let manifests: Vec<ModManifest> = (dirs.iter())
        .filter_map(|d| std::fs::read_to_string(d.join(MANIFEST)).ok())
        .filter_map(|t| ron::from_str(&t).ok())
        .collect();
    let mut found = Vec::new();
    for (i, a) in manifests.iter().enumerate() {
        for b in &manifests[i + 1..] {
            if a.id != b.id && !go_together(a, b) {
                found.push(pair(&a.id, &b.id));
            }
        }
    }
    found
}

/// The active mods in load order: the first loads first, the last wins over the others and over the
/// game.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModList(Vec<Mod>);

impl ModList {
    /// No mod at all.
    pub fn none() -> Self {
        Self::default()
    }

    /// Read the manifest of every folder, in the order given, and check them against `game` (a
    /// version) and each other. Every problem of every mod is reported, not the first.
    pub fn load(dirs: &[PathBuf], game: &str) -> Result<ModList, ContentError> {
        Self::load_accepting(dirs, game, &[])
    }

    /// [`ModList::load`] where the pairs in `accepted` may be on together although neither mod
    /// says it works with the other.
    pub fn load_accepting(
        dirs: &[PathBuf],
        game: &str,
        accepted: &[Pair],
    ) -> Result<ModList, ContentError> {
        let mut issues = Issues::new();
        let Some(game) = Version::parse(game) else {
            issues.out_of_range("", "", "game version", game, "major.minor.patch");
            return issues.into_result(ModList::none());
        };
        let mut mods: Vec<Mod> = Vec::new();
        for dir in dirs {
            match read_manifest(dir, game) {
                Ok(m) => mods.push(m),
                Err(e) => issues.extend_error(e),
            }
        }
        check_together(&mods, accepted, &mut issues);
        issues.into_result(ModList(mods))
    }

    pub fn mods(&self) -> &[Mod] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, id: &str) -> Option<&Mod> {
        self.0.iter().find(|m| m.id() == id)
    }

    /// The folders of one kind of file that exist, the mod that wins first: put the game's own folder
    /// after them and each file is read from the first folder that has it.
    pub fn layers(&self, part: Part) -> Vec<PathBuf> {
        self.0
            .iter()
            .rev()
            .flat_map(|m| m.part_dirs(part))
            .filter(|d| d.is_dir())
            .collect()
    }

    /// The mod a content file is read from: the one that wins and has a file of this name in its
    /// `content/` folder, or the one whose folder a path points into (an issue of a manifest names the
    /// manifest's path). `None` is the game itself.
    pub fn owner_of(&self, file: &str) -> Option<&Mod> {
        let path = Path::new(file);
        self.0.iter().rev().find(|m| {
            path.starts_with(&m.dir)
                || (path.is_relative()
                    && m.part_dirs(Part::Content).any(|d| d.join(file).is_file()))
        })
    }
}

fn read_manifest(dir: &Path, game: Version) -> Result<Mod, ContentError> {
    let path = dir.join(MANIFEST);
    let file = path.display().to_string();
    let text = std::fs::read_to_string(&path).map_err(|e| ContentError::io(&path, &e))?;
    let manifest: ModManifest =
        ron::from_str(&text).map_err(|e| ContentError::parse(&file, &text, &e))?;
    let mut issues = Issues::new();
    let id = &manifest.id;
    if id.is_empty()
        || !id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        issues.out_of_range(&file, "id", "id", id, "letters a to z, digits and _");
    } else if dir.file_name().and_then(|n| n.to_str()) != Some(id.as_str()) {
        issues.conflict(
            &file,
            "id",
            format!("the id {id} must be the name of the mod's folder"),
        );
    }
    if manifest.name.trim().is_empty() {
        issues.missing(&file, "name", "name");
    }
    let version = Version::parse(&manifest.version);
    if version.is_none() {
        issues.out_of_range(
            &file,
            "version",
            "version",
            &manifest.version,
            "major.minor.patch",
        );
    }
    match VersionReq::parse(&manifest.game) {
        None => issues.out_of_range(
            &file,
            "game",
            "game",
            &manifest.game,
            "a version requirement such as >=0.1.0",
        ),
        Some(req) if !req.matches(game) => {
            issues.out_of_range(&file, "game", "the game version", game, &manifest.game)
        }
        Some(_) => {}
    }
    for (i, (other, req)) in manifest.requires.iter().enumerate() {
        if VersionReq::parse(req).is_none() {
            issues.out_of_range(
                &file,
                format!("requires[{i}]"),
                "requires",
                req,
                "a version requirement such as >=1.0.0",
            );
        }
        if other == id {
            issues.conflict(
                &file,
                format!("requires[{i}]"),
                "a mod cannot require itself",
            );
        }
    }
    let version = version.unwrap_or(Version(0, 0, 0));
    issues.into_result(Mod {
        manifest,
        version,
        dir: dir.to_path_buf(),
    })
}

/// What the manifests say about each other: unique ids, the required mods active, earlier and of
/// the version asked, and every two written to work together or accepted.
fn check_together(mods: &[Mod], accepted: &[Pair], issues: &mut Issues) {
    let file_of = |m: &Mod| m.dir.join(MANIFEST).display().to_string();
    for (i, m) in mods.iter().enumerate() {
        if mods[..i].iter().any(|e| e.id() == m.id()) {
            issues.duplicate(&file_of(m), "id", "mod", m.id());
        }
    }
    for (i, m) in mods.iter().enumerate() {
        let file = file_of(m);
        for (k, (other, req)) in m.manifest.requires.iter().enumerate() {
            let at = format!("requires[{k}]");
            let Some(j) = mods.iter().position(|e| e.id() == other) else {
                issues.dangling(&file, at, "requires", "mod", other);
                continue;
            };
            if j > i {
                issues.conflict(
                    &file,
                    at,
                    format!(
                        "{} must load before {}: put it earlier in the list",
                        other,
                        m.id()
                    ),
                );
            } else if VersionReq::parse(req).is_some_and(|r| !r.matches(mods[j].version)) {
                issues.out_of_range(
                    &file,
                    at,
                    &format!("the version of {other}"),
                    mods[j].version,
                    req,
                );
            }
        }
    }
    // A game is one version of the original: a second mod that is one is refused, never accepted anyway.
    for (i, m) in mods.iter().enumerate() {
        if let (Some(_), Some(first)) = (
            &m.manifest.version_of,
            mods[..i].iter().find(|e| e.manifest.version_of.is_some()),
        ) {
            issues.conflict(
                &file_of(m),
                "version_of",
                format!(
                    "{} and {} are both a version of the game",
                    first.id(),
                    m.id()
                ),
            );
        }
    }
    for (i, a) in mods.iter().enumerate() {
        for b in &mods[i + 1..] {
            if a.id() != b.id()
                && !go_together(&a.manifest, &b.manifest)
                && !accepted.contains(&pair(a.id(), b.id()))
            {
                issues.conflict(
                    &file_of(b),
                    "compatible",
                    format!("{} and {} are not written to work together", a.id(), b.id()),
                );
            }
        }
    }
}

/// What a save keeps of an active mod: enough to tell at a load whether the mod is the one the game
/// was made with (`docs/modding.md` "Saves").
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct ModRecord {
    pub id: String,
    pub version: String,
    /// The hash of the mod's `.ron` files ([`Mod::hash`]).
    pub hash: String,
}

impl Mod {
    /// The hash of the mod's data: every `.ron` file under its folder (the manifest, the content, the
    /// client's data and the text), by path and bytes. Pictures and sounds are not in it: they change
    /// how the game looks, never how it plays.
    pub fn hash(&self) -> String {
        let files = crate::content_hash::hashes_of(&self.dir).unwrap_or_default();
        let lines: String = files.iter().map(|(n, h)| format!("{n} {h}\n")).collect();
        crate::content_hash::hex_of(lines.as_bytes())
    }

    pub fn record(&self) -> ModRecord {
        ModRecord {
            id: self.id().to_string(),
            version: self.version.to_string(),
            hash: self.hash(),
        }
    }
}

impl ModList {
    /// The list as a save keeps it, in load order.
    pub fn records(&self) -> Vec<ModRecord> {
        self.0.iter().map(Mod::record).collect()
    }
}

/// One way the mods of a save differ from the active ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModDifference {
    /// The game was made with this mod and it is not active.
    Missing(String),
    /// The mod is active and the game was made without it.
    Extra(String),
    /// Another version of the mod: saved, active.
    Version(String, String, String),
    /// The same version with other files.
    Changed(String),
    /// The mods are the same but load in another order (the later one wins).
    Order,
}

/// What differs between the mods a game was made with (`saved`) and the active ones (`now`); empty
/// when they are the same.
pub fn differences(saved: &[ModRecord], now: &[ModRecord]) -> Vec<ModDifference> {
    let mut out = Vec::new();
    for s in saved {
        match now.iter().find(|n| n.id == s.id) {
            None => out.push(ModDifference::Missing(s.id.clone())),
            Some(n) if n.version != s.version => out.push(ModDifference::Version(
                s.id.clone(),
                s.version.clone(),
                n.version.clone(),
            )),
            Some(n) if n.hash != s.hash => out.push(ModDifference::Changed(s.id.clone())),
            Some(_) => {}
        }
    }
    for n in now.iter().filter(|n| !saved.iter().any(|s| s.id == n.id)) {
        out.push(ModDifference::Extra(n.id.clone()));
    }
    let ids = |l: &[ModRecord], other: &[ModRecord]| -> Vec<String> {
        l.iter()
            .filter(|r| other.iter().any(|o| o.id == r.id))
            .map(|r| r.id.clone())
            .collect()
    };
    if ids(saved, now) != ids(now, saved) {
        out.push(ModDifference::Order);
    }
    out
}
