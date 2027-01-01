//! Row patches of a mod's table files (`docs/modding.md`, "The patch"); the merge works on row text.

use super::rules::is_there;
use crate::issue::{ContentError, IssueKind, Issues};
use serde::de::DeserializeOwned;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

type Fields<'a> = Vec<(&'a str, &'a str)>;

#[derive(Debug, Clone)]
struct Row {
    id: String,
    num: u16,
    text: String,
}

#[derive(Debug, Clone)]
struct Touched {
    file: String,
    at: String,
    text: String,
}

#[derive(Debug, Clone)]
pub(super) struct Merged {
    pub text: String,
    touched: Vec<Touched>,
    pub disabled: Vec<u16>,
}

impl Merged {
    pub(super) fn empty() -> Self {
        Merged {
            text: "[]".into(),
            touched: Vec::new(),
            disabled: Vec::new(),
        }
    }

    pub(super) fn check<T: DeserializeOwned>(&self) -> Result<(), ContentError> {
        let mut issues = Issues::new();
        for t in &self.touched {
            if let Err(e) = ron::from_str::<T>(&t.text) {
                let mut found = ContentError::parse(&t.file, &t.text, &e);
                for i in &mut found.issues {
                    i.at = t.at.clone();
                }
                issues.extend_error(found);
            }
        }
        issues.into_result(())
    }
}

pub(super) struct Keying<'a> {
    pub field: &'a str,
    pub numbered: bool,
    pub canon: &'a dyn Fn(&str) -> Option<String>,
}

pub(super) const BY_NUM: Keying<'static> = Keying {
    field: "num",
    numbered: true,
    canon: &|t| t.trim().parse::<u16>().ok().map(|n| n.to_string()),
};

pub(super) fn merge_table(dirs: &[&Path], name: &str) -> Result<Merged, ContentError> {
    merge_keyed(dirs, name, &BY_NUM)
}

pub(super) fn merge_keyed(
    dirs: &[&Path],
    name: &str,
    keying: &Keying<'_>,
) -> Result<Merged, ContentError> {
    let layers: Vec<PathBuf> = dirs
        .iter()
        .rev()
        .map(|d| d.join(name))
        .filter(|p| is_there(p))
        .collect();
    let read = |path: &Path| std::fs::read_to_string(path).map_err(|e| ContentError::io(path, &e));
    let Some(first) = layers.first() else {
        let path = dirs.first().map_or_else(|| name.into(), |d| d.join(name));
        return Err(ContentError::io(
            &path,
            &std::io::Error::from(std::io::ErrorKind::NotFound),
        ));
    };
    if layers.len() == 1 {
        let text = read(first)?;
        if !is_patch(&text) {
            return Ok(Merged {
                text,
                touched: Vec::new(),
                disabled: Vec::new(),
            });
        }
    }
    let mut issues = Issues::new();
    let mut rows: Vec<Row> = Vec::new();
    let mut touched: Vec<Touched> = Vec::new();
    let mut last: HashMap<(String, String), String> = HashMap::new();
    let mut used: HashSet<u16> = HashSet::new();
    let mut off: HashSet<String> = HashSet::new();
    for (i, path) in layers.iter().enumerate() {
        let file = path.display().to_string();
        let text = match read(path) {
            Ok(t) => t,
            Err(e) => {
                issues.extend_error(e);
                continue;
            }
        };
        if !is_patch(&text) {
            match complete_rows(&text, keying) {
                Ok(new) => {
                    used.extend(new.iter().map(|r| r.num));
                    rows = new;
                    last.clear();
                    off.clear();
                }
                Err(e) => issues.corrupt(&file, "", e),
            }
        } else if i == 0 {
            issues.missing(&file, "", "the rows to patch: the game's file");
        } else {
            let mut done = Done {
                rows: &mut rows,
                used: &mut used,
                issues: &mut issues,
                touched: &mut touched,
                last: &mut last,
                off: &mut off,
                name,
                keying,
            };
            apply(&text, &file, &mut done);
        }
    }
    if !issues.is_empty() {
        return Err(ContentError::new(issues.into_vec()));
    }
    rows.sort_by_key(|r| r.num);
    let body: Vec<&str> = rows.iter().map(|r| r.text.as_str()).collect();
    let mut disabled: Vec<u16> = rows
        .iter()
        .filter(|r| off.contains(&r.id))
        .map(|r| r.num)
        .collect();
    disabled.sort_unstable();
    Ok(Merged {
        text: format!("[\n{}\n]\n", body.join(",\n")),
        touched,
        disabled,
    })
}

