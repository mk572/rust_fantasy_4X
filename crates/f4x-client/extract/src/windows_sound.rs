//! The recordings of Caster of Magic for Windows, written under the original's names (`docs/sound.md`).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::thread;

const SONGS: &str = include_str!("../tables/windows_song.tsv");
/// The effects are the original's sound files one after another, each with its number of entries.
const EFFECTS: [(&str, u16); 3] = [("soundfx", 119), ("newsound", 21), ("cmbtsnd", 8)];

fn songs() -> impl Iterator<Item = (u16, u16)> {
    SONGS
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let (windows, original) = l.split_once('\t')?;
            Some((windows.parse().ok()?, original.parse().ok()?))
        })
}

pub(crate) fn child(dir: &Path, name: &str) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    entries.flatten().map(|e| e.path()).find(|p| {
        p.is_dir()
            && p.file_name()
                .is_some_and(|n| n.to_string_lossy().eq_ignore_ascii_case(name))
    })
}

fn folders(dir: &Path) -> Option<(PathBuf, PathBuf)> {
    let data = child(dir, "Data")?;
    Some((child(&data, "Music")?, child(&data, "Sound")?))
}

/// The Windows version's folder: `dir` itself or a folder in it.
pub fn find(dir: &Path) -> Option<PathBuf> {
    if folders(dir).is_some() {
        return Some(dir.to_path_buf());
    }
    let mut inside: Vec<PathBuf> = fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| folders(p).is_some())
        .collect();
    inside.sort();
    inside.into_iter().next()
}

fn numbered(dir: &Path) -> Result<BTreeMap<u16, PathBuf>, String> {
    let entries = fs::read_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("wav")))
        .filter_map(|p| Some((p.file_stem()?.to_str()?.parse().ok()?, p.clone())))
        .collect())
}

struct Wav {
    rate: u32,
    channels: Vec<Vec<f32>>,
}

/// Reads uncompressed sound of 8 or 16 bits.
fn parse_wav(bytes: &[u8]) -> Result<Wav, String> {
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("not a wav file".into());
    }
    let mut rest = bytes.get(12..).unwrap_or_default();
    let mut format = None;
    while let Some((head, body)) = rest.split_at_checked(8) {
        let size = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        let chunk = body.get(..size.min(body.len())).unwrap_or_default();
        match &head[..4] {
            b"fmt " => {
                let word = |i: usize| match chunk.get(i..i + 2) {
                    Some(b) => Ok(u16::from_le_bytes([b[0], b[1]])),
                    None => Err("its format is cut short".to_string()),
                };
                let rate = u32::from(word(4)?) | u32::from(word(6)?) << 16;
                format = Some((word(0)?, usize::from(word(2)?), rate, word(14)?));
            }
            b"data" => {
                let samples: Vec<f32> = match format {
                    Some((1, _, _, 8)) => chunk
                        .iter()
                        .map(|&b| (f32::from(b) - 128.0) / 128.0)
                        .collect(),
                    Some((1, _, _, 16)) => chunk
                        .as_chunks::<2>()
                        .0
                        .iter()
                        .map(|b| f32::from(i16::from_le_bytes(*b)) / 32_768.0)
                        .collect(),
                    _ => return Err("not plain sound of 8 or 16 bits".into()),
                };
                let (count, rate) = format.map_or((0, 0), |f| (f.1, f.2));
                if count == 0 {
                    return Err("a sound with no channels".into());
                }
                let frames = samples.len() / count;
                let channels = (0..count)
                    .map(|c| {
                        samples
                            .iter()
                            .skip(c)
                            .step_by(count)
                            .take(frames)
                            .copied()
                            .collect()
                    })
                    .collect();
                return Ok(Wav { rate, channels });
            }
            _ => {}
        }
        rest = body.get(size + size % 2..).unwrap_or_default();
    }
    Err("it has no sound in it".into())
}

fn convert(wav: &Path, target: &Path) -> Result<(), String> {
    let bytes = fs::read(wav).map_err(|e| format!("{}: {e}", wav.display()))?;
    let sound = parse_wav(&bytes).map_err(|e| format!("{}: {e}", wav.display()))?;
    crate::ogg::encode(sound.rate, &sound.channels, target)
}

/// Writes the songs and effects of the folder [`find`] gave as OGG under `out`, by the original's numbers. Files the
/// folder lacks are left out. Returns how many were written.
pub fn extract(
    windows: &Path,
    out: &Path,
    progress: &mut dyn FnMut(usize, usize),
) -> Result<usize, String> {
    let (music, sound) = folders(windows).ok_or_else(|| {
        format!(
            "{} has no folders Data/Music and Data/Sound",
            windows.display()
        )
    })?;
    let (music, sound) = (numbered(&music)?, numbered(&sound)?);
    let mut jobs: Vec<(PathBuf, PathBuf)> = Vec::new();
    for (number, ours) in songs() {
        if let Some(wav) = music.get(&number) {
            jobs.push((wav.clone(), out.join(format!("music/{ours:03}.ogg"))));
        }
    }
    let mut first = 0;
    for (folder, count) in EFFECTS {
        for entry in 0..count {
            if let Some(wav) = sound.get(&(first + entry)) {
                jobs.push((wav.clone(), out.join(format!("{folder}/{entry:03}.ogg"))));
            }
        }
        first += count;
    }
    if jobs.is_empty() {
        return Err(format!("{} has no sounds", windows.display()));
    }
    convert_all(&jobs, progress)
}

