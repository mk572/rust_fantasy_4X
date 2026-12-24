//! Player-facing messages by key, with count, plural and gender (`docs/text.md`).

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::path::Path;

use f4x_def::text::{Gender, FALLBACK_LANGUAGE};
use serde::de::{self, MapAccess, Visitor};
use serde::Deserialize;
use serde::Deserializer;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Arg {
    Text(String),
    Count(i64),
    Named(String, Gender),
    Term(Term),
    List(Vec<String>),
}

/// In a `name/*.ron` table a term is a string or `(text: "...", gender: Masculine, dat: "...")`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Term {
    pub text: String,
    pub gender: Option<Gender>,
    pub plural: bool,
    pub an: bool,
    pub forms: BTreeMap<String, String>,
}

impl Term {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    pub fn indefinite(&self, lang: &str) -> String {
        if let Some(form) = self.forms.get("a") {
            return form.clone();
        }
        match (lang, self.plural, self.an) {
            ("en", false, false) => format!("a {}", self.text),
            ("en", false, true) => format!("an {}", self.text),
            _ => self.text.clone(),
        }
    }

    /// Form `a`/`A` is the indefinite article.
    pub fn render_form(&self, form: &str, lang: &str) -> String {
        match form {
            "a" => self.indefinite(lang),
            "A" => {
                let a = self.indefinite(lang);
                let mut chars = a.chars();
                chars
                    .next()
                    .into_iter()
                    .flat_map(char::to_uppercase)
                    .chain(chars)
                    .collect()
            }
            // A capitalised form name (`Def`) is the form with its first letter capitalised.
            other if other.chars().next().is_some_and(char::is_uppercase) => {
                let mut name = other.chars();
                let lower: String = name
                    .next()
                    .into_iter()
                    .flat_map(char::to_lowercase)
                    .chain(name)
                    .collect();
                let form = self.form(&lower);
                let mut chars = form.chars();
                chars
                    .next()
                    .into_iter()
                    .flat_map(char::to_uppercase)
                    .chain(chars)
                    .collect()
            }
            other => self.form(other).to_string(),
        }
    }

    pub fn short(&self) -> &str {
        self.form("short")
    }

    pub fn form(&self, name: &str) -> &str {
        self.forms
            .get(name)
            .map_or(self.text.as_str(), String::as_str)
    }
}

struct Field(String);

impl<'de> Deserialize<'de> for Field {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = Field;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("text, gender, plural, an or the name of a form")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Field, E> {
                Ok(Field(v.to_string()))
            }
        }
        d.deserialize_identifier(V)
    }
}

impl<'de> Deserialize<'de> for Term {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Term;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a text, or (text: .., gender: .., plural: .., an: .., form: ..)")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Term, E> {
                Ok(Term::plain(v))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Term, A::Error> {
                let mut term = Term::default();
                let mut has_text = false;
                while let Some(Field(key)) = m.next_key::<Field>()? {
                    match key.as_str() {
                        "text" => {
                            term.text = m.next_value()?;
                            has_text = true;
                        }
                        "gender" => term.gender = Some(m.next_value()?),
                        "plural" => term.plural = m.next_value()?,
                        "an" => term.an = m.next_value()?,
                        _ => {
                            term.forms.insert(key, m.next_value()?);
                        }
                    }
                }
                if has_text {
                    Ok(term)
                } else {
                    Err(de::Error::missing_field("text"))
                }
            }
        }
        d.deserialize_any(V)
    }
}

