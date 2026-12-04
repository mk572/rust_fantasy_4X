//! Splitting a line into words and reading the things commands take: positions, unit
//! lists, targets and definitions by id or name.
//!
//! Tests: below for the word and position reading; the rest in `tests.rs`.

use f4x_core::map::{Plane, Position};
use f4x_core::player::PlayerId;
use f4x_core::world::serial::Serial;

use f4x_core::rules::exec::Target;
use f4x_core::world::World;
use f4x_def::rules::ids::Id;
use f4x_def::rules::{Def, Registry};

use crate::ConsoleError;

/// Split a line into words; double quotes keep spaces together.
pub fn tokenize(line: &str) -> Result<Vec<String>, ConsoleError> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut any) = (false, false);
    for c in line.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    words.push(std::mem::take(&mut cur));
                    any = false;
                }
            }
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    if quoted {
        return Err(ConsoleError::Parse("unclosed quote".into()));
    }
    if any {
        words.push(cur);
    }
    Ok(words)
}

/// The words after the command name.
pub struct Args<'a> {
    pub words: &'a [String],
}

impl<'a> Args<'a> {
    pub fn len(&self) -> usize {
        self.words.len()
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    pub fn get(&self, i: usize) -> Option<&'a str> {
        self.words.get(i).map(String::as_str)
    }

    pub fn need(&self, i: usize, what: &str) -> Result<&'a str, ConsoleError> {
        self.get(i)
            .ok_or_else(|| ConsoleError::Usage(format!("missing {what}")))
    }

    pub fn int(&self, i: usize, what: &str) -> Result<i64, ConsoleError> {
        let w = self.need(i, what)?;
        w.parse()
            .map_err(|_| ConsoleError::Parse(format!("{what}: {w:?} is not a number")))
    }

    /// Words from `i` on, joined with spaces (a name).
    pub fn rest(&self, i: usize) -> String {
        self.words.get(i..).unwrap_or(&[]).join(" ")
    }

    /// `key=value` words (anywhere) as pairs; the others are returned in order.
    pub fn split_options(&self) -> (Vec<&'a str>, Vec<(&'a str, &'a str)>) {
        let (mut plain, mut opts) = (Vec::new(), Vec::new());
        for w in self.words {
            match w.split_once('=') {
                Some((k, v)) if !k.is_empty() => opts.push((k, v)),
                _ => plain.push(w.as_str()),
            }
        }
        (plain, opts)
    }
}

pub fn parse_plane(text: &str) -> Option<Plane> {
    match text.to_lowercase().as_str() {
        "a" | "arcanus" | "0" => Some(Plane::Arcanus),
        "m" | "myrror" | "1" => Some(Plane::Myrror),
        _ => None,
    }
}

/// `x,y` or `x,y,plane` (`a` or `m`); `default` supplies a missing plane.
pub fn parse_pos(text: &str, default: Plane) -> Result<Position, ConsoleError> {
    let bad = || ConsoleError::Parse(format!("{text:?} is not a position (x,y or x,y,a|m)"));
    let parts: Vec<&str> = text.split(',').collect();
    if !(2..=3).contains(&parts.len()) {
        return Err(bad());
    }
    let x = parts[0].parse().map_err(|_| bad())?;
    let y = parts[1].parse().map_err(|_| bad())?;
    let plane = match parts.get(2) {
        Some(p) => parse_plane(p).ok_or_else(bad)?,
        None => default,
    };
    Ok(Position { plane, x, y })
}

/// A position as `parse_pos` reads it: `x,y,a` or `x,y,m`.
pub fn format_pos(at: Position) -> String {
    let plane = match at.plane {
        Plane::Arcanus => "a",
        Plane::Myrror => "m",
    };
    format!("{},{},{plane}", at.x, at.y)
}

pub fn parse_player(text: &str) -> Result<PlayerId, ConsoleError> {
    text.parse::<u8>()
        .map(PlayerId)
        .map_err(|_| ConsoleError::Parse(format!("{text:?} is not a player number")))
}

pub fn unit_by_serial(world: &World, serial: u64) -> Result<hecs::Entity, ConsoleError> {
    world
        .units()
        .entity_of_serial(Serial(serial))
        .filter(|&e| world.units().unit_position(e).is_some())
        .ok_or_else(|| ConsoleError::NoSuch(format!("unit {serial}")))
}

