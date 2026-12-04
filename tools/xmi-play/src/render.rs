//! Rendering one song on a fresh emulated unit.

use std::path::{Path, PathBuf};

use std::collections::BTreeMap;

use mt32_rs::analog::AnalogMode;
use mt32_rs::engine::Engine;
use mt32_rs::memory::Memory;
use mt32_rs::midi::{Parser, Sink};

use crate::driver::Driver;
use crate::xmi::{self, Event, Library, Timing};

/// The two ROM files the renderer reads (the new revision).
pub const CONTROL_ROM: &str = "mt32_ctrl_2_07.rom";
pub const PCM_ROM: &str = "mt32_pcm.rom";
/// The ROMs and the timbre library, read once; the library is checked whole when read, and the
/// game's startup setup (`startup`) applied once to check it.
pub struct Unit {
    pub control: Vec<u8>,
    pub pcm: Vec<u8>,
    pub library: Library,
    /// Whether the game's startup setup is applied before every song; without it the songs play on
    /// the unit as it comes out of reset.
    pub startup: bool,
    /// The timbres the startup setup puts into the unit: (slot, patch, bank, name).
    pub startup_timbres: Vec<(usize, u8, u8, String)>,
    /// What the startup setup could not do as asked. The same before every song, so kept here once.
    pub startup_warnings: Vec<String>,
}

impl Unit {
    /// Read the ROMs from `roms` and the timbre library from `timbres`; `startup` applies the game's
    /// startup setup before every song.
    pub fn read(roms: &Path, timbres: &Path, startup: bool) -> Result<Unit, String> {
        let read =
            |p: PathBuf| std::fs::read(&p).map_err(|e| format!("cannot read {}: {e}", p.display()));
        let library = Library::read(&read(timbres.to_path_buf())?)
            .map_err(|e| format!("{}: {e}", timbres.display()))?;
        let mut unit = Unit {
            control: read(roms.join(CONTROL_ROM))?,
            pcm: read(roms.join(PCM_ROM))?,
            library,
            startup,
            startup_timbres: Vec::new(),
            startup_warnings: Vec::new(),
        };
        if unit.startup {
            let mut engine = unit.engine()?;
            let mut play = Play::default();
            play.start(&unit, &mut engine, false);
            let mut warnings = std::mem::take(&mut play.driver.warnings);
            warnings.extend(play.check(engine.memory())?);
            unit.startup_timbres = play
                .driver
                .slots
                .iter()
                .enumerate()
                .map(|(i, s)| (i, s.patch, s.bank, s.name.clone()))
                .collect();
            unit.startup_warnings = warnings;
        }
        Ok(unit)
    }

    /// One line for the console: what the startup song sets up.
    pub fn startup_summary(&self) -> String {
        if !self.startup {
            return "no startup setup: the songs play on the unit as it comes out of reset".into();
        }
        let names: Vec<&str> = self.startup_timbres.iter().map(|t| t.3.as_str()).collect();
        format!(
            "the startup setup: {} timbres in slots 0 to {} ({}), {} warnings",
            names.len(),
            names.len().saturating_sub(1),
            names.join(", "),
            self.startup_warnings.len()
        )
    }

    fn engine(&self) -> Result<Engine, String> {
        Engine::open_with_analog(&self.control, &self.pcm, AnalogMode::Accurate)
            .map_err(|e| format!("the ROMs are not usable: {e}"))
    }
}

/// What the rendering of one song used and what it had to leave out.
#[derive(Debug, Default)]
pub struct Report {
    /// The slots the startup setup filled before the song's timbres.
    pub startup_slots: usize,
    /// The song's timbres put into the unit: (patch, bank, slot, name).
    pub installed: Vec<(u8, u8, usize, String)>,
    /// The rhythm keys the song names (bank 127): they sound as the rhythm setup has them.
    pub rhythm_keys: Vec<u8>,
    pub tempo_events: usize,
    /// Everything dropped or replaced by a default: the reader's, the driver's and the unit's.
    pub warnings: Vec<String>,
}

