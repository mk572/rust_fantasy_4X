//! The six realms of magic. A realm is named by this enum everywhere: in the code and in the
//! content files (`realm: Nature`); `realms.ron` holds what is data about each.
//!
//! Tests: in `f4x-core`'s `battle/immunity/tests.rs`, on the shipped content.

use super::damage_type::DamageType;

/// The realms of magic, in the original's order (`sbr_Nature` 0 to `sbr_Arcane` 5).
// The realms are fixed on purpose: not content, and no mod changes them or their numbers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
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

    /// The realm's character in text: the Unicode character closest in meaning, which the client's
    /// symbol font draws as the realm's own picture (`docs/fonts.md`, "The symbol font"; text
    /// writes it as `{@nature}`).
    pub const fn symbol(self) -> char {
        match self {
            Realm::Nature => '\u{1F333}',  // deciduous tree
            Realm::Sorcery => '\u{1F4A7}', // droplet
            Realm::Chaos => '\u{1F525}',   // fire
            Realm::Life => '\u{2625}',     // ankh
            Realm::Death => '\u{1F480}',   // skull
            Realm::Arcane => '\u{25C9}',   // fisheye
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

thread_local! {
    /// Whether realms are read by number ([`read_realms_by_number`]).
    static BY_NUMBER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `read` with realms read by their number (`Realm::num`) instead of their name: for a save
/// or replay written before realms were saved by name (save version 5 and older). Content files
/// never are: they name realms.
pub fn read_realms_by_number<T>(read: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            BY_NUMBER.with(|b| b.set(self.0));
        }
    }
    let _restore = Restore(BY_NUMBER.with(|b| b.replace(true)));
    read()
}

/// A realm by name, as files write it (the derived form of [`Realm`]).
#[derive(serde::Deserialize)]
#[serde(rename = "Realm")]
enum ByName {
    Nature,
    Sorcery,
    Chaos,
    Life,
    Death,
    Arcane,
}

impl<'de> serde::Deserialize<'de> for Realm {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        if BY_NUMBER.with(std::cell::Cell::get) {
            let num = u16::deserialize(d)?;
            return Realm::from_num(num)
                .ok_or_else(|| serde::de::Error::custom(format!("no realm numbered {num}")));
        }
        Ok(match ByName::deserialize(d)? {
            ByName::Nature => Realm::Nature,
            ByName::Sorcery => Realm::Sorcery,
            ByName::Chaos => Realm::Chaos,
            ByName::Life => Realm::Life,
            ByName::Death => Realm::Death,
            ByName::Arcane => Realm::Arcane,
        })
    }
}

/// The realm's row in `realms.ron`: `rules.realms.get(realm)`.
impl From<Realm> for super::Id<super::RealmDef> {
    fn from(realm: Realm) -> Self {
        super::Id::new(realm.num())
    }
}
