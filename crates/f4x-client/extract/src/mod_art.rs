//! The pictures of the spells that Caster of Magic for Windows and the Warlord mod bring (`tables/mod_art.tsv`), written
//! under the names of the mods' own `client/spell_art.ron`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::pack_build::{decode_png, encode_png};

const TABLE: &str = include_str!("../tables/mod_art.tsv");
/// Only in the Warlord mod's folder.
const MARK: &str = "cusen1_0.png";
/// The mod whose own files go before the program's.
const WARLORD: &str = "warlord";
/// Caster of Magic for Windows shows only the first frames of a city picture.
const CITY_FRAMES: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    Global,
    City,
    Field,
    Info,
    Cast,
}

struct Row {
    of_mod: &'static str,
    shown: Use,
    folder: &'static str,
    number: u16,
}

fn rows() -> impl Iterator<Item = Row> {
    TABLE
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut cells = l.split('\t');
            let (of_mod, shown) = (cells.next()?, cells.next()?);
            Some(Row {
                of_mod,
                shown: match shown {
                    "global" => Use::Global,
                    "city" => Use::City,
                    "field" => Use::Field,
                    "info" => Use::Info,
                    "cast" => Use::Cast,
                    _ => return None,
                },
                folder: cells.next()?,
                number: cells.next()?.parse().ok()?,
            })
        })
}

/// The files of a folder by their name in small letters.
struct Folder(HashMap<String, PathBuf>);

impl Folder {
    fn read(dir: &Path) -> Folder {
        let entries = fs::read_dir(dir).into_iter().flatten().flatten();
        Folder(
            entries
                .map(|e| (e.file_name().to_string_lossy().to_lowercase(), e.path()))
                .collect(),
        )
    }

    fn get(&self, name: &str) -> Option<&PathBuf> {
        self.0.get(&name.to_lowercase())
    }
}

/// The Warlord mod's folder of files: `dir` itself, or a folder in it or one below.
pub fn find_warlord(dir: &Path) -> Option<PathBuf> {
    let inside = |dir: &Path| {
        let mut found: Vec<PathBuf> = fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        found.sort();
        found
    };
    let below = inside(dir);
    let deeper: Vec<PathBuf> = below.iter().flat_map(|d| inside(d)).collect();
    [dir.to_path_buf()]
        .into_iter()
        .chain(below)
        .chain(deeper)
        .find(|d| Folder::read(d).get(MARK).is_some())
}

struct Picture {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

impl Picture {
    fn read(file: &Path) -> Result<Picture, String> {
        let problem = |e: String| format!("{}: {e}", file.display());
        let bytes = fs::read(file).map_err(|e| problem(e.to_string()))?;
        let (width, height, rgba) = decode_png(&bytes).map_err(problem)?;
        Ok(Picture {
            width,
            height,
            rgba,
        })
    }

    fn write(&self, file: &Path) -> Result<(), String> {
        let bytes = encode_png(self.width, self.height, &self.rgba, None)?;
        fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))
    }

    fn clear(&mut self, i: usize) {
        if let Some(pixel) = self.rgba.get_mut(i * 4..i * 4 + 4) {
            pixel.fill(0);
        }
    }

    /// Takes away what lies outside the oval that touches the edges: black corners would hide the mirror's frame.
    fn cut_to_oval(&mut self) {
        let (w, h) = (self.width as f32 / 2.0, self.height as f32 / 2.0);
        for i in 0..self.width * self.height {
            let x = ((i % self.width) as f32 + 0.5 - w) / w;
            let y = ((i / self.width) as f32 + 0.5 - h) / h;
            if x * x + y * y > 1.0 {
                self.clear(i);
            }
        }
    }

    /// Takes away a background that is not clear: what touches the edges in the colour of the corner.
    fn cut_out(&mut self) {
        let corner = self.rgba.get(..4).map(<[u8]>::to_vec).unwrap_or_default();
        if corner.last().is_none_or(|&alpha| alpha == 0) {
            return;
        }
        let (w, h) = (self.width, self.height);
        let mut open: Vec<usize> = (0..w * h)
            .filter(|i| i % w == 0 || i % w == w - 1 || i / w == 0 || i / w == h - 1)
            .collect();
        while let Some(i) = open.pop() {
            if self.rgba.get(i * 4..i * 4 + 4) != Some(&corner[..]) {
                continue;
            }
            self.clear(i);
            let (x, y) = (i % w, i / w);
            open.extend((x > 0).then(|| i - 1));
            open.extend((x + 1 < w).then_some(i + 1));
            open.extend((y > 0).then(|| i - w));
            open.extend((y + 1 < h).then_some(i + w));
        }
    }
}

