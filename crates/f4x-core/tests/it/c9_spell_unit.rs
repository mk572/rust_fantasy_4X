//! Class 9, the spell: the instant spells cast on a unit (`spell/special.rs`, `unit/mutation.rs`,
//! `spell/temp_effect.rs`): Chaos Channels and the lasting changes it leaves, Nature's Cures, Plane Shift,
//! Black Wind and Stasis.

use crate::support::{around, content, text, worlds};
use f4x_core::map::{Plane, Position};
use f4x_core::player::PlayerId;
use f4x_core::rules::exec::Target;
use f4x_core::rules::{Ability, Realm, SpellId, Stat, UnitId, UnitKind};
use f4x_core::spell::target_error::TargetError;
use f4x_core::unit::mutation::Mutation;
use f4x_core::wizard::magic::MagicError;
use f4x_core::world::save::Snapshot;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event, Rejection, World};
use f4x_def::half_int::HalfInt;

/// The first wizard of each world, with plenty of mana.
fn casters() -> Vec<(String, Table, PlayerId)> {
    worlds()
        .into_iter()
        .map(|(name, mut w)| {
            let p = w.wizards()[0];
            w.treasury_mut(p).expect("a treasury").mana = HalfInt::from_int(100_000);
            (name, w, p)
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

/// A unit of `unit` for `owner` on `at`, or `None` when the game takes it nowhere there.
fn create(w: &mut Table, owner: PlayerId, at: Position, unit: UnitId) -> Option<hecs::Entity> {
    w.apply(Command::CreateUnit {
        owner,
        pos: at,
        unit,
    })
    .iter()
    .find_map(|e| match e {
        Event::UnitCreated { unit, .. } => Some(*unit),
        _ => None,
    })
}

/// The normal units of the content (no realm).
fn normals(w: &World) -> Vec<UnitId> {
    w.content()
        .rules
        .units
        .defs()
        .iter()
        .filter(|d| d.kind == UnitKind::Normal && d.realm.is_none())
        .map(|d| UnitId::new(d.num))
        .collect()
}

/// A square beside the wizard's first city where `unit` can stand, and the unit made there.
fn beside_home(w: &mut Table, p: PlayerId, unit: UnitId) -> Option<(Position, hecs::Entity)> {
    let home = w.economy().cities_of(p)[0].1;
    let empty: Vec<Position> = around(w, home)
        .into_iter()
        .filter(|&q| q != home && w.units().units_at(q).is_empty())
        .collect();
    empty
        .into_iter()
        .find_map(|q| create(w, p, q, unit).map(|u| (q, u)))
}

#[test]
fn chaos_channels_leaves_a_lasting_mutation_the_content_describes_and_works_once() {
    for (name, mut w, p) in casters() {
        let home = w.economy().cities_of(p)[0].1;
        // `abilities.mutation`: what each mutation gives.
        let m = w.content().rules.config.abilities.mutation.clone();
        let mut seen = Vec::new();
        for unit in normals(&w) {
            let Some(u) = create(&mut w, p, home, unit) else {
                continue;
            };
            let defense = w.units().unit_stat(u, Stat::Defense);
            // Spell 93, chaos_channels.
            let events = cast_at(&mut w, p, 93, Target::Unit(u));
            assert_eq!(refusal(&events), None, "{name}: unit {unit:?}: {events:?}");
            let mutation = events
                .iter()
                .find_map(|e| match e {
                    Event::UnitMutated { unit: x, mutation } if *x == u => Some(*mutation),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{name}: unit {unit:?}: {events:?}"));
            assert!(w.units().unit_is_mutated(u), "{name}");
            assert_eq!(
                w.units().unit_realm(u),
                Some(Realm::Chaos),
                "{name}: not of chaos"
            );
            match mutation {
                Mutation::Armor => assert_eq!(
                    w.units().unit_stat(u, Stat::Defense),
                    defense + m.armor_defense,
                    "{name}: unit {unit:?}"
                ),
                Mutation::Wings => {
                    assert!(
                        w.units().unit_has_ability(u, Ability::new(m.wings_ability)),
                        "{name}"
                    );
                    assert!(
                        w.units().unit_max_moves(u) >= m.wings_moves,
                        "{name}: unit {unit:?} has wings and fewer moves"
                    );
                }
                Mutation::Breath => {
                    assert!(
                        w.units()
                            .unit_has_ability(u, Ability::new(m.breath_ability)),
                        "{name}"
                    );
                    assert_eq!(
                        w.units().unit_stat(u, Stat::Ranged),
                        m.breath_strength,
                        "{name}: unit {unit:?}"
                    );
                }
            }
            if !seen.contains(&mutation) {
                seen.push(mutation);
            }
            let events = cast_at(&mut w, p, 93, Target::Unit(u));
            assert_eq!(
                refusal(&events),
                Some(Rejection::Magic(MagicError::Target(
                    TargetError::AlreadyMutated
                ))),
                "{name}: unit {unit:?}"
            );
            w.cheat_remove_unit(u);
            if seen.len() == 3 {
                break;
            }
        }
        assert!(!seen.is_empty(), "{name}: nothing was mutated");

        // The changes are kept by a save and a turn.
        let Some(u) = normals(&w)
            .into_iter()
            .find_map(|unit| create(&mut w, p, home, unit))
        else {
            panic!("{name}: no unit made");
        };
        cast_at(&mut w, p, 93, Target::Unit(u));
        let saved = text(&w);
        let back = Snapshot::from_text(&saved)
            .expect("reads")
            .restore(content())
            .expect("restores");
        assert_eq!(text(&back), saved, "{name}");
        w.end_player_turn(p);
        w.start_player_turn(p, 2);
        assert!(
            w.units().unit_is_mutated(u),
            "{name}: the mutation wore off"
        );
    }
}

#[test]
fn natures_cures_heals_every_unit_on_the_square_but_the_creatures_of_death() {
    for (name, mut w, p) in casters() {
        let units = normals(&w);
        let Some((q, first)) = units.iter().find_map(|&u| beside_home(&mut w, p, u)) else {
            panic!("{name}: no square beside the city");
        };
        let mut stack = vec![first];
        stack.extend(
            units
                .iter()
                .skip(1)
                .take(2)
                .filter_map(|&u| create(&mut w, p, q, u)),
        );
        // A creature of death, which the cure leaves alone.
        let dead: Vec<UnitId> = w
            .content()
            .rules
            .units
            .defs()
            .iter()
            .filter(|d| d.realm == Some(Realm::Death))
            .map(|d| UnitId::new(d.num))
            .collect();
        let ghoul = dead
            .iter()
            .find_map(|&u| create(&mut w, p, q, u))
            .unwrap_or_else(|| panic!("{name}: no creature of death joins the stack"));
        for &u in stack.iter().chain([&ghoul]) {
            w.scenario_set_hurt(u, 1);
        }
        // Spell 19, natures_cures, aimed at one unit of the stack.
        let events = cast_at(&mut w, p, 19, Target::Unit(first));
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        for &u in &stack {
            let (left, most) = w.units().unit_hits(u);
            assert_eq!(left, most, "{name}: {u:?} not healed");
        }
        let (left, most) = w.units().unit_hits(ghoul);
        assert_eq!(left + 1, most, "{name}: the creature of death was healed");
    }
}

#[test]
fn plane_shift_takes_the_whole_stack_across_unless_an_enemy_holds_the_other_side() {
    for (name, mut w, p) in casters() {
        let other = w.wizards()[1];
        let units = normals(&w);
        // A stack on land whose square on the other plane it can stand on.
        let found = units.iter().find_map(|&unit| {
            let (q, u) = beside_home(&mut w, p, unit)?;
            if w.plane_shift_destination(u).is_ok() {
                Some((q, u, unit))
            } else {
                w.cheat_remove_unit(u);
                None
            }
        });
        let (q, u, kind) = found.unwrap_or_else(|| panic!("{name}: no stack can shift"));
        let mate = create(&mut w, p, q, kind).expect("a second unit");
        let across = Position {
            plane: match q.plane {
                Plane::Arcanus => Plane::Myrror,
                Plane::Myrror => Plane::Arcanus,
            },
            ..q
        };
        // An enemy on the other side.
        let foe = create(&mut w, other, across, kind).expect("an enemy across");
        // Spell 132, plane_shift.
        let events = cast_at(&mut w, p, 132, Target::Unit(u));
        assert_eq!(
            refusal(&events),
            Some(Rejection::Magic(MagicError::Target(
                TargetError::EnemyOnOtherPlane
            ))),
            "{name}: {events:?}"
        );
        assert_eq!(w.units().unit_position(u), Some(q), "{name}");
        w.cheat_remove_unit(foe);
        let events = cast_at(&mut w, p, 132, Target::Unit(u));
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        for x in [u, mate] {
            assert_eq!(
                w.units().unit_position(x),
                Some(across),
                "{name}: {x:?} stayed"
            );
        }
    }
}

#[test]
fn black_wind_strikes_only_the_square_and_takes_whole_figures() {
    for (name, mut w, p) in casters() {
        let other = w.wizards()[1];
        w.make_contact(p, other);
        let units = normals(&w);
        let Some((q, first)) = units.iter().find_map(|&u| beside_home(&mut w, other, u)) else {
            panic!("{name}: no square beside the city");
        };
        let mut struck = vec![first];
        struck.extend(
            units
                .iter()
                .skip(1)
                .take(3)
                .filter_map(|&u| create(&mut w, other, q, u)),
        );
        let elsewhere: Vec<hecs::Entity> = w
            .units()
            .player_units(other)
            .into_iter()
            .filter(|u| !struck.contains(u))
            .collect();
        let hits = |w: &World, u| w.units().unit_hits(u).0;
        let before: Vec<u32> = struck.iter().map(|&u| hits(&w, u)).collect();
        let kept: Vec<u32> = elsewhere.iter().map(|&u| hits(&w, u)).collect();
        // Spell 187, black_wind.
        let events = cast_at(&mut w, p, 187, Target::Tile(q));
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        for (&u, &was) in struck.iter().zip(&before) {
            if w.units().unit_def(u).is_none() {
                continue;
            }
            let per_figure = w.units().unit_stat(u, Stat::MaxHp) as u32;
            assert_eq!(
                (was - hits(&w, u)) % per_figure,
                0,
                "{name}: {u:?} lost part of a figure"
            );
        }
        let after: Vec<u32> = elsewhere.iter().map(|&u| hits(&w, u)).collect();
        assert_eq!(after, kept, "{name}: a unit elsewhere was struck");
    }
}

// ---- Stasis ---------------------------------------------------------------------------------------

/// The chance a unit with `resistance` breaks free of Stasis at a turn change.
fn freeing_chance(w: &World, resistance: i32) -> f32 {
    let battle = &w.content().rules.battle;
    1.0 - battle.resistance_failure_chance(resistance, battle.freeing_modifier)
}

#[test]
fn stasis_holds_the_enemy_units_of_a_square_a_turn_and_then_frees_each_as_its_resistance_says() {
    let (name, mut w, p) = casters().remove(0);
    let other = w.wizards()[1];
    // Spell 68, stasis.
    let stasis = 68;
    // Of the units that can be held, the one whose chance to break free is nearest an even one.
    let mut best: Option<(f32, Position, hecs::Entity)> = None;
    let units: Vec<UnitId> = w
        .content()
        .rules
        .units
        .defs()
        .iter()
        .filter(|d| d.kind != UnitKind::Hero)
        .map(|d| UnitId::new(d.num))
        .collect();
    for unit in units {
        let Some((at, u)) = beside_home(&mut w, other, unit) else {
            continue;
        };
        let chance = freeing_chance(
            &w,
            w.units().unit_resistance_against(u, Some(Realm::Sorcery)),
        );
        if chance > 0.0 && chance < 1.0 {
            let off = (chance - 0.5).abs();
            if best.is_none_or(|(b, ..)| off < (b - 0.5).abs()) {
                best = Some((chance, at, u));
            }
        }
    }
    let (chance, at, unit) = best.expect("a unit that can break free");
    let rounds = 300;
    let (mut rolls, mut freed) = (0, 0);
    for _ in 0..rounds {
        let events = cast_at(&mut w, p, stasis, Target::Tile(at));
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        assert!(w.unit_in_stasis(unit), "{name}: not held");
        // The turn after the cast holds it whatever it rolls, with no moves.
        let events = w.start_player_turn(other, 1);
        assert!(w.unit_in_stasis(unit), "{name}: freed at once: {events:?}");
        assert_eq!(w.units().unit_moves_left(unit), HalfInt::ZERO, "{name}");
        let refused = w.apply(Command::MoveStack {
            units: vec![unit],
            to: w.economy().cities_of(other)[0].1,
        });
        assert!(refusal(&refused).is_some(), "{name}: a held unit moved");
        // Then it rolls each turn; once free it moves in that same turn.
        loop {
            rolls += 1;
            let events = w.start_player_turn(other, 1);
            if !w.unit_in_stasis(unit) {
                freed += 1;
                assert!(
                    events
                        .iter()
                        .any(|e| matches!(e, Event::StasisEnded { unit: u } if *u == unit)),
                    "{name}: {events:?}"
                );
                assert_eq!(
                    w.units().unit_moves_left(unit),
                    w.units().unit_max_moves(unit),
                    "{name}"
                );
                break;
            }
            assert_eq!(w.units().unit_moves_left(unit), HalfInt::ZERO, "{name}");
        }
    }
    let rate = freed as f32 / rolls as f32;
    // Within a margin a fair draw leaves only once in many thousand runs.
    let margin = 4.0 * (chance * (1.0 - chance) / rolls as f32).sqrt();
    assert!(
        (rate - chance).abs() < margin,
        "{name}: freed {rate} of the turns, chance {chance}"
    );
}

#[test]
fn stasis_passes_over_a_unit_with_magic_immunity_and_holds_the_others_on_its_square() {
    let (name, mut w, p) = casters().remove(0);
    let other = w.wizards()[1];
    let kinds = |immune: bool| -> Vec<UnitId> {
        w.content()
            .rules
            .units
            .defs()
            .iter()
            .filter(|d| {
                d.kind != UnitKind::Hero
                    && d.abilities.contains(&Ability::new(40 /* magic_immunity */)) == immune
            })
            .map(|d| UnitId::new(d.num))
            .collect()
    };
    let (immune, plain) = (kinds(true), kinds(false));
    assert!(!immune.is_empty(), "{name}: no unit has magic immunity");
    let (at, held) = plain
        .iter()
        .find_map(|&k| beside_home(&mut w, other, k))
        .expect("a plain unit beside the city");
    let spared = immune
        .iter()
        .find_map(|&k| create(&mut w, other, at, k))
        .expect("an immune unit on the same square");
    // Spell 68, stasis.
    let events = cast_at(&mut w, p, 68, Target::Tile(at));
    assert_eq!(refusal(&events), None, "{name}: {events:?}");
    assert!(w.unit_in_stasis(held), "{name}: the plain unit is not held");
    assert!(
        !w.unit_in_stasis(spared),
        "{name}: magic immunity did not protect"
    );
}
