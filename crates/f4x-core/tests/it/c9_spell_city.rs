//! Class 9, the spell: the city spells whose effects are more than stat changes (`spell/city.rs`): Wall of
//! Stone, Spell Ward, Consecration, Chaos Rift and Evil Presence; and the Nightshade that turns curses away.

use crate::support::worlds;
use f4x_core::map::Position;
use f4x_core::player::PlayerId;
use f4x_core::rules::exec::Target;
use f4x_core::rules::{BuildingId, Realm, SpellId, UnitKind};
use f4x_core::spell::target_error::TargetError;
use f4x_core::wizard::magic::MagicError;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event, Rejection, World};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::{Duration, SpellTarget};

/// The most turns a test waits for a drawn outcome to come up once.
const TRIES: usize = 300;

/// Two wizards who have met, both with plenty of mana.
fn rivals() -> Vec<(String, Table, PlayerId, PlayerId)> {
    worlds()
        .into_iter()
        .map(|(name, mut w)| {
            let ids: Vec<PlayerId> = w
                .player_ids()
                .into_iter()
                .filter(|&p| !w.is_neutral_player(p) && w.wizard(p).is_some())
                .collect();
            for (a, b) in [(ids[0], ids[1]), (ids[1], ids[0])] {
                w.make_contact(a, b);
                w.treasury_mut(a).expect("a treasury").mana = HalfInt::from_int(100_000);
            }
            (name, w, ids[0], ids[1])
        })
        .collect()
}

/// `player` casts spell `number` on `target`, paid at once.
fn cast_at(w: &mut Table, player: PlayerId, number: u16, target: Target) -> Vec<Event> {
    let spell = SpellId::new(number);
    w.cheat_learn_spell(player, spell);
    w.scenario_casting_with(player, spell, 0, 0);
    w.apply(Command::ResolveCast { player, target })
}

fn refusal(events: &[Event]) -> Option<Rejection> {
    events.iter().find_map(|e| match e {
        Event::Rejected(r) => Some(*r),
        _ => None,
    })
}

fn fizzled(events: &[Event]) -> bool {
    events
        .iter()
        .any(|e| matches!(e, Event::SpellFizzled { .. }))
}

/// The spells of the content that are cast overland on an enemy city, by realm.
fn city_curses(w: &World) -> Vec<(u16, Realm)> {
    w.content()
        .rules
        .spells
        .defs()
        .iter()
        .filter(|d| {
            d.target == SpellTarget::EnemyCity
                && d.contexts.contains(&f4x_def::rules::CastContext::Overland)
        })
        .map(|d| (d.num, d.realm))
        .collect()
}

#[test]
fn wall_of_stone_gives_a_city_walls_once() {
    for (name, mut w, p, _) in rivals() {
        let (city, _) = w.economy().cities_of(p)[0];
        // `spell_effects.city_walls`: the building Wall of Stone raises.
        let walls = w.content().rules.config.spell_effects.city_walls;
        w.scenario_set_building(city, walls, false);
        // Spell 2, wall_of_stone.
        let events = cast_at(&mut w, p, 2, Target::City(city));
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        assert!(w.city_buildings(city).contains(&walls), "{name}: no walls");
        let before = w.city_buildings(city);
        let events = cast_at(&mut w, p, 2, Target::City(city));
        assert_eq!(
            refusal(&events),
            Some(Rejection::Magic(MagicError::Target(TargetError::Walled))),
            "{name}: {events:?}"
        );
        assert_eq!(w.city_buildings(city), before, "{name}");
    }
}

#[test]
fn a_spell_ward_turns_away_the_curses_of_its_realm_only_and_is_set_once_per_realm() {
    for (name, mut w, p, other) in rivals() {
        let (city, _) = w.economy().cities_of(p)[0];
        let curses = city_curses(&w);
        let (_, warded) = curses[0];
        // Spell 71, spell_ward, against the realm of the first curse.
        let events = cast_at(&mut w, p, 71, Target::CityRealm(city, warded));
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        let events = cast_at(&mut w, p, 71, Target::CityRealm(city, warded));
        assert_eq!(
            refusal(&events),
            Some(Rejection::Magic(MagicError::Target(TargetError::Warded))),
            "{name}: {events:?}"
        );
        let (mut stopped, mut passed) = (0, 0);
        for &(curse, realm) in &curses {
            let events = cast_at(&mut w, other, curse, Target::City(city));
            if refusal(&events).is_some() {
                continue;
            }
            assert_eq!(
                fizzled(&events),
                realm == warded,
                "{name}: spell {curse} of {realm:?}: {events:?}"
            );
            if realm == warded {
                stopped += 1;
            } else {
                passed += 1;
            }
        }
        assert!(
            stopped > 0 && passed > 0,
            "{name}: {stopped} turned away, {passed} let through"
        );
    }
}

