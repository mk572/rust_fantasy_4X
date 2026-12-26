//! The least and the greatest value each number of the setting files may have (`limits.ron`, `limits_ai.ron`), and the walk over
//! a loaded record that holds its numbers against them (`docs/testing.md`, "The limits of the settings").

use crate::content::Content;
use crate::issue::{ContentError, ContentIssue, Issues};
use serde::ser::{self, Serialize};
use std::collections::{HashMap, HashSet};
use std::fmt;

/// Some rows of `limits.ron`: the numbers they are about and what those may be.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Limit {
    pub files: Vec<String>,
    /// The ways to the numbers inside a row of the file, their names joined by `.`, with `*` for any letters of a
    /// name and `**` for any number of names.
    pub fields: Vec<String>,
    pub min: f64,
    pub max: f64,
}

impl Limit {
    pub fn holds(&self, v: f64) -> bool {
        (self.min..=self.max).contains(&v)
    }

    fn is_about(&self, file: &str, field: &str) -> bool {
        self.files.iter().any(|f| f == file) && self.fields.iter().any(|f| way_fits(f, field))
    }
}

impl fmt::Display for Limit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} to {}", self.min, self.max)
    }
}

/// Whether a way of `limits.ron` is about a number.
pub fn way_fits(want: &str, have: &str) -> bool {
    let (first, rest) = want.split_once('.').unwrap_or((want, ""));
    if first == "**" {
        return rest.is_empty()
            || way_fits(rest, have)
            || have.split_once('.').is_some_and(|(_, h)| way_fits(want, h));
    }
    let (name, below) = have.split_once('.').unwrap_or((have, ""));
    name_fits(first, name)
        && match (rest.is_empty(), below.is_empty()) {
            (true, true) => true,
            (false, false) => way_fits(rest, below),
            _ => false,
        }
}

fn name_fits(want: &str, have: &str) -> bool {
    match want.split_once('*') {
        None => want == have,
        Some((start, rest)) => have.strip_prefix(start).is_some_and(|h| {
            (0..=h.len())
                .filter(|&i| h.is_char_boundary(i))
                .any(|i| name_fits(rest, &h[i..]))
        }),
    }
}

/// The rows of `limits.ron`.
#[derive(Debug, Default)]
pub struct Limits(Vec<Limit>);

impl Limits {
    pub fn parse(src: &str) -> Result<Self, ContentError> {
        ron::from_str(src)
            .map(Limits)
            .map_err(|e| ContentError::parse(FILE, src, &e))
    }

    /// The limits of every setting file, built into the program so that no mod changes them.
    pub fn shipped() -> &'static Limits {
        static SHIPPED: std::sync::OnceLock<Limits> = std::sync::OnceLock::new();
        SHIPPED.get_or_init(|| Limits([Limits::of_game().0, Limits::of_ai().0].concat()))
    }

    /// `limits.ron`: the rules and the choices of a new game.
    #[expect(clippy::expect_used, reason = "the file is built into the program")]
    pub fn of_game() -> Limits {
        Limits::parse(include_str!("../../content/limits.ron"))
            .expect("crates/f4x-def/content/limits.ron parses")
    }

    /// `limits_ai.ron`: the levers of the AI.
    #[expect(clippy::expect_used, reason = "the file is built into the program")]
    pub fn of_ai() -> Limits {
        Limits::parse(include_str!("../../content/limits_ai.ron"))
            .expect("crates/f4x-def/content/limits_ai.ron parses")
    }

    /// The rows that make no sense: about none of these numbers (a file and the way in it), or with no value between
    /// their ends.
    pub fn idle(&self, numbers: &HashSet<(&str, String)>) -> Vec<String> {
        let mut idle = Vec::new();
        for row in &self.0 {
            if row.min > row.max {
                idle.push(format!("{row} holds nothing: {row:?}"));
            }
            for way in &row.fields {
                let about = |(file, have): &(&str, String)| {
                    row.files.iter().any(|f| f == file) && way_fits(way, have)
                };
                if !numbers.iter().any(about) {
                    idle.push(format!("{way} of {:?} is no number", row.files));
                }
            }
        }
        idle
    }

    pub fn rows(&self) -> &[Limit] {
        &self.0
    }

    /// The row that counts for a number: the last that is about it.
    pub fn of(&self, file: &str, field: &str) -> Option<&Limit> {
        self.0.iter().rfind(|r| r.is_about(file, field))
    }

    /// What of a table that is no part of the content (one of the client's) is outside its limits, and what has none.
    pub fn problems_of(&self, file: &str, table: &impl Serialize) -> Vec<ContentIssue> {
        let mut p = Issues::new();
        let walked = each_number(table, &mut |field, v| {
            hold(&mut p, self.of(file, field), (file, "", field), v);
        });
        if let Err(e) = walked {
            p.conflict(FILE, "", e.to_string());
        }
        p.into_vec()
    }

    /// What of a content is outside its limits, and what has none.
    pub fn problems(&self, c: &Content) -> Vec<ContentIssue> {
        let mut found: HashMap<(&'static str, String), Option<&Limit>> = HashMap::new();
        let mut p = Issues::new();
        let walked = each_setting(c, &mut |file, at, field, v| {
            let key = (file, field.to_string());
            let limit = *found.entry(key).or_insert_with(|| self.of(file, field));
            hold(&mut p, limit, (file, at, field), v);
        });
        if let Err(e) = walked {
            p.conflict(FILE, "", e.to_string());
        }
        p.into_vec()
    }
}

