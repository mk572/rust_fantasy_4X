//! Fixed-point values in halves. Arithmetic saturates instead of wrapping or panicking.
use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct HalfInt(i32);

impl HalfInt {
    pub const ZERO: Self = Self(0);

    pub const HALF: Self = Self(1);

    pub const MAX: Self = Self(i32::MAX);

    pub const fn from_raw(raw: i32) -> Self {
        Self(raw)
    }

    pub const fn from_int(value: i32) -> Self {
        Self(value.saturating_mul(2))
    }

    pub const fn raw(self) -> i32 {
        self.0
    }

    pub const fn is_whole(self) -> bool {
        self.0 % 2 == 0
    }

    pub const fn floor(self) -> i32 {
        self.0.div_euclid(2)
    }

    pub const fn ceil(self) -> i32 {
        (self.0 as i64 + 1).div_euclid(2) as i32
    }

    pub const fn half(self) -> Self {
        Self((self.0 as i64 + 1).div_euclid(2) as i32)
    }

    pub const fn plus_half(self) -> Self {
        Self(self.0.saturating_add(1))
    }

    pub const fn scaled(self, num: i64, den: i64) -> Self {
        Self::clamped((self.0 as i128 * num as i128).div_euclid(den as i128))
    }

    const fn clamped(raw: i128) -> Self {
        if raw > i32::MAX as i128 {
            Self(i32::MAX)
        } else if raw < i32::MIN as i128 {
            Self(i32::MIN)
        } else {
            Self(raw as i32)
        }
    }

    pub const fn percent(self, percent: i32) -> Self {
        self.scaled(percent as i64, 100)
    }

    pub const fn percent_nearest(self, percent: i32) -> Self {
        Self::clamped((self.0 as i128 * percent as i128 + 50).div_euclid(100))
    }

    pub const fn abs(self) -> Self {
        Self(self.0.saturating_abs())
    }

    pub fn as_f32(self) -> f32 {
        self.0 as f32 / 2.0
    }

    pub fn saturating_sub(self, other: Self) -> Self {
        Self(self.0.saturating_sub(other.0).max(0))
    }
}

thread_local! {
    static IN_HALVES: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn read_moves_in_halves<T>(read: impl FnOnce() -> T) -> T {
    struct Restore(bool);
    impl Drop for Restore {
        fn drop(&mut self) {
            IN_HALVES.with(|b| b.set(self.0));
        }
    }
    let _restore = Restore(IN_HALVES.with(|b| b.replace(true)));
    read()
}

pub mod saved_moves {
    use super::HalfInt;

    pub fn serialize<S: serde::Serializer>(value: &HalfInt, s: S) -> Result<S::Ok, S::Error> {
        serde::Serialize::serialize(value, s)
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(d: D) -> Result<HalfInt, D::Error> {
        if super::IN_HALVES.with(std::cell::Cell::get) {
            <i32 as serde::Deserialize>::deserialize(d).map(HalfInt::from_raw)
        } else {
            serde::Deserialize::deserialize(d)
        }
    }
}

impl Add for HalfInt {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self(self.0.saturating_add(rhs.0))
    }
}

impl Sub for HalfInt {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0.saturating_sub(rhs.0))
    }
}

impl Neg for HalfInt {
    type Output = Self;

    fn neg(self) -> Self::Output {
        Self(self.0.saturating_neg())
    }
}

impl PartialEq<i32> for HalfInt {
    fn eq(&self, other: &i32) -> bool {
        i64::from(self.0) == i64::from(*other) * 2
    }
}

impl PartialOrd<i32> for HalfInt {
    fn partial_cmp(&self, other: &i32) -> Option<std::cmp::Ordering> {
        Some(i64::from(self.0).cmp(&(i64::from(*other) * 2)))
    }
}

impl Add<i32> for HalfInt {
    type Output = Self;

    fn add(self, rhs: i32) -> Self::Output {
        self + Self::from_int(rhs)
    }
}

impl Sub<i32> for HalfInt {
    type Output = Self;

    fn sub(self, rhs: i32) -> Self::Output {
        self - Self::from_int(rhs)
    }
}

impl AddAssign<i32> for HalfInt {
    fn add_assign(&mut self, rhs: i32) {
        *self += Self::from_int(rhs);
    }
}

impl SubAssign<i32> for HalfInt {
    fn sub_assign(&mut self, rhs: i32) {
        *self -= Self::from_int(rhs);
    }
}

impl Mul<i32> for HalfInt {
    type Output = Self;

    fn mul(self, rhs: i32) -> Self::Output {
        Self(self.0.saturating_mul(rhs))
    }
}

impl Div<i32> for HalfInt {
    type Output = Self;

    fn div(self, rhs: i32) -> Self::Output {
        Self(self.0 / rhs)
    }
}

impl AddAssign for HalfInt {
    fn add_assign(&mut self, rhs: Self) {
        self.0 = self.0.saturating_add(rhs.0);
    }
}

impl SubAssign for HalfInt {
    fn sub_assign(&mut self, rhs: Self) {
        self.0 = self.0.saturating_sub(rhs.0);
    }
}

impl Sum for HalfInt {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, |a, b| a + b)
    }
}

impl fmt::Display for HalfInt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = match (self.0 < 0, f.sign_plus()) {
            (true, _) => "-",
            (false, true) => "+",
            (false, false) => "",
        };
        let abs = self.0.unsigned_abs();
        if abs.is_multiple_of(2) {
            write!(f, "{sign}{}", abs / 2)
        } else {
            write!(f, "{sign}{}.5", abs / 2)
        }
    }
}

impl serde::Serialize for HalfInt {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.is_whole() {
            serializer.serialize_i32(self.0 / 2)
        } else {
            serializer.serialize_f64(f64::from(self.0) / 2.0)
        }
    }
}

impl<'de> serde::Deserialize<'de> for HalfInt {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Amount;
        impl serde::de::Visitor<'_> for Amount {
            type Value = HalfInt;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a whole number or a number ending in .5")
            }

            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<HalfInt, E> {
                self.visit_f64(v as f64)
            }

            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<HalfInt, E> {
                self.visit_f64(v as f64)
            }

            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<HalfInt, E> {
                let doubled = v * 2.0;
                if doubled.fract() != 0.0
                    || doubled < f64::from(i32::MIN)
                    || doubled > f64::from(i32::MAX)
                {
                    return Err(E::custom(format!("{v} is not a whole or a half number")));
                }
                Ok(HalfInt(doubled as i32))
            }
        }
        deserializer.deserialize_any(Amount)
    }
}
