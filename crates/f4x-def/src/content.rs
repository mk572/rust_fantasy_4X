//! All loaded game content: the registries and tables the simulation reads.

use crate::feature::Features;
use crate::map::Terrains;

#[derive(Debug, Clone, PartialEq, Default)]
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
    pub fn as_loaded(&self) -> &Content {
        self.loaded.as_deref().unwrap_or(self)
    }
}