const FILE: &str = "limits.ron";

fn hold(p: &mut Issues, limit: Option<&Limit>, (file, at, field): (&str, &str, &str), v: f64) {
    match limit {
        None => p.missing(FILE, format!("{file} {at}").trim_end(), field),
        Some(limit) if !limit.holds(v) => p.out_of_range(file, at, field, v, limit),
        Some(_) => {}
    }
}

/// Calls `f` with the way to every number of a record and its value.
pub fn each_number(value: &impl Serialize, f: &mut dyn FnMut(&str, f64)) -> Result<(), WalkError> {
    value.serialize(&mut Walk {
        path: String::new(),
        key: false,
        f,
    })
}

#[derive(Debug)]
pub struct WalkError(String);

impl fmt::Display for WalkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for WalkError {}

impl ser::Error for WalkError {
    fn custom<T: fmt::Display>(msg: T) -> Self {
        WalkError(msg.to_string())
    }
}

/// The serializer that writes nothing and tells of the numbers. `key` is set while the key of a map is read,
/// which becomes a part of the way.
struct Walk<'a> {
    path: String,
    key: bool,
    f: &'a mut dyn FnMut(&str, f64),
}

impl Walk<'_> {
    fn part(&mut self, name: &str) {
        if !self.path.is_empty() {
            self.path.push('.');
        }
        self.path.push_str(name);
    }

    fn below<T: Serialize + ?Sized>(&mut self, name: &str, value: &T) -> Result<(), WalkError> {
        let before = self.path.len();
        self.part(name);
        let done = value.serialize(&mut *self);
        self.path.truncate(before);
        done
    }

    fn number(&mut self, v: f64) -> Result<(), WalkError> {
        if self.key {
            self.part("*");
        } else {
            (self.f)(&self.path, v);
        }
        Ok(())
    }

    fn word(&mut self, name: &str) -> Result<(), WalkError> {
        if self.key {
            self.part(name);
        }
        Ok(())
    }
}

macro_rules! numbers {
    ($($name:ident: $kind:ty,)*) => {
        $(fn $name(self, v: $kind) -> Result<(), WalkError> {
            self.number(v as f64)
        })*
    };
}

/// The inside of a list, a pair, a map or a record. The parts of a list have the way of the list; those of a pair
/// are numbered.
struct Inside<'w, 'a> {
    walk: &'w mut Walk<'a>,
    back: usize,
    part: Option<usize>,
}

