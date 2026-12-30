//! The pictures and songs that Caster of Magic for Windows, the Warlord mod (`tables/mod_art.tsv`) and the Caster of Magic
//! DLC (`tables/dlc_art.tsv`) bring, written under the names of the mods' own `client/*.ron`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::mod_picture::Picture;
use crate::windows_sound::{child, convert_all};

const TABLE: &str = include_str!("../tables/mod_art.tsv");
const DLC_TABLE: &str = include_str!("../tables/dlc_art.tsv");
/// Only in the Warlord mod's folder: the portrait of the Wanderer, a hero that Caster of Magic for Windows does not have. Most
/// other names are in the program's `Data` too.
pub const MARK: &str = "Hero47.png";
/// The mod whose own files go before the program's.
const WARLORD: &str = "warlord";
/// Caster of Magic for Windows itself.
const CASTER_II: &str = "caster_of_magic_2";
/// Caster of Magic for Windows shows only the first frames of a city picture.
const CITY_FRAMES: usize = 8;
const FACINGS: usize = 8;
const FIGURE_FRAMES: usize = 4;
/// The folders of the programs' data with more pictures.
const DEEPER: [&str; 2] = ["Units", "Wizard"];
/// Only in the DLC's folder, beside the original's files.
const DLC_MARKS: [&str; 2] = ["casterofmagic.html", "fonts.lbx"];
/// The first rows of the main menu's picture are its title, which moves.
const TITLE_HEIGHT: usize = 41;
const TITLE_FRAMES: usize = 20;
/// Where the tower stands in the picture of a city with a fortress: left, top, width, height.
const TOWER: (usize, usize, usize, usize) = (7, 0, 10, 20);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Use {
    Global,
    City,
    Field,
    Info,
    Cast,
    Unit,
    Portrait,
    Building,
    Townsfolk,
    Wizard,
    Peak,
    Song,
}

struct Row<'a> {
    of_mod: &'a str,
    shown: Use,
    folder: &'a str,
    number: u16,
}

impl Use {
    fn named(name: &str) -> Option<Use> {
        Some(match name {
            "global" => Use::Global,
            "city" => Use::City,
            "field" => Use::Field,
            "info" => Use::Info,
            "cast" => Use::Cast,
            "unit" => Use::Unit,
            "portrait" => Use::Portrait,
            "building" => Use::Building,
            "townsfolk" => Use::Townsfolk,
            "wizard" => Use::Wizard,
            "peak" => Use::Peak,
            "song" => Use::Song,
            _ => return None,
        })
    }
}

/// The table of a mod that lists its own pictures, in the mod's folder: the lines of `tables/mod_art.tsv` without the mod.
pub const OWN_TABLE: &str = "import.tsv";

fn rows() -> impl Iterator<Item = Row<'static>> {
    TABLE
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut cells = l.split('\t');
            let (of_mod, shown) = (cells.next()?, cells.next()?);
            Some(Row {
                of_mod,
                shown: Use::named(shown)?,
                folder: cells.next()?,
                number: cells.next()?.parse().ok()?,
            })
        })
}

/// The files of a folder and of those in it with more pictures, by their name in small letters.
struct Folder(HashMap<String, PathBuf>);

impl Folder {
    fn read(dir: &Path) -> Folder {
        let mut files = HashMap::new();
        let folders = DEEPER.iter().filter_map(|name| child(dir, name));
        // The folder's own files last: they go before those deeper in it.
        for folder in folders.chain([dir.to_path_buf()]) {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                files.insert(
                    entry.file_name().to_string_lossy().to_lowercase(),
                    entry.path(),
                );
            }
        }
        Folder(files)
    }

    fn get(&self, name: &str) -> Option<&PathBuf> {
        self.0.get(&name.to_lowercase())
    }
}