pub fn city_by_serial(world: &World, serial: u64) -> Result<hecs::Entity, ConsoleError> {
    world
        .units()
        .entity_of_serial(Serial(serial))
        .filter(|&e| world.economy().city_owner(e).is_some())
        .ok_or_else(|| ConsoleError::NoSuch(format!("city {serial}")))
}

/// A unit list: creation numbers separated by commas (`12,13`), or `@x,y[,plane]` for every
/// unit on that square (the owner is checked by the caller).
pub fn parse_units(world: &World, text: &str) -> Result<Vec<hecs::Entity>, ConsoleError> {
    if let Some(at) = text.strip_prefix('@') {
        let pos = parse_pos(at, Plane::Arcanus)?;
        let mut units = world.units().units_at(pos);
        world.units().sort_by_serial(&mut units);
        if units.is_empty() {
            return Err(ConsoleError::NoSuch(format!("units at {at}")));
        }
        return Ok(units);
    }
    let mut units = Vec::new();
    for part in text.split(',') {
        let n: u64 = part
            .parse()
            .map_err(|_| ConsoleError::Parse(format!("{part:?} is not a unit number")))?;
        units.push(unit_by_serial(world, n)?);
    }
    Ok(units)
}

/// A spell target: `unit:12` (`unit:12@x,y` with the summoning circle it is recalled to), `city:3`, `ward:3:chaos` (a Spell Ward's city and realm),
/// `tile:x,y[,plane]` or `player:0`.
pub fn parse_target(world: &World, text: &str) -> Result<Target, ConsoleError> {
    let (kind, rest) = text.split_once(':').ok_or_else(|| {
        ConsoleError::Parse(
            "a target is unit:N, city:N, ward:N:<realm>, tile:x,y, player:N or global:N:<spell>"
                .into(),
        )
    })?;
    let num = || {
        rest.parse::<u64>()
            .map_err(|_| ConsoleError::Parse(format!("{rest:?} is not a number")))
    };
    Ok(match kind {
        // `unit:12@x,y[,plane]`: a unit and the summoning circle Word of Recall sends it to.
        "unit" => match rest.split_once('@') {
            Some((n, at)) => Target::UnitAt(
                unit_by_serial(
                    world,
                    n.parse::<u64>()
                        .map_err(|_| ConsoleError::Parse(format!("{n:?} is not a number")))?,
                )?,
                parse_pos(at, Plane::Arcanus)?,
            ),
            None => Target::Unit(unit_by_serial(world, num()?)?),
        },
        "city" => Target::City(city_by_serial(world, num()?)?),
        // A Spell Ward's target: the city and the realm it is set against, as `ward:3:chaos`.
        "ward" => {
            let (city, name) = rest.split_once(':').ok_or_else(|| {
                ConsoleError::Parse("a ward target is ward:<city>:<realm>".into())
            })?;
            let city = city_by_serial(
                world,
                city.parse::<u64>()
                    .map_err(|_| ConsoleError::Parse(format!("{city:?} is not a number")))?,
            )?;
            let realm = resolve_realm(&world.content().rules.realms, name)?;
            Target::CityRealm(city, realm)
        }
        "tile" => Target::Tile(parse_pos(rest, Plane::Arcanus)?),
        "player" => Target::Player(parse_player(rest)?),
        // An enemy wizard's global enchantment: the wizard and the spell, as `global:1:awareness`.
        "global" => {
            let (who, name) = rest.split_once(':').ok_or_else(|| {
                ConsoleError::Parse("a global target is global:<player>:<spell>".into())
            })?;
            let spell = resolve(&world.content().rules.spells, name, |d| &d.id, "spell")?;
            let owner = parse_player(who)?;
            Target::Spell(world.global_instance(owner, spell).ok_or_else(|| {
                ConsoleError::Parse(format!("player {} keeps no {name:?} going", owner.0))
            })?)
        }
        other => {
            return Err(ConsoleError::Parse(format!(
                "unknown target kind {other:?}"
            )))
        }
    })
}

