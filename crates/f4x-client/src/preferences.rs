//! Off: a right click moves; Play Intro; Dim Behind Boxes; Edge Scrolling; Open Finished Cities).
//! Twenty-two switches that change how the game is shown or asked about, not its rules. They live
//! outside the saves, in `settings/preferences.txt`, one `name=0|1` line each, so every game shares
//! them.

use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Pref {
    SoundEffects,
    BackgroundMusic,
    EventMusic,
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
}

pub(crate) const PREFS: &[Pref] = &[
    Pref::SoundEffects,
    Pref::BackgroundMusic,
    Pref::EventMusic,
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
];

impl Pref {
    /// The name in the file.
    pub fn key(self) -> &'static str {
        match self {
            Pref::SoundEffects => "sound_effects",
            Pref::BackgroundMusic => "background_music",
            Pref::EventMusic => "event_music",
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
        }
    }

    /// The key of the label on the Settings screen.
    pub fn label(self) -> &'static str {
        match self {
            Pref::SoundEffects => "preferences.sound_effects",
            Pref::BackgroundMusic => "preferences.background_music",
            Pref::EventMusic => "preferences.event_music",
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
        }
    }

    /// The state without a `client_settings.ron`: everything is on except strategic combat and
    /// edge scrolling.
    fn default_on(self) -> bool {
        !matches!(self, Pref::StrategicCombatOnly | Pref::EdgeScrolling)
    }
}

/// Where the preferences are kept.
pub(crate) const FILE: &str = "settings/preferences.txt";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Preferences {
    /// Whether each preference is on, by `Pref` number (as long as `PREFS`).
    on: Vec<bool>,
    /// The music and effect volumes, 0 to 100 (the Settings screen's sliders).
    pub music_volume: u8,
    pub effects_volume: u8,
    /// The scale of the art (1, 2 or 4; `crate::resolution`): 320x200, 640x400 or 1280x800
    /// pictures for the same screen layout. Read at start-up.
    pub art_scale: u8,
    /// The `key=value` lines of the file this version does not know (a newer version wrote them):
    /// kept, and written back, so that going back and forth between versions loses nothing.
    unknown: Vec<String>,
}

/// The volumes a game starts with.
const MUSIC_VOLUME: u8 = 70;
const EFFECTS_VOLUME: u8 = 100;

impl Default for Preferences {
    fn default() -> Self {
        Self {
            on: PREFS.iter().copied().map(Pref::default_on).collect(),
            music_volume: MUSIC_VOLUME,
            effects_volume: EFFECTS_VOLUME,
            art_scale: 1,
            unknown: Vec::new(),
        }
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

    /// The switches as `content/client_settings.ron` sets them; one it does not name stays at the
    /// built-in default. A name that is no switch is an error (a typo would go unnoticed).
    pub fn from_defaults(named: &BTreeMap<String, bool>) -> Result<Self, String> {
        let mut prefs = Self::default();
        for (key, &on) in named {
            let Some(&p) = PREFS.iter().find(|p| p.key() == key) else {
                return Err(format!("client_settings.ron: {key:?} is not a preference"));
            };
            prefs.set(p, on);
        }
        Ok(prefs)
    }

    /// Read the file over `base`; a missing or damaged one gives `base`, and a name it does not
    /// know is skipped.
    pub fn load(path: &Path, base: Self) -> Self {
        let mut prefs = base;
        let Ok(text) = std::fs::read_to_string(path) else {
            return prefs;
        };
        for line in text.lines() {
            if let Some((key, value)) = line.split_once('=') {
                let volume = value.trim().parse::<u8>().ok().map(|v| v.min(100));
                match (key.trim(), volume) {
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
    fn everything_is_on_but_strategic_combat_and_edge_scrolling() {
        let p = Preferences::default();
        assert!(p.get(Pref::SoundEffects) && p.get(Pref::SpellAnimations));
        assert!(!p.get(Pref::StrategicCombatOnly) && !p.get(Pref::EdgeScrolling));
    }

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
        let named: BTreeMap<_, _> = [("sound_effects".to_string(), false)].into();
        let base = Preferences::from_defaults(&named)?;
        assert!(!base.get(Pref::SoundEffects) && base.get(Pref::RazeCity));
        let gone = Path::new("no/such/preferences.txt");
        assert_eq!(Preferences::load(gone, base.clone()), base);
        let typo: BTreeMap<_, _> = [("sound_effect".to_string(), false)].into();
        assert!(Preferences::from_defaults(&typo).is_err());
        Ok(())
    }

    #[test]
    fn the_shipped_settings_name_every_preference() -> TestResult {
        let def = crate::client_settings::ClientSettings::load(&[std::path::Path::new(
            crate::test_app::CLIENT_CONTENT,
        )])?;
        for &p in PREFS {
            assert!(def.preferences.contains_key(p.key()), "{}", p.key());
        }
        let base = Preferences::from_defaults(&def.preferences)?;
        assert!(!base.get(Pref::StrategicCombatOnly) && base.get(Pref::SoundEffects));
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