/// The folder of the Caster of Magic DLC (for DOS): `dir` itself or a folder in it.
pub fn find_dlc(dir: &Path) -> Option<PathBuf> {
    let is_dlc = |dir: &Path| {
        let files = Folder::read(dir);
        DLC_MARKS.iter().all(|name| files.get(name).is_some())
    };
    let mut inside: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    inside.sort();
    [dir.to_path_buf()]
        .into_iter()
        .chain(inside)
        .find(|d| is_dlc(d))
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

/// Where the mods' files come from; what is not there is left out.
#[derive(Debug, Clone, Copy, Default)]
struct Sources<'a> {
    /// The folder `windows_sound::find` gave.
    windows: Option<&'a Path>,
    /// The one of [`find_warlord`].
    warlord: Option<&'a Path>,
    /// The pictures of the DLC, extracted as loose files.
    dlc: Option<&'a Path>,
    /// The same of the DLC or the original: the shape of the scenes of Warlord's wizard.
    original: Option<&'a Path>,
}

/// The folders of the player's own copies, each if there is one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Copies {
    pub windows: Option<PathBuf>,
    pub warlord: Option<PathBuf>,
    pub dlc: Option<PathBuf>,
}

impl Copies {
    pub fn is_empty(&self) -> bool {
        *self == Copies::default()
    }
}

/// Writes what the copies bring under `home(mod)`. `original` is a folder of the original game, and `staging` one that is
/// used on the way and deleted. Returns how many pictures and songs were written.
pub fn import(
    copies: &Copies,
    original: Option<&Path>,
    staging: &Path,
    home: &dyn Fn(&str) -> PathBuf,
) -> Result<usize, String> {
    crate::paths::remove_dir_if_there(staging)?;
    let dlc = copies.dlc.as_deref();
    let archives = dlc.or(original.filter(|_| copies.warlord.is_some()));
    // One folder deeper: the extractor lays what no screen uses beside it.
    let loose = staging.join("loose");
    if let Some(archives) = archives {
        let (units, spells) = (crate::unit_art::shipped()?, crate::spell_art::shipped()?);
        let wizards = crate::wizard_art::shipped()?;
        let out = loose.join("art");
        crate::art::extract_with(archives, &out, &units, &spells, &wizards, false)?;
    }
    let loose = archives.map(|_| loose.as_path());
    let sources = Sources {
        windows: copies.windows.as_deref(),
        warlord: copies.warlord.as_deref(),
        dlc: loose.filter(|_| dlc.is_some()),
        original: loose,
    };
    let written = extract(&sources, home);
    crate::paths::remove_dir_if_there(staging)?;
    written
}

/// What is done to a picture on the way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Nothing,
    Oval,
    CutOut,
    /// Written with the mask of the player's colour beside it.
    Banner,
}

fn write(picture: &Picture, file: &Path) -> Result<(), String> {
    let folder = file.parent().unwrap_or(Path::new(""));
    fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    picture.write(file)
}

fn copy(from: &Path, to: &Path) -> Result<(), String> {
    let folder = to.parent().unwrap_or(Path::new(""));
    fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    fs::copy(from, to)
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", from.display()))
}

/// The files of a row as (name in the source, place without `.png`), and what is done to them.
fn files(row: &Row) -> (Change, Vec<(String, String)>) {
    let (n, folder) = (row.number, row.folder);
    let spell = |name: &str, frame: usize| format!("spells/{folder}/{name}_{frame:02}");
    match row.shown {
        Use::Global => (
            Change::Oval,
            vec![(format!("GE{n}.png"), spell("global", 0))],
        ),
        Use::City => {
            let of = |f| (format!("CusEn{n}_{f}.png"), spell("city", f));
            (Change::CutOut, (0..CITY_FRAMES).map(of).collect())
        }
        Use::Field => {
            let file = (format!("ComEnch{n}.png"), spell("field", 0));
            (Change::Nothing, vec![file])
        }
        Use::Info => {
            let place = format!("battle_info/{folder}{n}_00");
            (Change::Nothing, vec![(format!("{folder}{n}.png"), place)])
        }
        Use::Cast => {
            let of = |f| (format!("{folder}_{f}.png"), spell("cast", f));
            (Change::Nothing, (0..usize::from(n)).map(of).collect())
        }
        Use::Unit => {
            let home = format!("art/units/{folder}");
            let map = (format!("ui{n}.png"), format!("{home}/picture_00"));
            let figures = (0..FACINGS * FIGURE_FRAMES).map(|i| {
                let (facing, frame) = (i / FIGURE_FRAMES, i % FIGURE_FRAMES);
                (
                    format!("u{n}x{}_{frame}.png", facing + 1),
                    format!("{home}/figure_{facing}_{frame:02}"),
                )
            });
            (Change::Banner, figures.chain([map]).collect())
        }
        Use::Portrait => {
            let place = format!("art/units/{folder}/portrait_00");
            (Change::Nothing, vec![(format!("Hero{n}.png"), place)])
        }
        Use::Townsfolk => {
            let of = |job: &str| {
                (
                    format!("{job}{n}.png"),
                    format!("townsfolk/{folder}_{job}_00"),
                )
            };
            (
                Change::Nothing,
                ["farmer", "worker", "rebel"].map(of).into(),
            )
        }
        Use::Peak => {
            let of = |f| (format!("CMount{}.png", f + 1), format!("{folder}_{f:02}"));
            (Change::CutOut, (0..usize::from(n)).map(of).collect())
        }
        // Those with a number of files that is not known, or with more to do.
        Use::Building | Use::Wizard | Use::Song => (Change::Nothing, Vec::new()),
    }
}

