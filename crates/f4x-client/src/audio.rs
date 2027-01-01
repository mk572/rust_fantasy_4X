//! Sound effects and music (`docs/sound.md`).

use crate::wizard_art::Music;
use std::collections::HashMap;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::task::{Context, Poll, Waker};
use strum::IntoEnumIterator;

use crate::input::Input;
use f4x_core::player::PlayerId;
use f4x_extract::sound::SoundTable;
use macroquad::audio::{
    load_sound_from_bytes, play_sound, set_sound_volume, stop_sound, PlaySoundParams, Sound,
};
use macroquad::prelude::*;

use crate::preferences::Pref;
use crate::view::{App, Screen};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, strum::EnumIter)]
pub(crate) enum Archive {
    SoundFx,
    Combat,
    NewSound,
    Music,
}

impl Archive {
    pub fn named(name: &str) -> Option<Self> {
        Self::iter().find(|a| a.folder() == name)
    }

    fn folder(self) -> &'static str {
        match self {
            Archive::SoundFx => "soundfx",
            Archive::Combat => "cmbtsnd",
            Archive::NewSound => "newsound",
            Archive::Music => "music",
        }
    }

    pub fn key(self, entry: u16) -> Key {
        format!("{}/{entry:03}", self.folder())
    }
}

pub(crate) type Key = String;

pub(crate) fn fx(entry: u16) -> Key {
    Archive::SoundFx.key(entry)
}

pub(crate) fn shot_sound(missile: usize) -> Option<Key> {
    Some(fx(match missile {
        0 => 19,  // lightning
        1 => 17,  // arrow
        2 => 20,  // fireball
        3 => 21,  // illusion
        4 => 15,  // rocks: the catapult
        5 => 18,  // sling
        6 => 22,  // death bolt
        7 => 23,  // ice bolt
        9 => 24,  // priest
        10 => 25, // dark elf
        11 => 26, // sprite and nature bolt
        _ => return None,
    }))
}

pub(crate) fn scream_sound(feminine: bool) -> Key {
    fx(if feminine { 34 } else { 35 })
}

pub(crate) fn click() -> Key {
    fx(2)
}

pub(crate) fn warning() -> Key {
    fx(0)
}

pub(crate) fn cannon_sound(unit_number: u16) -> Option<Key> {
    (unit_number == 80/* dwarven_steam_cannon */).then_some(fx(16))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Track {
    pub entry: u16,
    pub file: Option<&'static str>,
    pub looped: bool,
    pub event: bool,
}

impl Track {
    pub fn looping(entry: u16) -> Self {
        Self {
            entry,
            file: None,
            looped: true,
            event: false,
        }
    }

    pub fn piece(entry: u16) -> Self {
        Self {
            entry,
            file: None,
            looped: false,
            event: false,
        }
    }

    pub fn piece_file(file: &str) -> Self {
        static NAMES: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());
        let mut names = NAMES.lock().unwrap_or_else(|e| e.into_inner());
        let name = match names.iter().find(|n| **n == file) {
            Some(n) => *n,
            None => {
                let n: &'static str = Box::leak(file.to_string().into_boxed_str());
                names.push(n);
                n
            }
        };
        Self {
            entry: 0,
            file: Some(name),
            looped: false,
            event: false,
        }
    }

    fn key(&self) -> Key {
        self.file
            .map_or_else(|| Archive::Music.key(self.entry), str::to_string)
    }
}

pub(crate) mod music {
    pub const SOM_STARTED: u16 = 12;
    pub const INTRO: u16 = 112;
    pub const FANFARE: u16 = 115;
    pub const SPELL_FAILURE: u16 = 17;
    pub const NEW_SPELL: u16 = 40;
    pub const BACKGROUND_GOOD: u16 = 99;
    pub const BACKGROUND_NEUTRAL: u16 = 100;
    pub const BACKGROUND_NEGATIVE: u16 = 101;
    pub const COMBAT: u16 = 102; // + 0 or 1
    pub const MAIN_MENU: u16 = 104;
    pub const SITE_DISCOVERY: u16 = 105;
    pub const EVENT_GOOD: u16 = 106;
    pub const NEW_OUTPOST: u16 = 107;
    pub const BUILDING_FINISHED: u16 = 108;
    pub const WIN_MILITARY: u16 = 109;
    pub const LOSE_MILITARY: u16 = 110;
    pub const LOSE_BY_MAGIC: u16 = 111;
    pub const EVENT_BAD: u16 = 114;
    pub const FORCE_OF_NATURE: u16 = 27;
}

