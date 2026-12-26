//! What a city is built up for, by the auto-builder and the AI.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default, strum::EnumIter)]
pub enum Focus {
    Magic,
    Population,
    Production,
    Defense,
    Offense,
    Exploration,
    Gold,
    #[default]
    Balanced,
}

impl Focus {
    pub fn choosable() -> impl Iterator<Item = Focus> {
        <Focus as strum::IntoEnumIterator>::iter().filter(|f| *f != Focus::Balanced)
    }

    pub fn key(self) -> &'static str {
        match self {
            Focus::Magic => "autobuild.focus_magic",
            Focus::Population => "autobuild.focus_population",
            Focus::Production => "autobuild.focus_production",
            Focus::Defense => "autobuild.focus_defense",
            Focus::Offense => "autobuild.focus_offense",
            Focus::Exploration => "autobuild.focus_exploration",
            Focus::Gold => "autobuild.focus_gold",
            Focus::Balanced => "autobuild.focus_balanced",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Focus::Magic => "Magic",
            Focus::Population => "Population",
            Focus::Production => "Production",
            Focus::Defense => "Defense",
            Focus::Offense => "Offense",
            Focus::Exploration => "Exploration",
            Focus::Gold => "Gold",
            Focus::Balanced => "Balanced",
        }
    }

    pub fn index(self) -> Option<usize> {
        Focus::choosable().position(|f| f == self)
    }
}

impl Focus {
    pub fn parse(text: &str) -> Option<Focus> {
        let t = text.to_lowercase();
        Focus::choosable()
            .chain([Focus::Balanced])
            .find(|f| f.name().to_lowercase() == t)
    }
}