/// Writes the pictures for each mod under `home(mod)`. `windows` is the folder `windows_sound::find` gave, `warlord` the
/// one of [`find_warlord`]. Pictures that neither has are left out. Returns how many were written.
pub fn extract(
    windows: Option<&Path>,
    warlord: Option<&Path>,
    home: &dyn Fn(&str) -> PathBuf,
) -> Result<usize, String> {
    let program = windows
        .and_then(|w| crate::windows_sound::child(w, "Data"))
        .map(|d| Folder::read(&d));
    let warlord = warlord.map(Folder::read);
    let mut written = 0;
    for row in rows() {
        let own = warlord.as_ref().filter(|_| row.of_mod == WARLORD);
        let sources = [own, program.as_ref()];
        let find = |name: String| sources.into_iter().flatten().find_map(|s| s.get(&name));
        let n = row.number;
        let (name, files): (&str, Vec<Option<&PathBuf>>) = match row.shown {
            Use::Global => ("global", vec![find(format!("GE{n}.png"))]),
            Use::City => (
                "city",
                (0..CITY_FRAMES)
                    .map(|frame| find(format!("CusEn{n}_{frame}.png")))
                    .collect(),
            ),
            Use::Field => ("field", vec![find(format!("ComEnch{n}.png"))]),
            Use::Info => ("", vec![find(format!("{}{n}.png", row.folder))]),
            Use::Cast => (
                "cast",
                (0..n)
                    .map(|frame| find(format!("{}_{frame}.png", row.folder)))
                    .collect(),
            ),
        };
        let (folder, name) = match row.shown {
            Use::Info => (
                home(row.of_mod).join("battle_info"),
                format!("{}{n}", row.folder),
            ),
            _ => (
                home(row.of_mod).join("spells").join(row.folder),
                name.to_string(),
            ),
        };
        for (frame, file) in files.into_iter().flatten().enumerate() {
            let mut picture = Picture::read(file)?;
            match row.shown {
                Use::Global => picture.cut_to_oval(),
                Use::City => picture.cut_out(),
                Use::Field | Use::Info | Use::Cast => {}
            }
            fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
            picture.write(&folder.join(format!("{name}_{frame:02}.png")))?;
            written += 1;
        }
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("f4x_mod_art_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Four by four pixels: black, with `colour` in the middle.
    fn put(file: &Path, colour: [u8; 4]) {
        let mut picture = Picture {
            width: 4,
            height: 4,
            rgba: [0, 0, 0, 255].repeat(16),
        };
        for i in [5, 6, 9, 10] {
            picture.rgba[i * 4..i * 4 + 4].copy_from_slice(&colour);
        }
        picture.write(file).unwrap();
    }

    fn number(of_mod: &str, shown: Use) -> (&'static str, u16) {
        let row = rows().find(|r| r.of_mod == of_mod && r.shown == shown);
        row.map(|r| (r.folder, r.number)).unwrap()
    }

    #[test]
    fn every_line_of_the_table_is_read_and_no_picture_is_written_twice() {
        let lines = TABLE.lines().filter(|l| !l.starts_with('#')).count();
        assert_eq!(rows().count(), lines);
        let mut places: Vec<_> = rows()
            .map(|r| {
                let number = (r.shown == Use::Info).then_some(r.number);
                (r.of_mod, r.folder, r.shown as u8, number)
            })
            .collect();
        places.sort_unstable();
        places.dedup();
        assert_eq!(places.len(), lines);
    }

    #[test]
    fn warlords_own_picture_goes_before_the_programs_and_the_other_mod_gets_the_programs() {
        let root = temp("order");
        let (data, own) = (root.join("game/Data"), root.join("game/WARLORD"));
        fs::create_dir_all(&data).unwrap();
        fs::create_dir_all(&own).unwrap();
        let both = rows()
            .filter(|r| r.of_mod != WARLORD && r.shown == Use::Global)
            .find(|a| rows().any(|b| b.of_mod == WARLORD && b.folder == a.folder))
            .unwrap();
        let file = format!("GE{}.png", both.number);
        put(&data.join(&file), [1, 1, 1, 255]);
        put(&own.join(file.to_lowercase()), [2, 2, 2, 255]);
        put(&own.join("CusEn1_0.png"), [3, 3, 3, 255]);
        let game = root.join("game");
        assert_eq!(find_warlord(&game), Some(own.clone()));
        assert_eq!(find_warlord(&data), None);
        let home = |of_mod: &str| root.join("out").join(of_mod);
        let written = extract(Some(&game), Some(&own), &home).unwrap();
        assert_eq!(written, 3);
        for (of_mod, shade) in [(WARLORD, 2), (both.of_mod, 1)] {
            let made = home(of_mod).join("spells").join(both.folder);
            let picture = Picture::read(&made.join("global_00.png")).unwrap();
            assert_eq!(picture.rgba[5 * 4], shade, "{of_mod}");
            assert_eq!(picture.rgba[3], 0, "the corner is cut away");
        }
    }

    #[test]
    fn a_city_picture_loses_its_background_and_its_further_frames() {
        let root = temp("city");
        let (folder, n) = number(WARLORD, Use::City);
        for frame in 0..CITY_FRAMES + 1 {
            put(&root.join(format!("CusEn{n}_{frame}.png")), [9, 9, 9, 255]);
        }
        let home = |_: &str| root.join("out");
        assert_eq!(extract(None, Some(&root), &home), Ok(CITY_FRAMES));
        let made = root.join("out/spells").join(folder).join("city_00.png");
        let picture = Picture::read(&made).unwrap();
        let clear = picture.rgba.chunks(4).filter(|p| p[3] == 0).count();
        assert_eq!(clear, 12, "all but the middle");
    }

    #[test]
    fn a_file_that_is_no_picture_is_named() {
        let root = temp("broken");
        let (_, n) = number(WARLORD, Use::Field);
        fs::write(root.join(format!("ComEnch{n}.png")), "no picture").unwrap();
        let why = extract(None, Some(&root), &|_| root.join("out")).unwrap_err();
        assert!(why.contains(&format!("ComEnch{n}.png")), "{why}");
    }
}