impl<'w, 'a> ser::Serializer for &'w mut Walk<'a> {
    type Ok = ();
    type Error = WalkError;
    type SerializeSeq = Inside<'w, 'a>;
    type SerializeTuple = Inside<'w, 'a>;
    type SerializeTupleStruct = Inside<'w, 'a>;
    type SerializeTupleVariant = Inside<'w, 'a>;
    type SerializeMap = Inside<'w, 'a>;
    type SerializeStruct = Inside<'w, 'a>;
    type SerializeStructVariant = Inside<'w, 'a>;

    numbers! {
        serialize_i8: i8,
        serialize_i16: i16,
        serialize_i32: i32,
        serialize_i64: i64,
        serialize_u8: u8,
        serialize_u16: u16,
        serialize_u32: u32,
        serialize_u64: u64,
        serialize_f32: f32,
        serialize_f64: f64,
    }

    fn serialize_bool(self, _: bool) -> Result<(), WalkError> {
        Ok(())
    }
    fn serialize_char(self, _: char) -> Result<(), WalkError> {
        Ok(())
    }
    fn serialize_str(self, v: &str) -> Result<(), WalkError> {
        self.word(v)
    }
    fn serialize_bytes(self, _: &[u8]) -> Result<(), WalkError> {
        Ok(())
    }
    fn serialize_none(self) -> Result<(), WalkError> {
        Ok(())
    }
    fn serialize_some<T: Serialize + ?Sized>(self, value: &T) -> Result<(), WalkError> {
        value.serialize(self)
    }
    fn serialize_unit(self) -> Result<(), WalkError> {
        Ok(())
    }
    fn serialize_unit_struct(self, _: &'static str) -> Result<(), WalkError> {
        Ok(())
    }
    fn serialize_unit_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
    ) -> Result<(), WalkError> {
        self.word(variant)
    }
    fn serialize_newtype_struct<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        value: &T,
    ) -> Result<(), WalkError> {
        value.serialize(self)
    }
    fn serialize_newtype_variant<T: Serialize + ?Sized>(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        value: &T,
    ) -> Result<(), WalkError> {
        if self.key {
            return self.word(variant);
        }
        self.below(variant, value)
    }
    fn serialize_seq(self, _: Option<usize>) -> Result<Self::SerializeSeq, WalkError> {
        Ok(Inside {
            back: self.path.len(),
            walk: self,
            part: None,
        })
    }
    fn serialize_tuple(self, _: usize) -> Result<Self::SerializeTuple, WalkError> {
        Ok(Inside {
            back: self.path.len(),
            walk: self,
            part: Some(0),
        })
    }
    fn serialize_tuple_struct(
        self,
        _: &'static str,
        len: usize,
    ) -> Result<Self::SerializeTupleStruct, WalkError> {
        self.serialize_tuple(len)
    }
    fn serialize_tuple_variant(
        self,
        _: &'static str,
        _: u32,
        variant: &'static str,
        _: usize,
    ) -> Result<Self::SerializeTupleVariant, WalkError> {
        let back = self.path.len();
        self.part(variant);
        Ok(Inside {
            back,
            walk: self,
            part: Some(0),
        })
    }
    fn serialize_map(self, _: Option<usize>) -> Result<Self::SerializeMap, WalkError> {
        self.serialize_seq(None)
    }
    fn serialize_struct(
        self,
        _: &'static str,
        _: usize,
    ) -> Result<Self::SerializeStruct, WalkError> {
        self.serialize_seq(None)
    }
    fn serialize_struct_variant(
        self,
        name: &'static str,
        index: u32,
        variant: &'static str,
        len: usize,
    ) -> Result<Self::SerializeStructVariant, WalkError> {
        self.serialize_tuple_variant(name, index, variant, len)
    }
}

macro_rules! listed {
    ($($kind:ident $add:ident,)*) => {
        $(impl ser::$kind for Inside<'_, '_> {
            type Ok = ();
            type Error = WalkError;
            fn $add<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), WalkError> {
                let Some(n) = self.part else {
                    return value.serialize(&mut *self.walk);
                };
                self.part = Some(n + 1);
                self.walk.below(&n.to_string(), value)
            }
            fn end(self) -> Result<(), WalkError> {
                self.walk.path.truncate(self.back);
                Ok(())
            }
        })*
    };
}