#[test]
fn consecration_turns_away_the_curses_of_the_realms_it_names() {
    for (name, mut w, p, other) in rivals() {
        let (city, _) = w.economy().cities_of(p)[0];
        // Spell 154, consecration; `spell_effects.consecration_realms`: the realms it keeps out.
        let events = cast_at(&mut w, p, 154, Target::City(city));
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        let kept_out = w
            .content()
            .rules
            .config
            .spell_effects
            .consecration_realms
            .clone();
        let (mut stopped, mut passed) = (0, 0);
        for (curse, realm) in city_curses(&w) {
            let events = cast_at(&mut w, other, curse, Target::City(city));
            if refusal(&events).is_some() {
                continue;
            }
            let out = kept_out.contains(&realm);
            assert_eq!(
                fizzled(&events),
                out,
                "{name}: spell {curse} of {realm:?}: {events:?}"
            );
            if out {
                stopped += 1;
            } else {
                passed += 1;
            }
        }
        assert!(
            stopped > 0 && passed > 0,
            "{name}: {stopped} turned away, {passed} let through"
        );
    }
}

#[test]
fn a_chaos_rift_strikes_the_city_each_turn_and_fells_only_buildings_no_other_needs() {
    let (name, mut w, p, other) = rivals().remove(0);
    let (city, at) = w.economy().cities_of(other)[0];
    // Spell 109, chaos_rift.
    let events = cast_at(&mut w, p, 109, Target::City(city));
    assert_eq!(refusal(&events), None, "{name}: {events:?}");
    let normals: Vec<_> = w
        .content()
        .rules
        .units
        .defs()
        .iter()
        .filter(|d| d.kind == UnitKind::Normal && d.realm.is_none())
        .map(|d| f4x_core::rules::UnitId::new(d.num))
        .take(4)
        .collect();
    // Buildings that others need: every building of the content whose needs the content names, with them.
    let needing: Vec<(u16, Vec<BuildingId>)> = w
        .content()
        .rules
        .buildings
        .iter()
        .filter(|(_, d)| !d.requires.is_empty())
        .map(|(_, d)| (d.num, d.requires.clone()))
        .collect();
    assert!(!needing.is_empty(), "{name}: no building needs another");
    for (b, needs) in needing {
        for n in needs {
            w.scenario_set_building(city, n, true);
        }
        w.scenario_set_building(city, BuildingId::new(b), true);
    }
    let mut fell = 0;
    for turn in 0..TRIES {
        if turn % 5 == 0 {
            for &unit in &normals {
                w.apply(Command::CreateUnit {
                    owner: other,
                    pos: at,
                    unit,
                });
            }
        }
        let units = w.units().units_at(at).len() as u32;
        let built = w.city_buildings(city);
        let events = w.start_player_turn(other, 2);
        let (units_lost, building) = events
            .iter()
            .find_map(|e| match e {
                Event::ChaosRiftStrikes {
                    city: c,
                    units_lost,
                    building,
                } if *c == city => Some((*units_lost, *building)),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name}: turn {turn}: no rift told: {events:?}"));
        assert_eq!(
            w.units().units_at(at).len() as u32,
            units - units_lost,
            "{name}: turn {turn}"
        );
        if let Some(b) = building {
            let rules = &w.content().rules;
            assert!(
                built.contains(&b) && !w.city_buildings(city).contains(&b),
                "{name}: {b:?}"
            );
            assert!(
                built
                    .iter()
                    .all(|&o| !rules.buildings.get(o).requires.contains(&b)),
                "{name}: {b:?} fell, which another building needs"
            );
            fell += 1;
        }
        if fell >= 3 && units_lost > 0 {
            return;
        }
    }
    assert!(fell > 0, "{name}: no building fell in {TRIES} turns");
}

#[test]
fn evil_presence_takes_the_power_of_the_temples_unless_their_owner_knows_death_magic() {
    for (name, mut w, p, other) in rivals() {
        let (city, _) = w.economy().cities_of(other)[0];
        // `spell_effects.religious_buildings`: the buildings whose power it takes.
        for &b in &w
            .content()
            .rules
            .config
            .spell_effects
            .religious_buildings
            .clone()
        {
            w.scenario_set_building(city, b, true);
        }
        w.cheat_set_books(other, Realm::Death, 0);
        let power = |w: &World| w.economy().city_economy(city).expect("a city").mana;
        let before = power(&w);
        // Spell 182, evil_presence.
        let events = cast_at(&mut w, p, 182, Target::City(city));
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        assert!(
            power(&w) < before,
            "{name}: {:?} of {before:?} left",
            power(&w)
        );
        w.cheat_set_books(other, Realm::Death, 1);
        assert_eq!(power(&w), before, "{name}: the owner knows death magic");
    }
}

// ---- Nightshade ---------------------------------------------------------------------------------

/// How often `curse`, cast by `p` at `city` `casts` times, fizzles. Each that takes hold is turned
/// off again.
fn fizzle_rate(w: &mut Table, p: PlayerId, city: hecs::Entity, curse: u16, casts: u32) -> f32 {
    let mut fizzles = 0;
    for _ in 0..casts {
        let events = cast_at(w, p, curse, Target::City(city));
        assert_eq!(refusal(&events), None, "{events:?}");
        if fizzled(&events) {
            fizzles += 1;
        } else {
            w.apply(Command::TurnOffCitySpell {
                player: p,
                city,
                spell: SpellId::new(curse),
            });
        }
    }
    fizzles as f32 / casts as f32
}

#[test]
fn nightshade_by_a_building_that_uses_it_turns_a_curse_away_as_often_as_its_strength_says() {
    let (name, mut w, p, other) = rivals().remove(0);
    let (city, at) = w.economy().cities_of(other)[0];
    let plant = w
        .content()
        .features
        .id_numbered(16 /* nightshade */)
        .expect("nightshade in the content");
    let effects = &w.content().rules.config.spell_effects;
    let users: Vec<BuildingId> = effects.nightshade_buildings.to_vec();
    let per_plant = effects.nightshade_strength;
    for &b in &users {
        w.scenario_set_building(city, b, false);
    }
    let area: Vec<Position> = w
        .economy()
        .city_area(at)
        .into_iter()
        .map(|(q, _)| q)
        .filter(|&q| q != at)
        .collect();
    for &q in area.iter().take(2) {
        assert!(w.cheat_set_feature(q, Some(plant)), "{name}");
    }
    let plants = area
        .iter()
        .filter(|&&q| w.economy().feature_id_at(q) == Some(plant))
        .count() as u32;
    assert!(plants >= 2, "{name}");
    // A lasting curse: one that strikes at once may knock the building down.
    let curse = city_curses(&w)
        .into_iter()
        .map(|(n, _)| n)
        .find(|&n| w.content().rules.spells.get(SpellId::new(n)).duration == Duration::Permanent)
        .expect("a lasting curse");
    // Without a building that uses them the plants do nothing.
    assert_eq!(w.nightshade_count(city), 0, "{name}");
    assert_eq!(fizzle_rate(&mut w, p, city, curse, 50), 0.0, "{name}");
    w.scenario_set_building(city, users[0], true);
    assert_eq!(w.nightshade_count(city), plants, "{name}");
    // The chance is the plants' strength over it and the spell's dispel difficulty.
    let strength = plants * per_plant;
    let difficulty = w.dispel_difficulty(SpellId::new(curse), Some(p));
    let odds = (u64::from(strength) * 100 / u64::from(strength + difficulty)) as f32 / 100.0;
    let casts = 400;
    let margin = 4.0 * (0.25 / casts as f32).sqrt();
    let rate = fizzle_rate(&mut w, p, city, curse, casts);
    assert!(
        (rate - odds).abs() < margin,
        "{name}: fizzled {rate} of the times, odds {odds}"
    );
}

#[test]
fn a_spell_ward_turns_away_a_rivals_spell_on_the_square_of_its_city_and_never_its_keepers_own() {
    let (mut stopped, mut own_tried) = (0, 0);
    for (name, mut w, p, other) in rivals() {
        let (city, at) = w.economy().cities_of(p)[0];
        // The spells that strike the units on a square, by realm.
        let square: Vec<(u16, Realm)> = w
            .content()
            .rules
            .spells
            .defs()
            .iter()
            .filter(|d| {
                d.target == SpellTarget::Tile
                    && d.contexts.contains(&f4x_def::rules::CastContext::Overland)
                    && w.is_square_spell(SpellId::new(d.num))
            })
            .map(|d| (d.num, d.realm))
            .collect();
        for (_, realm) in &square {
            // Spell 71, spell_ward, on the city against this realm (once per realm).
            let _ = cast_at(&mut w, p, 71, Target::CityRealm(city, *realm));
        }
        for &(spell, _) in &square {
            let mine = cast_at(&mut w, p, spell, Target::Tile(at));
            assert!(
                !fizzled(&mine),
                "{name}: the keeper's own spell {spell}: {mine:?}"
            );
            own_tried += 1;
            let theirs = cast_at(&mut w, other, spell, Target::Tile(at));
            stopped += usize::from(fizzled(&theirs));
        }
    }
    assert!(own_tried > 0, "no spell strikes the units of a square");
    assert!(stopped > 0, "no ward turned a rival's square spell away");
}
