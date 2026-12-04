//! XMI (AIL Extended MIDI) reading, and the Miles timbre library (`fat.mt`, "GTL").
//!
//! XMI is an IFF file: `FORM XDIR` (the song count), then `CAT XMID` with one `FORM XMID` per song, each
//! with a `TIMB` chunk (the timbres the song needs, as patch and bank pairs) and an `EVNT` chunk. In
//! `EVNT` a byte below 0x80 is a delay in ticks (consecutive ones add up); a note-on carries its duration
//! as a variable-length number after the velocity, so there are no note-offs.
//!
//! **Timing.** An XMI tick is always 1/120 s. The converter that made the files (MIDIFORM) built the
//! original MIDI's tempo into the delays and left its tempo events in the stream, which the Miles
//! driver does not use; ScummVM's XMI parser likewise forces them to the default 500 000 us. So the
//! tempo events are ignored ([`Timing::Fixed`]); [`Timing::TempoEvents`] applies them, only to compare.
//!
//! **Problems.** What breaks the file's structure is an error that says where. What is legal but
//! dropped or replaced by a default (an unknown chunk or controller, a timbre the library lacks) is a
//! warning in [`Song::warnings`] or [`Setup::warnings`], which the programs always print.
//!
//! Tests: below, on small songs built byte by byte.

use std::collections::{BTreeMap, BTreeSet};

/// One MIDI message at a time in seconds.
pub struct Event {
    pub seconds: f64,
    pub bytes: Vec<u8>,
}

/// How delays become seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Timing {
    /// 120 ticks a second whatever the tempo events say (the Miles driver).
    Fixed,
    /// The tempo events applied, at 60 ticks a quarter note (the reader's old behaviour).
    TempoEvents,
}

pub struct Song {
    /// The `TIMB` pairs: (patch, bank).
    pub timbres: Vec<(u8, u8)>,
    pub events: Vec<Event>,
    /// Every program change: (channel, patch, the bank the channel had selected with controller 114).
    pub programs: BTreeSet<(u8, u8, u8)>,
    /// How many tempo events the song has (ignored with [`Timing::Fixed`]).
    pub tempo_events: usize,
    /// What the reader dropped or could not use.
    pub warnings: Vec<String>,
}

const TICKS_PER_QUARTER: f64 = 60.0;
const TICKS_PER_SECOND: f64 = 120.0;
/// The XMI controller that selects a channel's timbre bank for its next program change.
const BANK_SELECT: u8 = 114;
/// The MIDI channel of the rhythm part (channel 10), counted from 0.
const RHYTHM_CHANNEL: u8 = 9;
/// The timbre bank AIL uses for rhythm keys: the `TIMB` pair's patch is the key.
pub const RHYTHM_BANK: u8 = 127;

fn be32(b: &[u8], at: usize) -> Result<usize, String> {
    b.get(at..at + 4)
        .map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as usize)
        .ok_or_else(|| format!("the file ends inside a chunk header at byte {at}"))
}

/// The `FORM XMID` bodies of the file, after the "XMID" type.
fn songs(file: &[u8]) -> Result<Vec<&[u8]>, String> {
    if file.get(..4) != Some(b"FORM") || file.get(8..12) != Some(b"XDIR") {
        return Err("not an XMI file (no FORM XDIR at the start)".into());
    }
    let xdir_end = 8 + be32(file, 4)?;
    if xdir_end > file.len() {
        return Err(format!(
            "the XDIR form says {} bytes, the file has {}",
            xdir_end - 8,
            file.len() - 8
        ));
    }
    // XDIR holds an INFO chunk with the song count (little-endian).
    let declared = (file.get(12..16) == Some(b"INFO"))
        .then(|| {
            file.get(20..22)
                .map(|c| usize::from(u16::from_le_bytes([c[0], c[1]])))
        })
        .flatten();
    let mut at = xdir_end + (xdir_end & 1);
    if file.get(at..at + 4) != Some(b"CAT ") {
        return Err(format!("no CAT chunk at byte {at}"));
    }
    let end = at + 8 + be32(file, at + 4)?;
    if end > file.len() {
        return Err(format!(
            "the CAT chunk at byte {at} says {} bytes, the file has {} after its header",
            end - at - 8,
            file.len() - at - 8
        ));
    }
    if file.get(at + 8..at + 12) != Some(b"XMID") {
        return Err(format!("the CAT chunk at byte {at} is not of type XMID"));
    }
    at += 12;
    let mut out = Vec::new();
    while at < end {
        let id = file
            .get(at..at + 4)
            .ok_or(format!("a chunk header is cut short at byte {at}"))?;
        let size = be32(file, at + 4)?;
        if id != b"FORM" {
            return Err(format!(
                "the CAT chunk holds a {:?} chunk at byte {at}, not a FORM",
                String::from_utf8_lossy(id)
            ));
        }
        if at + 8 + size > end {
            return Err(format!(
                "the song at byte {at} runs past the end of the CAT chunk"
            ));
        }
        if file.get(at + 8..at + 12) != Some(b"XMID") {
            return Err(format!("the FORM at byte {at} is not of type XMID"));
        }
        out.push(&file[at + 12..at + 8 + size]);
        at += 8 + size + (size & 1);
    }
    if let Some(n) = declared.filter(|&n| n != out.len()) {
        return Err(format!(
            "the XDIR says {n} songs, the CAT chunk has {}",
            out.len()
        ));
    }
    Ok(out)
}

