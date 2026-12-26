//! The client's own settings (`crates/f4x-client/content/client_settings.ron`): the language of the
//! messages and the starting state of the Settings screen's switches.

use std::collections::BTreeMap;
use std::path::Path;

pub const FILE: &str = "client_settings.ron";
const SHIPPED: &str = include_str!("../content/client_settings.ron");

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ClientSettings {
    pub language: String,
    pub music_volume: u8,
    pub effects_volume: u8,
    pub art_scale: u8,
    pub preferences: BTreeMap<String, bool>,
}

impl Default for ClientSettings {
    /// The shipped file, which is built into the program.
    fn default() -> Self {
        let mut all = Self {
            language: f4x_def::text::FALLBACK_LANGUAGE.into(),
            music_volume: 0,
            effects_volume: 0,
            art_scale: 1,
            preferences: BTreeMap::new(),
        };
        if let Ok(layer) = parse(SHIPPED) {
            all.lay(layer);
        }
        all
    }
}

impl ClientSettings {
    pub fn load(dirs: &[&Path]) -> Result<Self, String> {
        let mut all = Self::default();
        for dir in dirs.iter().rev() {
            let path = dir.join(FILE);
            if !path.exists() {
                continue;
            }
            let at = |e: String| format!("{}: {e}", path.display());
            let text = std::fs::read_to_string(&path).map_err(|e| at(e.to_string()))?;
            all.lay(parse(&text).map_err(|e| at(e.to_string()))?);
            all.check().map_err(at)?;
        }
        Ok(all)
    }

    fn lay(&mut self, layer: Layer) {
        if !layer.language.is_empty() {
            self.language = layer.language;
        }
        self.music_volume = layer.music_volume.unwrap_or(self.music_volume);
        self.effects_volume = layer.effects_volume.unwrap_or(self.effects_volume);
        self.art_scale = layer.art_scale.unwrap_or(self.art_scale);
        self.preferences.extend(layer.preferences);
    }

    fn check(&self) -> Result<(), String> {
        crate::limit::check(FILE, self)?;
        if !crate::resolution::ART_SCALES.contains(&self.art_scale) {
            return Err(format!("{} is no art scale", self.art_scale));
        }
        Ok(())
    }
}

fn parse(text: &str) -> Result<Layer, ron::error::SpannedError> {
    ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(text)
}

#[derive(serde::Deserialize)]
struct Layer {
    #[serde(default)]
    language: String,
    #[serde(default)]
    music_volume: Option<u8>,
    #[serde(default)]
    effects_volume: Option<u8>,
    #[serde(default)]
    art_scale: Option<u8>,
    #[serde(default)]
    preferences: BTreeMap<String, bool>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::{TestDir, TestResult};

    #[test]
    fn the_shipped_settings_name_every_switch() -> TestResult {
        let c = ClientSettings::load(&[Path::new(crate::test_app::CLIENT_CONTENT)])?;
        for p in crate::preferences::PREFS {
            assert!(c.preferences.contains_key(p.key()), "{}", p.key());
        }
        assert_eq!(c.preferences.len(), crate::preferences::PREFS.len());
        assert_eq!(c, ClientSettings::default());
        Ok(())
    }

    #[test]
    fn a_file_with_a_number_outside_its_limits_or_an_art_scale_without_art_is_refused() -> TestResult
    {
        let over = TestDir::new("client-settings-range");
        for field in ["music_volume", "effects_volume", "art_scale"] {
            for v in 0..=u8::MAX {
                let scale = field != "art_scale" || crate::resolution::ART_SCALES.contains(&v);
                let taken = scale && crate::limit::allows(FILE, field, v);
                std::fs::write(over.join(FILE), format!("({field}: {v})"))?;
                assert_eq!(
                    ClientSettings::load(&[&over]).is_ok(),
                    taken,
                    "{field}: {v}"
                );
            }
        }
        std::fs::write(over.join("client_settings.ron"), "(music_volume: 5)")?;
        assert_eq!(ClientSettings::load(&[&over])?.music_volume, 5);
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
