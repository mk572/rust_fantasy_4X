//! An AI lever (a number or switch of the AI files) and the macro declaring a group.

pub enum Lever<'a> {
    Number(&'a mut f32),
    Count(&'a mut u32),
    Int(&'a mut i32),
    Size(&'a mut usize),
    Byte(&'a mut u8),
    Long(&'a mut u64),
    Switch(&'a mut bool),
}

macro_rules! lever_from {
    ($($kind:ty => $variant:ident,)*) => {
        $(impl<'a> From<&'a mut $kind> for Lever<'a> {
            fn from(v: &'a mut $kind) -> Self {
                Lever::$variant(v)
            }
        })*
    };
}

lever_from!(
    f32 => Number,
    u32 => Count,
    i32 => Int,
    usize => Size,
    u8 => Byte,
    u64 => Long,
    bool => Switch,
);

impl Lever<'_> {
    pub fn value(&self) -> f64 {
        match self {
            Lever::Number(v) => f64::from(**v),
            Lever::Count(v) => f64::from(**v),
            Lever::Int(v) => f64::from(**v),
            Lever::Size(v) => **v as f64,
            Lever::Byte(v) => f64::from(**v),
            Lever::Long(v) => **v as f64,
            Lever::Switch(v) => f64::from(u8::from(**v)),
        }
    }

    pub fn take(self, text: &str, allowed: impl Fn(f64) -> bool) -> Result<(), OverrideError> {
        fn parsed<T: std::str::FromStr + Copy>(
            text: &str,
            allowed: impl Fn(T) -> bool,
        ) -> Option<T> {
            text.parse().ok().filter(|&v| allowed(v))
        }
        match self {
            Lever::Number(v) => parsed(text, |n: f32| allowed(f64::from(n))).map(|n| *v = n),
            Lever::Count(v) => parsed(text, |n: u32| allowed(f64::from(n))).map(|n| *v = n),
            Lever::Int(v) => parsed(text, |n: i32| allowed(f64::from(n))).map(|n| *v = n),
            Lever::Size(v) => parsed(text, |n: usize| allowed(n as f64)).map(|n| *v = n),
            Lever::Byte(v) => parsed(text, |n: u8| allowed(f64::from(n))).map(|n| *v = n),
            Lever::Long(v) => parsed(text, |n: u64| allowed(n as f64)).map(|n| *v = n),
            Lever::Switch(v) => match text {
                "1" | "true" => Some(true),
                "0" | "false" => Some(false),
                _ => None,
            }
            .map(|n| *v = n),
        }
        .ok_or(OverrideError::BadValue)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverrideError {
    UnknownLever,
    BadValue,
}

pub fn allows(name: &str, v: f64, signed: bool, at_most_one: &[&str], above_zero: &[&str]) -> bool {
    v.is_finite()
        && (signed || v >= 0.0)
        && (v <= 1.0 || !at_most_one.contains(&name))
        && (v > 0.0 || !above_zero.contains(&name))
}

pub(super) fn wanted(name: &str, at_most_one: &[&str], above_zero: &[&str]) -> &'static str {
    if at_most_one.contains(&name) {
        "a share, 0 to 1"
    } else if above_zero.contains(&name) {
        "a number above 0"
    } else {
        "a number of 0 or more"
    }
}

macro_rules! levers {
    ($(#[$meta:meta])* $group:ident { $($name:ident: $kind:ty),* $(,)? }) => {
        $crate::rules::lever::levers!(
            @group [derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize,
                Default)]
            $(#[$meta])* $group { $($name: $kind,)* } {}
        );
    };
    ($(#[$meta:meta])* $group:ident {
        $($name:ident: $kind:ty),* $(,)?
    }
    lists { $($(#[$list_meta:meta])* $list:ident: $list_kind:ty,)* }) => {
        $crate::rules::lever::levers!(
            @group [derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize,
                Default)]
            $(#[$meta])* $group { $($name: $kind,)* }
            { $($(#[$list_meta])* $list: $list_kind,)* }
        );
    };
    (@group [$derive:meta] $(#[$meta:meta])* $group:ident { $($name:ident: $kind:ty,)* }
        { $($(#[$list_meta:meta])* $list:ident: $list_kind:ty,)* }) => {
        $(#[$meta])*
        #[$derive]
        #[serde(deny_unknown_fields)]
        pub struct $group {
            $(pub $name: $kind,)*
            $($(#[$list_meta])* pub $list: $list_kind,)*
        }

        impl $group {
            fn each(
                &mut self,
                f: &mut dyn FnMut(&'static str, $crate::rules::lever::Lever<'_>),
            ) {
                $(f(stringify!($name), (&mut self.$name).into());)*
            }
        }
    };
}

pub(crate) use levers;