/// The frames of a building, as many as `there` knows.
fn building_files(row: &Row, there: &dyn Fn(&str) -> bool) -> Vec<(String, String)> {
    let (n, folder) = (row.number, row.folder);
    (0..)
        .map(|f| (format!("Building{n}_{f}.png"), f))
        .take_while(|(name, _)| there(name))
        .map(|(name, f)| (name, format!("buildings/{folder}_{f:02}")))
        .collect()
}

/// Writes one picture as `<home>/<place>.png`, changed on the way.
fn bring(file: &Path, change: Change, home: &Path, place: &str) -> Result<(), String> {
    let mut picture = Picture::read(file)?;
    match change {
        Change::Nothing => {}
        Change::Oval => picture.cut_to_oval(),
        Change::CutOut => picture.cut_out(),
        Change::Banner => {
            let mask = home.join(format!("{place}_banner.png"));
            write(&picture.banner(), &mask)?;
        }
    }
    write(&picture, &home.join(format!("{place}.png")))
}

/// Writes what the table in a mod's own folder ([`OWN_TABLE`]) lists, from the folder `from` of the player's copy, into the
/// mod's `assets-local/`. Returns how many pictures were written; one that is not there is refused by its name.
pub fn import_own(of_mod: &Path, from: &Path) -> Result<usize, String> {
    let table = of_mod.join(OWN_TABLE);
    let text = fs::read_to_string(&table).map_err(|e| format!("{}: {e}", table.display()))?;
    let source = Folder::read(from);
    let home = of_mod.join("assets-local");
    let mut written = 0;
    for (i, line) in text.lines().enumerate() {
        if line.starts_with('#') || line.is_empty() {
            continue;
        }
        let wrong = || format!("{}: line {} cannot be read", table.display(), i + 1);
        let cells: Vec<&str> = line.split('\t').collect();
        let &[shown, folder, number] = cells.as_slice() else {
            return Err(wrong());
        };
        let row = Row {
            of_mod: "",
            shown: Use::named(shown).ok_or_else(wrong)?,
            folder,
            number: number.parse().map_err(|_| wrong())?,
        };
        let (change, mut pictures) = files(&row);
        if row.shown == Use::Building {
            pictures = building_files(&row, &|name| source.get(name).is_some());
        }
        if pictures.is_empty() {
            return Err(wrong());
        }
        for (name, place) in pictures {
            let missing = || format!("{} has no {name}", from.display());
            bring(
                source.get(&name).ok_or_else(missing)?,
                change,
                &home,
                &place,
            )?;
            written += 1;
        }
    }
    Ok(written)
}

