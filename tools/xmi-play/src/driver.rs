//! What the original's MT-32 driver (Miles AIL 2, `SNDDRV.LBX` entry 16) does with a song's
//! messages (`docs/KNOWLEDGE.md`, "The MT-32 music"): timbre cache, program changes by bank, and
//! its own controllers.

use std::collections::BTreeSet;

use crate::startup;
use crate::xmi::{self, Library, RHYTHM_BANK, SLOTS};

fn flat_of(bytes: [u8; 3]) -> usize {
    (usize::from(bytes[0]) << 14) | (usize::from(bytes[1]) << 7) | usize::from(bytes[2])
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Slot {
    pub patch: u8,
    pub bank: u8,
    pub name: String,
    pub timbre: Vec<u8>,
    pub protected: bool,
}

#[derive(Debug, Default, Clone)]
struct Queue {
    address: [u8; 3],
    data: Vec<u8>,
}

#[derive(Debug)]
pub struct Driver {
    pub slots: Vec<Slot>,
    patch_bank: [u8; 128],
    channel_bank: [u8; 16],
    channel_program: [Option<u8>; 16],
    channel_slot: [Option<usize>; 16],
    queues: [Queue; 3],
    pub rhythm_keys: BTreeSet<u8>,
    pub warnings: Vec<String>,
    warned: BTreeSet<(u8, u8)>,
}

impl Default for Driver {
    fn default() -> Self {
        Driver {
            slots: Vec::new(),
            patch_bank: [0; 128],
            channel_bank: [0; 16],
            channel_program: [None; 16],
            channel_slot: [None; 16],
            queues: Default::default(),
            rhythm_keys: BTreeSet::new(),
            warnings: Vec::new(),
            warned: BTreeSet::new(),
        }
    }
}

fn rhythm_address(key: u8) -> usize {
    xmi::flat(0x03_0110) + (usize::from(key) - 24) * 4
}

fn system_address(offset: usize) -> usize {
    xmi::flat(0x10_0000) + offset
}

impl Driver {
    pub fn start(&mut self, library: &Library) -> Vec<Vec<u8>> {
        let bank = startup::TIMBRE_BANK;
        let pairs: Vec<(u8, u8)> = startup::TIMBRES.iter().map(|&p| (p, bank)).collect();
        let mut out = self.install(&pairs, library);
        for (slot, s) in self.slots.iter_mut().enumerate() {
            s.protected = true;
            self.patch_bank[usize::from(s.patch)] = bank;
            out.push(xmi::dt1(xmi::patch_address(s.patch), &[2, slot as u8]));
        }
        let rhythm: Vec<u8> = startup::RHYTHM.iter().flatten().copied().collect();
        for (i, chunk) in rhythm.chunks(128).enumerate() {
            out.push(xmi::dt1(rhythm_address(24) + i * 128, chunk));
        }
        out.push(xmi::dt1(system_address(1), &startup::REVERB));
        out.push(xmi::dt1(system_address(0x16), &[startup::MASTER_VOLUME]));
        for &(channel, bank) in &startup::CHANNEL_BANKS {
            self.channel_bank[usize::from(channel)] = bank;
        }
        out
    }

    pub fn install(&mut self, timbres: &[(u8, u8)], library: &Library) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        for &(patch, bank) in timbres {
            if bank == 0 {
                continue;
            }
            if bank == RHYTHM_BANK {
                if library.get(patch, bank).is_some() {
                    self.warnings.push(format!(
                        "rhythm key {patch} has a timbre of its own in the library, which the driver does not install"
                    ));
                }
                self.rhythm_keys.insert(patch);
                continue;
            }
            if self.find(patch, bank).is_some() {
                continue;
            }
            let Some(timbre) = library.get(patch, bank) else {
                let what = if library.is_empty_record(patch, bank) {
                    "is an empty record of the library"
                } else {
                    "is not in the library"
                };
                self.warnings.push(format!(
                    "timbre patch {patch} bank {bank} {what}: the unit's own patch {patch} sounds instead"
                ));
                continue;
            };
            let slot = self.slots.len();
            if slot >= SLOTS {
                self.warnings.push(format!(
                    "timbre patch {patch} bank {bank} ({}): timbre memory is full ({SLOTS} slots), the unit's own patch {patch} sounds instead",
                    xmi::timbre_name(timbre)
                ));
                continue;
            }
            out.push(xmi::dt1(xmi::timbre_address(slot), timbre));
            self.slots.push(Slot {
                patch,
                bank,
                name: xmi::timbre_name(timbre),
                timbre: timbre.to_vec(),
                protected: false,
            });
        }
        out
    }

    fn find(&self, patch: u8, bank: u8) -> Option<usize> {
        self.slots
            .iter()
            .position(|s| s.patch == patch && s.bank == bank)
    }

    pub fn message(&mut self, bytes: &[u8]) -> Vec<Vec<u8>> {
        let (Some(&status), Some(&first)) = (bytes.first(), bytes.get(1)) else {
            return vec![bytes.to_vec()];
        };
        let channel = usize::from(status & 15);
        match status & 0xf0 {
            0xc0 => self.program(channel, first, bytes),
            0xb0 => {
                let value = bytes.get(2).copied().unwrap_or(0);
                self.controller(channel, first, value)
                    .unwrap_or_else(|| vec![bytes.to_vec()])
            }
            _ => vec![bytes.to_vec()],
        }
    }

    fn program(&mut self, channel: usize, patch: u8, bytes: &[u8]) -> Vec<Vec<u8>> {
        let bank = self.channel_bank[channel];
        self.channel_program[channel] = Some(patch);
        let slot = self.find(patch, bank);
        self.channel_slot[channel] = slot;
        let mut out = Vec::new();
        if bank != self.patch_bank[usize::from(patch)] {
            self.patch_bank[usize::from(patch)] = bank;
            let pointer = match slot {
                Some(s) if bank != 0 => [2, s as u8],
                _ => {
                    if bank != 0 && self.warned.insert((patch, bank)) {
                        self.warnings.push(format!(
                            "channel {} plays patch {patch} of bank {bank}, which is not installed: the unit's own patch {patch} sounds instead",
                            channel + 1
                        ));
                    }
                    [u8::from(patch >= 64), patch & 63]
                }
            };
            out.push(xmi::dt1(xmi::patch_address(patch), &pointer));
        }
        out.push(bytes.to_vec());
        out
    }

    fn controller(&mut self, channel: usize, number: u8, value: u8) -> Option<Vec<Vec<u8>>> {
        let program = self.channel_program[channel];
        let slot = self.channel_slot[channel];
        Some(match number {
            xmi::BANK_SELECT => {
                self.channel_bank[channel] = value;
                Vec::new()
            }
            113 => {
                if let Some(s) = slot {
                    self.slots[s].protected = value >= 64;
                }
                Vec::new()
            }
            58 => match slot {
                Some(s) if value >= 24 => vec![xmi::dt1(rhythm_address(value), &[s as u8])],
                Some(_) => {
                    self.warnings.push(format!(
                        "controller 58 names rhythm key {value}, below 24: ignored"
                    ));
                    Vec::new()
                }
                None => Vec::new(),
            },
            59 | 60 => match program {
                Some(p) => {
                    let offset = if number == 59 { 6 } else { 4 };
                    vec![
                        xmi::dt1(xmi::patch_address(p) + offset, &[value]),
                        vec![0xc0 | channel as u8, p],
                    ]
                }
                None => Vec::new(),
            },
            61..=63 => vec![xmi::dt1(system_address(usize::from(number - 60)), &[value])],
            32..=46 => {
                let queue = &mut self.queues[usize::from(number - 32) / 5];
                match (number - 32) % 5 {
                    r @ 0..=2 => {
                        queue.address[usize::from(r)] = value;
                        Vec::new()
                    }
                    3 if queue.data.len() < 31 => {
                        queue.data.push(value);
                        Vec::new()
                    }
                    last => {
                        // A full queue, or the sending controller: its value is the last byte.
                        queue.data.push(value);
                        let at = flat_of(queue.address);
                        let message = xmi::dt1(at, &queue.data);
                        let moved = if last == 3 {
                            queue.data.len()
                        } else {
                            queue.data.len() - 1
                        };
                        queue.address = xmi::printed(at + moved);
                        queue.data.clear();
                        vec![message]
                    }
                }
            }
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn library(entries: &[(u8, u8, &str)]) -> Result<Library, String> {
        let records_at = entries.len() * 6 + 2;
        let mut bytes = Vec::new();
        for (i, &(patch, bank, _)) in entries.iter().enumerate() {
            bytes.extend([patch, bank]);
            bytes.extend(((records_at + i * 248) as u32).to_le_bytes());
        }
        bytes.extend([0xff, 0xff]);
        for (_, _, name) in entries {
            bytes.extend(248u16.to_le_bytes());
            let mut t = [9u8; xmi::TIMBRE_BYTES];
            t[..10].copy_from_slice(format!("{name:<10}").as_bytes());
            bytes.extend(t);
        }
        Library::read(&bytes)
    }

    #[test]
    fn timbres_take_the_first_free_slots_and_banks_0_and_127_are_not_installed(
    ) -> Result<(), String> {
        let lib = library(&[(38, 60, "Kick"), (5, 55, "Horn")])?;
        let mut d = Driver::default();
        let messages = d.install(&[(38, 60), (3, 0), (36, RHYTHM_BANK)], &lib);
        assert_eq!(messages.len(), 1);
        let messages = d.install(&[(5, 55), (38, 60), (6, 55)], &lib);
        assert_eq!(
            messages,
            [xmi::dt1(
                xmi::timbre_address(1),
                lib.get(5, 55).unwrap_or(&[])
            )]
        );
        assert_eq!(
            d.slots.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(),
            ["Kick", "Horn"]
        );
        assert_eq!(d.rhythm_keys, BTreeSet::from([36]));
        assert_eq!(d.warnings.len(), 1, "patch 6 bank 55: {:?}", d.warnings);
        Ok(())
    }

    #[test]
    fn a_program_change_points_its_patch_at_the_slot_of_the_channels_bank() -> Result<(), String> {
        let lib = library(&[(38, 60, "Kick"), (5, 55, "Horn")])?;
        let mut d = Driver::default();
        d.install(&[(38, 60), (5, 55)], &lib);
        assert!(d.message(&[0xb1, 114, 55]).is_empty());
        assert_eq!(
            d.message(&[0xc1, 5]),
            [xmi::dt1(xmi::patch_address(5), &[2, 1]), vec![0xc1, 5]]
        );
        assert_eq!(d.message(&[0xc1, 5]), [vec![0xc1, 5]]);
        assert_eq!(
            d.message(&[0xc2, 5]),
            [xmi::dt1(xmi::patch_address(5), &[0, 5]), vec![0xc2, 5]]
        );
        d.message(&[0xb3, 114, 55]);
        assert_eq!(
            d.message(&[0xc3, 70])[0],
            xmi::dt1(xmi::patch_address(70), &[1, 6]),
            "not installed: back to B7"
        );
        assert_eq!(d.warnings.len(), 1);
        Ok(())
    }

    #[test]
    fn the_drivers_controllers_become_sysex_and_others_pass() -> Result<(), String> {
        let lib = library(&[(38, 60, "Kick")])?;
        let mut d = Driver::default();
        d.install(&[(38, 60)], &lib);
        d.message(&[0xb9, 114, 60]);
        d.message(&[0xc9, 38]);
        assert!(d.message(&[0xb9, 113, 127]).is_empty());
        assert!(d.slots[0].protected);
        assert_eq!(
            d.message(&[0xb9, 58, 36]),
            [xmi::dt1(xmi::flat(0x03_0140), &[0])]
        );
        assert_eq!(
            d.message(&[0xb1, 61, 1]),
            [xmi::dt1(xmi::flat(0x10_0001), &[1])]
        );
        for (c, v) in [(32, 0x10), (33, 0), (34, 0x16), (35, 50)] {
            assert!(d.message(&[0xb1, c, v]).is_empty());
        }
        assert_eq!(
            d.message(&[0xb1, 36, 0]),
            [xmi::dt1(xmi::flat(0x10_0016), &[50, 0])]
        );
        assert_eq!(d.message(&[0xb1, 7, 90]), [vec![0xb1, 7, 90]]);
        Ok(())
    }

    #[test]
    fn the_startup_protects_its_timbres_and_leaves_the_channels_banks() -> Result<(), String> {
        let lib = library(&[(38, startup::TIMBRE_BANK, "Kick"), (5, 55, "Horn")])?;
        let mut d = Driver::default();
        let messages = d.start(&lib);
        assert_eq!(d.slots.len(), 1);
        assert!(d.slots[0].protected);
        assert!(messages.contains(&xmi::dt1(xmi::patch_address(38), &[2, 0])));
        assert_eq!(d.warnings.len(), startup::TIMBRES.len() - 1);
        let rhythm: usize = messages
            .iter()
            .filter_map(|m| xmi::dt1_parts(m))
            .filter(|(at, _)| (rhythm_address(24)..rhythm_address(109)).contains(at))
            .map(|(_, data)| data.len())
            .sum();
        assert_eq!(rhythm, startup::RHYTHM.len() * 4);
        d.install(&[(5, 55)], &lib);
        let (channel, _) = startup::CHANNEL_BANKS
            .iter()
            .copied()
            .find(|&(_, b)| b == 55)
            .ok_or("no channel on bank 55")?;
        assert_eq!(
            d.message(&[0xc0 | channel, 5])[0],
            xmi::dt1(xmi::patch_address(5), &[2, 1])
        );
        Ok(())
    }
}
