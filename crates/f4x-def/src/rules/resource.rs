//! The resources: what cities make and wizards store and spend. A resource is named by this enum
//! where the code picks one (the city screen's rows, the window that breaks a row down, the
//! symbols); the amounts themselves stay the typed fields of what holds them (a city's economy, a
//! wizard's treasury).
//!
//! Tests: in `f4x-lang`'s `symbol.rs`.

/// The resources, in the order of the city screen's rows (mana, which a wizard stores, after the
/// power the cities make).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Resource {
    Food,
    Production,
    Gold,
    /// The magic power a city makes, which the wizard divides into mana, research and skill.
    Power,
    Mana,
    Research,
}

impl Resource {
    /// Every resource, in order.
    pub const ALL: [Resource; 6] = [
        Resource::Food,
        Resource::Production,
        Resource::Gold,
        Resource::Power,
        Resource::Mana,
        Resource::Research,
    ];

    /// The rows of the city screen, top to bottom (`City_Screen_Draw`).
    pub const CITY_ROWS: [Resource; 5] = [
        Resource::Food,
        Resource::Production,
        Resource::Gold,
        Resource::Power,
        Resource::Research,
    ];

    /// The symbol of the gold a city's buildings cost each turn, and the one worth ten of it.
    pub const GOLD_UPKEEP_SYMBOL: char = '\u{26AB}';
    pub const GOLD_UPKEEP_SYMBOL_TEN: char = '\u{1F4B8}';

    /// The resource's name in lower case, as keys write it (`"food"`).
    pub const fn alias(self) -> &'static str {
        match self {
            Resource::Food => "food",
            Resource::Production => "production",
            Resource::Gold => "gold",
            Resource::Power => "power",
            Resource::Mana => "mana",
            Resource::Research => "research",
        }
    }

    /// The resource's character in text: the Unicode character closest in meaning, which the
    /// client's symbol font draws as the resource's own picture (`docs/fonts.md`, "The symbol
    /// font"; text writes it as `{@gold}`). Power is drawn with mana's symbol, as the original's
    /// city screen does.
    pub const fn symbol(self) -> char {
        match self {
            Resource::Food => '\u{1F35E}',
            Resource::Production => '\u{26CF}',
            Resource::Gold => '\u{1FA99}',
            Resource::Power | Resource::Mana => '\u{2728}',
            Resource::Research => '\u{1F4D5}',
        }
    }

    /// The character of the symbol worth ten (`{@gold10}`), which a long row draws first.
    pub const fn symbol_ten(self) -> char {
        match self {
            Resource::Food => '\u{1F956}',
            Resource::Production => '\u{1F3ED}',
            Resource::Gold => '\u{1F4B0}',
            Resource::Power | Resource::Mana => '\u{1F4A5}',
            Resource::Research => '\u{1F4D6}',
        }
    }
}
