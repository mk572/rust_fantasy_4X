//! Class 9: global enchantments.

use crate::support::{around, worlds};
use f4x_core::city::production::ProductionItem;
use f4x_core::map::Position;
use f4x_core::player::PlayerId;
use f4x_core::rules::exec::Target;
use f4x_core::rules::{MovementType, Realm, SpellId, Stat, UnitId, UnitKind};
use f4x_core::spell::target_error::TargetError;
use f4x_core::wizard::magic::MagicError;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event, Rejection, World};
use f4x_def::half_int::HalfInt;

fn rivals() -> Vec<(String, Table, PlayerId, PlayerId)> {
    worlds()
        .into_iter()
        .map(|(name, mut w)| {
            let (p, other) = (w.wizards()[0], w.wizards()[1]);
            let t = w.treasury_mut(p).expect("a treasury");
            t.mana = HalfInt::from_int(100_000);
            t.gold = HalfInt::from_int(100_000);
            (name, w, p, other)
        })
        .collect()
}

fn refusal(events: &[Event]) -> Option<Rejection> {
    events.iter().find_map(|e| match e {
        Event::Rejected(r) => Some(*r),
        _ => None,
    })
}

fn place(w: &mut Table, owner: PlayerId, unit: UnitId) -> Option<hecs::Entity> {
    let at = w.economy().cities_of(owner).first()?.1;
    let mut squares = vec![at];
    squares.extend(around(w, at));
    squares.into_iter().find_map(|pos: Position| {
        w.apply(Command::CreateUnit { owner, pos, unit })
            .iter()
            .find_map(|e| match e {
                Event::UnitCreated { unit, .. } => Some(*unit),
                _ => None,
            })
    })
}

fn units_where(w: &World, keep: impl Fn(&f4x_def::rules::UnitDef) -> bool) -> Vec<UnitId> {
    w.content()
        .rules
        .units
        .defs()
        .iter()
        .filter(|d| keep(d))
        .map(|d| UnitId::new(d.num))
        .collect()
}

fn soldiers(w: &mut Table, owners: &[PlayerId]) -> Vec<hecs::Entity> {
    let normals = units_where(w, |d| d.kind == UnitKind::Normal && d.realm.is_none());
    owners
        .iter()
        .map(|&o| {
            normals
                .iter()
                .find_map(|&u| place(w, o, u))
                .expect("a normal unit placed")
        })
        .collect()
}

#[test]
fn herb_mastery_heals_its_keepers_units_each_round_but_not_the_creatures_of_death() {
    for (name, mut w, p, other) in rivals() {
        let mine = soldiers(&mut w, &[p, other]);
        let death = units_where(&w, |d| d.realm == Some(Realm::Death));
        let ghoul = death
            .iter()
            .find_map(|&u| place(&mut w, p, u))
            .expect("a creature of death");
        for &u in mine.iter().chain([&ghoul]) {
            w.scenario_set_hurt(u, 1);
        }
        w.scenario_add_global(p, SpellId::new(37 /* herb_mastery */));
        w.end_round();
        let healed = |w: &World, u| {
            let (left, most) = w.units().unit_hits(u);
            left == most
        };
        assert!(
            healed(&w, mine[0]),
            "{name}: the keeper's unit was not healed"
        );
        assert!(!healed(&w, mine[1]), "{name}: the rival's unit was healed");
        assert!(
            !healed(&w, ghoul),
            "{name}: the creature of death was healed"
        );
    }
}

#[test]
fn wind_mastery_speeds_its_keepers_ships_and_fliers_and_slows_the_others() {
    for (name, mut w, p, other) in rivals() {
        let fliers = units_where(&w, |d| d.movement == MovementType::Flying);
        let walkers = units_where(&w, |d| d.movement == MovementType::Walking);
        let mut placed = Vec::new();
        for owner in [p, other] {
            let flier = fliers
                .iter()
                .find_map(|&u| place(&mut w, owner, u))
                .expect("a flier");
            let walker = walkers
                .iter()
                .find_map(|&u| place(&mut w, owner, u))
                .expect("a walker");
            placed.push((flier, walker));
        }
        let moves = |w: &World, u| w.units().unit_max_moves(u);
        let before: Vec<(HalfInt, HalfInt)> = placed
            .iter()
            .map(|&(f, s)| (moves(&w, f), moves(&w, s)))
            .collect();
        w.scenario_add_global(p, SpellId::new(56 /* wind_mastery */));
        let e = w.content().rules.config.spell_effects.clone();
        for (i, percent) in [e.wind_mastery_own_percent, e.wind_mastery_other_percent]
            .into_iter()
            .enumerate()
        {
            let (flier, walker) = placed[i];
            assert_eq!(
                moves(&w, flier),
                before[i].0.percent(percent),
                "{name}: flier {i}"
            );
            assert_eq!(
                moves(&w, walker),
                before[i].1,
                "{name}: a walker {i} changed"
            );
        }
    }
}

