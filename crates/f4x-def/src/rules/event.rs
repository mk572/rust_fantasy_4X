//! The kinds of random event (`docs/game-flow.md` 13), named by the content's table of what is drawn.

use serde::{Deserialize, Serialize};

/// One row of the table a random event is drawn from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventRow {
    pub event: EventKind,
    /// Chances in the draw, against the sum of the table's.
    pub weight: u32,
    /// The first turn the event can happen.
    #[serde(default)]
    pub from_turn: u32,
}

/// The events. The first eighteen are numbered as in `EVENTS.LBX`, the others come after them.
/// Which of them are drawn, and how often, is content: `events.table` of `rules.ron`.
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
}

impl EventKind {
    /// Every kind.
    pub fn all() -> impl Iterator<Item = EventKind> {
        <EventKind as strum::IntoEnumIterator>::iter()
    }

    /// The event's number in `EVENTS.LBX` and `EVENTMSG.LBX`, from 1.
    pub fn number(self) -> u32 {
        self as u32
    }

    /// The name a save file and the console use.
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
        }
    }

    pub fn from_id(id: &str) -> Option<EventKind> {
        Self::all().find(|e| e.id() == id)
    }

    /// Good events fall more on the weak wizards, bad ones on the strong (`m_event_good_array`).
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
        )
    }

    /// The events that act on the whole world while they last: the moons, the conjunctions and
    /// Mana Short. Only one of them goes on at a time.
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

    /// The one-off events that happen to every wizard at once.
    pub fn is_for_all(self) -> bool {
        matches!(self, EventKind::Disjunction | EventKind::StrokeOfGenius)
    }

    /// Whether the event goes on for turns (the others happen and are over).
    pub fn lasts(self) -> bool {
        self.is_world() || matches!(self, EventKind::Plague | EventKind::PopulationBoom)
    }

    /// Events that fall on one of the victim's cities.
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
