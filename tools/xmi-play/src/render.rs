//! Rendering one song on a fresh emulated unit.

use std::path::{Path, PathBuf};

use mt32_rs::analog::AnalogMode;
use mt32_rs::engine::Engine;
use mt32_rs::midi::{Parser, Sink};

use crate::xmi::{self, Library, Timing};

/// The two ROM files the renderer reads (the new revision).
pub const CONTROL_ROM: &str = "mt32_ctrl_2_07.rom";
pub const PCM_ROM: &str = "mt32_pcm.rom";

/// The ROMs and the timbre library, read once; the library is checked whole when read.
pub struct Unit {
    pub control: Vec<u8>,
    pub pcm: Vec<u8>,
    pub library: Library,
}

impl Unit {
    /// Read the ROMs from `roms` and the timbre library from `timbres`.
    pub fn read(roms: &Path, timbres: &Path) -> Result<Unit, String> {
        let read =
            |p: PathBuf| std::fs::read(&p).map_err(|e| format!("cannot read {}: {e}", p.display()));
        let library = Library::read(&read(timbres.to_path_buf())?)
            .map_err(|e| format!("{}: {e}", timbres.display()))?;
        Ok(Unit {
            control: read(roms.join(CONTROL_ROM))?,
            pcm: read(roms.join(PCM_ROM))?,
            library,
        })
    }
}

/// What the rendering of one song used and what it had to leave out.
#[derive(Debug, Default)]
pub struct Report {
    /// The timbres put into the unit: (patch, bank, slot, name).
    pub uploaded: Vec<(u8, u8, usize, String)>,
    /// Rhythm keys that keep the unit's own sound (the library has no timbre for them).
    pub rhythm_own: Vec<u8>,
    pub tempo_events: usize,
    /// Everything dropped or replaced by a default: the reader's, the setup's and the program
    /// changes'.
    pub warnings: Vec<String>,
}

impl Report {
    /// One line for the console: what was uploaded and what the unit's own sounds stand in for.
    pub fn summary(&self, timing: Timing) -> String {
        let names: Vec<&str> = self.uploaded.iter().map(|u| u.3.as_str()).collect();
        let tempo = match (timing, self.tempo_events) {
            (_, 0) => String::new(),
            (Timing::Fixed, n) => format!(", {n} tempo events ignored (fixed 120 Hz)"),
            (Timing::TempoEvents, n) => format!(", {n} tempo events applied"),
        };
        format!(
            "{} timbres uploaded ({}), {} rhythm keys with the unit's own sound{tempo}, {} warnings",
            self.uploaded.len(),
            names.join(", "),
            self.rhythm_own.len(),
            self.warnings.len()
        )
    }
}

/// A rendered song.
pub struct Rendered {
    pub samples: Vec<(i16, i16)>,
    pub rate: u32,
    pub events: usize,
    pub report: Report,
}

/// How to render.
#[derive(Debug, Clone, Copy)]
pub struct Options {
    pub sequence: usize,
    pub timing: Timing,
    /// Print the timbres and every event.
    pub verbose: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            sequence: 0,
            timing: Timing::Fixed,
            verbose: false,
        }
    }
}

/// Hands the parser's messages to the engine and keeps what the parser had to drop: every message
/// is built here, so a dropped one is a bug of this program, not of the song.
struct Checked<'a> {
    engine: &'a mut Engine,
    dropped: Vec<&'static str>,
}

impl Sink for Checked<'_> {
    fn short_message(&mut self, message: u32) {
        self.engine.play_msg(message);
    }
    fn sysex(&mut self, frame: &[u8]) {
        self.engine.play_sysex(frame);
    }
    fn dropped(&mut self, what: &'static str) {
        self.dropped.push(what);
    }
}

/// Where timbre memory starts in the emulation's table of timbres (banks A and B come first).
const MEMORY_TIMBRES: usize = 128;

/// Apply the setup at once and read the unit's memory back: every uploaded timbre must be in its
/// slot and its patch must point at it, or the song would play other sounds. The unit clamps each
/// parameter to its range, as the real one does: a parameter byte that reads back lower than it was
/// sent is a value out of range in the library, returned as a warning; a name that differs, or any
/// other difference, means the message did not land and is an error.
fn upload(engine: &mut Engine, setup: &xmi::Setup) -> Result<Vec<String>, String> {
    for message in &setup.messages {
        engine.play_sysex_now(message);
    }
    let memory = engine.memory();
    let mut warnings = Vec::new();
    for u in &setup.uploaded {
        let landed = memory.bank_timbre(MEMORY_TIMBRES + u.slot);
        for (at, (&got, &sent)) in landed.iter().zip(&u.timbre).enumerate() {
            if got == sent {
                continue;
            }
            let what = format!(
                "timbre patch {} bank {} ({}), byte {at} ({})",
                u.patch,
                u.bank,
                u.name,
                timbre_byte(at)
            );
            if got < sent && at >= 10 {
                warnings.push(format!("{what}: the unit clamps {sent} to {got}"));
            } else {
                return Err(format!(
                    "{what} did not land in slot {}: it reads {got:#04x}, {sent:#04x} was sent",
                    u.slot
                ));
            }
        }
        let patch = memory.patch(usize::from(u.patch));
        if patch != xmi::patch_entry(u.slot) {
            return Err(format!(
                "patch {} does not point at slot {}: patch memory reads {patch:02x?}",
                u.patch, u.slot
            ));
        }
    }
    Ok(warnings)
}