pub fn parse(file: &[u8], sequence: usize, timing: Timing) -> Result<Song, String> {
    let all = songs(file)?;
    let body = all
        .get(sequence)
        .ok_or_else(|| format!("the file has {} songs, no song {sequence}", all.len()))?;
    let mut warnings = Vec::new();
    let (mut timb, mut evnt): (Option<&[u8]>, Option<&[u8]>) = (None, None);
    let mut at = 0;
    while at < body.len() {
        if at + 8 > body.len() {
            return Err(format!(
                "{} stray bytes at the end of the song (byte {at} of its form)",
                body.len() - at
            ));
        }
        let size = be32(body, at + 4)?;
        let id = &body[at..at + 4];
        let data = body.get(at + 8..at + 8 + size).ok_or_else(|| {
            format!(
                "the {:?} chunk at byte {at} of the song says {size} bytes, {} are left",
                String::from_utf8_lossy(id),
                body.len() - at - 8
            )
        })?;
        let slot = match id {
            b"TIMB" => Some(&mut timb),
            b"EVNT" => Some(&mut evnt),
            _ => None,
        };
        match slot {
            Some(slot) if slot.is_some() => {
                return Err(format!("two {:?} chunks", String::from_utf8_lossy(id)));
            }
            Some(slot) => *slot = Some(data),
            None => warnings.push(format!(
                "the {:?} chunk ({size} bytes) is not used",
                String::from_utf8_lossy(id)
            )),
        }
        at += 8 + size + (size & 1);
    }
    let evnt = evnt.ok_or("the song has no EVNT chunk")?;
    let timbres = match timb {
        None => {
            warnings.push("no TIMB chunk: only the unit's own timbres are used".into());
            Vec::new()
        }
        Some(t) => timb_pairs(t)?,
    };
    let mut seen = BTreeSet::new();
    for pair in &timbres {
        if !seen.insert(pair) {
            warnings.push(format!("TIMB names patch {} bank {} twice", pair.0, pair.1));
        }
    }
    let read = events(evnt, timing, &mut warnings)?;
    Ok(Song {
        timbres,
        events: read.events,
        programs: read.programs,
        tempo_events: read.tempo_events,
        warnings,
    })
}

/// The `TIMB` chunk: a little-endian count, then that many (patch, bank) pairs.
fn timb_pairs(t: &[u8]) -> Result<Vec<(u8, u8)>, String> {
    let count = t
        .get(..2)
        .map(|c| usize::from(u16::from_le_bytes([c[0], c[1]])))
        .ok_or("the TIMB chunk is too short for its count")?;
    if t.len() != 2 + 2 * count {
        return Err(format!(
            "the TIMB chunk says {count} timbres ({} bytes) but has {} bytes",
            2 + 2 * count,
            t.len()
        ));
    }
    Ok(t[2..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| (p[0], p[1]))
        .collect())
}

fn variable(b: &[u8], at: &mut usize) -> Result<u32, String> {
    let mut v = 0u32;
    loop {
        let byte = *b
            .get(*at)
            .ok_or_else(|| format!("the song ends inside a number at byte {}", *at))?;
        *at += 1;
        v = (v << 7) | u32::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Ok(v);
        }
    }
}

/// What [`events`] read besides the events.
struct Read {
    events: Vec<Event>,
    programs: BTreeSet<(u8, u8, u8)>,
    tempo_events: usize,
}

/// The name of an XMI controller (AIL 2 manual), for warnings.
fn xmi_controller(number: u8) -> &'static str {
    match number {
        110 => "channel lock",
        111 => "channel lock protect",
        112 => "voice protect",
        113 => "timbre protect",
        114 => "patch bank select",
        115 => "indirect controller prefix",
        116 => "for loop",
        117 => "next/break loop",
        118 => "clear beat/bar count",
        119 => "callback trigger",
        120 => "sequence branch index",
        _ => "unknown",
    }
}

/// Meta events that only describe the song (text, key, time signature, port...) and change no sound.
fn descriptive_meta(kind: u8) -> bool {
    matches!(kind, 0x00..=0x0f | 0x20 | 0x21 | 0x54 | 0x58 | 0x59 | 0x7f)
}