#[derive(Debug, Clone, Default)]
pub struct Args(Vec<(&'static str, Arg)>);

impl Args {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn text(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.0.push((name, Arg::Text(value.into())));
        self
    }

    pub fn count(mut self, name: &'static str, value: impl TryInto<i64>) -> Self {
        let n = value.try_into().unwrap_or(i64::MAX);
        self.0.push((name, Arg::Count(n)));
        self
    }

    pub fn list(mut self, name: &'static str, items: Vec<String>) -> Self {
        self.0.push((name, Arg::List(items)));
        self
    }

    pub fn named(mut self, name: &'static str, value: impl Into<String>, gender: Gender) -> Self {
        self.0.push((name, Arg::Named(value.into(), gender)));
        self
    }

    pub fn term(mut self, name: &'static str, value: Term) -> Self {
        self.0.push((name, Arg::Term(value)));
        self
    }

    fn get(&self, name: &str) -> Option<&Arg> {
        self.0.iter().find(|(n, _)| *n == name).map(|(_, a)| a)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plural {
    One,
    Few,
    Many,
    Other,
}

pub fn plural(lang: &str, n: i64) -> Plural {
    let n = n.unsigned_abs();
    match lang {
        "en" | "de" | "nl" | "sv" | "da" | "nb" | "es" | "it" | "fi" | "el" | "hu" | "tr" => {
            if n == 1 {
                Plural::One
            } else {
                Plural::Other
            }
        }
        "fr" | "pt" => {
            if n < 2 {
                Plural::One
            } else {
                Plural::Other
            }
        }
        "ru" | "uk" => match (n % 10, n % 100) {
            (1, r) if r != 11 => Plural::One,
            (2..=4, r) if !(12..=14).contains(&r) => Plural::Few,
            _ => Plural::Many,
        },
        "pl" => match (n, n % 10, n % 100) {
            (1, ..) => Plural::One,
            (_, 2..=4, r) if !(12..=14).contains(&r) => Plural::Few,
            _ => Plural::Many,
        },
        "cs" | "sk" => match n {
            1 => Plural::One,
            2..=4 => Plural::Few,
            _ => Plural::Other,
        },
        _ => Plural::Other,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Text(String),
    Count {
        by: String,
        zero: Option<Box<Entry>>,
        one: Option<Box<Entry>>,
        few: Option<Box<Entry>>,
        many: Option<Box<Entry>>,
        other: Box<Entry>,
    },
    Pick {
        by: String,
        lines: Vec<Entry>,
    },
    Number {
        by: String,
        singular: Box<Entry>,
        plural: Box<Entry>,
    },
    Gender {
        by: String,
        masculine: Box<Entry>,
        feminine: Box<Entry>,
        neuter: Box<Entry>,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reads {
    pub counts: std::collections::BTreeSet<String>,
    pub genders: std::collections::BTreeSet<String>,
    pub terms: std::collections::BTreeSet<String>,
    pub in_text: std::collections::BTreeSet<String>,
}

#[derive(PartialEq, Eq, Hash)]
enum Key {
    Count,
    Gender,
    Number,
    Pick,
    Lines,
    Zero,
    One,
    Few,
    Many,
    Other,
    Masculine,
    Feminine,
    Neuter,
    Singular,
    Plural,
}

impl<'de> Deserialize<'de> for Key {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl Visitor<'_> for V {
            type Value = Key;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("count, gender or the name of a form")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Key, E> {
                Ok(match v {
                    "count" => Key::Count,
                    "gender" => Key::Gender,
                    "number" => Key::Number,
                    "singular" => Key::Singular,
                    "plural" => Key::Plural,
                    "pick" => Key::Pick,
                    "lines" => Key::Lines,
                    "zero" => Key::Zero,
                    "one" => Key::One,
                    "few" => Key::Few,
                    "many" => Key::Many,
                    "other" => Key::Other,
                    "masculine" => Key::Masculine,
                    "feminine" => Key::Feminine,
                    "neuter" => Key::Neuter,
                    other => return Err(E::unknown_field(other, &["count", "gender"])),
                })
            }
        }
        d.deserialize_identifier(V)
    }
}

impl<'de> Deserialize<'de> for Entry {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Entry;

            fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                f.write_str("a text, or (count: ..) / (gender: ..) with its forms")
            }

            fn visit_str<E: de::Error>(self, v: &str) -> Result<Entry, E> {
                Ok(Entry::Text(v.to_string()))
            }

            fn visit_map<A: MapAccess<'de>>(self, mut m: A) -> Result<Entry, A::Error> {
                let mut count = None;
                let mut gender = None;
                let mut number = None;
                let mut pick = None;
                let mut lines = None;
                let mut forms: HashMap<Key, Entry> = HashMap::new();
                while let Some(key) = m.next_key::<Key>()? {
                    match key {
                        Key::Count => count = Some(m.next_value::<String>()?),
                        Key::Gender => gender = Some(m.next_value::<String>()?),
                        Key::Number => number = Some(m.next_value::<String>()?),
                        Key::Pick => pick = Some(m.next_value::<String>()?),
                        Key::Lines => lines = Some(m.next_value::<Vec<Entry>>()?),
                        form => {
                            forms.insert(form, m.next_value()?);
                        }
                    }
                }
                let mut take = |key: Key| forms.remove(&key).map(Box::new);
                match (count, gender, pick, number) {
                    (None, None, None, Some(by)) => Ok(Entry::Number {
                        by,
                        singular: take(Key::Singular)
                            .ok_or_else(|| de::Error::missing_field("singular"))?,
                        plural: take(Key::Plural)
                            .ok_or_else(|| de::Error::missing_field("plural"))?,
                    }),
                    (None, None, Some(by), None) => {
                        let lines = lines
                            .filter(|l| !l.is_empty())
                            .ok_or_else(|| de::Error::missing_field("lines"))?;
                        Ok(Entry::Pick { by, lines })
                    }
                    (Some(by), None, None, None) => Ok(Entry::Count {
                        by,
                        zero: take(Key::Zero),
                        one: take(Key::One),
                        few: take(Key::Few),
                        many: take(Key::Many),
                        other: take(Key::Other).ok_or_else(|| de::Error::missing_field("other"))?,
                    }),
                    (None, Some(by), None, None) => Ok(Entry::Gender {
                        by,
                        masculine: take(Key::Masculine)
                            .ok_or_else(|| de::Error::missing_field("masculine"))?,
                        feminine: take(Key::Feminine)
                            .ok_or_else(|| de::Error::missing_field("feminine"))?,
                        neuter: take(Key::Neuter)
                            .ok_or_else(|| de::Error::missing_field("neuter"))?,
                    }),
                    _ => Err(de::Error::custom(
                        "an entry has exactly one of count, gender, number and pick",
                    )),
                }
            }
        }
        d.deserialize_any(V)
    }
}

impl Entry {
    /// A translation must read the same arguments as the original.
    #[cfg(test)]
    pub(crate) fn arguments(&self) -> std::collections::BTreeSet<String> {
        fn in_text(t: &str, out: &mut std::collections::BTreeSet<String>) {
            let mut rest = t;
            while let Some(open) = rest.find('{') {
                if rest[open..].starts_with("{{") {
                    rest = &rest[open + 2..];
                    continue;
                }
                let Some(close) = rest[open..].find('}') else {
                    return;
                };
                let name = &rest[open + 1..open + close];
                out.insert(name.split(':').next().unwrap_or(name).to_string());
                rest = &rest[open + close + 1..];
            }
        }
        fn walk(e: &Entry, out: &mut std::collections::BTreeSet<String>) {
            match e {
                Entry::Text(t) => in_text(t, out),
                Entry::Count {
                    by,
                    zero,
                    one,
                    few,
                    many,
                    other,
                } => {
                    out.insert(by.clone());
                    for f in [zero, one, few, many].into_iter().flatten() {
                        walk(f, out);
                    }
                    walk(other, out);
                }
                Entry::Pick { by, lines } => {
                    out.insert(by.clone());
                    lines.iter().for_each(|l| walk(l, out));
                }
                Entry::Number {
                    by,
                    singular,
                    plural,
                } => {
                    out.insert(by.clone());
                    walk(singular, out);
                    walk(plural, out);
                }
                Entry::Gender {
                    by,
                    masculine,
                    feminine,
                    neuter,
                } => {
                    out.insert(by.clone());
                    for f in [masculine, feminine, neuter] {
                        walk(f, out);
                    }
                }
            }
        }
        let mut out = std::collections::BTreeSet::new();
        walk(self, &mut out);
        out
    }

    pub fn reads(&self) -> Reads {
        fn in_text(t: &str, out: &mut std::collections::BTreeSet<String>) {
            let mut rest = t;
            while let Some(open) = rest.find('{') {
                if rest[open..].starts_with("{{") {
                    rest = &rest[open + 2..];
                    continue;
                }
                let Some(close) = rest[open..].find('}') else {
                    return;
                };
                let name = &rest[open + 1..open + close];
                out.insert(name.split(':').next().unwrap_or(name).to_string());
                rest = &rest[open + close + 1..];
            }
        }
        fn walk(e: &Entry, r: &mut Reads) {
            match e {
                Entry::Text(t) => in_text(t, &mut r.in_text),
                Entry::Count {
                    by,
                    zero,
                    one,
                    few,
                    many,
                    other,
                } => {
                    r.counts.insert(by.clone());
                    for f in [zero, one, few, many].into_iter().flatten() {
                        walk(f, r);
                    }
                    walk(other, r);
                }
                Entry::Pick { by, lines } => {
                    r.counts.insert(by.clone());
                    lines.iter().for_each(|l| walk(l, r));
                }
                Entry::Number {
                    by,
                    singular,
                    plural,
                } => {
                    r.terms.insert(by.clone());
                    walk(singular, r);
                    walk(plural, r);
                }
                Entry::Gender {
                    by,
                    masculine,
                    feminine,
                    neuter,
                } => {
                    r.genders.insert(by.clone());
                    for f in [masculine, feminine, neuter] {
                        walk(f, r);
                    }
                }
            }
        }
        let mut r = Reads::default();
        walk(self, &mut r);
        r
    }

    fn render(&self, lang: &str, args: &Args, out: &mut String) {
        match self {
            Entry::Text(t) => substitute(lang, t, args, out),
            Entry::Count {
                by,
                zero,
                one,
                few,
                many,
                other,
            } => {
                let n = match args.get(by) {
                    Some(Arg::Count(n)) => *n,
                    _ => 0,
                };
                let form = match plural(lang, n) {
                    _ if n == 0 && zero.is_some() => zero,
                    Plural::One => one,
                    Plural::Few => few,
                    Plural::Many => many,
                    _ => &None,
                };
                form.as_deref().unwrap_or(other).render(lang, args, out);
            }
            Entry::Pick { by, lines } => {
                let n = match args.get(by) {
                    Some(Arg::Count(n)) => n.unsigned_abs() as usize,
                    _ => 0,
                };
                lines[n % lines.len()].render(lang, args, out);
            }
            Entry::Number {
                by,
                singular,
                plural,
            } => match args.get(by) {
                Some(Arg::Term(t)) if t.plural => plural,
                _ => singular,
            }
            .render(lang, args, out),
            Entry::Gender {
                by,
                masculine,
                feminine,
                neuter,
            } => {
                let gender = match args.get(by) {
                    Some(Arg::Named(_, g)) => *g,
                    Some(Arg::Term(t)) => t.gender.unwrap_or_default(),
                    _ => Gender::Neuter,
                };
                match gender {
                    Gender::Masculine => masculine,
                    Gender::Feminine => feminine,
                    Gender::Neuter => neuter,
                }
                .render(lang, args, out);
            }
        }
    }
}

fn substitute(lang: &str, text: &str, args: &Args, out: &mut String) {
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '{' if chars.peek() == Some(&'{') => {
                chars.next();
                out.push('{');
            }
            '}' if chars.peek() == Some(&'}') => {
                chars.next();
                out.push('}');
            }
            '{' => {
                let name: String = chars.by_ref().take_while(|c| *c != '}').collect();
                let (name, form) = match name.split_once(':') {
                    Some((n, f)) => (n.to_string(), Some(f.to_string())),
                    None => (name, None),
                };
                match args.get(&name) {
                    Some(Arg::Term(t)) => match form.as_deref() {
                        Some(f) => out.push_str(&t.render_form(f, lang)),
                        None => out.push_str(&t.text),
                    },
                    Some(Arg::Text(t)) | Some(Arg::Named(t, _)) => out.push_str(t),
                    Some(Arg::Count(n)) => out.push_str(&n.to_string()),
                    Some(Arg::List(items)) => out.push_str(&items.join(", ")),
                    None => {
                        out.push('{');
                        out.push_str(&name);
                        out.push('}');
                    }
                }
            }
            c => out.push(c),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Texts {
    lang: String,
    entries: HashMap<String, Entry>,
    fallback_lang: String,
    fallback: HashMap<String, Entry>,
}

impl Texts {
    pub fn new(
        lang: &str,
        entries: HashMap<String, Entry>,
        fallback_lang: &str,
        fallback: HashMap<String, Entry>,
    ) -> Self {
        Self {
            lang: lang.to_string(),
            entries,
            fallback_lang: fallback_lang.to_string(),
            fallback,
        }
    }

    pub fn join(&self, items: &[String]) -> String {
        let pair =
            |key: &str, a: &str, b: &str| self.get(key, &Args::new().text("a", a).text("b", b));
        match items {
            [] => String::new(),
            [one] => one.clone(),
            [a, b] => pair("list.two", a, b),
            [first, middle @ .., last] => {
                let mut tail = middle.iter().fold(String::new(), |acc, item| {
                    if acc.is_empty() {
                        item.clone()
                    } else {
                        pair("list.middle", &acc, item)
                    }
                });
                if tail.is_empty() {
                    tail = last.clone();
                } else {
                    tail = pair("list.end", &tail, last);
                }
                pair("list.start", first, &tail)
            }
        }
    }

    pub fn language(&self) -> &str {
        &self.lang
    }

    pub fn own_keys(&self) -> impl Iterator<Item = &str> {
        let own = if self.lang == self.fallback_lang {
            &self.fallback
        } else {
            &self.entries
        };
        own.keys().map(String::as_str)
    }

    pub fn own_entry(&self, key: &str) -> Option<&Entry> {
        if self.lang == self.fallback_lang {
            self.fallback.get(key)
        } else {
            self.entries.get(key)
        }
    }

    pub fn has_own(&self, key: &str) -> bool {
        self.entries.contains_key(key)
            || (self.lang == self.fallback_lang && self.fallback.contains_key(key))
    }

    pub fn has(&self, key: &str) -> bool {
        self.entries.contains_key(key) || self.fallback.contains_key(key)
    }

    pub fn half_amount(&self, amount: f4x_def::half_int::HalfInt) -> String {
        if amount < f4x_def::half_int::HalfInt::ZERO {
            return format!("-{}", self.half_amount(-amount));
        }
        let whole = amount.floor();
        match (amount.is_whole(), whole) {
            (true, _) => whole.to_string(),
            (false, 0) => self.get("ui.amount_half", &Args::new()),
            (false, _) => self.get("ui.amount_whole_and_half", &Args::new().count("n", whole)),
        }
    }

    pub fn get(&self, key: &str, args: &Args) -> String {
        let joined;
        let args = if args.0.iter().any(|(_, a)| matches!(a, Arg::List(_))) {
            joined = Args(
                args.0
                    .iter()
                    .map(|(n, a)| match a {
                        Arg::List(items) => (*n, Arg::Text(self.join(items))),
                        other => (*n, other.clone()),
                    })
                    .collect(),
            );
            &joined
        } else {
            args
        };
        let mut out = String::new();
        if let Some(e) = self.entries.get(key) {
            e.render(&self.lang, args, &mut out);
        } else if let Some(e) = self.fallback.get(key) {
            e.render(&self.fallback_lang, args, &mut out);
        } else {
            out.push_str(key);
        }
        out
    }
}

/// A key may be in one file only; an earlier directory wins.
fn load_language(dirs: &[&Path], lang: &str) -> Result<HashMap<String, Entry>, String> {
    let mut all = HashMap::new();
    for dir in dirs.iter().rev() {
        let folder = dir.join("text").join(lang);
        let Ok(files) = std::fs::read_dir(&folder) else {
            continue;
        };
        let mut paths: Vec<_> = files
            .filter_map(|f| f.ok().map(|f| f.path()))
            .filter(|p| p.extension().is_some_and(|e| e == "ron"))
            .collect();
        paths.sort();
        let mut here: HashMap<String, Entry> = HashMap::new();
        let mut problems = Vec::new();
        let shorts = crate::names::resource_shorts(dirs, lang)?;
        for path in paths {
            let src =
                std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            let src =
                crate::symbol::expand(&src).map_err(|e| format!("{}: {e}", path.display()))?;
            let src = crate::names::expand_shorts(&src, &shorts)
                .map_err(|e| format!("{}: {e}", path.display()))?;
            let entries: HashMap<String, Entry> =
                ron::from_str(&src).map_err(|e| format!("{}: {e}", path.display()))?;
            for (key, entry) in entries {
                if here.insert(key.clone(), entry).is_some() {
                    problems.push(format!(
                        "{}: the key {key} is in two files",
                        folder.display()
                    ));
                }
            }
        }
        if !problems.is_empty() {
            return Err(problems.join("; "));
        }
        all.extend(here);
    }
    Ok(all)
}

pub fn load_texts(dirs: &[&Path], lang: &str) -> Result<Texts, String> {
    let fallback = load_language(dirs, FALLBACK_LANGUAGE)?;
    let entries = if lang == FALLBACK_LANGUAGE {
        HashMap::new()
    } else {
        load_language(dirs, lang)?
    };
    Ok(Texts::new(lang, entries, FALLBACK_LANGUAGE, fallback))
}

#[cfg(test)]
mod tests;
