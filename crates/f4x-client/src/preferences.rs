//! Switches for how the game is shown or asked about, not its rules; kept outside the saves in
//! `settings/preferences.txt`.

use crate::client_settings::ClientSettings;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pref {
    SoundEffects,
    BackgroundMusic,
    EventMusic,
    WindowsSounds,
    CitySpellEvents,
    OverlandSpellEvents,
    SummoningEvents,
    EndOfTurnSummary,
    RazeCity,
    RandomEvents,
    EndOfTurnWait,
    StrategicCombatOnly,
    AutoUnitInformation,
    EnemyMoves,
    EnemySpells,
    SpellAnimations,
    ExpandingHelp,
    LeftClickMoves,
    PlayIntro,
    DimBehindBoxes,
    EdgeScrolling,
    OpenFinishedCities,
    CityBorders,
    AttackPreview,
    AbilityBox,
}

pub(crate) const PREFS: &[Pref] = &[
    Pref::SoundEffects,
    Pref::BackgroundMusic,
    Pref::EventMusic,
    Pref::WindowsSounds,
    Pref::CitySpellEvents,
    Pref::OverlandSpellEvents,
    Pref::SummoningEvents,
    Pref::EndOfTurnSummary,
    Pref::RazeCity,
    Pref::RandomEvents,
    Pref::EndOfTurnWait,
    Pref::StrategicCombatOnly,
    Pref::AutoUnitInformation,
    Pref::EnemyMoves,
    Pref::EnemySpells,
    Pref::SpellAnimations,
    Pref::ExpandingHelp,
    Pref::LeftClickMoves,
    Pref::PlayIntro,
    Pref::DimBehindBoxes,
    Pref::EdgeScrolling,
    Pref::OpenFinishedCities,
    Pref::CityBorders,
    Pref::AttackPreview,
    Pref::AbilityBox,
];

/// The switches in the battle's information window.
pub(crate) const BATTLE_PREFS: &[Pref] = &[
    Pref::AutoUnitInformation,
    Pref::AttackPreview,
    Pref::AbilityBox,
];

impl Pref {
    pub fn key(self) -> &'static str {
        match self {
            Pref::SoundEffects => "sound_effects",
            Pref::BackgroundMusic => "background_music",
            Pref::EventMusic => "event_music",
            Pref::WindowsSounds => "windows_sounds",
            Pref::CitySpellEvents => "city_spell_events",
            Pref::OverlandSpellEvents => "overland_spell_events",
            Pref::SummoningEvents => "summoning_events",
            Pref::EndOfTurnSummary => "end_of_turn_summary",
            Pref::RazeCity => "raze_city",
            Pref::RandomEvents => "random_events",
            Pref::EndOfTurnWait => "end_of_turn_wait",
            Pref::StrategicCombatOnly => "strategic_combat_only",
            Pref::AutoUnitInformation => "auto_unit_information",
            Pref::EnemyMoves => "enemy_moves",
            Pref::EnemySpells => "enemy_spells",
            Pref::SpellAnimations => "spell_animations",
            Pref::ExpandingHelp => "expanding_help",
            Pref::LeftClickMoves => "left_click_moves",
            Pref::PlayIntro => "play_intro",
            Pref::DimBehindBoxes => "dim_behind_boxes",
            Pref::EdgeScrolling => "edge_scrolling",
            Pref::OpenFinishedCities => "open_finished_cities",
            Pref::CityBorders => "city_borders",
            Pref::AttackPreview => "attack_preview",
            Pref::AbilityBox => "ability_box",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Pref::SoundEffects => "preferences.sound_effects",
            Pref::BackgroundMusic => "preferences.background_music",
            Pref::EventMusic => "preferences.event_music",
            Pref::WindowsSounds => "preferences.windows_sounds",
            Pref::CitySpellEvents => "preferences.city_spell_events",
            Pref::OverlandSpellEvents => "preferences.overland_spell_events",
            Pref::SummoningEvents => "preferences.summoning_events",
            Pref::EndOfTurnSummary => "preferences.end_of_turn_summary",
            Pref::RazeCity => "preferences.raze_city",
            Pref::RandomEvents => "preferences.random_events",
            Pref::EndOfTurnWait => "preferences.end_of_turn_wait",
            Pref::StrategicCombatOnly => "preferences.strategic_combat_only",
            Pref::AutoUnitInformation => "preferences.auto_unit_information",
            Pref::EnemyMoves => "preferences.enemy_moves",
            Pref::EnemySpells => "preferences.enemy_spells",
            Pref::SpellAnimations => "preferences.spell_animations",
            Pref::ExpandingHelp => "preferences.expanding_help",
            Pref::LeftClickMoves => "preferences.left_click_moves",
            Pref::PlayIntro => "preferences.play_intro",
            Pref::DimBehindBoxes => "preferences.dim_behind_boxes",
            Pref::EdgeScrolling => "preferences.edge_scrolling",
            Pref::OpenFinishedCities => "preferences.open_finished_cities",
            Pref::CityBorders => "preferences.city_borders",
            Pref::AttackPreview => "preferences.attack_preview",
            Pref::AbilityBox => "preferences.ability_box",
        }
    }
}

pub(crate) const FILE: &str = "settings/preferences.txt";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Preferences {
    on: Vec<bool>,
    pub music_volume: u8,
    pub effects_volume: u8,
    pub art_scale: u8,
    unknown: Vec<String>,
}

