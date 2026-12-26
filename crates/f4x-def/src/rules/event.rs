//! The kinds of random event (`docs/game-flow.md` 13).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventRow {
    pub event: EventKind,
    pub weight: u32,
    #[serde(default)]
    pub from_turn: u32,
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, strum::EnumIter, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    GreatMeteor = 1,
    Gift,
    Disjunction,
    Marriage,
    Earthquake,
    Piracy,
    Plague,
    Rebellion,
    Donation,
    Depletion,
    NewMinerals,
    PopulationBoom,
    GoodMoon,
    BadMoon,
    ConjunctionChaos,
    ConjunctionNature,
    ConjunctionSorcery,
    ManaShort,
    AetherFlux,
    StrokeOfGenius,
    MonsterInvasion,
    RaisingIsland,
}

impl EventKind {
    pub fn all() -> impl Iterator<Item = EventKind> {
        <EventKind as strum::IntoEnumIterator>::iter()
    }

    pub fn number(self) -> u32 {
        self as u32
    }

    pub fn id(self) -> &'static str {
        match self {
            EventKind::GreatMeteor => "great_meteor",
            EventKind::Gift => "gift",
            EventKind::Disjunction => "disjunction",
            EventKind::Marriage => "marriage",
            EventKind::Earthquake => "earthquake",
            EventKind::Piracy => "piracy",
            EventKind::Plague => "plague",
            EventKind::Rebellion => "rebellion",
            EventKind::Donation => "donation",
            EventKind::Depletion => "depletion",
            EventKind::NewMinerals => "new_minerals",
            EventKind::PopulationBoom => "population_boom",
            EventKind::GoodMoon => "good_moon",
            EventKind::BadMoon => "bad_moon",
            EventKind::ConjunctionChaos => "conjunction_chaos",
            EventKind::ConjunctionNature => "conjunction_nature",
            EventKind::ConjunctionSorcery => "conjunction_sorcery",
            EventKind::ManaShort => "mana_short",
            EventKind::AetherFlux => "aether_flux",
            EventKind::StrokeOfGenius => "stroke_of_genius",
            EventKind::MonsterInvasion => "monster_invasion",
            EventKind::RaisingIsland => "raising_island",
        }
    }

    pub fn from_id(id: &str) -> Option<EventKind> {
        Self::all().find(|e| e.id() == id)
    }

    pub fn is_good(self) -> bool {
        !matches!(
            self,
            EventKind::GreatMeteor
                | EventKind::Earthquake
                | EventKind::Piracy
                | EventKind::Plague
                | EventKind::Rebellion
                | EventKind::Depletion
                | EventKind::ManaShort
                | EventKind::AetherFlux
                | EventKind::MonsterInvasion
        )
    }

    pub fn is_world(self) -> bool {
        matches!(
            self,
            EventKind::GoodMoon
                | EventKind::BadMoon
                | EventKind::ConjunctionChaos
                | EventKind::ConjunctionNature
                | EventKind::ConjunctionSorcery
                | EventKind::ManaShort
                | EventKind::AetherFlux
        )
    }

    pub fn is_for_all(self) -> bool {
        matches!(
            self,
            EventKind::Disjunction
                | EventKind::StrokeOfGenius
                | EventKind::MonsterInvasion
                | EventKind::RaisingIsland
        )
    }

    pub fn lasts(self) -> bool {
        self.is_world() || matches!(self, EventKind::Plague | EventKind::PopulationBoom)
    }

    pub fn needs_city(self) -> bool {
        matches!(
            self,
            EventKind::GreatMeteor
                | EventKind::Marriage
                | EventKind::Earthquake
                | EventKind::Plague
                | EventKind::Rebellion
                | EventKind::PopulationBoom
        )
    }
}