fn squash(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The definition whose alias (the `id` of its entry in the rules files) is exactly `text`. The
/// console takes aliases as a typing aid; the game itself refers to a definition by its number.
pub fn alias_id<T: Def>(reg: &Registry<T>, text: &str) -> Option<Id<T>> {
    reg.iter().find(|(_, d)| d.id() == text).map(|(id, _)| id)
}

/// Find a definition by its id, its display name (spaces, case and punctuation ignored) or a
/// unique prefix of its id.
/// The realm `text` names, as [`resolve`] finds it in `realms.ron`.
pub fn resolve_realm(
    reg: &Registry<f4x_core::rules::RealmDef>,
    text: &str,
) -> Result<f4x_core::rules::Realm, ConsoleError> {
    let id = resolve(reg, text, |d| d.id(), "realm")?;
    f4x_core::rules::Realm::from_num(id.num())
        .ok_or_else(|| ConsoleError::NoSuch(format!("realm {text:?}")))
}

pub fn resolve<T: Def>(
    reg: &Registry<T>,
    text: &str,
    name_of: impl Fn(&T) -> &str,
    what: &str,
) -> Result<Id<T>, ConsoleError> {
    if let Some(id) = alias_id(reg, text) {
        return Ok(id);
    }
    let key = squash(text);
    if let Some((id, _)) = reg
        .iter()
        .find(|(_, d)| squash(name_of(d)) == key || squash(d.id()) == key)
    {
        return Ok(id);
    }
    let hits: Vec<_> = reg
        .iter()
        .filter(|(_, d)| d.id().starts_with(text))
        .collect();
    match hits.as_slice() {
        [(id, _)] => Ok(*id),
        [] => Err(ConsoleError::NoSuch(format!("{what} {text:?}"))),
        many => Err(ConsoleError::Parse(format!(
            "{what} {text:?} is ambiguous: {}",
            many.iter()
                .take(6)
                .map(|(_, d)| d.id())
                .collect::<Vec<_>>()
                .join(", ")
        ))),
    }
}

/// A place for an item: `vault:3`, `award:1` (slots count from 1) or `hero:12:2` (the hero's
/// unit number and its slot).
pub fn parse_item_spot(
    world: &World,
    text: &str,
) -> Result<f4x_core::item::armory::ItemSpot, ConsoleError> {
    use f4x_core::item::armory::ItemSpot;
    let bad = || {
        ConsoleError::Parse(format!(
            "{text:?} is not an item place (vault:N, award:N, hero:UNIT:SLOT)"
        ))
    };
    let number = |s: &str| -> Result<usize, ConsoleError> {
        s.parse::<usize>()
            .ok()
            .filter(|n| *n >= 1)
            .map(|n| n - 1)
            .ok_or_else(bad)
    };
    let parts: Vec<&str> = text.split(':').collect();
    match parts.as_slice() {
        ["vault", n] => Ok(ItemSpot::Vault(number(n)?)),
        ["award", n] => Ok(ItemSpot::Award(number(n)?)),
        ["hero", unit, slot] => {
            let serial: u64 = unit.parse().map_err(|_| bad())?;
            Ok(ItemSpot::Hero(
                unit_by_serial(world, serial)?,
                number(slot)?,
            ))
        }
        _ => Err(bad()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use f4x_def::testdir::TestResult;

    #[test]
    fn words_split_on_spaces_and_quotes() -> TestResult {
        assert_eq!(
            tokenize(r#"found 12 "New York" x"#)?,
            ["found", "12", "New York", "x"]
        );
        assert!(matches!(
            tokenize(r#"say "oops"#),
            Err(ConsoleError::Parse(_))
        ));
        assert!(tokenize("   ")?.is_empty());
        Ok(())
    }

    #[test]
    fn positions_take_an_optional_plane() -> TestResult {
        let p = parse_pos("4,5,m", Plane::Arcanus)?;
        assert_eq!((p.x, p.y, p.plane), (4, 5, Plane::Myrror));
        assert_eq!(parse_pos("4,5", Plane::Myrror)?.plane, Plane::Myrror);
        for bad in ["4", "a,b"] {
            assert!(
                matches!(parse_pos(bad, Plane::Arcanus), Err(ConsoleError::Parse(_))),
                "{bad}"
            );
        }
        Ok(())
    }
}
