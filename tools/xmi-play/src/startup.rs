//! What the game's startup song sets up in the unit before any music: `SNDDRV.LBX` entry 20
//! (`Roland_Timbre_Init`, loaded and played in ReMoM's `MoX/src/SOUND.c`), an XMI song with no notes
//! that the original plays through its MT-32 driver (`driver`). These are its effects, not the song:
//! no file of the original is in the repository. They were read off the song played through the
//! driver model. Rendered with the same time between the setup and the song, the main menu with these
//! numbers equals, bit for bit, the main menu after the song; the unit's output depends a little on
//! that time, which in the game is however long the player takes to reach the music.
//!
//! Tests: `driver` (`Driver::start`).

/// The bank of the startup timbres in the timbre library (`fat.mt`).
pub const TIMBRE_BANK: u8 = 60;

/// The patches of bank [`TIMBRE_BANK`] installed into timbre memory, slot 0 first, each protected
/// (controller 113) and its patch pointed at its slot (a program change in bank 60 on channel 10).
pub const TIMBRES: [u8; 28] = [
    38, 1, 39, 41, 42, 44, 45, 46, 47, 48, 51, 50, 5, 53, 7, 52, 49, 19, 20, 21, 26, 27, 28, 31,
    32, 33, 3, 0,
];

/// The rhythm setup of keys 24 to 108 (the unit's rhythm temp, printed 03 01 10): timbre (0 to 63
/// timbre memory, 64 and up the unit's rhythm sounds, 127 none), output level, pan, reverb switch.
/// Two SysEx messages of the song, then controller 58 for the drum timbres. Some keys name memory
/// slots above the startup timbres (29 to 37), which the songs' own timbres then fill.
pub const RHYTHM: [[u8; 4]; 85] = [
    [127, 0, 7, 0],
    [127, 0, 7, 0],
    [127, 0, 7, 0],
    [70, 100, 7, 0], // 24
    [93, 100, 7, 0],
    [71, 100, 7, 0],
    [73, 100, 7, 0],
    [55, 100, 7, 0], // 28
    [48, 100, 7, 0],
    [55, 100, 7, 0],
    [56, 100, 7, 0],
    [43, 100, 7, 1], // 32
    [0, 100, 7, 1],
    [1, 100, 7, 1],
    [2, 100, 7, 1],
    [3, 100, 9, 1], // 36
    [3, 100, 7, 1],
    [4, 100, 12, 1],
    [5, 100, 7, 1],
    [4, 100, 10, 1], // 40
    [6, 100, 7, 1],
    [4, 100, 8, 1],
    [7, 100, 7, 1],
    [4, 100, 6, 1], // 44
    [4, 100, 4, 1],
    [8, 100, 7, 1],
    [4, 100, 2, 1],
    [9, 100, 7, 1], // 48
    [10, 100, 7, 1],
    [11, 100, 7, 1],
    [12, 100, 11, 1],
    [13, 100, 7, 0], // 52
    [14, 100, 9, 1],
    [15, 100, 5, 0],
    [9, 100, 7, 1],
    [16, 100, 11, 0], // 56
    [11, 100, 3, 1],
    [12, 100, 5, 1],
    [13, 100, 9, 1],
    [14, 100, 9, 1], // 60
    [15, 100, 11, 1],
    [16, 100, 5, 1],
    [17, 100, 3, 1],
    [18, 100, 11, 1], // 64
    [17, 100, 11, 1],
    [18, 100, 9, 1],
    [19, 100, 5, 1],
    [22, 100, 9, 1], // 68
    [23, 100, 9, 1],
    [24, 100, 11, 1],
    [25, 100, 11, 0],
    [20, 100, 13, 1], // 72
    [21, 100, 7, 1],
    [22, 100, 7, 1],
    [29, 100, 3, 1],
    [30, 100, 5, 1], // 76
    [23, 100, 4, 1],
    [24, 100, 4, 1],
    [25, 100, 14, 1],
    [34, 100, 5, 1], // 80
    [35, 100, 7, 1],
    [26, 100, 7, 1],
    [36, 100, 7, 1],
    [37, 100, 7, 1], // 84
    [27, 100, 7, 1],
    [99, 100, 3, 1],
    [65, 100, 9, 1],
    [98, 100, 11, 1], // 88
    [69, 100, 9, 1],
    [97, 100, 5, 1],
    [72, 100, 3, 1],
    [124, 100, 11, 1], // 92
    [125, 100, 9, 1],
    [126, 100, 7, 1],
    [127, 0, 7, 0],
    [127, 0, 7, 0], // 96
    [127, 0, 7, 0],
    [127, 0, 7, 0],
    [127, 0, 7, 0],
    [127, 0, 7, 0], // 100
    [127, 0, 7, 0],
    [127, 0, 7, 0],
    [127, 0, 7, 0],
    [127, 0, 7, 0], // 104
    [127, 0, 7, 0], // 108
];

/// Reverb mode, time and level (controllers 61, 62 and 63).
pub const REVERB: [u8; 3] = [1, 3, 2];

/// Master volume (the SysEx queue of controllers 32 to 36). The song sends a second byte past the
/// system area, which the unit drops: not here.
pub const MASTER_VOLUME: u8 = 50;

/// The bank each channel has selected (controller 114) when the songs start, the channel counted
/// from 0: bank 55 on channels 2 to 9, bank 60 on channel 10. A song's program change without a bank
/// select of its own uses it.
pub const CHANNEL_BANKS: [(u8, u8); 9] = [
    (1, 55),
    (2, 55),
    (3, 55),
    (4, 55),
    (5, 55),
    (6, 55),
    (7, 55),
    (8, 55),
    (9, 60),
];