fn ready<F: Future>(future: F) -> Option<F::Output> {
    let mut future = std::pin::pin!(future);
    match future
        .as_mut()
        .poll(&mut Context::from_waker(Waker::noop()))
    {
        Poll::Ready(v) => Some(v),
        Poll::Pending => None,
    }
}

type Files = HashMap<Key, PathBuf>;

/// The folder of the Windows version's recordings, beside that of the original's: the same songs and effects
/// under the same names (`f4x-extract windows-audio`).
fn windows_dir(own: &Path) -> PathBuf {
    let mut name = own.file_name().unwrap_or_default().to_os_string();
    name.push("-windows");
    own.with_file_name(name)
}

pub(crate) struct Audio {
    of_mods: Files,
    original: Files,
    windows: Files,
    windows_first: bool,
    loaded: HashMap<Key, Option<Sound>>,
    playing: Option<(Track, Option<Sound>)>,
    pub battle_track: Option<(PlayerId, Track)>,
    pub table: SoundTable,
    pub effects_on: bool,
    pub music_on: bool,
    pub event_music_on: bool,
    music_volume: f32,
    effects_volume: f32,
    warning_drawn: bool,
    warning_open: bool,
}

impl Audio {
    pub fn silent() -> Self {
        Self {
            of_mods: Files::new(),
            original: Files::new(),
            windows: Files::new(),
            windows_first: false,
            loaded: HashMap::new(),
            playing: None,
            battle_track: None,
            table: SoundTable::default(),
            effects_on: false,
            music_on: false,
            event_music_on: false,
            music_volume: 0.7,
            effects_volume: 1.0,
            warning_drawn: false,
            warning_open: false,
        }
    }

    pub fn note_warning(&mut self) {
        self.warning_drawn = true;
    }

    pub fn warning_opened(&mut self) -> bool {
        let opened = self.warning_drawn && !self.warning_open;
        self.warning_open = self.warning_drawn;
        self.warning_drawn = false;
        opened
    }

    pub fn scan(mod_dirs: &[PathBuf], own: &Path, table: SoundTable) -> Self {
        let mut audio = Self::silent();
        audio.table = table;
        for dir in mod_dirs.iter().rev() {
            Self::scan_folder(&mut audio.of_mods, dir, "");
        }
        Self::scan_folder(&mut audio.original, own, "");
        Self::scan_folder(&mut audio.windows, &windows_dir(own), "");
        audio
    }