pub(super) fn read_table<T: DeserializeOwned>(
    dirs: &[&Path],
    name: &str,
) -> Result<String, ContentError> {
    let merged = merge_table(dirs, name)?;
    merged.check::<T>()?;
    if !merged.disabled.is_empty() {
        return Err(ContentError::new(vec![crate::issue::ContentIssue::new(
            name,
            "disable",
            IssueKind::Conflict,
        )
        .with(["this table has no rows that can be switched off"])]));
    }
    Ok(merged.text)
}

pub(super) fn read_table_with_off<T: DeserializeOwned>(
    dirs: &[&Path],
    name: &str,
) -> Result<(String, Vec<u16>), ContentError> {
    let merged = merge_table(dirs, name)?;
    merged.check::<T>()?;
    Ok((merged.text, merged.disabled))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentNote {
    pub file: String,
    pub at: String,
    pub earlier: String,
    pub later: String,
}

thread_local! {
    static REMOVED: std::cell::RefCell<Vec<(String, u16)>> = const { std::cell::RefCell::new(Vec::new()) };
    static NOTES: std::cell::RefCell<Vec<ContentNote>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(super) fn clear_notes() {
    NOTES.with(|n| n.borrow_mut().clear());
    REMOVED.with(|n| n.borrow_mut().clear());
}

pub(super) fn take_removed() -> Vec<(String, u16)> {
    REMOVED.with(|n| std::mem::take(&mut *n.borrow_mut()))
}

pub(super) fn take_notes() -> Vec<ContentNote> {
    NOTES.with(|n| std::mem::take(&mut *n.borrow_mut()))
}

fn note_set(last: &mut HashMap<(String, String), String>, name: &str, at: String, later: &str) {
    if let Some(earlier) = last.insert((name.to_string(), at.clone()), later.to_string()) {
        if earlier != later {
            NOTES.with(|n| {
                n.borrow_mut().push(ContentNote {
                    file: name.to_string(),
                    at,
                    earlier,
                    later: later.to_string(),
                })
            });
        }
    }
}

struct Done<'a> {
    rows: &'a mut Vec<Row>,
    used: &'a mut HashSet<u16>,
    issues: &'a mut Issues,
    touched: &'a mut Vec<Touched>,
    last: &'a mut HashMap<(String, String), String>,
    off: &'a mut HashSet<String>,
    name: &'a str,
    keying: &'a Keying<'a>,
}

fn apply(text: &str, file: &str, done: &mut Done<'_>) {
    let Done {
        rows,
        used,
        issues,
        touched,
        last,
        off,
        name: file_name,
        keying,
    } = done;
    let parts = match fields(text) {
        Ok((_, f)) => f,
        Err(e) => return issues.corrupt(file, "", e),
    };
    let mut change = Vec::new();
    let mut remove = Vec::new();
    let mut disable = Vec::new();
    let mut enable = Vec::new();
    let mut add = Vec::new();
    for (key, value) in &parts {
        let target = match *key {
            "change" => &mut change,
            "remove" => &mut remove,
            "disable" => &mut disable,
            "enable" => &mut enable,
            "add" => &mut add,
            other => {
                issues.push(
                    crate::issue::ContentIssue::new(file, *key, IssueKind::UnknownKey)
                        .with([other]),
                );
                continue;
            }
        };
        match elements(value) {
            Ok((_, list)) => *target = list.into_iter().map(str::to_string).collect::<Vec<_>>(),
            Err(e) => issues.corrupt(file, *key, e),
        }
    }
    let mut seen: Vec<String> = Vec::new();
    for text in &change {
        let (_, mut given) = match fields(text) {
            Ok(f) => f,
            Err(e) => {
                issues.corrupt(file, "change", e);
                continue;
            }
        };
        let Some(id) = take_key(&mut given, keying) else {
            issues.missing(file, "change", keying.field);
            continue;
        };
        let at = format!("change[{id}]");
        if seen.contains(&id) {
            issues.duplicate(file, &at, "row in change", &id);
            continue;
        }
        seen.push(id.clone());
        let Some(row) = rows.iter_mut().find(|r| r.id == id) else {
            issues.dangling(file, &at, "change", "row", &id);
            continue;
        };
        if keying.numbered && given.iter().any(|(k, _)| *k == "id") {
            issues.conflict(
                file,
                &at,
                "the id and the number of a row cannot be changed",
            );
            continue;
        }
        let Ok((row_name, mut have)) = fields(&row.text) else {
            continue;
        };
        for (key, value) in given {
            if key == keying.field {
                continue;
            }
            note_set(last, file_name, format!("{id}.{key}"), file);
            match have.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = value,
                None => have.push((key, value)),
            }
        }
        row.text = build(row_name, &have);
        touched.push(Touched {
            file: file.to_string(),
            at,
            text: row.text.clone(),
        });
    }

    let mut gone: Vec<String> = Vec::new();
    for text in &remove {
        let id = (keying.canon)(text);
        let at = format!("remove[{}]", id.as_deref().unwrap_or(text));
        let Some(id) = id else {
            issues.out_of_range(file, &at, "remove", text, "the id of a row");
            continue;
        };
        if gone.contains(&id) {
            issues.duplicate(file, &at, "row in remove", &id);
        } else if let Some(i) = rows.iter().position(|r| r.id == id) {
            let row = rows.remove(i);
            off.remove(&id);
            if keying.numbered {
                REMOVED.with(|r| r.borrow_mut().push((file_name.to_string(), row.num)));
            }
            gone.push(id);
        } else {
            issues.dangling(file, &at, "remove", "row", &id);
        }
    }

    for text in &add {
        let (name, mut given) = match fields(text) {
            Ok(f) => f,
            Err(e) => {
                issues.corrupt(file, "add", e);
                continue;
            }
        };
        let Some(id) = take_key(&mut given, keying) else {
            issues.missing(file, "add", keying.field);
            continue;
        };
        let at = format!("add[{id}]");
        if rows.iter().any(|r| r.id == id) {
            issues.duplicate(file, &at, "row", &id);
            continue;
        }
        let mut num = 0;
        let mut all = Vec::new();
        if keying.numbered {
            let Ok(n) = id.parse::<u16>() else {
                continue;
            };
            if !used.insert(n) {
                issues.duplicate(file, &at, "row number (removed)", &id);
                continue;
            }
            num = n;
            all = vec![("num", num.to_string())];
        }
        all.extend(given.into_iter().map(|(k, v)| (k, v.to_string())));
        let text = build_owned(name, &all);
        touched.push(Touched {
            file: file.to_string(),
            at,
            text: text.clone(),
        });
        rows.push(Row { id, num, text });
    }

    if !keying.numbered && (!disable.is_empty() || !enable.is_empty()) {
        issues.conflict(
            file,
            "disable",
            "this table has no numbers to switch off by",
        );
    } else {
        for (part, on) in [("disable", false), ("enable", true)] {
            let list = if on { &enable } else { &disable };
            let mut named: Vec<String> = Vec::new();
            for text in list {
                let id = (keying.canon)(text);
                let at = format!("{part}[{}]", id.as_deref().unwrap_or(text));
                let Some(id) = id else {
                    issues.out_of_range(file, &at, part, text, "the number of a row");
                    continue;
                };
                if named.contains(&id) {
                    issues.duplicate(file, &at, &format!("row in {part}"), &id);
                } else if rows.iter().any(|r| r.id == id) {
                    if on {
                        off.remove(&id);
                    } else {
                        off.insert(id.clone());
                    }
                    named.push(id);
                } else {
                    issues.dangling(file, &at, part, "row", &id);
                }
            }
        }
    }
}

