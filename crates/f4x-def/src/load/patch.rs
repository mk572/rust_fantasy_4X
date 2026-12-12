//! Row patches: a mod's file of a table lists the rows it changes, adds and removes, by id
//! (`docs/modding.md`, "The patch"; task 997).
//!
//! The merge works on the text of the rows, not on typed values: a row is cut into its fields without
//! reading them, the fields a patch gives replace the row's, and the result is read as the row's own type
//! like any other row. A generic tree (`ron::Value`) would lose the enum variants of the rows.
//!
//! A layer's file is a complete file when it begins with `[` (its rows replace all the rows so far, as a
//! mod's whole file always did) and a patch when it begins with `(`:
//!
//! ```ron
//! (
//!     change: [ (id: "dwarf", cost: 120) ],      // the fields given replace the row's, whole
//!     remove: [ "bard" ],                        // the row goes; its number is never used again
//!     add:    [ (id: "ogre", cost: 90, ...) ],   // a complete row without `num`: the loader numbers it
//! )
//! ```
//!
//! The parts apply in the order change, remove, add. Layers apply from the lowest (the game's file)
//! to the highest.
//!
//! Tests: `tests/it/c10_patch.rs`.

use super::rules::is_there;
use crate::issue::{ContentError, IssueKind, Issues};
use serde::de::DeserializeOwned;
use std::path::{Path, PathBuf};

/// The keys of a struct's fields with the text of each value.
type Fields<'a> = Vec<(&'a str, &'a str)>;

/// A row of a table, cut out of its file.
#[derive(Debug, Clone)]
struct Row {
    id: String,
    num: u16,
    text: String,
}

/// The text of a table file, merged over its layers (`dirs`, the highest first): the file of the
/// lowest layer, then what each higher layer replaces or patches. With one layer that is the file
/// as it is. `T` is the type of a row, to read the rows a patch touched one by one.
pub(super) fn read_table<T: DeserializeOwned>(
    dirs: &[&Path],
    name: &str,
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
    if layers.len() == 1 {
        let text = read(first)?;
        if !is_patch(&text) {
            return Ok(text);
        }
    }
    let mut issues = Issues::new();
    let mut rows: Vec<Row> = Vec::new();
    // The next number to give: above every number a row ever had, so a removed number is not reused.
    let mut next: u32 = 0;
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
            match complete_rows(&text) {
                Ok(new) => {
                    next = next.max(highest(&new));
                    rows = new;
                }
                Err(e) => issues.corrupt(&file, "", e),
            }
        } else if i == 0 {
            issues.missing(&file, "", "the rows to patch: the game's file");
        } else {
            apply::<T>(&text, &file, &mut rows, &mut next, &mut issues);
        }
    }
    if !issues.is_empty() {
        return Err(ContentError::new(issues.into_vec()));
    }
    let body: Vec<&str> = rows.iter().map(|r| r.text.as_str()).collect();
    Ok(format!("[\n{}\n]\n", body.join(",\n")))
}

/// One above the highest number of the rows (0 for none).
fn highest(rows: &[Row]) -> u32 {
    rows.iter().map(|r| u32::from(r.num) + 1).max().unwrap_or(0)
}

