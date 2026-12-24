//! The resources cities make and wizards spend.

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize,
)]
pub enum Resource {
    Food,
    Production,
    Gold,
    Power,
    Mana,
    Research,
    Skill,
}

impl Resource {
    pub const ALL: [Resource; 7] = [
        Resource::Food,
        Resource::Production,
        Resource::Gold,
        Resource::Power,
        Resource::Mana,
        Resource::Research,
        Resource::Skill,
    ];

    pub const CITY_ROWS: [Resource; 5] = [
        Resource::Food,
        Resource::Production,
        Resource::Gold,
        Resource::Power,
        Resource::Research,
    ];

    pub const GOLD_UPKEEP_SYMBOL: char = '\u{26AB}';
    pub const GOLD_UPKEEP_SYMBOL_TEN: char = '\u{1F4B8}';

    pub const fn alias(self) -> &'static str {
        match self {
            Resource::Food => "food",
            Resource::Production => "production",
            Resource::Gold => "gold",
            Resource::Power => "power",
            Resource::Mana => "mana",
            Resource::Research => "research",
            Resource::Skill => "skill",
        }
    }

    pub const fn symbol(self) -> char {
        match self {
            Resource::Food => '\u{1F35E}',
            Resource::Production => '\u{26CF}',
            Resource::Gold => '\u{1FA99}',
            Resource::Power | Resource::Mana | Resource::Skill => '\u{2728}',
            Resource::Research => '\u{1F4D5}',
        }
    }

    pub const fn symbol_ten(self) -> char {
        match self {
            Resource::Food => '\u{1F956}',
            Resource::Production => '\u{1F3ED}',
            Resource::Gold => '\u{1F4B0}',
            Resource::Power | Resource::Mana | Resource::Skill => '\u{1F4A5}',
            Resource::Research => '\u{1F4D6}',
        }
    }
}