fn take_key<'a>(given: &mut Vec<(&'a str, &'a str)>, keying: &Keying<'_>) -> Option<String> {
    let at = given.iter().position(|(k, _)| *k == keying.field)?;
    let key = (keying.canon)(given[at].1);
    if keying.numbered {
        given.remove(at);
    }
    key
}

fn build(name: &str, given: &[(&str, &str)]) -> String {
    let owned: Vec<(&str, String)> = given.iter().map(|(k, v)| (*k, v.to_string())).collect();
    build_owned(name, &owned)
}

fn build_owned(name: &str, given: &[(&str, String)]) -> String {
    let mut out = format!("{name}(\n");
    for (key, value) in given {
        out.push_str(&format!("    {key}: {value},\n"));
    }
    out.push(')');
    out
}

fn complete_rows(text: &str, keying: &Keying<'_>) -> Result<Vec<Row>, String> {
    let (_, list) = elements(text)?;
    list.into_iter()
        .map(|row| {
            let (_, f) = fields(row)?;
            let id = f
                .iter()
                .find(|(k, _)| *k == keying.field)
                .and_then(|(_, v)| (keying.canon)(v))
                .ok_or_else(|| format!("a row has no {}", keying.field))?;
            let num = if keying.numbered {
                id.parse()
                    .map_err(|_| format!("the row {id} has no number"))?
            } else {
                0
            };
            Ok(Row {
                id,
                num,
                text: row.to_string(),
            })
        })
        .collect()
}

