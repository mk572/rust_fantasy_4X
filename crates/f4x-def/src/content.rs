//! All loaded game content: the registries and tables the simulation reads.

use crate::feature::Features;
use crate::map::Terrains;

/// Large, and the same for a whole game: share it (`Arc`). It is not `Clone` on purpose, so that no copy is made
/// by accident; [`Content::copy_to_change`] makes one.
#[derive(Debug, PartialEq, Default)]
pub struct Content {
    pub terrains: Terrains,
    pub features: Features,
    pub rules: crate::rules::Rules,
    pub settings: crate::settings::SettingsDef,
    pub fingerprint: String,
    pub mods: Vec<crate::modding::ModRecord>,
    pub notes: Vec<crate::load::ContentNote>,
    pub removed: Vec<(String, u16)>,
    pub loaded: Option<std::sync::Arc<Content>>,
}

impl Content {
    /// A copy of all of it, for one that is then changed.
    pub fn copy_to_change(&self) -> Content {
        let Content {
            terrains,
            features,
            rules,
            settings,
            fingerprint,
            mods,
            notes,
            removed,
            loaded,
        } = self;
        Content {
            terrains: terrains.clone(),
            features: features.clone(),
            rules: rules.copy_to_change(),
            settings: settings.clone(),
            fingerprint: fingerprint.clone(),
            mods: mods.clone(),
            notes: notes.clone(),
            removed: removed.clone(),
            loaded: loaded.clone(),
        }
    }

    pub fn as_loaded(&self) -> &Content {
        self.loaded.as_deref().unwrap_or(self)
    }
}