/// Writes the pictures and songs for each mod under `home(mod)`. Returns how many were written.
fn extract(sources: &Sources, home: &dyn Fn(&str) -> PathBuf) -> Result<usize, String> {
    let program = sources
        .windows
        .and_then(|w| child(w, "Data"))
        .map(|d| Folder::read(&d));
    let warlord = sources.warlord.map(Folder::read);
    let songs = sources.warlord.and_then(|w| child(w, "Music"));
    let songs = songs.map(|d| Folder::read(&d));
    let mut written = 0;
    let mut recordings = Vec::new();
    for row in rows() {
        let own = warlord.as_ref().filter(|_| row.of_mod == WARLORD);
        let find = |name: &str| {
            let folders = [own, program.as_ref()].into_iter().flatten();
            folders.into_iter().find_map(|s| s.get(name))
        };
        let (change, mut pictures) = files(&row);
        let (n, folder, home) = (row.number, row.folder, home(row.of_mod));
        match row.shown {
            Use::Building => pictures = building_files(&row, &|name| find(name).is_some()),
            Use::Song => {
                let wav = songs.as_ref().and_then(|s| s.get(&format!("{n}.wav")));
                let ogg = home.join("audio").join(format!("{folder}.ogg"));
                recordings.extend(wav.map(|w| (w.clone(), ogg)));
            }
            Use::Wizard => {
                if let (Some(own), Some(original)) = (own, sources.original) {
                    let read = |name: &str| match own.get(name) {
                        Some(file) => Picture::read(file),
                        None => Err(format!("the mod has no {name}")),
                    };
                    let place = home.join("art/wizards").join(folder);
                    let originals = original.join("art/wizards");
                    for (kind, frames) in crate::mod_wizard::pictures(n, &read, &originals)? {
                        for (frame, picture) in frames.iter().enumerate() {
                            write(picture, &place.join(format!("{kind}_{frame:02}.png")))?;
                            written += 1;
                        }
                    }
                }
            }
            _ => {}
        }
        for (name, place) in pictures {
            if let Some(file) = find(&name) {
                bring(file, change, &home, &place)?;
                written += 1;
            }
        }
    }
    written += menus(sources, warlord.as_ref(), home)?;
    if let Some(program) = &program {
        written += fortress(program, sources, home)?;
    }
    if let Some(dlc) = sources.dlc {
        written += from_dlc(dlc, home)?;
    }
    written += convert_all(&recordings, &mut |_, _| {})?;
    Ok(written)
}

/// The main menus of the mods for Windows, each cut in the title, which moves, and the background.
fn menus(
    sources: &Sources,
    warlord: Option<&Folder>,
    home: &dyn Fn(&str) -> PathBuf,
) -> Result<usize, String> {
    let optional = sources.windows.and_then(|w| child(w, "OptionalArt"));
    let still = optional.map(|d| Folder::read(&d));
    let still = still.as_ref().and_then(|f| f.get("mainscr.png"));
    let moving = (0..TITLE_FRAMES).map(|n| warlord?.get(&format!("mainscr{n:03}.png")));
    let mut written = 0;
    for (of_mod, pictures) in [
        (WARLORD, moving.collect()),
        (CASTER_II, vec![still; TITLE_FRAMES]),
    ] {
        let place = home(of_mod).join("screens/main_menu");
        for (frame, file) in pictures.into_iter().enumerate() {
            let Some(file) = file else {
                continue;
            };
            let whole = Picture::read(file)?;
            let title = whole.crop(0, 0, whole.width, TITLE_HEIGHT);
            write(&title, &place.join(format!("title_{frame:02}.png")))?;
            written += 1;
            if frame == 0 {
                let rest = whole.height.saturating_sub(TITLE_HEIGHT);
                let rest = whole.crop(0, TITLE_HEIGHT, whole.width, rest);
                write(&rest, &place.join("background_00.png"))?;
                written += 1;
            }
        }
    }
    Ok(written)
}