fn is_patch(text: &str) -> bool {
    let b = text.as_bytes();
    b.get(skip_trivia(b, 0)) != Some(&b'[')
}

fn elements(text: &str) -> Result<(&str, Vec<&str>), String> {
    let b = text.as_bytes();
    let mut i = skip_trivia(b, 0);
    let name_at = i;
    while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
        i += 1;
    }
    let name = &text[name_at..i];
    i = skip_trivia(b, i);
    let close = match b.get(i) {
        Some(b'(') => b')',
        Some(b'[') => b']',
        Some(b'{') => b'}',
        _ => return Err("an opening bracket was expected".into()),
    };
    i += 1;
    let mut depth = 0usize;
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut end = 0;
    loop {
        i = skip_trivia(b, i);
        let Some(&c) = b.get(i) else {
            return Err("the bracket is never closed".into());
        };
        if depth == 0 && (c == close || c == b',') {
            if let Some(s) = start.take() {
                out.push(&text[s..end]);
            }
            i += 1;
            if c == close {
                break;
            }
            continue;
        }
        start.get_or_insert(i);
        match c {
            b'"' => i = skip_string(b, i)?,
            b'\'' => i = skip_char(b, i)?,
            b'r' if raw_string_at(b, i) => i = skip_raw_string(b, i)?,
            b'(' | b'[' | b'{' => {
                depth += 1;
                i += 1;
            }
            b')' | b']' | b'}' => {
                depth = depth
                    .checked_sub(1)
                    .ok_or("a closing bracket has no opening one")?;
                i += 1;
            }
            _ => i += 1,
        }
        end = i;
    }
    if skip_trivia(b, i) != b.len() {
        return Err("there is text after the closing bracket".into());
    }
    Ok((name, out))
}