fn events(b: &[u8], timing: Timing, warnings: &mut Vec<String>) -> Result<Read, String> {
    // (tick, order, bytes): note-offs are made from the durations, then everything is sorted by tick.
    let mut raw: Vec<(u64, usize, Vec<u8>)> = Vec::new();
    let mut tempos: Vec<(u64, f64)> = vec![(0, 500_000.0)];
    let mut programs = BTreeSet::new();
    let mut bank = [0u8; 16];
    // Ignored XMI controllers and unknown meta events, counted, for one warning each.
    let mut ignored_controllers: BTreeMap<(u8, u8), usize> = BTreeMap::new();
    let mut unknown_meta: BTreeMap<u8, usize> = BTreeMap::new();
    let mut loops: BTreeMap<u8, usize> = BTreeMap::new();
    let (mut at, mut tick) = (0, 0u64);
    let mut ended = false;
    while at < b.len() {
        let status = b[at];
        if status < 0x80 {
            tick += u64::from(status);
            at += 1;
            continue;
        }
        let start = at;
        at += 1;
        let order = raw.len();
        match status {
            0xff => {
                let kind = *b
                    .get(at)
                    .ok_or_else(|| format!("a meta event is cut short at byte {start}"))?;
                at += 1;
                let len = variable(b, &mut at)? as usize;
                let data = b.get(at..at + len).ok_or_else(|| {
                    format!("the meta event {kind:#04x} at byte {start} is cut short")
                })?;
                at += len;
                match kind {
                    0x51 if len == 3 => {
                        let us = f64::from(u32::from_be_bytes([0, data[0], data[1], data[2]]));
                        tempos.push((tick, us));
                    }
                    0x51 => {
                        return Err(format!(
                            "a tempo event of {len} bytes at byte {start}, not 3"
                        ));
                    }
                    0x2f => {
                        ended = true;
                        break;
                    }
                    k if descriptive_meta(k) => {}
                    k => *unknown_meta.entry(k).or_default() += 1,
                }
            }
            0xf0 => {
                let len = variable(b, &mut at)? as usize;
                let data = b
                    .get(at..at + len)
                    .ok_or_else(|| format!("the SysEx at byte {start} is cut short"))?;
                at += len;
                if data.last() != Some(&0xf7) {
                    return Err(format!("the SysEx at byte {start} does not end with f7"));
                }
                let mut m = vec![0xf0];
                m.extend(data);
                raw.push((tick, order, m));
            }
            0x80..=0xef => {
                let two = matches!(status & 0xf0, 0xc0 | 0xd0);
                let data = b.get(at..at + if two { 1 } else { 2 }).ok_or_else(|| {
                    format!("the message {status:#04x} at byte {start} is cut short")
                })?;
                if let Some(bad) = data.iter().find(|&&d| d >= 0x80) {
                    return Err(format!(
                        "the message {status:#04x} at byte {start} has the data byte {bad:#04x}"
                    ));
                }
                at += data.len();
                let channel = status & 15;
                let mut m = vec![status];
                m.extend(data);
                if status & 0xf0 == 0x90 {
                    let length = u64::from(variable(b, &mut at)?);
                    raw.push((tick + length, order, vec![0x80 | channel, data[0], 0]));
                }
                if status & 0xf0 == 0xc0 {
                    programs.insert((channel, data[0], bank[usize::from(channel)]));
                }
                // The XMI controllers (110 to 120) are the driver's, not the unit's: never sent.
                if status & 0xf0 == 0xb0 && (110..=120).contains(&data[0]) {
                    match data[0] {
                        BANK_SELECT => bank[usize::from(channel)] = data[1],
                        // A for loop of 0 rounds is endless: the song is rendered once and the game
                        // loops the recording. Any other count would repeat a part in the original.
                        116 if data[1] == 0 => {}
                        116 => *loops.entry(data[1]).or_default() += 1,
                        117 => {}
                        c => *ignored_controllers.entry((c, channel)).or_default() += 1,
                    }
                } else {
                    raw.push((tick, order, m));
                }
            }
            other => return Err(format!("unknown status byte {other:#04x} at byte {start}")),
        }
    }
    if !ended {
        return Err("the song has no end-of-track event".into());
    }
    if b[at..].iter().any(|&x| x != 0) {
        warnings.push(format!(
            "{} bytes after the end-of-track event are not padding: {:02x?}",
            b.len() - at,
            &b[at..b.len().min(at + 8)]
        ));
    }
    for ((c, channel), n) in ignored_controllers {
        warnings.push(format!(
            "XMI controller {c} ({}) on channel {} ignored {n} times",
            xmi_controller(c),
            channel + 1
        ));
    }
    for (kind, n) in unknown_meta {
        warnings.push(format!("meta event {kind:#04x} ignored {n} times"));
    }
    for (rounds, n) in loops {
        warnings.push(format!(
            "a for loop of {rounds} rounds ({n} times): its part is rendered once, not repeated"
        ));
    }
    let tempo_events = tempos.len() - 1;
    // Note-offs sort before the note-ons of the same tick, so that a repeated note is heard twice.
    raw.sort_by_key(|(t, order, m)| (*t, u8::from(m[0] & 0xf0 != 0x80), *order));
    let seconds = |tick: u64| match timing {
        Timing::Fixed => tick as f64 / TICKS_PER_SECOND,
        Timing::TempoEvents => {
            let (mut s, mut last, mut us) = (0.0, 0u64, 500_000.0);
            for &(t, new) in &tempos {
                if t >= tick {
                    break;
                }
                s += (t - last) as f64 * us / TICKS_PER_QUARTER / 1e6;
                (last, us) = (t, new);
            }
            s + (tick - last) as f64 * us / TICKS_PER_QUARTER / 1e6
        }
    };
    Ok(Read {
        events: raw
            .into_iter()
            .map(|(t, _, bytes)| Event {
                seconds: seconds(t),
                bytes,
            })
            .collect(),
        programs,
        tempo_events,
    })
}