    fn scan_folder(files: &mut Files, folder: &Path, relative: &str) {
        let Ok(entries) = std::fs::read_dir(folder) else {
            return;
        };
        for e in entries.flatten() {
            let path = e.path();
            let Some(name) = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_string)
            else {
                continue;
            };
            if path.is_dir() {
                Self::scan_folder(files, &path, &format!("{relative}{name}/"));
                continue;
            }
            let ext = path.extension().and_then(|x| x.to_str()).unwrap_or("");
            if !ext.eq_ignore_ascii_case("ogg") && !ext.eq_ignore_ascii_case("wav") {
                continue;
            }
            let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
            if relative.is_empty() {
                continue;
            }
            files.insert(format!("{relative}{stem}"), path.clone());
            let digits: String = stem.chars().take_while(char::is_ascii_digit).collect();
            if !digits.is_empty()
                && digits.len() < stem.len()
                && stem[digits.len()..].starts_with('_')
            {
                files.insert(format!("{relative}{digits}"), path);
            }
        }
    }

    pub fn has_sound(&self, key: &str) -> bool {
        self.file(key).is_some()
    }

    /// A mod's file, else the chosen version's, else the other version's.
    fn file(&self, key: &str) -> Option<&PathBuf> {
        let (first, second) = if self.windows_first {
            (&self.windows, &self.original)
        } else {
            (&self.original, &self.windows)
        };
        [&self.of_mods, first, second]
            .into_iter()
            .find_map(|files| files.get(key))
    }

    /// Chooses the version whose recordings come first; the running piece starts again in it.
    pub fn prefer_windows(&mut self, windows: bool) {
        if self.windows_first == windows {
            return;
        }
        self.windows_first = windows;
        for sound in self.loaded.drain().filter_map(|(_, sound)| sound) {
            stop_sound(&sound);
        }
        if let Some((_, Some(sound))) = self.playing.take() {
            stop_sound(&sound);
        }
    }

    pub fn has_files(&self) -> bool {
        [&self.of_mods, &self.original, &self.windows]
            .iter()
            .any(|files| !files.is_empty())
    }

    fn load(&mut self, key: Key) -> Option<&Sound> {
        if !self.loaded.contains_key(&key) {
            let sound = self
                .file(&key)
                .and_then(|p| std::fs::read(p).ok())
                .and_then(|bytes| ready(load_sound_from_bytes(&bytes)))
                .and_then(Result::ok);
            self.loaded.insert(key.clone(), sound);
        }
        self.loaded.get(&key)?.as_ref()
    }

    pub fn set_volumes(&mut self, music: u8, effects: u8) {
        let music = f32::from(music) / 100.0;
        self.effects_volume = f32::from(effects) / 100.0;
        if (music - self.music_volume).abs() > f32::EPSILON {
            self.music_volume = music;
            if let Some((_, Some(sound))) = &self.playing {
                set_sound_volume(sound, music);
            }
        }
    }

    pub fn can_play(&mut self, key: Key) -> bool {
        self.load(key).is_some()
    }

    pub fn effect(&mut self, key: Option<Key>) {
        let Some(key) = key else { return };
        if !self.effects_on {
            return;
        }
        let volume = self.effects_volume;
        if let Some(sound) = self.load(key) {
            play_sound(
                sound,
                PlaySoundParams {
                    looped: false,
                    volume,
                },
            );
        }
    }

    pub fn stop_effect(&mut self, key: Option<Key>) {
        if let Some(Some(sound)) = key.and_then(|k| self.loaded.get(&k)) {
            stop_sound(sound);
        }
    }

    pub fn music(&mut self, want: Option<Track>) {
        let allowed = want.filter(|t| {
            if t.event {
                self.event_music_on
            } else {
                self.music_on
            }
        });
        if self.playing.as_ref().map(|(t, _)| *t) == allowed {
            return;
        }
        if let Some((_, Some(sound))) = self.playing.take() {
            stop_sound(&sound);
        }
        let Some(track) = allowed else { return };
        let sound = self
            .file(&track.key())
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|bytes| ready(load_sound_from_bytes(&bytes)))
            .and_then(Result::ok);
        if let Some(s) = &sound {
            play_sound(
                s,
                PlaySoundParams {
                    looped: track.looped,
                    volume: self.music_volume,
                },
            );
        }
        self.playing = Some((track, sound));
    }

    #[cfg(test)]
    fn current(&self) -> Option<Track> {
        self.playing.as_ref().map(|(t, _)| *t)
    }
}

fn background_entry(me: i32, rivals: &[i32]) -> u16 {
    let (Some(&best), Some(&worst)) = (rivals.iter().max(), rivals.iter().min()) else {
        return music::BACKGROUND_NEUTRAL;
    };
    if worst > 0 && me - worst / 10 <= worst {
        music::BACKGROUND_NEGATIVE
    } else if me + best / 10 >= best {
        music::BACKGROUND_GOOD
    } else {
        music::BACKGROUND_NEUTRAL
    }
}

fn combat_entry(wizard: Option<Music>, pick: usize) -> u16 {
    let second = pick % 2 == 1;
    match wizard {
        Some(w) if second => w.battle.1,
        Some(w) => w.battle.0,
        None => music::COMBAT + u16::from(second),
    }
}

pub(crate) fn diplomacy_entry(wizard: Music, bad: bool) -> u16 {
    if bad {
        wizard.angry
    } else {
        wizard.friendly
    }
}