fn fields(text: &str) -> Result<(&str, Fields<'_>), String> {
    let (name, list) = elements(text)?;
    let fields = list
        .into_iter()
        .map(|f| {
            let b = f.as_bytes();
            let mut i = 0;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let key = &f[..i];
            let i = skip_trivia(b, i);
            if key.is_empty() || b.get(i) != Some(&b':') {
                return Err(format!("`{f}` is not a field written as key: value"));
            }
            let at = skip_trivia(b, i + 1);
            Ok((key, &f[at..]))
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok((name, fields))
}

fn skip_trivia(b: &[u8], mut i: usize) -> usize {
    loop {
        match (b.get(i), b.get(i + 1)) {
            (Some(c), _) if c.is_ascii_whitespace() => i += 1,
            (Some(b'/'), Some(b'/')) => {
                while i < b.len() && b[i] != b'\n' {
                    i += 1;
                }
            }
            (Some(b'/'), Some(b'*')) => {
                let mut depth = 0usize;
                while i < b.len() {
                    if b[i..].starts_with(b"/*") {
                        depth += 1;
                        i += 2;
                    } else if b[i..].starts_with(b"*/") {
                        depth -= 1;
                        i += 2;
                        if depth == 0 {
                            break;
                        }
                    } else {
                        i += 1;
                    }
                }
            }
            _ => return i,
        }
    }
}

fn skip_string(b: &[u8], mut i: usize) -> Result<usize, String> {
    i += 1;
    while let Some(&c) = b.get(i) {
        match c {
            b'\\' => i += 2,
            b'"' => return Ok(i + 1),
            _ => i += 1,
        }
    }
    Err("a string is never closed".into())
}

fn skip_char(b: &[u8], mut i: usize) -> Result<usize, String> {
    i += 1;
    while let Some(&c) = b.get(i) {
        match c {
            b'\\' => i += 2,
            b'\'' => return Ok(i + 1),
            _ => i += 1,
        }
    }
    Err("a character is never closed".into())
}

fn raw_string_at(b: &[u8], i: usize) -> bool {
    let word_before = i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_');
    if word_before {
        return false;
    }
    let mut j = i + 1;
    while b.get(j) == Some(&b'#') {
        j += 1;
    }
    b.get(j) == Some(&b'"')
}

fn skip_raw_string(b: &[u8], i: usize) -> Result<usize, String> {
    let mut j = i + 1;
    let mut hashes = 0;
    while b.get(j) == Some(&b'#') {
        hashes += 1;
        j += 1;
    }
    let mut end = vec![b'"'];
    end.extend(std::iter::repeat_n(b'#', hashes));
    b[j + 1..]
        .windows(end.len())
        .position(|w| w == end.as_slice())
        .map(|p| j + 1 + p + end.len())
        .ok_or_else(|| "a raw string is never closed".into())
}

pub(super) fn read_record(
    dirs: &[&Path],
    name: &str,
    check: impl Fn(&str) -> Result<(), ron::error::SpannedError>,
    parse_error: impl Fn(&str, &str, &ron::error::SpannedError) -> ContentError,
) -> Result<String, ContentError> {
    let layers: Vec<PathBuf> = dirs
        .iter()
        .rev()
        .map(|d| d.join(name))
        .filter(|p| is_there(p))
        .collect();
    let read = |path: &Path| std::fs::read_to_string(path).map_err(|e| ContentError::io(path, &e));
    let Some(first) = layers.first() else {
        let path = dirs.first().map_or_else(|| name.into(), |d| d.join(name));
        return Err(ContentError::io(
            &path,
            &std::io::Error::from(std::io::ErrorKind::NotFound),
        ));
    };
    let text = read(first)?;
    if is_record_patch(&text) {
        let mut issues = Issues::new();
        issues.missing(
            &first.display().to_string(),
            "",
            "the record to patch: the game's file",
        );
        return Err(ContentError::new(issues.into_vec()));
    }
    let layers: Vec<(PathBuf, Option<&str>)> =
        layers[1..].iter().map(|p| (p.clone(), None)).collect();
    lay_over(text, &layers, name, check, parse_error)
}

/// The text of a record with layers over it, the lowest first: each a patch of some fields or a whole new record.
/// A layer is a file, or a name and the text built into the program.
pub(super) fn lay_over(
    mut text: String,
    layers: &[(PathBuf, Option<&str>)],
    name: &str,
    check: impl Fn(&str) -> Result<(), ron::error::SpannedError>,
    parse_error: impl Fn(&str, &str, &ron::error::SpannedError) -> ContentError,
) -> Result<String, ContentError> {
    let mut issues = Issues::new();
    let mut last: HashMap<(String, String), String> = HashMap::new();
    for (path, built_in) in layers {
        let file = path.display().to_string();
        let read = match built_in {
            Some(text) => Ok((*text).to_string()),
            None => std::fs::read_to_string(path).map_err(|e| ContentError::io(path, &e)),
        };
        let layer = match read {
            Ok(l) => l,
            Err(e) => {
                issues.extend_error(e);
                continue;
            }
        };
        if !is_record_patch(&layer) {
            text = layer;
            last.clear();
            continue;
        }
        let given = match fields(&layer) {
            Ok((_, g)) => g,
            Err(e) => {
                issues.corrupt(&file, "", e);
                continue;
            }
        };
        for (key, value) in given {
            let Ok((record, have)) = fields(&text) else {
                issues.corrupt(&file, key, "the record cannot be cut into fields");
                break;
            };
            let old = have.iter().find(|(k, _)| *k == key).map(|(_, v)| *v);
            let mut set = Vec::new();
            let new = match old {
                Some(o) => merge_value(o, value, key, &mut set),
                None => {
                    set.push(key.to_string());
                    first_value(value)
                }
            };
            let mut kept: Vec<(&str, String)> =
                have.iter().map(|(k, v)| (*k, (*v).to_string())).collect();
            match kept.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = new,
                None => kept.push((key, new)),
            }
            let merged = build_owned(record, &kept);
            match check(&merged) {
                Ok(()) => {
                    text = merged;
                    for at in set {
                        note_set(&mut last, name, at, &file);
                    }
                }
                Err(e) => {
                    let mut found = parse_error(&file, &merged, &e);
                    for i in &mut found.issues {
                        i.at = key.to_string();
                    }
                    issues.extend_error(found);
                }
            }
        }
    }
    issues.into_result(text)
}

fn is_record_patch(text: &str) -> bool {
    let b = text.as_bytes();
    let at = skip_trivia(b, 0);
    text[at..].starts_with("Patch")
        && b.get(at + 5)
            .is_none_or(|c| !c.is_ascii_alphanumeric() && *c != b'_')
}

/// `More([...])`: what it holds comes after what the list has.
fn longer_list(base: &str, patch: &str) -> Option<String> {
    let ("More", added) = elements(patch).ok()? else {
        return None;
    };
    let &[added] = added.as_slice() else {
        return None;
    };
    let is_list = |t: &str| t[skip_trivia(t.as_bytes(), 0)..].starts_with('[');
    if !is_list(base) || !is_list(added) {
        return None;
    }
    let mut all = elements(base).ok()?.1;
    all.extend(elements(added).ok()?.1);
    Some(format!("[{}]", all.join(", ")))
}

/// The value of a field that no layer below gives: `More([...])` is then the whole list.
fn first_value(patch: &str) -> String {
    longer_list("[]", patch).unwrap_or_else(|| patch.to_string())
}

fn merge_value(base: &str, patch: &str, path: &str, set: &mut Vec<String>) -> String {
    if let Some(list) = longer_list(base, patch) {
        return list;
    }
    let (Ok((bn, bf)), Ok((pn, pf))) = (fields(base), fields(patch)) else {
        set.push(path.to_string());
        return patch.to_string();
    };
    if bn != pn || bf.is_empty() || pf.is_empty() {
        set.push(path.to_string());
        return patch.to_string();
    }
    let mut out: Vec<(&str, String)> = bf.iter().map(|(k, v)| (*k, v.to_string())).collect();
    for (key, value) in pf {
        match out.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = merge_value(&slot.1, value, &format!("{path}.{key}"), set),
            None => {
                set.push(format!("{path}.{key}"));
                out.push((key, first_value(value)))
            }
        }
    }
    let built = build_owned(bn, &out);
    match base[skip_trivia(base.as_bytes(), 0)..].strip_prefix('{') {
        Some(_) => format!("{{{}}}", &built[1..built.len() - 1]),
        None => built,
    }
}
