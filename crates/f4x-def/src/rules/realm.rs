//! The six realms of magic.

use super::damage_type::DamageType;

/// In the original's order.
// Fixed on purpose: no mod changes them or their numbers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize)]
pub enum Realm {
    #[default]
    Nature,
    Sorcery,
    Chaos,
    Life,
    Death,
    Arcane,
}

impl Realm {
    pub const ALL: [Realm; 6] = [
        Realm::Nature,
        Realm::Sorcery,
        Realm::Chaos,
        Realm::Life,
        Realm::Death,
        Realm::Arcane,
    ];

    pub const BOOKS: [Realm; 5] = [
        Realm::Nature,
        Realm::Sorcery,
        Realm::Chaos,
        Realm::Life,
        Realm::Death,
    ];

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

    pub fn num(self) -> u16 {
        self as u16
    }

    pub fn index(self) -> usize {
        self as usize
    }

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

    pub fn from_alias(alias: &str) -> Option<Realm> {
        Realm::ALL.into_iter().find(|r| r.alias() == alias)
    }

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
    static BY_NUMBER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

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

impl From<Realm> for super::Id<super::RealmDef> {
    fn from(realm: Realm) -> Self {
        super::Id::new(realm.num())
    }
}