impl Report {
    /// One line for the console: what was installed and what the unit's own sounds stand in for.
    pub fn summary(&self, timing: Timing) -> String {
        let names: Vec<&str> = self.installed.iter().map(|u| u.3.as_str()).collect();
        let tempo = match (timing, self.tempo_events) {
            (_, 0) => String::new(),
            (Timing::Fixed, n) => format!(", {n} tempo events ignored (fixed 120 Hz)"),
            (Timing::TempoEvents, n) => format!(", {n} tempo events applied"),
        };
        let setup = if self.startup_slots == 0 {
            "the unit's factory rhythm setup".to_string()
        } else {
            format!(
                "the startup rhythm setup, after its {} timbres",
                self.startup_slots
            )
        };
        format!(
            "{} timbres installed ({}), {} rhythm keys from {setup}{tempo}, {} warnings",
            self.installed.len(),
            names.join(", "),
            self.rhythm_keys.len(),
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

/// The songs played on one unit through the driver, and every SysEx the unit got, to read back.
#[derive(Default)]
struct Play {
    driver: Driver,
    parser: Parser,
    sent: Vec<Vec<u8>>,
}

impl Play {
    /// Install a song's timbres at once (the game does it before the song starts).
    fn install(&mut self, unit: &Unit, engine: &mut Engine, timbres: &[(u8, u8)], verbose: bool) {
        for message in self.driver.install(timbres, &unit.library) {
            if verbose {
                println!("install {:02x?}", &message[..8]);
            }
            engine.play_sysex_now(&message);
            self.sent.push(message);
        }
    }

    /// Play the events of a song into `samples`, from where it is.
    fn events(
        &mut self,
        engine: &mut Engine,
        events: &[Event],
        samples: &mut Vec<(i16, i16)>,
        verbose: bool,
    ) -> Result<(), String> {
        let rate = engine.output_sample_rate();
        let start = samples.len();
        for event in events {
            let due = start + (event.seconds * f64::from(rate)) as usize;
            if due > samples.len() {
                render_frames(engine, due - samples.len(), samples);
            }
            for message in self.driver.message(&event.bytes) {
                if verbose {
                    let by = if message == event.bytes {
                        ""
                    } else {
                        " (driver)"
                    };
                    println!("{:8.3}s {message:02x?}{by}", event.seconds);
                }
                let mut sink = Checked {
                    engine,
                    dropped: Vec::new(),
                };
                self.parser.parse(&message, &mut sink);
                if !sink.dropped.is_empty() {
                    return Err(format!(
                        "the MIDI parser dropped the message {message:02x?} at {:.3} s: {}",
                        event.seconds,
                        sink.dropped.join(", ")
                    ));
                }
                if message.first() == Some(&0xf0) {
                    self.sent.push(message);
                }
            }
        }
        Ok(())
    }

    /// Apply the game's startup setup, if the unit has it, and render a second after it, into
    /// nothing: the game does it long before any music.
    fn start(&mut self, unit: &Unit, engine: &mut Engine, verbose: bool) {
        if !unit.startup {
            return;
        }
        for message in self.driver.start(&unit.library) {
            if verbose {
                println!("startup {:02x?}", &message[..message.len().min(12)]);
            }
            engine.play_sysex_now(&message);
            self.sent.push(message);
        }
        // A second of silence, into nothing, before the song: the unit settles after the setup.
        let second = engine.output_sample_rate() as usize;
        render_frames(engine, second, &mut Vec::new());
    }

    /// Read back every byte of every SysEx the unit got, as the last message left it. A byte that
    /// reads back lower than it was sent is a value the unit clamps to its range, as the real one
    /// does: a warning. A byte outside the unit's memory is dropped by the unit: a warning. Anything
    /// else means a message did not land: an error.
    fn check(&self, memory: &mut Memory) -> Result<Vec<String>, String> {
        let mut expected = BTreeMap::new();
        let mut warnings = Vec::new();
        for message in &self.sent {
            match xmi::dt1_parts(message) {
                Some((at, data)) => {
                    for (i, &b) in data.iter().enumerate() {
                        expected.insert(at + i, b);
                    }
                }
                None => warnings.push(format!(
                    "the SysEx message {:02x?} is not a DT1 to the unit: not read back",
                    &message[..message.len().min(8)]
                )),
            }
        }
        let mut outside = Vec::new();
        for (&at, &sent) in &expected {
            let mut got = [0u8];
            if memory.read(at as u32, &mut got) == 0 {
                outside.push(at);
                continue;
            }
            let got = got[0];
            if got == sent {
                continue;
            }
            let what = self.describe(at);
            if got < sent && !what.contains("(name)") {
                warnings.push(format!("{what}: the unit clamps {sent} to {got}"));
            } else {
                return Err(format!(
                    "{what} did not land: it reads {got:#04x}, {sent:#04x} was sent"
                ));
            }
        }
        if let Some(&first) = outside.first() {
            warnings.push(format!(
                "{} bytes were sent past the unit's memory (the first to printed {:02x?}), which the unit drops",
                outside.len(),
                xmi::printed(first)
            ));
        }
        Ok(warnings)
    }

    /// What a flat address of the unit's memory holds.
    fn describe(&self, at: usize) -> String {
        let timbres = xmi::timbre_address(0)..xmi::timbre_address(xmi::SLOTS);
        let patches = xmi::patch_address(0)..xmi::patch_address(127) + 8;
        if timbres.contains(&at) {
            let (slot, byte) = ((at - timbres.start) / 256, (at - timbres.start) % 256);
            let name = self
                .driver
                .slots
                .get(slot)
                .map(|s| format!("timbre patch {} bank {} ({})", s.patch, s.bank, s.name))
                .unwrap_or_else(|| "a timbre".into());
            format!("{name} in slot {slot}, byte {byte} ({})", timbre_byte(byte))
        } else if patches.contains(&at) {
            let n = at - patches.start;
            format!("patch {}, byte {}", n / 8, n % 8)
        } else {
            format!("the byte at printed {:02x?}", xmi::printed(at))
        }
    }
}

fn render_frames(engine: &mut Engine, frames: usize, samples: &mut Vec<(i16, i16)>) {
    let at = samples.len();
    samples.resize(at + frames, (0, 0));
    engine.render(&mut samples[at..]);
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

/// Render a song of the song file `song` on a fresh unit, after the startup setup.
pub fn render(unit: &Unit, song: &Path, options: Options) -> Result<Rendered, String> {
    let bytes = std::fs::read(song).map_err(|e| format!("cannot read {}: {e}", song.display()))?;
    let file = xmi::parse(&bytes, options.sequence, options.timing)?;
    let mut engine = unit.engine()?;
    let mut play = Play::default();
    play.start(unit, &mut engine, options.verbose);
    // The startup setup's warnings are the unit's, reported once.
    play.driver.warnings.clear();
    let startup_slots = play.driver.slots.len();
    if options.verbose {
        println!("the song:");
    }
    play.install(unit, &mut engine, &file.timbres, options.verbose);
    let mut samples: Vec<(i16, i16)> = Vec::new();
    play.events(&mut engine, &file.events, &mut samples, options.verbose)?;
    let rate = engine.output_sample_rate();
    render_frames(&mut engine, 3 * rate as usize, &mut samples); // the release and the reverb
    let mut warnings = file.warnings.clone();
    warnings.append(&mut play.driver.warnings);
    let checked = play.check(engine.memory())?;
    // The startup setup's own clamps are in the unit's warnings already.
    warnings.extend(
        checked
            .into_iter()
            .filter(|w| !unit.startup_warnings.contains(w)),
    );
    Ok(Rendered {
        samples,
        rate,
        events: file.events.len(),
        report: Report {
            startup_slots,
            installed: play.driver.slots[startup_slots..]
                .iter()
                .enumerate()
                .map(|(i, s)| (s.patch, s.bank, startup_slots + i, s.name.clone()))
                .collect(),
            rhythm_keys: play.driver.rhythm_keys.iter().copied().collect(),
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