/// The flat address of an address printed the MT-32 manual's way (`08 00 00`): each printed byte
/// holds 7 bits. Addresses are added to and sent flat, so a printed one must go through here.
const fn flat(printed: usize) -> usize {
    ((printed & 0x7f_0000) >> 2) | ((printed & 0x7f00) >> 1) | (printed & 0x7f)
}

/// A Roland SysEx data-set message (DT1) for the MT-32 (device 0x10, model 0x16) at the **flat**
/// `address` ([`flat`]).
fn dt1(address: usize, data: &[u8]) -> Vec<u8> {
    let addr = [
        ((address >> 14) & 0x7f) as u8,
        ((address >> 7) & 0x7f) as u8,
        (address & 0x7f) as u8,
    ];
    let sum: u32 = addr.iter().chain(data).map(|&b| u32::from(b)).sum();
    let mut m = vec![0xf0, 0x41, 0x10, 0x16, 0x12];
    m.extend(addr);
    m.extend(data);
    m.push(((128 - sum % 128) % 128) as u8);
    m.push(0xf7);
    m
}

/// The bytes of an MT-32 timbre: the common part (14 bytes, the first 10 its name) and four partials
/// of 58 bytes.
pub const TIMBRE_BYTES: usize = 246;
/// A GTL record: its 2-byte size field, which counts itself, and the timbre.
const RECORD_BYTES: usize = TIMBRE_BYTES + 2;
/// Timbre memory has 64 slots.
pub const SLOTS: usize = 64;

/// The timbre library (GTL): checked whole when it is read, so a lookup that fails means the library
/// does not have the timbre, never that it was misread.
pub struct Library {
    timbres: BTreeMap<(u8, u8), Vec<u8>>,
    /// Entries whose record is all zero: placeholders with no timbre (`fat.mt` has ten in bank 60).
    empty: BTreeSet<(u8, u8)>,
}

impl Library {
    /// The directory is (patch, bank, 4-byte little-endian offset) entries ended by the two bytes
    /// ff ff (as in `fat.mt`); each offset points at a record of [`RECORD_BYTES`]. Anything else is an
    /// error that names the entry.
    pub fn read(bytes: &[u8]) -> Result<Library, String> {
        let mut timbres = BTreeMap::new();
        let mut empty = BTreeSet::new();
        let mut first_record = bytes.len();
        let mut at = 0;
        let runs_out = |at: usize| {
            format!("the library's directory runs to the end of the file (byte {at}) without its ff ff end mark")
        };
        let directory_end = loop {
            if bytes.get(at) == Some(&0xff) {
                if bytes.get(at + 1) != Some(&0xff) {
                    return Err(format!("the library's end mark at byte {at} is not ff ff"));
                }
                break at + 2;
            }
            let e = bytes.get(at..at + 6).ok_or_else(|| runs_out(at))?;
            let (patch, bank) = (e[0], e[1]);
            let name = format!("the library's entry {} (patch {patch} bank {bank})", at / 6);
            let offset = u32::from_le_bytes([e[2], e[3], e[4], e[5]]) as usize;
            let record = offset
                .checked_add(RECORD_BYTES)
                .and_then(|end| bytes.get(offset..end))
                .ok_or_else(|| {
                    format!(
                        "{name} points at byte {offset}, past the end of the {}-byte file",
                        bytes.len()
                    )
                })?;
            let size = usize::from(u16::from_le_bytes([record[0], record[1]]));
            if size != RECORD_BYTES {
                return Err(format!(
                    "{name}: the record at byte {offset} has the size {size}, not {RECORD_BYTES}"
                ));
            }
            let timbre = &record[2..];
            first_record = first_record.min(offset);
            at += 6;
            if timbre.iter().all(|&b| b == 0) {
                if !empty.insert((patch, bank)) || timbres.contains_key(&(patch, bank)) {
                    return Err(format!("{name} is in the directory twice"));
                }
                continue;
            }
            if let Some(i) = timbre.iter().position(|&b| b >= 0x80) {
                return Err(format!(
                    "{name}: byte {i} of its timbre is {:#04x}, which a SysEx cannot carry",
                    timbre[i]
                ));
            }
            if let Some(i) = timbre[..10]
                .iter()
                .position(|&b| !(0x20..0x7f).contains(&b))
            {
                return Err(format!(
                    "{name}: its name {:?} has the byte {:#04x} at {i}, so the record is misaligned",
                    String::from_utf8_lossy(&timbre[..10]),
                    timbre[i]
                ));
            }
            if timbres.insert((patch, bank), timbre.to_vec()).is_some()
                || empty.contains(&(patch, bank))
            {
                return Err(format!("{name} is in the directory twice"));
            }
        };
        if directory_end > first_record {
            return Err(format!(
                "a record starts at byte {first_record}, inside the directory (which ends at {directory_end})"
            ));
        }
        Ok(Library { timbres, empty })
    }