listed! {
    SerializeSeq serialize_element,
    SerializeTuple serialize_element,
    SerializeTupleStruct serialize_field,
    SerializeTupleVariant serialize_field,
}

macro_rules! named {
    ($($kind:ident,)*) => {
        $(impl ser::$kind for Inside<'_, '_> {
            type Ok = ();
            type Error = WalkError;
            fn serialize_field<T: Serialize + ?Sized>(
                &mut self,
                name: &'static str,
                value: &T,
            ) -> Result<(), WalkError> {
                self.walk.below(name, value)
            }
            fn end(self) -> Result<(), WalkError> {
                self.walk.path.truncate(self.back);
                Ok(())
            }
        })*
    };
}

named! {
    SerializeStruct,
    SerializeStructVariant,
}

impl ser::SerializeMap for Inside<'_, '_> {
    type Ok = ();
    type Error = WalkError;
    fn serialize_key<T: Serialize + ?Sized>(&mut self, key: &T) -> Result<(), WalkError> {
        self.walk.path.truncate(self.back);
        self.walk.key = true;
        let done = key.serialize(&mut *self.walk);
        self.walk.key = false;
        done
    }
    fn serialize_value<T: Serialize + ?Sized>(&mut self, value: &T) -> Result<(), WalkError> {
        value.serialize(&mut *self.walk)
    }
    fn end(self) -> Result<(), WalkError> {
        self.walk.path.truncate(self.back);
        Ok(())
    }
}

/// Calls `f` with every number the setting files gave a content: the file, the row it is in (empty for a file
/// that is one record), the way to it and the value.
pub fn each_setting(
    c: &Content,
    f: &mut dyn FnMut(&'static str, &str, &str, f64),
) -> Result<(), WalkError> {
    fn table<T: Serialize>(
        f: &mut dyn FnMut(&'static str, &str, &str, f64),
        file: &'static str,
        kind: &str,
        rows: impl Iterator<Item = (T, String)>,
    ) -> Result<(), WalkError> {
        for (row, name) in rows {
            let at = format!("{kind} {name:?}");
            each_number(&row, &mut |field, v| f(file, &at, field, v))?;
        }
        Ok(())
    }
    macro_rules! tables {
        ($($file:literal $kind:literal $defs:expr;)*) => {
            $(table(f, $file, $kind, $defs.iter().map(|d| (d, d.id.clone())))?;)*
        };
    }
    macro_rules! records {
        ($($file:literal $record:expr;)*) => {
            $(each_number(&$record, &mut |field, v| f($file, "", field, v))?;)*
        };
    }
    let r = &c.rules;
    tables! {
        "terrain.ron" "terrain" c.terrains.defs();
        "features.ron" "feature" c.features.defs();
        "races.ron" "race" r.races.defs();
        "units.ron" "unit" r.units.defs();
        "abilities.ron" "ability" r.abilities.defs();
        "buildings.ron" "building" r.buildings.defs();
        "spells.ron" "spell" r.spells.defs();
        "items.ron" "item" r.items.defs();
        "item_powers.ron" "item power" r.item_powers.defs();
        "level_paths.ron" "level path" r.level_paths.defs();
        "wizards.ron" "wizard" r.wizards.defs();
        "retorts.ron" "retort" r.retorts.defs();
    }
    let realms = r.realms.defs().iter();
    table(
        f,
        "realms.ron",
        "realm",
        realms.map(|d| (d, format!("{:?}", d.realm))),
    )?;
    let heroes = r
        .hero_templates
        .iter()
        .map(|t| (t, format!("of unit {}", t.unit.num())));
    table(f, "heroes.ron", "hero", heroes)?;
    records! {
        "rules_settings.ron" c.settings;
        "rules.ron" r.config;
        "battle.ron" r.battle;
        "lairs.ron" r.lairs;
        "ai_strategy.ron" r.ai_strategy;
        "ai_battle.ron" r.ai_battle;
        "unit_estimate.ron" r.estimate;
    }
    Ok(())
}
