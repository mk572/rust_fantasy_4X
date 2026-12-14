//! Typed ids: the number of a definition in a [`super::registry::Registry`] of one definition type
//! (the number kept in the content file).
//! A content file writes an id as that number, never as a name.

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
struct IdVisitor<T>(PhantomData<fn() -> T>);

impl<'de, T> serde::de::Visitor<'de> for IdVisitor<T> {
    type Value = Id<T>;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("a number up to 65535")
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
}

impl<'de, T> Deserialize<'de> for Id<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        if d.is_human_readable() {
            d.deserialize_u16(IdVisitor(PhantomData))
        } else {
            u16::deserialize(d).map(Id::new)
        }
    }
}