    /// Whether the library's entry for the pair is an empty (all-zero) record.
    pub fn is_empty_record(&self, patch: u8, bank: u8) -> bool {
        self.empty.contains(&(patch, bank))
    }

    /// How many entries are empty records.
    pub fn empty_records(&self) -> usize {
        self.empty.len()
    }

    pub fn get(&self, patch: u8, bank: u8) -> Option<&[u8]> {
        self.timbres.get(&(patch, bank)).map(Vec::as_slice)
    }

    pub fn len(&self) -> usize {
        self.timbres.len()
    }

    pub fn is_empty(&self) -> bool {
        self.timbres.is_empty()
    }
}

/// A timbre's name: its first 10 bytes.
pub fn timbre_name(timbre: &[u8]) -> String {
    String::from_utf8_lossy(&timbre[..10])
        .trim_end()
        .to_string()
}

/// One timbre put into the unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Uploaded {
    pub patch: u8,
    pub bank: u8,
    pub slot: usize,
    pub name: String,
    pub timbre: Vec<u8>,
}

/// The messages that set the unit up for a song, and what they do.
#[derive(Debug, Default)]
pub struct Setup {
    pub messages: Vec<Vec<u8>>,
    pub uploaded: Vec<Uploaded>,
    /// Rhythm keys (bank 127) the library has no timbre for: the unit's own rhythm sounds play, as
    /// with the original driver.
    pub rhythm_own: Vec<u8>,
    pub warnings: Vec<String>,
}

/// The 8 bytes of patch memory that point a patch at timbre memory `slot`: group 2 = memory, slot,
/// key shift 24, fine tune 50, bender range 12, assign mode 0, reverb 1, dummy.
pub fn patch_entry(slot: usize) -> [u8; 8] {
    [2, slot as u8, 24, 50, 12, 0, 1, 0]
}

/// What the DOS driver did before a song: put each timbre of the `TIMB` chunk into the unit's timbre
/// memory (64 slots of 256 address units, printed 08 00 00) and point the patch of that number at it
/// (patch memory printed 05 00 00, 8 bytes per patch, [`patch_entry`]).
pub fn timbre_setup(timbres: &[(u8, u8)], library: &Library) -> Setup {
    let mut setup = Setup::default();
    let mut bank_of_patch: BTreeMap<u8, u8> = BTreeMap::new();
    for &(patch, bank) in timbres {
        let found = library.get(patch, bank);
        if bank == RHYTHM_BANK {
            if found.is_some() {
                setup.warnings.push(format!(
                    "rhythm key {patch} has a timbre of its own in the library, which is not uploaded (rhythm timbres are not supported)"
                ));
            } else {
                setup.rhythm_own.push(patch);
            }
            continue;
        }
        let Some(timbre) = found else {
            if library.is_empty_record(patch, bank) {
                setup.warnings.push(format!(
                    "timbre patch {patch} bank {bank} is an empty record of the library: the unit's own patch {patch} sounds instead"
                ));
                continue;
            }
            setup.warnings.push(format!(
                "timbre patch {patch} bank {bank} is not in the library: the unit's own patch {patch} sounds instead"
            ));
            continue;
        };
        let slot = setup.uploaded.len();
        if slot >= SLOTS {
            setup.warnings.push(format!(
                "timbre patch {patch} bank {bank} ({}): timbre memory is full ({SLOTS} slots), the unit's own patch {patch} sounds instead",
                timbre_name(timbre)
            ));
            continue;
        }
        if let Some(earlier) = bank_of_patch.insert(patch, bank) {
            setup.warnings.push(format!(
                "patch {patch} is wanted from bank {earlier} and bank {bank}: patch memory holds one, bank {bank} wins"
            ));
        }
        setup.messages.push(dt1(timbre_address(slot), timbre));
        setup
            .messages
            .push(dt1(patch_address(patch), &patch_entry(slot)));
        setup.uploaded.push(Uploaded {
            patch,
            bank,
            slot,
            name: timbre_name(timbre),
            timbre: timbre.to_vec(),
        });
    }
    setup
}

