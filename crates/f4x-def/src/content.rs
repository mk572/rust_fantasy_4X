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
    /// The settings of crates above this one, which they read themselves.
    pub attached: Vec<std::sync::Arc<dyn Attachment>>,
}

/// Settings of a crate above this one that travel with the content (the AI's). This crate knows nothing of them.
pub trait Attachment: std::any::Any + std::fmt::Debug + Send + Sync {
    fn as_any(&self) -> &dyn std::any::Any;
    fn same(&self, other: &dyn Attachment) -> bool;
}

impl<T: std::any::Any + std::fmt::Debug + PartialEq + Send + Sync> Attachment for T {
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn same(&self, other: &dyn Attachment) -> bool {
        other.as_any().downcast_ref::<T>() == Some(self)
    }
}

impl PartialEq for dyn Attachment {
    fn eq(&self, other: &dyn Attachment) -> bool {
        self.same(other)
    }
}

impl Content {
    /// Whether the bans of the chosen score options leave the computer wizards a race to be.
    pub fn leaves_a_race(&self, chosen: crate::settings::score_option::ChosenOptions) -> bool {
        let banned = |race: u16| {
            (self.settings.score_options.iter())
                .any(|o| chosen.has(o.num) && o.rules.ai_races_banned.contains(&race))
        };
        self.rules.races.defs().iter().any(|r| !banned(r.num))
    }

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
            attached,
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
            attached: attached.clone(),
        }
    }

    /// Puts settings of a crate above this one on the content, in place of those of the same type.
    pub fn attach<T: Attachment>(&mut self, settings: T) {
        self.attached.retain(|a| !(**a).as_any().is::<T>());
        self.attached.push(std::sync::Arc::new(settings));
    }

    /// The settings of this type that were put on the content.
    pub fn attached<T: Attachment>(&self) -> Option<&T> {
        self.attached
            .iter()
            .find_map(|a| (**a).as_any().downcast_ref())
    }

    pub fn as_loaded(&self) -> &Content {
        self.loaded.as_deref().unwrap_or(self)
    }
}