/// The tower that marks a wizard's fortress city on the map, cut out of the program's picture of such a city.
fn fortress(
    program: &Folder,
    sources: &Sources,
    home: &dyn Fn(&str) -> PathBuf,
) -> Result<usize, String> {
    let files = (
        program.get("city_0_fortress.png"),
        program.get("city_0.png"),
    );
    let (Some(with), Some(without)) = files else {
        return Ok(0);
    };
    let (with, without) = (Picture::read(with)?, Picture::read(without)?);
    let (left, top, width, height) = TOWER;
    let mut tower = with.without(&without);
    for (i, pixel) in tower.pixels.iter_mut().enumerate() {
        let (x, y) = (i % with.width, i / with.width);
        if !(left..left + width).contains(&x) || !(top..top + height).contains(&y) {
            *pixel = [0; 4];
        }
    }
    let mods = [Some(CASTER_II), sources.warlord.map(|_| WARLORD)];
    let mods = mods.into_iter().flatten();
    let mut written = 0;
    for of_mod in mods {
        let place = home(of_mod).join("art/map/locations/fortress_tower_00.png");
        write(&tower, &place)?;
        written += 1;
    }
    Ok(written)
}

fn dlc_rows() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    let lines = DLC_TABLE.lines().filter(|l| !l.starts_with('#'));
    lines.filter_map(|l| {
        let mut cells = l.split('\t');
        Some((cells.next()?, cells.next()?, cells.next()?))
    })
}