#[test]
fn doom_mastery_mutates_the_normal_units_its_keeper_trains() {
    for (name, mut w, p, _) in rivals() {
        let (city, at) = w.economy().cities_of(p)[0];
        w.scenario_add_global(p, SpellId::new(116 /* doom_mastery */));
        let normals = units_where(&w, |d| d.kind == UnitKind::Normal && d.realm.is_none());
        let item = normals
            .iter()
            .map(|&u| ProductionItem::Unit(u))
            .find(|&item| refusal(&w.apply(Command::SetProduction { city, item })).is_none())
            .expect("a normal unit the city trains");
        let events = w.apply(Command::BuyProduction { city });
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        let before = w.units().units_at(at);
        w.end_player_turn(p);
        let trained: Vec<hecs::Entity> = w
            .units()
            .units_at(at)
            .into_iter()
            .filter(|u| !before.contains(u))
            .collect();
        assert_eq!(trained.len(), 1, "{name}: {item:?} not trained");
        assert!(
            w.units().unit_is_mutated(trained[0]),
            "{name}: trained unmutated"
        );
    }
}

#[test]
fn just_cause_adds_its_fame_to_its_keeper_alone() {
    for (name, mut w, p, other) in rivals() {
        let (mine, theirs) = (w.fame(p), w.fame(other));
        w.scenario_add_global(p, SpellId::new(126 /* just_cause */));
        let more = w.content().rules.config.renown.just_cause_fame;
        assert_eq!(w.fame(p), mine + more, "{name}");
        assert_eq!(w.fame(other), theirs, "{name}");
    }
}

#[test]
fn planar_seal_of_anyone_keeps_every_stack_on_its_plane() {
    for (name, mut w, p, other) in rivals() {
        let normals = units_where(&w, |d| d.kind == UnitKind::Normal && d.realm.is_none());
        let home = w.economy().cities_of(p)[0].1;
        let empty: Vec<Position> = around(&w, home)
            .into_iter()
            .filter(|&q| q != home && w.units().units_at(q).is_empty())
            .collect();
        let unit = normals
            .iter()
            .flat_map(|&u| empty.iter().map(move |&q| (u, q)))
            .find_map(|(u, q)| {
                let x = w
                    .apply(Command::CreateUnit {
                        owner: p,
                        pos: q,
                        unit: u,
                    })
                    .iter()
                    .find_map(|e| match e {
                        Event::UnitCreated { unit, .. } => Some(*unit),
                        _ => None,
                    })?;
                if w.plane_shift_destination(x).is_ok() {
                    Some(x)
                } else {
                    w.cheat_remove_unit(x);
                    None
                }
            })
            .expect("a unit that could shift");
        w.scenario_add_global(other, SpellId::new(134 /* planar_seal */));
        let from = w.units().unit_position(unit);
        let spell = SpellId::new(131 /* plane_shift */);
        w.cheat_learn_spell(p, spell);
        w.scenario_casting_with(p, spell, 0, 0);
        let events = w.apply(Command::ResolveCast {
            player: p,
            target: Target::Unit(unit),
        });
        assert_eq!(
            refusal(&events),
            Some(Rejection::Magic(MagicError::Target(
                TargetError::PlanarSeal
            ))),
            "{name}: {events:?}"
        );
        assert_eq!(w.units().unit_position(unit), from, "{name}");
    }
}