/// The song's program changes that do not get the timbre they ask for: a custom bank whose timbre was
/// not uploaded (the unit's own patch plays), or bank 0 on a patch an upload repointed.
pub fn program_warnings(song: &Song, setup: &Setup) -> Vec<String> {
    let uploaded: BTreeMap<u8, u8> = setup.uploaded.iter().map(|u| (u.patch, u.bank)).collect();
    let mut out = Vec::new();
    for &(channel, patch, bank) in &song.programs {
        if channel == RHYTHM_CHANNEL {
            continue;
        }
        match (bank, uploaded.get(&patch)) {
            (0, None) => {}
            (0, Some(&b)) => out.push(format!(
                "channel {} plays the unit's own patch {patch}, but patch {patch} now holds the timbre of bank {b}",
                channel + 1
            )),
            (bank, Some(&b)) if b == bank => {}
            (bank, _) => out.push(format!(
                "channel {} plays patch {patch} of bank {bank}, which was not uploaded: the unit's own patch {patch} sounds instead",
                channel + 1
            )),
        }
    }
    out
}

/// Timbre memory slot n, flat: printed 08 (2n) 00, 256 flat units a slot.
fn timbre_address(slot: usize) -> usize {
    flat(0x08_0000) + slot * 256
}

/// Patch memory entry n, flat: printed 05 00 00 plus 8n.
fn patch_address(patch: u8) -> usize {
    flat(0x05_0000) + usize::from(patch) * 8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(name: &[u8; 4], body: &[u8]) -> Vec<u8> {
        let mut c = name.to_vec();
        c.extend((body.len() as u32).to_be_bytes());
        c.extend(body);
        if body.len() % 2 == 1 {
            c.push(0);
        }
        c
    }

    const END: [u8; 3] = [0xff, 0x2f, 0];

    /// An XMI file of one song with the given `TIMB` pairs and `EVNT` bytes (end of track added).
    fn file(timbres: &[(u8, u8)], evnt: &[u8]) -> Vec<u8> {
        let mut timb = (timbres.len() as u16).to_le_bytes().to_vec();
        timb.extend(timbres.iter().flat_map(|&(p, b)| [p, b]));
        let mut events = evnt.to_vec();
        events.extend(END);
        let mut song = b"XMID".to_vec();
        song.extend(chunk(b"TIMB", &timb));
        song.extend(chunk(b"EVNT", &events));
        let mut xdir = b"XDIR".to_vec();
        xdir.extend(chunk(b"INFO", &1u16.to_le_bytes()));
        let mut cat = b"XMID".to_vec();
        cat.extend(chunk(b"FORM", &song));
        let mut out = chunk(b"FORM", &xdir);
        out.extend(chunk(b"CAT ", &cat));
        out
    }

    fn fixed(bytes: &[u8]) -> Result<Song, String> {
        parse(bytes, 0, Timing::Fixed)
    }

    #[test]
    fn a_note_ends_after_its_duration_and_a_delay_moves_the_next_event() -> Result<(), String> {
        // Program change, delay 60 ticks (half a second: 120 ticks a second), note on with
        // duration 120 ticks.
        let song = fixed(&file(&[(5, 1)], &[0xc0, 7, 60, 0x90, 64, 100, 120]))?;
        assert_eq!(song.timbres, [(5, 1)]);
        let at: Vec<(f64, Vec<u8>)> = song
            .events
            .iter()
            .map(|e| (e.seconds, e.bytes.clone()))
            .collect();
        assert_eq!(
            at,
            [
                (0.0, vec![0xc0, 7]),
                (0.5, vec![0x90, 64, 100]),
                (1.5, vec![0x80, 64, 0]),
            ]
        );
        assert!(song.warnings.is_empty(), "{:?}", song.warnings);
        Ok(())
    }

    #[test]
    fn tempo_events_are_counted_but_change_the_time_only_when_asked() -> Result<(), String> {
        // Twice the tempo length (1 000 000 us per quarter note) from tick 0, then a program
        // change after 60 ticks: half a second at the fixed 120 Hz, one second by the tempo.
        let bytes = file(&[], &[0xff, 0x51, 3, 0x0f, 0x42, 0x40, 60, 0xc0, 1]);
        let song = fixed(&bytes)?;
        assert_eq!(song.tempo_events, 1);
        assert!((song.events[0].seconds - 0.5).abs() < 1e-9);
        let song = parse(&bytes, 0, Timing::TempoEvents)?;
        assert!((song.events[0].seconds - 1.0).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn the_loop_controllers_are_dropped_and_a_repeated_note_is_heard_twice() -> Result<(), String> {
        let song = fixed(&file(
            &[],
            &[0xb0, 116, 0, 0x90, 60, 90, 10, 10, 0x90, 60, 90, 10],
        ))?;
        let status: Vec<u8> = song.events.iter().map(|e| e.bytes[0]).collect();
        // on, off and on at tick 10 (the off first), then the off of the second note.
        assert_eq!(status, [0x90, 0x80, 0x90, 0x80]);
        assert!(song.warnings.is_empty(), "an endless loop is no loss");
        Ok(())
    }

    #[test]
    fn a_program_change_records_the_bank_its_channel_selected() -> Result<(), String> {
        // Channel 2: program 3 in bank 0, then bank 55 selected and program 3 again.
        let song = fixed(&file(&[], &[0xc1, 3, 0xb1, 114, 55, 0xc1, 3]))?;
        assert_eq!(song.programs, BTreeSet::from([(1, 3, 0), (1, 3, 55)]));
        assert!(
            song.events.iter().all(|e| e.bytes[0] & 0xf0 != 0xb0),
            "the bank select is the driver's, not sent"
        );
        Ok(())
    }

    #[test]
    fn what_is_dropped_is_a_warning() -> Result<(), String> {
        // A callback trigger, a repeated loop and an unknown meta event.
        let song = fixed(&file(&[], &[0xb0, 119, 1, 0xb0, 116, 2, 0xff, 0x60, 0]))?;
        assert_eq!(song.warnings.len(), 3, "{:?}", song.warnings);
        Ok(())
    }

    #[test]
    fn bad_files_are_refused_with_the_reason() {
        assert!(fixed(b"nothing at all").is_err());
        assert!(
            parse(&file(&[], &[]), 3, Timing::Fixed).is_err(),
            "no song 3"
        );
        assert!(fixed(&file(&[], &[0x90, 60])).is_err(), "a note cut short");
        assert!(fixed(&file(&[], &[0xf8])).is_err(), "an unknown status");
        assert!(
            fixed(&file(&[], &[0x90, 0x80, 1, 1])).is_err(),
            "a data byte above 7f"
        );
        assert!(
            fixed(&file(&[], &[0xff, 0x51, 2, 1, 1])).is_err(),
            "a short tempo"
        );
        // The end of track taken away.
        let mut no_end = file(&[], &[0xc0, 1]);
        let at = no_end.windows(3).position(|w| w == END).unwrap_or(0);
        no_end[at + 1] = 0x01;
        assert!(fixed(&no_end).is_err(), "no end of track");
        // A TIMB chunk whose count does not fit its size.
        let mut wrong_count = file(&[(5, 1)], &[]);
        let at = wrong_count
            .windows(4)
            .position(|w| w == b"TIMB")
            .unwrap_or(0);
        wrong_count[at + 8] = 2;
        assert!(
            fixed(&wrong_count).is_err(),
            "a TIMB count of 2 with 1 pair"
        );
        // The CAT chunk said to be longer than the file.
        let mut long_cat = file(&[], &[]);
        let at = long_cat.windows(4).position(|w| w == b"CAT ").unwrap_or(0);
        long_cat[at + 4] = 0x7f;
        assert!(fixed(&long_cat).is_err(), "a CAT chunk past the end");
    }

    #[test]
    fn numbers_are_seven_bits_a_byte() -> Result<(), String> {
        let mut at = 0;
        assert_eq!(variable(&[0x81, 0x00], &mut at)?, 128);
        assert_eq!(at, 2);
        assert!(variable(&[0x81], &mut 0).is_err());
        Ok(())
    }

    #[test]
    fn a_sysex_message_ends_with_the_roland_checksum() {
        // The address and data bytes plus the checksum add up to a multiple of 128.
        let m = dt1(timbre_address(0), &[1, 2, 3]);
        assert_eq!(&m[..5], [0xf0, 0x41, 0x10, 0x16, 0x12]);
        assert_eq!(m.last(), Some(&0xf7));
        let sum: u32 = m[5..m.len() - 1].iter().map(|&b| u32::from(b)).sum();
        assert_eq!(sum % 128, 0);
    }

    #[test]
    fn the_messages_go_to_the_printed_addresses_of_timbre_and_patch_memory() {
        // Checked against the emulation's own encoder, which takes the printed address: timbre
        // slot n at 08 (2n) 00, patch n at 05 00 00 plus 8n (patch 16 at 05 01 00).
        let data = [1, 2, 3];
        for slot in [0, 1, 63] {
            let printed = 0x08_0000 + ((2 * slot as u32) << 8);
            assert_eq!(
                dt1(timbre_address(slot), &data),
                mt32_rs::sysex::dt1(printed, &data),
                "slot {slot}"
            );
        }
        for (patch, printed) in [
            (0, 0x05_0000),
            (15, 0x05_0078),
            (16, 0x05_0100),
            (127, 0x05_0778),
        ] {
            assert_eq!(
                dt1(patch_address(patch), &data),
                mt32_rs::sysex::dt1(printed, &data),
                "patch {patch}"
            );
        }
    }

    /// A timbre whose name is `name` and the rest `fill`.
    fn timbre(name: &str, fill: u8) -> [u8; TIMBRE_BYTES] {
        let mut t = [fill; TIMBRE_BYTES];
        let padded = format!("{name:<10}");
        t[..10].copy_from_slice(&padded.as_bytes()[..10]);
        t
    }

    /// A small GTL library in the on-disk format: six-byte directory entries, the end mark ff ff,
    /// then records of a two-byte size (248) and the timbre.
    fn gtl_library(entries: &[(u8, u8, [u8; TIMBRE_BYTES])]) -> Vec<u8> {
        let records_at = entries.len() * 6 + 2;
        let mut library = Vec::new();
        for (i, &(patch, bank, _)) in entries.iter().enumerate() {
            library.extend([patch, bank]);
            library.extend(((records_at + i * RECORD_BYTES) as u32).to_le_bytes());
        }
        library.extend([0xff, 0xff]);
        for (_, _, data) in entries {
            library.extend((RECORD_BYTES as u16).to_le_bytes());
            library.extend_from_slice(data);
        }
        library
    }

    #[test]
    fn the_library_is_looked_up_by_patch_and_bank() -> Result<(), String> {
        let (a, b) = (timbre("Strings", 0x11), timbre("Horn", 0x22));
        let library = Library::read(&gtl_library(&[(5, 55, a), (5, 60, b)]))?;
        assert_eq!(library.len(), 2);
        assert_eq!(library.get(5, 55), Some(a.as_slice()));
        assert_eq!(library.get(5, 60), Some(b.as_slice()));
        assert_eq!(library.get(5, 100), None);
        assert_eq!(library.get(6, 55), None);
        Ok(())
    }

    #[test]
    fn a_damaged_library_is_refused() {
        let good = gtl_library(&[(12, 100, timbre("Bass", 0x35))]);
        let record = 8; // one directory entry and its end mark
        let damaged = |change: &dyn Fn(&mut Vec<u8>)| {
            let mut l = good.clone();
            change(&mut l);
            Library::read(&l).is_err()
        };
        assert!(damaged(&|l| l[record] = 0xf6), "a record size of 246");
        assert!(damaged(&|l| l.truncate(l.len() - 1)), "a record cut short");
        assert!(
            damaged(&|l| l[2..6].copy_from_slice(&u32::MAX.to_le_bytes())),
            "an offset past the end"
        );
        assert!(
            damaged(&|l| l[record + 20] = 0x80),
            "a byte a SysEx cannot carry"
        );
        assert!(
            damaged(&|l| l[record + 2] = 0x01),
            "a name that is not text"
        );
        assert!(damaged(&|l| l[6] = 0), "no end mark");
        assert!(damaged(&|l| l[7] = 0), "an end mark of ff 00");
        let blank = gtl_library(&[(12, 100, [0; TIMBRE_BYTES])]);
        let library = Library::read(&blank);
        assert!(
            library
                .as_ref()
                .is_ok_and(|l| l.is_empty_record(12, 100) && l.get(12, 100).is_none()),
            "an all-zero record is an empty slot, not damage"
        );
        let twice = gtl_library(&[(1, 2, timbre("A", 1)), (1, 2, timbre("B", 2))]);
        assert!(Library::read(&twice).is_err(), "an entry twice");
    }

    #[test]
    fn the_setup_uploads_the_timbre_and_points_its_patch_at_the_slot() -> Result<(), String> {
        let data = timbre("Horn", 0x2a);
        let library = Library::read(&gtl_library(&[(37, 60, data)]))?;
        let setup = timbre_setup(&[(37, 60)], &library);
        assert_eq!(setup.messages.len(), 2);
        assert_eq!(setup.messages[0], dt1(timbre_address(0), &data));
        assert_eq!(setup.messages[1], dt1(patch_address(37), &patch_entry(0)));
        assert_eq!(setup.uploaded[0].name, "Horn");
        assert!(setup.warnings.is_empty());
        Ok(())
    }

    #[test]
    fn a_missing_timbre_warns_and_a_rhythm_key_keeps_the_units_own_sound() -> Result<(), String> {
        let library = Library::read(&gtl_library(&[(5, 55, timbre("Horn", 9))]))?;
        let setup = timbre_setup(&[(5, 55), (6, 55), (38, RHYTHM_BANK)], &library);
        assert_eq!(setup.uploaded.len(), 1);
        assert_eq!(setup.rhythm_own, [38]);
        assert_eq!(setup.warnings.len(), 1, "patch 6: {:?}", setup.warnings);
        Ok(())
    }

    #[test]
    fn a_program_change_without_its_timbre_warns() -> Result<(), String> {
        let library = Library::read(&gtl_library(&[(5, 55, timbre("Horn", 9))]))?;
        let setup = timbre_setup(&[(5, 55)], &library);
        // Bank 55 patch 5 (uploaded), bank 55 patch 6 (not), bank 0 patch 5 (repointed), and the
        // rhythm channel, which is never checked.
        let song = fixed(&file(
            &[(5, 55)],
            &[0xb0, 114, 55, 0xc0, 5, 0xc0, 6, 0xc1, 5, 0xc9, 6],
        ))?;
        assert_eq!(program_warnings(&song, &setup).len(), 2);
        Ok(())
    }
}