/// Writes each wav file as OGG, several at a time. Returns how many.
pub(crate) fn convert_all(
    jobs: &[(PathBuf, PathBuf)],
    progress: &mut dyn FnMut(usize, usize),
) -> Result<usize, String> {
    for (_, target) in jobs {
        let dir = target.parent().unwrap_or(Path::new(""));
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let problem: Mutex<Option<String>> = Mutex::new(None);
    let failed = || problem.lock().map_or(true, |p| p.is_some());
    let work = || {
        while let Some((wav, target)) = jobs.get(next.fetch_add(1, Ordering::Relaxed)) {
            if failed() {
                return;
            }
            match convert(wav, target) {
                Ok(()) => {
                    done.fetch_add(1, Ordering::Relaxed);
                }
                Err(why) => {
                    if let Ok(mut p) = problem.lock() {
                        p.get_or_insert(why);
                    }
                }
            }
        }
    };
    // Half of the cores, so that the computer stays usable.
    let workers = thread::available_parallelism().map_or(1, |n| n.get().div_ceil(2));
    thread::scope(|scope| {
        let running: Vec<_> = (0..workers).map(|_| scope.spawn(work)).collect();
        while running.iter().any(|w| !w.is_finished()) {
            progress(done.load(Ordering::Relaxed), jobs.len());
            thread::sleep(std::time::Duration::from_millis(50));
        }
    });
    match problem.into_inner() {
        Ok(None) => Ok(done.into_inner()),
        Ok(Some(why)) => Err(why),
        Err(e) => Err(e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::{wav_bytes, Clip};

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("f4x_windows_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn clip() -> Vec<u8> {
        wav_bytes(&Clip {
            rate: 8_000,
            samples: vec![128; 800],
        })
    }

    #[test]
    fn no_song_is_named_twice_on_either_side() {
        let table: Vec<_> = songs().collect();
        assert_eq!(
            table.len(),
            SONGS.lines().filter(|l| !l.starts_with('#')).count()
        );
        let windows: std::collections::BTreeSet<_> = table.iter().map(|s| s.0).collect();
        let original: std::collections::BTreeSet<_> = table.iter().map(|s| s.1).collect();
        assert_eq!((windows.len(), original.len()), (table.len(), table.len()));
    }

    #[test]
    fn the_folder_is_found_itself_or_one_level_down() {
        let root = temp("find");
        assert_eq!(find(&root), None);
        let game = root.join("game");
        for folder in ["data/MUSIC", "data/Sound"] {
            fs::create_dir_all(game.join(folder)).unwrap();
        }
        assert_eq!(find(&game), Some(game.clone()));
        assert_eq!(find(&root), Some(game));
    }

    #[test]
    fn each_file_gets_the_originals_number_and_a_missing_one_is_left_out() {
        let root = temp("extract");
        let (song, ours) = songs().next().unwrap();
        for folder in ["Data/Music", "Data/Sound"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        fs::write(root.join(format!("Data/Music/{song}.wav")), clip()).unwrap();
        // The first entry of the second file follows the last of the first.
        fs::write(
            root.join(format!("Data/Sound/{:03}.WAV", EFFECTS[0].1)),
            clip(),
        )
        .unwrap();
        let out = root.join("out");
        assert_eq!(extract(&root, &out, &mut |_, _| {}), Ok(2));
        assert!(out.join(format!("music/{ours:03}.ogg")).is_file());
        assert!(out.join(EFFECTS[1].0).join("000.ogg").is_file());
    }

    #[test]
    fn a_damaged_file_is_named() {
        let root = temp("damaged");
        let (song, _) = songs().next().unwrap();
        for folder in ["Data/Music", "Data/Sound"] {
            fs::create_dir_all(root.join(folder)).unwrap();
        }
        let name = format!("{song}.wav");
        fs::write(root.join("Data/Music").join(&name), b"nothing").unwrap();
        let why = extract(&root, &root.join("out"), &mut |_, _| {}).unwrap_err();
        assert!(why.contains(&name), "{why}");
    }

    #[test]
    fn two_channels_of_16_bits_are_read_apart() {
        let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0".to_vec();
        for word in [1u16, 2, 44_100, 0, 0, 0, 4, 16] {
            wav.extend(word.to_le_bytes());
        }
        wav.extend(b"LIST\x01\0\0\0x\0data\x08\0\0\0");
        for sample in [16_384i16, -16_384, 0, 8_192] {
            wav.extend(sample.to_le_bytes());
        }
        let sound = parse_wav(&wav).unwrap();
        assert_eq!(sound.rate, 44_100);
        assert_eq!(sound.channels, [vec![0.5, 0.0], vec![-0.5, 0.25]]);
        assert!(parse_wav(&wav[..30]).is_err());
    }
}