#[test]
fn holy_arms_gives_its_keepers_living_normal_units_magical_weapons() {
    for (name, mut w, p, other) in rivals() {
        let plain: Vec<UnitId> =
            units_where(&w, |d| d.kind == UnitKind::Normal && d.realm.is_none());
        let unit = plain
            .iter()
            .find_map(|&u| {
                let x = place(&mut w, p, u)?;
                (!w.units().unit_has_magical_weapon(x)).then_some(x)
            })
            .expect("a normal unit without magical weapons");
        let theirs = plain
            .iter()
            .find_map(|&u| {
                let x = place(&mut w, other, u)?;
                (!w.units().unit_has_magical_weapon(x)).then_some(x)
            })
            .expect("a rival's unit without magical weapons");
        w.scenario_add_global(p, SpellId::new(153 /* holy_arms */));
        assert!(
            w.units().unit_has_magical_weapon(unit),
            "{name}: the keeper's unit"
        );
        assert!(
            !w.units().unit_has_magical_weapon(theirs),
            "{name}: the rival's unit"
        );
    }
}

#[test]
fn charm_of_life_adds_its_share_of_hit_points_to_its_keepers_units() {
    for (name, mut w, p, other) in rivals() {
        let units = soldiers(&mut w, &[p, other]);
        let hits = |w: &World, u| w.units().unit_stat(u, Stat::MaxHp);
        let before: Vec<i32> = units.iter().map(|&u| hits(&w, u)).collect();
        w.scenario_add_global(p, SpellId::new(159 /* charm_of_life */));
        let percent = w.content().rules.config.spell_effects.charm_of_life_percent;
        assert_eq!(
            hits(&w, units[0]),
            f4x_def::rules::global_effect::charm_of_life_hits(before[0], percent),
            "{name}: the keeper's unit"
        );
        assert!(hits(&w, units[0]) > before[0], "{name}: no hit point added");
        assert_eq!(hits(&w, units[1]), before[1], "{name}: the rival's unit");
    }
}

#[test]
fn detect_magic_shows_its_keeper_what_the_others_cast_and_nobody_else() {
    for (name, mut w, p, other) in rivals() {
        let spell = SpellId::new(79 /* time_stop */);
        w.cheat_learn_spell(other, spell);
        w.scenario_casting(other, spell, 1);
        assert!(
            w.detect_magic_view(p).is_empty(),
            "{name}: seen without the spell"
        );
        w.scenario_add_global(p, SpellId::new(205 /* detect_magic */));
        assert!(w.detect_magic_view(p).contains(&(other, spell)), "{name}");
        assert!(
            w.detect_magic_view(other).is_empty(),
            "{name}: the rival sees too"
        );
    }
}

