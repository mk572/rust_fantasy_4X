//! Mods: manifests, checks and load order (`docs/modding.md`).

use crate::issue::{ContentError, Issues};
use serde::Deserialize;
use std::fmt;
use std::path::{Path, PathBuf};

pub const MANIFEST: &str = "mod.ron";

pub const GAME_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version(pub u32, pub u32, pub u32);

impl Version {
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

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ModManifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub game: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub requires: Vec<(String, String)>,
    #[serde(default)]
    pub compatible: Vec<String>,
    #[serde(default)]
    pub version_of: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Content,
    Ai,
    Client,
    Text,
    Assets,
}

impl Part {
    pub fn folders(self) -> &'static [&'static str] {
        match self {
            Part::Content => &["content"],
            Part::Ai => &["ai"],
            Part::Client => &["client"],
            Part::Text => &["text"],
            Part::Assets => &["assets", "assets-local"],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mod {
    pub manifest: ModManifest,
    pub version: Version,
    pub dir: PathBuf,
}

impl Mod {
    pub fn id(&self) -> &str {
        &self.manifest.id
    }

    pub fn part_dirs(&self, part: Part) -> impl Iterator<Item = PathBuf> + '_ {
        part.folders().iter().map(|f| self.dir.join(f))
    }
}

pub type Pair = (String, String);

pub fn pair(a: &str, b: &str) -> Pair {
    let (a, b) = if a <= b { (a, b) } else { (b, a) };
    (a.to_string(), b.to_string())
}

pub fn pairs(ids: &[String]) -> Vec<Pair> {
    (ids.iter().enumerate())
        .flat_map(|(i, a)| ids[i + 1..].iter().map(move |b| pair(a, b)))
        .collect()
}

fn go_together(a: &ModManifest, b: &ModManifest) -> bool {
    let says = |x: &ModManifest, y: &str| {
        x.compatible.iter().any(|c| c == y) || x.requires.iter().any(|(r, _)| r == y)
    };
    says(a, &b.id) || says(b, &a.id)
}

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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ModList(Vec<Mod>);

impl ModList {
    pub fn none() -> Self {
        Self::default()
    }

    pub fn load(dirs: &[PathBuf], game: &str) -> Result<ModList, ContentError> {
        Self::load_accepting(dirs, game, &[])
    }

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

    pub fn layers(&self, part: Part) -> Vec<PathBuf> {
        self.0
            .iter()
            .rev()
            .flat_map(|m| m.part_dirs(part))
            .filter(|d| d.is_dir())
            .collect()
    }

    pub fn owner_of(&self, file: &str) -> Option<&Mod> {
        let path = Path::new(file);
        self.0.iter().rev().find(|m| {
            path.starts_with(&m.dir)
                || built_in_for(path, m.id())
                || (path.is_relative()
                    && [Part::Content, Part::Ai]
                        .into_iter()
                        .flat_map(|p| m.part_dirs(p))
                        .any(|d| d.join(file).is_file()))
        })
    }
}

/// Whether a file built into the program (the AI's settings of a mod of the game) is about this mod: it is in a folder
/// `mods/<mod id>` of its crate.
fn built_in_for(file: &Path, id: &str) -> bool {
    file.is_relative()
        && file
            .parent()
            .is_some_and(|dir| dir.ends_with(Path::new("mods").join(id)))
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

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, Deserialize)]
pub struct ModRecord {
    pub id: String,
    pub version: String,
    pub hash: String,
}

impl Mod {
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
    pub fn records(&self) -> Vec<ModRecord> {
        self.0.iter().map(Mod::record).collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModDifference {
    Missing(String),
    Extra(String),
    Version(String, String, String),
    Changed(String),
    Order,
}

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
