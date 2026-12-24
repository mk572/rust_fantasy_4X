//! Reading pictures out of sprite packs (`f4x_extract::pack`, `docs/local-assets.md`).

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use f4x_extract::pack::{Pack, Sheet};
use macroquad::prelude::{Image, ImageFormat};

const KEPT_SHEETS: usize = 8;

struct PackSet {
    root: PathBuf,
    folders: HashMap<String, Vec<String>>,
    packs: HashMap<String, Option<Rc<Opened>>>,
    sheets: Vec<((String, usize), Rc<Image>)>,
}

struct Opened {
    pack: Pack,
    pngs: Vec<Vec<u8>>,
}

thread_local! {
    static SETS: RefCell<HashMap<PathBuf, PackSet>> = RefCell::new(HashMap::new());
}

fn clean(base: &str, relative: &Path) -> Option<String> {
    let mut parts: Vec<String> = Vec::new();
    let joined = format!("{base}/{}", relative.to_string_lossy().replace('\\', "/"));
    for part in joined.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            other => parts.push(other.to_string()),
        }
    }
    Some(parts.join("/"))
}

impl PackSet {
    fn open(root: &Path) -> PackSet {
        let mut folders: HashMap<String, Vec<String>> = HashMap::new();
        for line in std::fs::read_to_string(root.join("packs.tsv"))
            .unwrap_or_default()
            .lines()
        {
            if let Some((dir, file)) = line.split_once('\t') {
                folders
                    .entry(dir.to_string())
                    .or_default()
                    .push(file.trim().to_string());
            }
        }
        PackSet {
            root: root.to_path_buf(),
            folders,
            packs: HashMap::new(),
            sheets: Vec::new(),
        }
    }

    fn pack(&mut self, folder: &str) -> Option<Rc<Opened>> {
        let files = self.folders.get(folder)?.clone();
        let root = &self.root;
        self.packs
            .entry(folder.to_string())
            .or_insert_with(|| {
                let load = || -> Result<Opened, String> {
                    let mut pngs = Vec::new();
                    let mut sheets = Vec::new();
                    for file in &files {
                        let bytes =
                            std::fs::read(root.join(file)).map_err(|e| format!("{file}: {e}"))?;
                        sheets.push(Sheet::parse(&bytes).map_err(|e| format!("{file}: {e}"))?);
                        pngs.push(bytes);
                    }
                    Ok(Opened {
                        pack: Pack::new(sheets),
                        pngs,
                    })
                };
                match load() {
                    Ok(opened) => Some(Rc::new(opened)),
                    Err(e) => {
                        eprintln!("{e}");
                        None
                    }
                }
            })
            .clone()
    }

    fn sheet(&mut self, folder: &str, opened: &Opened, index: usize) -> Option<Rc<Image>> {
        let key = (folder.to_string(), index);
        if let Some(at) = self.sheets.iter().position(|(k, _)| *k == key) {
            let kept = self.sheets.remove(at);
            let image = kept.1.clone();
            self.sheets.push(kept);
            return Some(image);
        }
        let png = opened.pngs.get(index)?;
        let image = Rc::new(Image::from_file_with_format(png, Some(ImageFormat::Png)).ok()?);
        if self.sheets.len() >= KEPT_SHEETS {
            self.sheets.remove(0);
        }
        self.sheets.push((key, image.clone()));
        Some(image)
    }

    fn read(&mut self, key: &str) -> Option<Image> {
        let (folder, name) = key.rsplit_once('/')?;
        let opened = self.pack(folder)?;
        let frame = opened.pack.frame(name)?;
        let sheet = self.sheet(folder, &opened, frame.sheet)?;
        let stride = usize::from(sheet.width) * 4;
        let mut bytes = Vec::with_capacity(frame.w * frame.h * 4);
        for row in frame.y..frame.y + frame.h {
            let from = row * stride + frame.x * 4;
            bytes.extend_from_slice(sheet.bytes.get(from..from + frame.w * 4)?);
        }
        Some(Image {
            bytes,
            width: u16::try_from(frame.w).ok()?,
            height: u16::try_from(frame.h).ok()?,
        })
    }
}

pub fn read(dir: &Path, relative: &Path) -> Option<Image> {
    let root = dir.parent()?;
    let base = dir.file_name()?.to_str()?;
    let key = clean(base, relative)?;
    SETS.with(|sets| {
        sets.borrow_mut()
            .entry(root.to_path_buf())
            .or_insert_with(|| PackSet::open(root))
            .read(&key)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_extract::pack_build::{build, Picture};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_path_is_cleaned_against_the_art_folder() {
        assert_eq!(
            clean("art", Path::new("units/orc/figure_0_00.png")).as_deref(),
            Some("art/units/orc/figure_0_00.png")
        );
        assert_eq!(
            clean("art", Path::new("../screens/main_screen/a_00.png")).as_deref(),
            Some("screens/main_screen/a_00.png")
        );
        assert_eq!(clean("art", Path::new("../../outside.png")), None);
    }

    #[test]
    fn a_picture_comes_out_of_its_pack_and_an_unknown_one_does_not() -> TestResult {
        let root = std::env::temp_dir().join(format!("f4x_pack_set_{}", std::process::id()));
        std::fs::create_dir_all(root.join("art/units/orc"))?;
        let pictures = vec![
            Picture {
                name: "figure_0_00.png".into(),
                w: 3,
                h: 2,
                rgba: (0..24).collect(),
            },
            Picture {
                name: "figure_0_01.png".into(),
                w: 2,
                h: 2,
                rgba: (100..116).collect(),
            },
        ];
        let sheets = build(&pictures)?;
        assert_eq!(sheets.len(), 1);
        std::fs::write(root.join("art/units/orc/orc_archers.sheet.png"), &sheets[0])?;
        std::fs::write(
            root.join("packs.tsv"),
            "art/units/orc_archers\tart/units/orc/orc_archers.sheet.png\n",
        )?;
        let art = root.join("art");
        let got = read(&art, Path::new("units/orc_archers/figure_0_01.png"));
        let got = got.ok_or("no picture")?;
        assert_eq!((got.width, got.height), (2, 2));
        assert_eq!(got.bytes, (100..116).collect::<Vec<u8>>());
        assert!(read(&art, Path::new("units/orc_archers/nope.png")).is_none());
        assert!(read(&art, Path::new("units/other/figure_0_00.png")).is_none());
        std::fs::remove_dir_all(&root)?;
        Ok(())
    }
}