impl App {
    pub(crate) fn update_audio(&mut self, input: &Input) {
        self.audio
            .set_volumes(self.prefs.music_volume, self.prefs.effects_volume);
        self.audio
            .prefer_windows(self.prefs.get(Pref::WindowsSounds));
        self.audio.effects_on = self.prefs.get(Pref::SoundEffects);
        self.audio.music_on = self.prefs.get(Pref::BackgroundMusic);
        self.audio.event_music_on = self.prefs.get(Pref::EventMusic);
        if input.mouse_pressed(MouseButton::Left) && self.click_lands_on_button(input) {
            self.audio.effect(Some(click()));
        }
        if self.audio.warning_opened() {
            self.audio.effect(Some(warning()));
        }
        let want = self.want_music();
        self.audio.music(want);
    }

    fn click_lands_on_button(&self, input: &Input) -> bool {
        let at: Vec2 = input.mouse_position().into();
        let lay = crate::frame::Layout::new();
        match self.screen {
            Screen::Console => false,
            Screen::Map => !lay.rect(crate::frame::spot::MAP).contains(at),
            Screen::Battle => !lay
                .rect((0.0, 0.0, crate::resolution::DESIGN_W, 164.0))
                .contains(at),
            _ => true,
        }
    }

    pub(crate) fn want_music(&mut self) -> Option<Track> {
        if self.game.in_battle() || matches!(self.screen, Screen::Battle) {
            return self.combat_track();
        }
        self.audio.battle_track = None;
        if let Some(track) = self.end_scene_track() {
            return Some(track);
        }
        match self.screen {
            Screen::MainMenu => return Some(Track::looping(music::MAIN_MENU)),
            Screen::Intro => return Some(Track::piece(music::INTRO)),
            Screen::Create | Screen::Options => return None,
            Screen::Diplomacy => return self.pages.get(&self.screen).and_then(|p| p.music(self)),
            Screen::GameOver => return self.game_over_track(),
            _ => {}
        }
        self.piece_track()
            .or_else(|| Some(Track::looping(self.background_track())))
    }

    fn piece_track(&self) -> Option<Track> {
        if !matches!(self.screen, Screen::Map | Screen::Magic | Screen::Outpost) {
            return None;
        }
        if let Screen::Outpost = self.screen {
            return self
                .pages
                .get(&self.screen)
                .and_then(|page| page.music(self));
        }
        if self.game_over_pending() {
            return None;
        }
        if let Some(track) = self.modals.music() {
            return Some(track);
        }
        None
    }

    fn game_over_pending(&self) -> bool {
        self.game.game_over().is_some() && !self.game_over_seen
    }

    fn background_track(&self) -> u16 {
        let at = (self.game.round() as usize).saturating_sub(1).min(287);
        let power = |p: PlayerId| {
            self.game
                .player(p)
                .and_then(|h| h.history().get(at).copied())
                .map(i32::from)
        };
        let rivals: Vec<i32> = self
            .game
            .player_ids()
            .into_iter()
            .filter(|&p| p != self.me && self.game.is_wizard(p))
            .filter_map(power)
            .collect();
        power(self.me).map_or(music::BACKGROUND_NEUTRAL, |me| {
            background_entry(me, &rivals)
        })
    }

    pub(crate) fn wizard_tracks_of(&self, player: PlayerId) -> Option<Music> {
        let slot = self.game.wizard(player)?.portrait();
        self.art
            .has_wizard(slot)
            .then(|| self.art.wizard(slot).music)
    }

    fn combat_track(&mut self) -> Option<Track> {
        let battle = self.game.battle()?;
        let foe = if battle.attacker == self.me {
            battle.defender
        } else {
            battle.attacker
        };
        if let Some((who, track)) = self.audio.battle_track {
            if who == foe {
                return Some(track);
            }
        }
        let pick = (self.game.round() as usize + usize::from(foe.0)) % 2;
        let wizard = self
            .wizard_tracks_of(foe)
            .filter(|_| self.game.is_wizard(foe));
        let track = Track::looping(combat_entry(wizard, pick));
        self.audio.battle_track = Some((foe, track));
        Some(track)
    }