fn apply<T: DeserializeOwned>(
    text: &str,
    file: &str,
    rows: &mut Vec<Row>,
    next: &mut u32,
    issues: &mut Issues,
) {
    let parts = match fields(text) {
        Ok((_, f)) => f,
        Err(e) => return issues.corrupt(file, "", e),
    };
    let mut change = Vec::new();
    let mut remove = Vec::new();
    let mut add = Vec::new();
    for (key, value) in &parts {
        let target = match *key {
            "change" => &mut change,
            "remove" => &mut remove,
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
    let mut touched: Vec<(String, String, String)> = Vec::new();

    let mut seen: Vec<String> = Vec::new();
    for text in &change {
        let (_, mut given) = match fields(text) {
            Ok(f) => f,
            Err(e) => {
                issues.corrupt(file, "change", e);
                continue;
            }
        };
        let Some(id) = take_id(&mut given) else {
            issues.missing(file, "change", "id");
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
        if given.iter().any(|(k, _)| *k == "num") {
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
            match have.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = value,
                None => have.push((key, value)),
            }
        }
        row.text = build(row_name, &have);
        touched.push((at, id, row.text.clone()));
    }

    let mut gone: Vec<String> = Vec::new();
    for text in &remove {
        let id = unquote(text);
        let at = format!("remove[{}]", id.as_deref().unwrap_or(text));
        let Some(id) = id else {
            issues.out_of_range(file, &at, "remove", text, "the id of a row, in quotes");
            continue;
        };
        if gone.contains(&id) {
            issues.duplicate(file, &at, "row in remove", &id);
        } else if let Some(i) = rows.iter().position(|r| r.id == id) {
            rows.remove(i);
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
        let Some(id) = take_id(&mut given) else {
            issues.missing(file, "add", "id");
            continue;
        };
        let at = format!("add[{id}]");
        if given.iter().any(|(k, _)| *k == "num") {
            issues.conflict(
                file,
                &at,
                "a new row is numbered by the loader: leave num out",
            );
            continue;
        }
        if rows.iter().any(|r| r.id == id) {
            issues.duplicate(file, &at, "row id", &id);
            continue;
        }
        let Ok(num) = u16::try_from(*next) else {
            issues.out_of_range(file, &at, "num", *next, "at most 65535");
            continue;
        };
        *next += 1;
        let quoted = format!("\"{id}\"");
        let mut all = vec![("num", num.to_string()), ("id", quoted)];
        all.extend(given.into_iter().map(|(k, v)| (k, v.to_string())));
        let text = build_owned(name, &all);
        touched.push((at, id.clone(), text.clone()));
        rows.push(Row { id, num, text });
    }

    for (at, _, text) in touched {
        if let Err(e) = ron::from_str::<T>(&text) {
            let mut found = ContentError::parse(file, &text, &e);
            for i in &mut found.issues {
                i.at = at.clone();
            }
            issues.extend_error(found);
        }
    }
}

/// The id out of the fields, taken from them; `None` when there is none or it is not a plain string.
fn take_id<'a>(given: &mut Vec<(&'a str, &'a str)>) -> Option<String> {
    let at = given.iter().position(|(k, _)| *k == "id")?;
    unquote(given.remove(at).1)
}

/// The text of a string literal without escapes: `"dwarf"` is `dwarf`.
fn unquote(text: &str) -> Option<String> {
    let inner = text.trim().strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains(['"', '\\'])).then(|| inner.to_string())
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

/// The rows of a complete file.
fn complete_rows(text: &str) -> Result<Vec<Row>, String> {
    let (_, list) = elements(text)?;
    list.into_iter()
        .map(|row| {
            let (_, f) = fields(row)?;
            let id = f
                .iter()
                .find(|(k, _)| *k == "id")
                .and_then(|(_, v)| unquote(v))
                .ok_or("a row has no id")?;
            let num = f
                .iter()
                .find(|(k, _)| *k == "num")
                .and_then(|(_, v)| v.trim().parse().ok())
                .ok_or_else(|| format!("the row {id} has no number"))?;
            Ok(Row {
                id,
                num,
                text: row.to_string(),
            })
        })
        .collect()
}

/// Whether the text is a patch: a complete table begins with `[`.
fn is_patch(text: &str) -> bool {
    let b = text.as_bytes();
    b.get(skip_trivia(b, 0)) != Some(&b'[')
}

// ---- cutting RON text without reading it ----

/// The text inside the outer brackets of `text` cut at the commas of the top level: the name before
/// the opening bracket (a struct's), and each element as it is written, trimmed.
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

/// The fields of a struct written as `Name(key: value, ...)`: the name and each key with the text of
/// its value.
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

/// The position of the first byte at or after `i` that is not a blank or part of a comment.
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

/// `r"..."` or `r#"..."#`, and `r` is not the end of a longer word.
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
