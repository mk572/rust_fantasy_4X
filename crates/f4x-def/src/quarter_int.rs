//! Fixed-point values in quarters.
use crate::half_int::HalfInt;
use std::fmt;
use std::iter::Sum;
use std::ops::{Add, AddAssign, Neg, Sub, SubAssign};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QuarterInt(i32);

impl QuarterInt {
    pub const ZERO: Self = Self(0);

    pub const QUARTER: Self = Self(1);

    pub const fn from_raw(raw: i32) -> Self {
        Self(raw)
    }

    pub const fn from_int(value: i32) -> Self {
        Self(value.saturating_mul(4))
    }

    pub const fn from_half(value: HalfInt) -> Self {
        Self(value.raw().saturating_mul(2))
    }

    pub const fn half_of(value: HalfInt) -> Self {
        Self(value.raw())
    }

    pub const fn raw(self) -> i32 {
        self.0
    }

    pub const fn is_whole(self) -> bool {
        self.0 % 4 == 0
    }

    pub const fn floor_half(self) -> HalfInt {
        HalfInt::from_raw(self.0.div_euclid(2))
    }

    pub const fn floor(self) -> i32 {
        self.0.div_euclid(4)
    }

    pub const fn ceil(self) -> i32 {
        (self.0 as i64 + 3).div_euclid(4) as i32
    }

    pub const fn percent(self, percent: i32) -> Self {
        let raw = (self.0 as i64 * percent as i64).div_euclid(100);
        Self(if raw > i32::MAX as i64 {
            i32::MAX
        } else if raw < i32::MIN as i64 {
            i32::MIN
        } else {
            raw as i32
        })
    }

    pub fn as_f32(self) -> f32 {
        self.0 as f32 / 4.0
    }
}

impl From<HalfInt> for QuarterInt {
    fn from(value: HalfInt) -> Self {
        Self::from_half(value)
    }
}

impl Add for QuarterInt {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self(self.0 + rhs.0)
    }
}

impl Sub for QuarterInt {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self(self.0 - rhs.0)
    }
}

impl Neg for QuarterInt {
    type Output = Self;

    fn neg(self) -> Self::Output {
        Self(-self.0)
    }
}

impl Add<HalfInt> for QuarterInt {
    type Output = Self;

    fn add(self, rhs: HalfInt) -> Self::Output {
        self + Self::from_half(rhs)
    }
}

impl AddAssign for QuarterInt {
    fn add_assign(&mut self, rhs: Self) {
        self.0 += rhs.0;
    }
}

impl SubAssign for QuarterInt {
    fn sub_assign(&mut self, rhs: Self) {
        self.0 -= rhs.0;
    }
}

impl Sum for QuarterInt {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.fold(Self::ZERO, |a, b| a + b)
    }
}

impl fmt::Display for QuarterInt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = match (self.0 < 0, f.sign_plus()) {
            (true, _) => "-",
            (false, true) => "+",
            (false, false) => "",
        };
        let abs = self.0.unsigned_abs();
        let fraction = match abs % 4 {
            0 => "",
            1 => ".25",
            2 => ".5",
            _ => ".75",
        };
        write!(f, "{sign}{}{fraction}", abs / 4)
    }
}

impl serde::Serialize for QuarterInt {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.is_whole() {
            serializer.serialize_i32(self.0 / 4)
        } else {
            serializer.serialize_f64(f64::from(self.0) / 4.0)
        }
    }
}

impl<'de> serde::Deserialize<'de> for QuarterInt {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Amount;
        impl serde::de::Visitor<'_> for Amount {
            type Value = QuarterInt;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a number that is a multiple of 0.25")
            }

            fn visit_i64<E: serde::de::Error>(self, v: i64) -> Result<QuarterInt, E> {
                self.visit_f64(v as f64)
            }

            fn visit_u64<E: serde::de::Error>(self, v: u64) -> Result<QuarterInt, E> {
                self.visit_f64(v as f64)
            }

            fn visit_f64<E: serde::de::Error>(self, v: f64) -> Result<QuarterInt, E> {
                let scaled = v * 4.0;
                if scaled.fract() != 0.0
                    || scaled < f64::from(i32::MIN)
                    || scaled > f64::from(i32::MAX)
                {
                    return Err(E::custom(format!("{v} is not a multiple of 0.25")));
                }
                Ok(QuarterInt(scaled as i32))
            }
        }
        deserializer.deserialize_any(Amount)
    }
}