/// Copies the pictures of `tables/dlc_art.tsv` out of the extracted DLC.
fn from_dlc(dlc: &Path, home: &dyn Fn(&str) -> PathBuf) -> Result<usize, String> {
    let mut folders: HashMap<PathBuf, Vec<String>> = HashMap::new();
    let mut written = 0;
    for (of_mod, from, to) in dlc_rows() {
        let home = home(of_mod);
        if from.ends_with(".png") {
            copy(&dlc.join(from), &home.join(to))?;
            written += 1;
            continue;
        }
        let from = dlc.join(from);
        let folder = from.parent().unwrap_or(dlc);
        let there = folders.entry(folder.to_path_buf()).or_insert_with(|| {
            let entries = fs::read_dir(folder).into_iter().flatten().flatten();
            entries
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .filter(|n| n.ends_with(".png"))
                .collect()
        });
        let start = from.file_name().unwrap_or_default().to_string_lossy();
        for name in there.iter() {
            let rest = name.strip_prefix(&*start).filter(|r| r.starts_with('_'));
            if let Some(rest) = rest {
                copy(&folder.join(name), &home.join(format!("{to}{rest}")))?;
                written += 1;
            }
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
            pixels: vec![[0, 0, 0, 255]; 16],
        };
        for i in [5, 6, 9, 10] {
            picture.pixels[i] = colour;
        }
        picture.write(file).unwrap();
    }

    fn sources<'a>(windows: Option<&'a Path>, warlord: Option<&'a Path>) -> Sources<'a> {
        Sources {
            windows,
            warlord,
            ..Sources::default()
        }
    }

    fn number(of_mod: &str, shown: Use) -> (&'static str, u16) {
        let row = rows().find(|r| r.of_mod == of_mod && r.shown == shown);
        row.map(|r| (r.folder, r.number)).unwrap()
    }

    #[test]
    fn a_mods_own_table_brings_its_pictures_into_its_own_folder() {
        let from = temp("own-from");
        let of_mod = temp("own-mod");
        fs::create_dir_all(&of_mod).unwrap();
        for job in ["farmer", "worker", "rebel"] {
            put(&from.join(format!("{job}9.png")), [9, 9, 9, 255]);
        }
        put(&from.join("Building7_0.png"), [1, 2, 3, 255]);
        let table = |text: &str| fs::write(of_mod.join(OWN_TABLE), text).unwrap();
        table("# use\tfolder\tnumber\ntownsfolk\tsome\t9\nbuilding\thut\t7\n");
        assert_eq!(import_own(&of_mod, &from), Ok(4));
        let home = of_mod.join("assets-local");
        assert!(home.join("townsfolk/some_worker_00.png").exists());
        assert!(home.join("buildings/hut_00.png").exists());
        table("townsfolk\tsome\t8\n");
        let refused = import_own(&of_mod, &from).unwrap_err();
        assert!(refused.contains("farmer8.png"), "{refused}");
        table("nothing\tsome\t8\n");
        assert!(import_own(&of_mod, &from).unwrap_err().contains("line 1"));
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
        put(&own.join(MARK), [3, 3, 3, 255]);
        put(&data.join("CusEn1_0.png"), [3, 3, 3, 255]);
        put(&own.join("CusEn1_0.png"), [3, 3, 3, 255]);
        let game = root.join("game");
        assert_eq!(find_warlord(&game), Some(own.clone()));
        assert_eq!(find_warlord(&data), None);
        let home = |of_mod: &str| root.join("out").join(of_mod);
        let written = extract(&sources(Some(&game), Some(&own)), &home).unwrap();
        assert_eq!(written, 4, "two scenes, a city picture and the portrait");
        for (of_mod, shade) in [(WARLORD, 2), (both.of_mod, 1)] {
            let made = home(of_mod).join("spells").join(both.folder);
            let picture = Picture::read(&made.join("global_00.png")).unwrap();
            assert_eq!(picture.pixels[5][0], shade, "{of_mod}");
            assert_eq!(picture.pixels[0][3], 0, "the corner is cut away");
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
        assert_eq!(extract(&sources(None, Some(&root)), &home), Ok(CITY_FRAMES));
        let made = root.join("out/spells").join(folder).join("city_00.png");
        let picture = Picture::read(&made).unwrap();
        let clear = picture.pixels.iter().filter(|p| p[3] == 0).count();
        assert_eq!(clear, 12, "all but the middle");
    }

    #[test]
    fn a_file_that_is_no_picture_is_named() {
        let root = temp("broken");
        let (_, n) = number(WARLORD, Use::Field);
        fs::write(root.join(format!("ComEnch{n}.png")), "no picture").unwrap();
        let why = extract(&sources(None, Some(&root)), &|_| root.join("out")).unwrap_err();
        assert!(why.contains(&format!("ComEnch{n}.png")), "{why}");
    }

    #[test]
    fn a_unit_gets_its_figures_its_map_picture_and_their_masks_and_a_building_all_its_frames() {
        let root = temp("unit");
        fs::create_dir_all(root.join("units")).unwrap();
        let (unit, n) = number(WARLORD, Use::Unit);
        let green = [0, 188, 0, 255];
        put(&root.join(format!("units/U{n}x1_2.png")), green);
        put(&root.join(format!("ui{n}.png")), [1, 1, 1, 255]);
        let (building, b) = number(WARLORD, Use::Building);
        for frame in 0..3 {
            put(&root.join(format!("building{b}_{frame}.png")), green);
        }
        let out = root.join("out");
        assert_eq!(
            extract(&sources(None, Some(&root)), &|_| out.clone()),
            Ok(5)
        );
        let folder = out.join("art/units").join(unit);
        let mask = Picture::read(&folder.join("figure_0_02_banner.png")).unwrap();
        assert_eq!(mask.pixels.iter().filter(|p| p[0] > 0).count(), 4);
        assert!(folder.join("picture_00.png").is_file());
        assert!(out.join(format!("buildings/{building}_02.png")).is_file());
    }

    #[test]
    fn the_dlc_is_known_by_its_files_and_its_pictures_go_to_the_mods() {
        let root = temp("dlc");
        let game = root.join("store/DLC");
        fs::create_dir_all(&game).unwrap();
        fs::write(game.join("FONTS.LBX"), "").unwrap();
        assert_eq!(find_dlc(&root.join("store")), None);
        fs::write(game.join("CASTEROFMAGIC.HTML"), "").unwrap();
        assert_eq!(find_dlc(&root.join("store")), Some(game));
        let loose = root.join("loose");
        let mut places = std::collections::BTreeSet::new();
        for (of_mod, from, to) in dlc_rows() {
            assert!(places.insert((of_mod, to)), "{of_mod} {to} twice");
            let name = if from.ends_with(".png") {
                from.to_string()
            } else {
                format!("{from}_00.png")
            };
            copy(&root.join("store/DLC/FONTS.LBX"), &loose.join(name)).unwrap();
        }
        let from = Sources {
            dlc: Some(&loose),
            ..Sources::default()
        };
        let out = root.join("out");
        assert_eq!(extract(&from, &|m| out.join(m)), Ok(places.len()));
    }
}
