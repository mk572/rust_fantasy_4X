//! Typed ids: the number of a definition in a [`super::registry::Registry`] of one definition type
//! (the number kept in the content file).
//!
//! A content file may write an id as its number or, in a mod, as the alias of the row (`"flying"`): the
//! alias is turned into the number while the files are read, by the aliases the loader installs
//! ([`install_aliases`]; `docs/modding.md`, "Numbers"). Everywhere else an id is its number.
//!
//! Tests: `tests/it/c11_alias.rs`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::marker::PhantomData;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

pub struct Id<T> {
    num: u16,
    _marker: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    pub const fn new(num: u16) -> Self {
        Self {
            num,
            _marker: PhantomData,
        }
    }

    /// The definition's number.
    pub fn num(self) -> u16 {
        self.num
    }
}

impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Id<T> {}
impl<T> std::fmt::Display for Id<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.num.fmt(f)
    }
}
impl<T> Default for Id<T> {
    fn default() -> Self {
        Self::new(0)
    }
}
impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.num == other.num
    }
}
impl<T> Eq for Id<T> {}
impl<T> PartialOrd for Id<T> {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl<T> Ord for Id<T> {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.num.cmp(&other.num)
    }
}
impl<T> std::hash::Hash for Id<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.num.hash(state);
    }
}
impl<T> std::fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Id({})", self.num)
    }
}
impl<T> Serialize for Id<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        self.num.serialize(s)
    }
}
/// The aliases of the rows of each kind of definition, by kind ([`kind_of`]): alias to number.
pub type Aliases = HashMap<&'static str, HashMap<String, u16>>;

/// The name a kind of definition goes by in [`Aliases`].
pub fn kind_of<T>() -> &'static str {
    std::any::type_name::<T>()
}

thread_local! {
    static ALIASES: RefCell<Option<Aliases>> = const { RefCell::new(None) };
}

/// While it lives the aliases are installed for this thread: an id read from a file may be an alias.
pub struct AliasGuard(Option<Aliases>);

impl Drop for AliasGuard {
    fn drop(&mut self) {
        let before = self.0.take();
        ALIASES.with(|a| *a.borrow_mut() = before);
    }
}

/// Make `aliases` the ones an id read from a file is looked up in, until the guard is dropped.
pub fn install_aliases(aliases: Aliases) -> AliasGuard {
    AliasGuard(ALIASES.with(|a| a.borrow_mut().replace(aliases)))
}

struct IdVisitor<T>(PhantomData<fn() -> T>);

impl<'de, T> serde::de::Visitor<'de> for IdVisitor<T> {
    type Value = Id<T>;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a number up to 65535 or the id of a row in quotes")
    }

    fn visit_u64<E: serde::de::Error>(self, n: u64) -> Result<Self::Value, E> {
        u16::try_from(n)
            .map(Id::new)
            .map_err(|_| E::custom(format!("invalid value: {n}, an id is a number up to 65535")))
    }

    fn visit_i64<E: serde::de::Error>(self, n: i64) -> Result<Self::Value, E> {
        u16::try_from(n)
            .map(Id::new)
            .map_err(|_| E::custom(format!("invalid value: {n}, an id is a number up to 65535")))
    }

    fn visit_str<E: serde::de::Error>(self, alias: &str) -> Result<Self::Value, E> {
        let found = ALIASES.with(|a| {
            a.borrow()
                .as_ref()
                .and_then(|all| all.get(kind_of::<T>()))
                .and_then(|rows| rows.get(alias).copied())
        });
        found
            .map(Id::new)
            .ok_or_else(|| E::custom(format!("unknown id {alias:?}: no row of that kind has it")))
    }
}

impl<'de, T> Deserialize<'de> for Id<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        if d.is_human_readable() {
            d.deserialize_any(IdVisitor(PhantomData))
        } else {
            u16::deserialize(d).map(Id::new)
        }
    }
}
