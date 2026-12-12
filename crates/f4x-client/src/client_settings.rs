//! The client's own settings (`crates/f4x-client/content/client_settings.ron`): the language of
//! the messages and the starting state of the Settings screen's switches. None of it changes the
//! rules of a game; the choices that do (starting gold, map size, difficulty) are in the rules'
//! `rules_settings.ron`.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct ClientSettings {
    /// The language of the messages: a folder of `content/text/` (two letters, `en`).
    pub language: String,
    /// The Settings screen's switches by name (the client knows the names), on or off.
    pub preferences: BTreeMap<String, bool>,
}

impl Default for ClientSettings {
    /// Without a file: the fallback language, every switch at the client's own default.
    fn default() -> Self {
        Self {
            language: f4x_def::text::FALLBACK_LANGUAGE.into(),
            preferences: BTreeMap::new(),
        }
    }
}

impl ClientSettings {
    /// Read `client_settings.ron` from every one of `dirs`, the game's first: a switch a mod names
    /// replaces the game's, and so does the language it names. The file is optional; one that is
    /// there must parse.
    pub fn load(dirs: &[&Path]) -> Result<Self, String> {
        let mut all = Self::default();
        for dir in dirs.iter().rev() {
            let path = dir.join("client_settings.ron");
            if !path.exists() {
                continue;
            }
            let text =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let layer: Layer =
                ron::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
            if !layer.language.is_empty() {
                all.language = layer.language;
            }
            all.preferences.extend(layer.preferences);
        }
        Ok(all)
    }
}

/// One file of `client_settings.ron`: what it names.
#[derive(serde::Deserialize)]
struct Layer {
    #[serde(default)]
    language: String,
    #[serde(default)]
    preferences: BTreeMap<String, bool>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::{TestDir, TestResult};

    #[test]
    fn the_shipped_settings_name_the_language_and_every_switch() -> TestResult {
        let c = ClientSettings::load(&[Path::new(crate::test_app::CLIENT_CONTENT)])?;
        assert_eq!(c.language, "en");
        assert_eq!(c.preferences.len(), crate::preferences::PREFS.len());
        assert!(!c.preferences["strategic_combat_only"] && c.preferences["sound_effects"]);
        Ok(())
    }

    #[test]
    fn a_settings_file_can_change_the_language_and_must_parse() -> TestResult {
        let over = TestDir::new("client-settings");
        assert_eq!(ClientSettings::load(&[&over])?, ClientSettings::default());
        std::fs::write(over.join("client_settings.ron"), r#"(language: "de")"#)?;
        assert_eq!(ClientSettings::load(&[&over])?.language, "de");
        std::fs::write(over.join("client_settings.ron"), "(language: ")?;
        assert!(ClientSettings::load(&[&over]).is_err());
        Ok(())
    }
}

#[cfg(test)]
mod layer_tests {
    use super::*;
    use f4x_def::testdir::{TestDir, TestResult};

    #[test]
    fn a_mod_changes_the_switches_it_names_and_leaves_the_rest() -> TestResult {
        let game = Path::new(crate::test_app::CLIENT_CONTENT);
        let base = ClientSettings::load(&[game])?;
        let (name, on) = base.preferences.iter().next().ok_or("no switches")?;
        let own = TestDir::new("client_settings_mod");
        std::fs::write(
            own.join("client_settings.ron"),
            format!(r#"(preferences: {{"{name}": {}}})"#, !on),
        )?;
        let mixed = ClientSettings::load(&[own.as_ref(), game])?;
        assert_eq!(mixed.preferences[name], !on);
        assert_eq!(mixed.preferences.len(), base.preferences.len());
        assert_eq!(mixed.language, base.language);
        Ok(())
    }
}