#[test]
fn a_suppressing_spell_stops_the_others_spells_of_the_realms_it_guards() {
    use f4x_def::rules::{CastContext, Duration, SpellTarget};
    let (name, base, p, other) = rivals().remove(0);
    let (city, _) = base.economy().cities_of(p)[0];
    let mut by_realm: Vec<(Realm, SpellId)> = Vec::new();
    for d in base.content().rules.spells.defs() {
        if d.target == SpellTarget::OwnCity
            && d.duration == Duration::Permanent
            && d.contexts.contains(&CastContext::Overland)
            && !f4x_core::spell::city::CityEffect::SpellWard.is_in(d)
            && !by_realm.iter().any(|&(r, _)| r == d.realm)
        {
            by_realm.push((d.realm, SpellId::new(d.num)));
        }
    }
    assert!(by_realm.len() >= 3, "{name}: city spells of {by_realm:?}");
    let guards: Vec<(SpellId, Vec<Realm>)> = base
        .content()
        .rules
        .spells
        .iter()
        .filter(|(_, d)| !d.suppresses.is_empty())
        .map(|(id, d)| (id, d.suppresses.clone()))
        .collect();
    assert!(!guards.is_empty(), "{name}: no spell suppresses others");
    let tries = 60;
    for (guard, covers) in guards {
        let mut w = rivals().remove(0).1;
        w.scenario_add_global(other, guard);
        w.scenario_add_global(p, guard);
        let mut covered = 0;
        for &(realm, spell) in &by_realm {
            let mut stopped = 0;
            for _ in 0..tries {
                w.cheat_learn_spell(p, spell);
                w.scenario_casting_with(p, spell, 0, 0);
                let events = w.apply(Command::ResolveCast {
                    player: p,
                    target: Target::City(city),
                });
                assert_eq!(
                    refusal(&events),
                    None,
                    "{name}: spell {spell:?}: {events:?}"
                );
                let suppressed = events.iter().find_map(|e| match e {
                    Event::SpellSuppressed { by, counter, .. } => Some((*by, *counter)),
                    _ => None,
                });
                match suppressed {
                    Some(who) => {
                        assert_eq!(who, (other, guard), "{name}: stopped by");
                        stopped += 1;
                    }
                    None => {
                        w.apply(Command::TurnOffCitySpell {
                            player: p,
                            city,
                            spell,
                        });
                    }
                }
            }
            if covers.contains(&realm) {
                assert!(
                    stopped > 0,
                    "{name}: {guard:?} let {tries} casts of {realm:?} through"
                );
                covered += 1;
            } else {
                assert_eq!(stopped, 0, "{name}: {guard:?} stopped a spell of {realm:?}");
            }
        }
        assert!(
            covered > 0,
            "{name}: {guard} guards no realm of the city spells"
        );
        let (theirs, _) = w.economy().cities_of(other)[0];
        w.treasury_mut(other).expect("a treasury").mana = HalfInt::from_int(100_000);
        w.apply(Command::TurnOffSpell {
            player: p,
            spell: guard,
        });
        for &(_, spell) in &by_realm {
            for _ in 0..tries / 4 {
                w.cheat_learn_spell(other, spell);
                w.scenario_casting_with(other, spell, 0, 0);
                let events = w.apply(Command::ResolveCast {
                    player: other,
                    target: Target::City(theirs),
                });
                assert!(
                    !events
                        .iter()
                        .any(|e| matches!(e, Event::SpellSuppressed { .. })),
                    "{name}: {guard:?} stopped its own keeper's spell"
                );
                w.apply(Command::TurnOffCitySpell {
                    player: other,
                    city: theirs,
                    spell,
                });
            }
        }
    }
}

#[test]
fn a_global_effect_is_held_only_while_a_wizard_keeps_its_spell_going() {
    use f4x_core::spell::global_enchantment::GlobalEffect;
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let effects: Vec<(GlobalEffect, SpellId)> = GlobalEffect::NAMES
            .iter()
            .filter_map(|n| GlobalEffect::named(n))
            .filter_map(|e| e.spell_in(&w.content().rules).map(|s| (e, s)))
            .collect();
        for &(effect, _) in &effects {
            assert!(
                !w.any_global_effect(effect),
                "{name}: {effect:?} at the start"
            );
        }
        let Some(&(_, spell)) = effects.first() else {
            continue;
        };
        w.scenario_add_global(p, spell);
        tried += 1;
        for &(effect, _) in &effects {
            let carried = effect.is_in(w.content().rules.spells.get(spell));
            assert_eq!(w.any_global_effect(effect), carried, "{name}: {effect:?}");
        }
    }
    assert!(tried > 0, "no global effect in the content");
}

#[test]
fn just_cause_calms_every_city_of_its_keeper_by_one_rebel_and_no_other() {
    let mut calmed = 0;
    for (name, mut w, p, other) in rivals() {
        let top = (w.content().rules.config.tax_unrest_percent.len() - 1) as u8;
        for who in [p, other] {
            w.apply(Command::SetTaxRate {
                player: who,
                rate: top,
            });
        }
        let rebels = |w: &Table, who: PlayerId| -> Vec<u32> {
            w.economy()
                .cities_of(who)
                .into_iter()
                .map(|(c, _)| w.economy().city_economy(c).expect("a city").rebels)
                .collect()
        };
        let (mine, theirs) = (rebels(&w, p), rebels(&w, other));
        w.scenario_add_global(p, SpellId::new(126 /* just_cause */));
        let want: Vec<u32> = mine.iter().map(|r| r.saturating_sub(1)).collect();
        assert_eq!(rebels(&w, p), want, "{name}");
        assert_eq!(rebels(&w, other), theirs, "{name}");
        calmed += mine.iter().filter(|&&r| r > 0).count();
    }
    assert!(calmed > 0, "no city had a rebel to calm");
}