    fn game_over_track(&self) -> Option<Track> {
        let over = self.game.game_over()?;
        let won = over.winner == self.me;
        Some(Track::piece(match (won, over.kind) {
            (true, _) => music::WIN_MILITARY,
            (false, f4x_core::world::endgame::EndKind::SpellOfMastery) => music::LOSE_BY_MAGIC,
            (false, _) => music::LOSE_MILITARY,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fixed_sounds_are_files_of_the_extracted_archives() {
        assert_eq!(shot_sound(1), Some(fx(17)));
        assert_eq!(shot_sound(8), None);
        assert_eq!(scream_sound(true), fx(34));
        assert_eq!(scream_sound(false), fx(35));
        assert_eq!(Archive::NewSound.key(20), "newsound/020");
        assert_eq!(Archive::Combat.key(3), "cmbtsnd/003");
    }

    #[test]
    fn the_steam_cannon_fires_a_cannon_and_nothing_else_does() -> Result<(), String> {
        let units = &crate::test_app::shipped::content().rules.units;
        let cannon = units
            .iter()
            .map(|(_, u)| u)
            .find(|u| u.id == "dwarven_steam_cannon")
            .ok_or("the steam cannon is missing")?;
        assert_eq!(cannon_sound(cannon.num), Some(fx(16)));
        assert!(units
            .iter()
            .map(|(_, u)| u)
            .filter(|u| u.id != "dwarven_steam_cannon")
            .all(|u| cannon_sound(u.num).is_none()));
        assert_eq!(warning(), fx(0));
        Ok(())
    }

    #[test]
    fn a_warning_box_clicks_once_when_it_opens() {
        let mut audio = Audio::silent();
        assert!(!audio.warning_opened(), "no box, no click");
        audio.note_warning();
        assert!(audio.warning_opened(), "it opens");
        audio.note_warning();
        assert!(!audio.warning_opened(), "it stays open: no second click");
        assert!(!audio.warning_opened(), "it closes");
        audio.note_warning();
        assert!(audio.warning_opened(), "another box opens");
    }

    #[test]
    fn every_missile_the_client_draws_has_a_sound_but_the_unknown() {
        for missile in [0, 1, 2, 3, 4, 5, 6, 7, 9, 10, 11] {
            assert!(shot_sound(missile).is_some(), "{missile}");
        }
    }

    #[test]
    fn the_background_track_follows_the_standing() {
        assert_eq!(background_entry(50, &[]), music::BACKGROUND_NEUTRAL);
        assert_eq!(background_entry(100, &[100, 40]), music::BACKGROUND_GOOD);
        assert_eq!(background_entry(90, &[120, 80]), music::BACKGROUND_NEUTRAL);
        assert_eq!(background_entry(60, &[100, 80]), music::BACKGROUND_NEGATIVE);
        assert_eq!(background_entry(10, &[100, 80]), music::BACKGROUND_NEGATIVE);
        assert_eq!(background_entry(80, &[80, 80]), music::BACKGROUND_NEGATIVE);
        assert_eq!(background_entry(100, &[0, 100]), music::BACKGROUND_GOOD);
    }

    #[test]
    fn battles_and_talks_use_the_wizards_own_pair() {
        assert_eq!(combat_entry(None, 0), 102);
        assert_eq!(combat_entry(None, 3), 103);
        let music = Music {
            friendly: 1,
            angry: 2,
            battle: (3, 4),
        };
        assert_eq!(combat_entry(Some(music), 0), 3);
        assert_eq!(combat_entry(Some(music), 1), 4);
        assert_eq!(diplomacy_entry(music, false), 1);
        assert_eq!(diplomacy_entry(music, true), 2);
    }

    #[test]
    fn music_follows_its_switch_and_event_pieces_their_own() {
        let mut a = Audio::silent();
        let bg = Track::looping(100);
        let event = Track {
            entry: 106,
            file: None,
            looped: false,
            event: true,
        };
        a.music(Some(bg));
        assert_eq!(a.current(), None, "music off");
        a.music_on = true;
        a.music(Some(bg));
        assert_eq!(a.current(), Some(bg));
        a.music(Some(event));
        assert_eq!(a.current(), None, "Event Music is off");
        a.event_music_on = true;
        a.music(Some(event));
        assert_eq!(a.current(), Some(event));
        a.music(None);
        assert_eq!(a.current(), None);
    }

    #[test]
    fn files_are_found_by_their_path_and_the_entry_of_an_extracted_name(
    ) -> f4x_def::testdir::TestResult {
        let dir = f4x_def::testdir::TestDir::new("audio-scan");
        std::fs::create_dir_all(dir.join("soundfx"))?;
        std::fs::create_dir_all(dir.join("music"))?;
        std::fs::write(dir.join("soundfx/002_left_btn_clk.ogg"), b"x")?;
        std::fs::write(dir.join("soundfx/readme.txt"), b"x")?;
        std::fs::write(dir.join("music/104_main_menu.ogg"), b"x")?;
        std::fs::write(dir.join("music/104_main_menu.xmi"), b"x")?;
        let a = Audio::scan(&[], &dir, SoundTable::default());
        assert!(a.has_sound(&fx(2)));
        assert!(a.has_sound("soundfx/002_left_btn_clk"));
        assert!(a.has_sound(&Archive::Music.key(104)));
        assert_eq!(a.original.len(), 4);
        std::fs::create_dir_all(dir.join("mymod/deep"))?;
        std::fs::write(dir.join("mymod/deep/zap.wav"), b"x")?;
        let a = Audio::scan(&[], &dir, SoundTable::default());
        assert!(a.has_sound("mymod/deep/zap"));
        assert!(!Audio::scan(&[], &dir.join("none"), SoundTable::default()).has_files());
        Ok(())
    }

    #[test]
    fn a_mods_sound_replaces_the_one_of_the_same_entry() -> f4x_def::testdir::TestResult {
        let root = f4x_def::testdir::TestDir::new("audio-mods");
        let (own, high) = (root.join("own"), root.join("high"));
        for d in [&own, &high] {
            std::fs::create_dir_all(d.join("soundfx"))?;
        }
        std::fs::write(own.join("soundfx/002_click.ogg"), b"x")?;
        std::fs::write(own.join("soundfx/003_other.ogg"), b"x")?;
        std::fs::write(high.join("soundfx/002_mine.ogg"), b"x")?;
        let a = Audio::scan(std::slice::from_ref(&high), &own, SoundTable::default());
        assert_eq!(a.file(&fx(2)), Some(&high.join("soundfx/002_mine.ogg")));
        assert_eq!(a.file(&fx(3)), Some(&own.join("soundfx/003_other.ogg")));
        Ok(())
    }

    #[test]
    fn the_chosen_versions_recording_plays_and_the_other_versions_fills_its_gaps(
    ) -> f4x_def::testdir::TestResult {
        let root = f4x_def::testdir::TestDir::new("audio-versions");
        let own = root.join("audio");
        let windows = windows_dir(&own);
        for (dir, name) in [
            (&own, "001_a"),
            (&own, "002"),
            (&windows, "002"),
            (&windows, "003"),
        ] {
            std::fs::create_dir_all(dir.join("soundfx"))?;
            std::fs::write(dir.join(format!("soundfx/{name}.ogg")), b"x")?;
        }
        let mut a = Audio::scan(&[], &own, SoundTable::default());
        for (windows_first, both) in [(false, &own), (true, &windows)] {
            a.prefer_windows(windows_first);
            assert_eq!(a.file(&fx(1)), Some(&own.join("soundfx/001_a.ogg")));
            assert_eq!(a.file(&fx(2)), Some(&both.join("soundfx/002.ogg")));
            assert_eq!(a.file(&fx(3)), Some(&windows.join("soundfx/003.ogg")));
        }
        std::fs::remove_dir_all(&own)?;
        let a = Audio::scan(&[], &own, SoundTable::default());
        assert!(a.has_files() && a.has_sound(&fx(2)));
        Ok(())
    }

    #[test]
    fn changing_the_version_starts_the_running_piece_again() {
        let mut a = Audio::silent();
        a.music_on = true;
        let track = Track::looping(music::MAIN_MENU);
        a.music(Some(track));
        a.prefer_windows(false);
        assert_eq!(a.current(), Some(track));
        a.prefer_windows(true);
        assert_eq!(a.current(), None);
        a.music(Some(track));
        assert_eq!(a.current(), Some(track));
    }
}