impl Default for Preferences {
    /// What the shipped `client_settings.ron` says.
    fn default() -> Self {
        let shipped = ClientSettings::default();
        Self::from_defaults(&shipped).unwrap_or_else(|_| Self::plain(&shipped))
    }
}

impl Preferences {
    pub fn get(&self, p: Pref) -> bool {
        self.on[p as usize]
    }

    pub fn set(&mut self, p: Pref, on: bool) {
        self.on[p as usize] = on;
    }

    pub fn toggle(&mut self, p: Pref) {
        self.on[p as usize] = !self.on[p as usize];
    }

    fn plain(settings: &ClientSettings) -> Self {
        Self {
            on: vec![false; PREFS.len()],
            music_volume: settings.music_volume,
            effects_volume: settings.effects_volume,
            art_scale: settings.art_scale,
            unknown: Vec::new(),
        }
    }

    pub fn from_defaults(settings: &ClientSettings) -> Result<Self, String> {
        let mut prefs = Self::plain(settings);
        for (key, &on) in &settings.preferences {
            let Some(&p) = PREFS.iter().find(|p| p.key() == key) else {
                return Err(format!("client_settings.ron: {key:?} is not a preference"));
            };
            prefs.set(p, on);
        }
        Ok(prefs)
    }

    pub fn load(path: &Path, base: Self) -> Self {
        let mut prefs = base;
        let Ok(text) = std::fs::read_to_string(path) else {
            return prefs;
        };
        for line in text.lines() {
            if let Some((key, value)) = line.split_once('=') {
                let allowed =
                    |v: &u8| crate::limit::allows(crate::client_settings::FILE, key.trim(), *v);
                match (key.trim(), value.trim().parse::<u8>().ok().filter(allowed)) {
                    ("music_volume", Some(v)) => prefs.music_volume = v,
                    ("effects_volume", Some(v)) => prefs.effects_volume = v,
                    ("art_scale", Some(v)) if crate::resolution::ART_SCALES.contains(&v) => {
                        prefs.art_scale = v
                    }
                    _ => {}
                }
                if let Some(&p) = PREFS.iter().find(|p| p.key() == key.trim()) {
                    prefs.set(p, value.trim() == "1");
                } else if !matches!(key.trim(), "music_volume" | "effects_volume" | "art_scale") {
                    prefs.unknown.push(line.trim().to_string());
                }
            }
        }
        prefs
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut text: String = PREFS
            .iter()
            .map(|&p| format!("{}={}\n", p.key(), u8::from(self.get(p))))
            .collect();
        for (key, value) in [
            ("music_volume", self.music_volume),
            ("effects_volume", self.effects_volume),
            ("art_scale", self.art_scale),
        ] {
            text += &format!("{}={}\n", key, value);
        }
        for line in &self.unknown {
            text += &format!("{line}\n");
        }
        std::fs::write(path, text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::{TestDir, TestResult};

    #[test]
    fn preferences_survive_a_save_and_unknown_lines_are_skipped() -> TestResult {
        let dir = TestDir::new("prefs");
        let path = dir.join("p.txt");
        let mut p = Preferences::default();
        p.toggle(Pref::RazeCity);
        p.toggle(Pref::StrategicCombatOnly);
        p.music_volume = 30;
        p.effects_volume = 0;
        p.art_scale = 2;
        p.save(&path)?;
        let mut text = std::fs::read_to_string(&path)?;
        text.push_str("nonsense=1\njunk\n");
        std::fs::write(&path, text)?;
        let loaded = Preferences::load(&path, Preferences::default());
        assert_eq!(loaded.unknown, ["nonsense=1"]);
        assert_eq!(
            Preferences {
                unknown: Vec::new(),
                ..loaded
            },
            p
        );
        assert_eq!(
            Preferences::load(&dir.join("gone.txt"), Preferences::default()),
            Preferences::default()
        );
        Ok(())
    }

    #[test]
    fn the_defaults_come_from_the_settings_file_and_a_saved_file_wins() -> TestResult {
        let mut settings = ClientSettings::default();
        for on in [false, true] {
            settings.preferences.insert("sound_effects".into(), on);
            assert_eq!(
                Preferences::from_defaults(&settings)?.get(Pref::SoundEffects),
                on
            );
        }
        settings.music_volume = 5;
        let base = Preferences::from_defaults(&settings)?;
        assert_eq!(base.music_volume, 5);
        let gone = Path::new("no/such/preferences.txt");
        assert_eq!(Preferences::load(gone, base.clone()), base);
        settings.preferences.insert("sound_effect".into(), false);
        assert!(Preferences::from_defaults(&settings).is_err());
        Ok(())
    }

    #[test]
    fn a_switch_toggles_both_ways_and_only_a_known_art_scale_is_taken() -> TestResult {
        let mut p = Preferences::default();
        let before = p.get(Pref::SoundEffects);
        p.toggle(Pref::SoundEffects);
        assert_eq!(p.get(Pref::SoundEffects), !before);
        p.toggle(Pref::SoundEffects);
        assert_eq!(p.get(Pref::SoundEffects), before);
        let dir = TestDir::new("prefs-scale");
        let path = dir.join("p.txt");
        let base = Preferences::default();
        for scale in 0..=u8::MAX {
            std::fs::write(&path, format!("art_scale={scale}\n"))?;
            let got = Preferences::load(&path, base.clone()).art_scale;
            let want = if crate::resolution::ART_SCALES.contains(&scale) {
                scale
            } else {
                base.art_scale
            };
            assert_eq!(got, want, "art_scale={scale}");
        }
        Ok(())
    }
}
