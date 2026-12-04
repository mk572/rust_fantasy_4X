//! The six realms of magic. A realm is named by this enum everywhere: in the code and in the
//! content files (`realm: Nature`); `realms.ron` holds what is data about each.
//!
//! Tests: in `f4x-core`'s `battle/immunity/tests.rs`, on the shipped content.

use super::damage_type::DamageType;

/// The realms of magic, in the original's order (`sbr_Nature` 0 to `sbr_Arcane` 5).
#[derive(
    Debug,
    Clone,
    Copy,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    serde::Serialize,
    serde::Deserialize,
)]
pub enum Realm {
    /// The default only fills a table that is not read yet (number 0, as it was).
    #[default]
    Nature,
    Sorcery,
    Chaos,
    Life,
    Death,
    Arcane,
}

impl Realm {
    /// Every realm, in order.
    pub const ALL: [Realm; 6] = [
        Realm::Nature,
        Realm::Sorcery,
        Realm::Chaos,
        Realm::Life,
        Realm::Death,
        Realm::Arcane,
    ];

    /// The five realms that have spell books (arcane has none).
    pub const BOOKS: [Realm; 5] = [
        Realm::Nature,
        Realm::Sorcery,
        Realm::Chaos,
        Realm::Life,
        Realm::Death,
    ];

    /// The realm numbered `num` (the original's realm number).
    pub fn from_num(num: u16) -> Option<Realm> {
        Some(match num {
            0 => Realm::Nature,
            1 => Realm::Sorcery,
            2 => Realm::Chaos,
            3 => Realm::Life,
            4 => Realm::Death,
            5 => Realm::Arcane,
            _ => return None,
        })
    }

    /// The realm's number (the original's), for a table indexed by realm.
    pub fn num(self) -> u16 {
        self as u16
    }

    /// The realm's place in [`Realm::ALL`].
    pub fn index(self) -> usize {
        self as usize
    }

    /// The realm's name in lower case, as keys and file names write it (`"nature"`).
    pub fn alias(self) -> &'static str {
        match self {
            Realm::Nature => "nature",
            Realm::Sorcery => "sorcery",
            Realm::Chaos => "chaos",
            Realm::Life => "life",
            Realm::Death => "death",
            Realm::Arcane => "arcane",
        }
    }

    /// The realm whose [`Realm::alias`] is `alias`.
    pub fn from_alias(alias: &str) -> Option<Realm> {
        Realm::ALL.into_iter().find(|r| r.alias() == alias)
    }

    /// The realm as a damage type.
    pub fn damage_type(self) -> DamageType {
        match self {
            Realm::Nature => DamageType::NatureRealm,
            Realm::Sorcery => DamageType::SorceryRealm,
            Realm::Chaos => DamageType::ChaosRealm,
            Realm::Life => DamageType::LifeRealm,
            Realm::Death => DamageType::DeathRealm,
            Realm::Arcane => DamageType::ArcaneRealm,
        }
    }
}

/// The realm's row in `realms.ron`: `rules.realms.get(realm)`.
impl From<Realm> for super::Id<super::RealmDef> {
    fn from(realm: Realm) -> Self {
        super::Id::new(realm.num())
    }
}