/// Which part of an MT-32 timbre byte `at` belongs to: the common part (name, structures, partial
/// mute, envelope mode) or a partial's parameter.
fn timbre_byte(at: usize) -> String {
    match at {
        0..=9 => "name".into(),
        10..=13 => "common".into(),
        _ => {
            let (partial, param) = ((at - 14) / 58 + 1, (at - 14) % 58);
            let group = match param {
                0..=4 => "WG",
                5..=13 => "pitch envelope",
                14..=16 => "pitch LFO",
                17..=30 => "TVF",
                _ => "TVA",
            };
            format!("partial {partial}, {group} parameter {param}")
        }
    }
}

/// Render a song of the song file `song` on a fresh unit.
pub fn render(unit: &Unit, song: &Path, options: Options) -> Result<Rendered, String> {
    let bytes = std::fs::read(song).map_err(|e| format!("cannot read {}: {e}", song.display()))?;
    let file = xmi::parse(&bytes, options.sequence, options.timing)?;
    let setup = xmi::timbre_setup(&file.timbres, &unit.library);
    let mut warnings = file.warnings.clone();
    warnings.extend(setup.warnings.iter().cloned());
    warnings.extend(xmi::program_warnings(&file, &setup));
    if options.verbose {
        for u in &setup.uploaded {
            println!(
                "timbre patch {} bank {}: {:?} in slot {}",
                u.patch, u.bank, u.name, u.slot
            );
        }
        if !setup.rhythm_own.is_empty() {
            println!(
                "rhythm keys with the unit's own sound: {:?}",
                setup.rhythm_own
            );
        }
    }
    let mut engine = Engine::open_with_analog(&unit.control, &unit.pcm, AnalogMode::Accurate)
        .map_err(|e| format!("the ROMs are not usable: {e}"))?;
    warnings.extend(upload(&mut engine, &setup)?);
    let mut parser = Parser::new();
    let rate = engine.output_sample_rate();
    let mut samples: Vec<(i16, i16)> = Vec::new();
    let render = |engine: &mut Engine, frames: usize, samples: &mut Vec<(i16, i16)>| {
        let at = samples.len();
        samples.resize(at + frames, (0, 0));
        engine.render(&mut samples[at..]);
    };
    for event in &file.events {
        let due = (event.seconds * f64::from(rate)) as usize;
        if due > samples.len() {
            render(&mut engine, due - samples.len(), &mut samples);
        }
        if options.verbose {
            println!("{:8.3}s {:02x?}", event.seconds, event.bytes);
        }
        let mut sink = Checked {
            engine: &mut engine,
            dropped: Vec::new(),
        };
        parser.parse(&event.bytes, &mut sink);
        if !sink.dropped.is_empty() {
            return Err(format!(
                "the MIDI parser dropped the message {:02x?} at {:.3} s: {}",
                event.bytes,
                event.seconds,
                sink.dropped.join(", ")
            ));
        }
    }
    render(&mut engine, 3 * rate as usize, &mut samples); // the release and the reverb
    Ok(Rendered {
        samples,
        rate,
        events: file.events.len(),
        report: Report {
            uploaded: setup
                .uploaded
                .iter()
                .map(|u| (u.patch, u.bank, u.slot, u.name.clone()))
                .collect(),
            rhythm_own: setup.rhythm_own.clone(),
            tempo_events: file.tempo_events,
            warnings,
        },
    })
}

/// The `.xmi` files of a folder, sorted.
pub fn xmi_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut songs: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|e| format!("cannot read {}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("xmi")))
        .collect();
    songs.sort();
    if songs.is_empty() {
        return Err(format!("no .xmi files in {}", dir.display()));
    }
    Ok(songs)
}

/// A 16-bit stereo PCM WAV file.
pub fn wav_bytes(samples: &[(i16, i16)], rate: u32) -> Vec<u8> {
    let data = (samples.len() * 4) as u32;
    let mut b = Vec::with_capacity(44 + data as usize);
    b.extend(b"RIFF");
    b.extend((36 + data).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes()); // PCM
    b.extend(2u16.to_le_bytes()); // channels
    b.extend(rate.to_le_bytes());
    b.extend((rate * 4).to_le_bytes());
    b.extend(4u16.to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(data.to_le_bytes());
    for (l, r) in samples {
        b.extend(l.to_le_bytes());
        b.extend(r.to_le_bytes());
    }
    b
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wav_header_describes_stereo_16_bit_pcm() -> Result<(), Box<dyn std::error::Error>> {
        let wav = wav_bytes(&[(1, -1), (2, -2)], 32_000);
        assert_eq!(&wav[0..4], b"RIFF");
        assert_eq!(u32::from_le_bytes(wav[4..8].try_into()?), 36 + 8);
        assert_eq!(u16::from_le_bytes(wav[22..24].try_into()?), 2, "channels");
        assert_eq!(u32::from_le_bytes(wav[24..28].try_into()?), 32_000);
        assert_eq!(u32::from_le_bytes(wav[28..32].try_into()?), 128_000);
        assert_eq!(u32::from_le_bytes(wav[40..44].try_into()?), 8);
        assert_eq!(wav.len(), 44 + 8);
        assert_eq!(&wav[44..48], &[1, 0, 255, 255]);
        Ok(())
    }

    #[test]
    fn songs_are_listed_sorted_and_an_empty_folder_is_an_error() {
        let dir = std::env::temp_dir().join(format!("xmi_play_list_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(xmi_files(&dir).is_err());
        for name in ["b.xmi", "a.XMI", "c.txt"] {
            std::fs::write(dir.join(name), b"").unwrap();
        }
        let names: Vec<String> = xmi_files(&dir)
            .unwrap()
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["a.XMI", "b.xmi"]);
    }
}
