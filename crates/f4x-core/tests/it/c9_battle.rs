//! Class 9, the battle: how one starts, who may be in it, how it ends and what the end changes.
//!
//! The battles here are begun on the fresh worlds: a unit of the first wizard and a unit of the second
//! on neighbouring squares. The game has no battle AI (it belongs to `f4x-ai`), so
//! what plays a side is the test.

use crate::support::{around, state, worlds};
use f4x_battle::battle::{BattleCommand, BattleError, BattleEvent, Side};
use f4x_battle::battlemagic::caster::SpellAim;
use f4x_battle::battlemagic::error::SpellError;
use f4x_core::battle::world::BattleStartError;
use f4x_core::diplomacy::{DiplomacyCommand as D, Treaty};
use f4x_core::map::terrain::TerrainClass;
use f4x_core::player::PlayerId;
use f4x_core::unit::ledger::Departure;
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event, Rejection, World};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::{CastContext, Stat};

/// A world with two stacks face to face: one unit of `a` and one unit of `b` on neighbouring squares.
struct Faceoff {
    name: String,
    w: Table,
    a: PlayerId,
    b: PlayerId,
    attacker: hecs::Entity,
    defender: hecs::Entity,
}

fn faceoffs() -> Vec<Faceoff> {
    let mut out = Vec::new();
    for (name, mut w) in worlds() {
        let ids = w.wizards();
        let (a, b) = (ids[0], ids[1]);
        let Some(attacker) = w.units().all_units().into_iter().find(|&u| {
            w.units().unit_owner(u) == Some(a)
                && w.units().unit_def(u).is_some_and(|d| {
                    d.stats
                        .get(&Stat::Melee)
                        .is_some_and(|m| *m > HalfInt::ZERO)
                })
        }) else {
            continue;
        };
        let at = w.units().unit_position(attacker).expect("a position");
        let kind = w.units().unit_kind_id(attacker).expect("a kind");
        let Some(to) = around(&w, at).into_iter().find(|&to| {
            w.units().units_at(to).is_empty()
                && w.economy().city_at(to).is_none()
                && w.economy().terrain_class_at(to) == Some(TerrainClass::Grassland)
                && w.apply(Command::CreateUnit {
                    owner: b,
                    pos: to,
                    unit: kind,
                })
                .iter()
                .all(|e| !matches!(e, Event::Rejected(_)))
        }) else {
            continue;
        };
        let defender = w.units().units_at(to)[0];
        out.push(Faceoff {
            name,
            w,
            a,
            b,
            attacker,
            defender,
        });
    }
    assert!(!out.is_empty(), "no world had room for a battle");
    out
}

fn start(f: &mut Faceoff) -> Vec<Event> {
    f.w.apply(Command::BeginBattle {
        attackers: vec![f.attacker],
        defenders: vec![f.defender],
    })
}

fn refusal(events: &[Event]) -> Option<BattleStartError> {
    events.iter().find_map(|e| match e {
        Event::Rejected(Rejection::BattleStart(why)) => Some(*why),
        _ => None,
    })
}

fn battle_error(events: &[Event]) -> Option<BattleError> {
    events.iter().find_map(|e| match e {
        Event::Rejected(Rejection::Battle(why)) => Some(*why),
        _ => None,
    })
}

#[test]
fn a_battle_starts_with_both_sides_and_the_site_of_the_defenders() {
    for mut f in faceoffs() {
        let site = f.w.units().unit_position(f.defender).expect("a position");
        let events = start(&mut f);
        assert_eq!(refusal(&events), None, "{}: {events:?}", f.name);
        assert!(
            events.iter().any(
                |e| matches!(e, Event::BattleStarted { attacker, defender, site: s }
                if *attacker == f.a && *defender == f.b && *s == site)
            ),
            "{}: the start is told: {events:?}",
            f.name
        );
        assert!(f.w.in_battle(), "{}", f.name);
        let battle = f.w.battle().expect("a battle");
        assert_eq!(
            (battle.attacker, battle.defender, battle.site),
            (f.a, f.b, Some(site)),
            "{}",
            f.name
        );
        assert_eq!(battle.active, Side::Attacker, "{}: who begins", f.name);
        assert_eq!(battle.winner, None, "{}", f.name);
        for side in [Side::Attacker, Side::Defender] {
            assert!(
                battle.units.iter().any(|u| u.side == side),
                "{}: {side:?} has no unit",
                f.name
            );
        }
    }
}

#[test]
fn a_battle_is_refused_for_bad_sides_a_battle_in_progress_and_a_treaty() {
    for mut f in faceoffs() {
        let name = f.name.clone();
        for (attackers, defenders) in [
            (vec![], vec![f.defender]),
            (vec![f.attacker], vec![]),
            (vec![f.attacker], vec![f.attacker]),
            (vec![f.attacker, f.defender], vec![f.defender]),
        ] {
            let before = state(&f.w);
            let events = f.w.apply(Command::BeginBattle {
                attackers,
                defenders,
            });
            assert_eq!(
                refusal(&events),
                Some(BattleStartError::BadSides),
                "{name}: {events:?}"
            );
            assert_eq!(
                state(&f.w),
                before,
                "{name}: a refused battle changed the game"
            );
        }
        for treaty in [Treaty::Pact, Treaty::Alliance] {
            f.w.make_contact(f.a, f.b);
            f.w.start_treaty(f.a, f.b, treaty);
            let before = state(&f.w);
            let events = start(&mut f);
            assert_eq!(
                refusal(&events),
                Some(BattleStartError::Treaty),
                "{name}: {treaty:?}: {events:?}"
            );
            assert_eq!(
                state(&f.w),
                before,
                "{name}: a refused battle changed the game"
            );
        }
        f.w.apply(Command::Diplomacy(D::BreakTreaty {
            player: f.a,
            with: f.b,
        }));
        assert_eq!(refusal(&start(&mut f)), None, "{name}: after the break");
        let again = start(&mut f);
        assert_eq!(
            refusal(&again),
            Some(BattleStartError::InProgress),
            "{name}: {again:?}"
        );
    }
}

#[test]
fn an_auto_resolved_attack_must_come_from_a_neighbouring_square() {
    for mut f in faceoffs() {
        let at = f.w.units().unit_position(f.attacker).expect("a position");
        // A unit of the defender's wizard two squares or more away from the attacker.
        let kind = f.w.units().unit_kind_id(f.attacker).expect("a kind");
        let far = around(&f.w, at)
            .into_iter()
            .flat_map(|n| around(&f.w, n))
            .find(|&q| {
                f.w.map()
                    .expect("a map")
                    .plane(q.plane)
                    .chebyshev((q.x, q.y), (at.x, at.y))
                    > 1
                    && f.w.units().units_at(q).is_empty()
                    && f.w.economy().city_at(q).is_none()
            });
        let Some(far) = far else { continue };
        let made = f.w.apply(Command::CreateUnit {
            owner: f.b,
            pos: far,
            unit: kind,
        });
        if made.iter().any(|e| matches!(e, Event::Rejected(_))) {
            continue;
        }
        let distant = f.w.units().units_at(far)[0];
        let before = state(&f.w);
        let events = f.w.apply(Command::AutoResolve {
            attackers: vec![f.attacker],
            defenders: vec![distant],
            mana_budget: None,
        });
        assert_eq!(
            refusal(&events),
            Some(BattleStartError::NotAdjacent),
            "{}: {events:?}",
            f.name
        );
        assert_eq!(state(&f.w), before, "{}", f.name);
    }
}

#[test]
fn a_battle_command_without_a_battle_is_over() {
    for mut f in faceoffs() {
        let before = state(&f.w);
        let events = f.w.apply(Command::Battle(BattleCommand::EndTurn));
        assert_eq!(battle_error(&events), Some(BattleError::Over), "{}", f.name);
        assert_eq!(state(&f.w), before, "{}", f.name);
    }
}

#[test]
fn fleeing_gives_the_battle_to_the_other_side_and_closes_it() {
    for mut f in faceoffs() {
        start(&mut f);
        let events = f.w.apply(Command::Battle(BattleCommand::Flee));
        assert_eq!(battle_error(&events), None, "{}: {events:?}", f.name);
        assert!(!f.w.in_battle(), "{}: the battle stayed open", f.name);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::BattleEnded { winner, loser }
                if *winner == f.b && *loser == f.a)),
            "{}: the defender wins: {events:?}",
            f.name
        );
        // The fleeing wizard's army is gone from the square or has moved: no unit of both
        // wizards is left on one square.
        for u in f.w.units().all_units() {
            let at = f.w.units().unit_position(u);
            let owners: Vec<_> =
                f.w.units()
                    .units_at(at.expect("a position"))
                    .into_iter()
                    .filter_map(|v| f.w.units().unit_owner(v))
                    .collect();
            assert!(
                owners.windows(2).all(|p| p[0] == p[1]),
                "{}: two wizards share a square after the battle",
                f.name
            );
        }
        // A new battle can be begun at once, if both sides still have a unit.
        assert!(!f.w.in_battle());
    }
}

#[test]
fn a_battle_played_to_the_end_tells_one_end_and_leaves_no_battle_open() {
    for mut f in faceoffs() {
        start(&mut f);
        let mut ended = Vec::new();
        for _ in 0..5_000 {
            if !f.w.in_battle() {
                break;
            }
            // The side to play attacks the nearest enemy, or ends its turn.
            let battle = f.w.battle().expect("a battle");
            let me = battle.active;
            let mine: Vec<usize> = (0..battle.units.len())
                .filter(|&i| battle.units[i].side == me && battle.units[i].is_active())
                .collect();
            let foes: Vec<usize> = (0..battle.units.len())
                .filter(|&i| battle.units[i].side != me && battle.units[i].is_active())
                .collect();
            let mut did = false;
            'units: for &u in &mine {
                for &t in &foes {
                    let ev = f.w.apply(Command::Battle(BattleCommand::Attack {
                        unit: u,
                        target: t,
                    }));
                    if battle_error(&ev).is_none() {
                        ended.extend(ev);
                        did = true;
                        break 'units;
                    }
                }
            }
            if !did {
                ended.extend(f.w.apply(Command::Battle(BattleCommand::EndTurn)));
            }
        }
        // Whatever stalls ends by fleeing, as `auto_resolve` does.
        if f.w.in_battle() {
            ended.extend(f.w.apply(Command::Battle(BattleCommand::Flee)));
        }
        assert!(!f.w.in_battle(), "{}", f.name);
        assert_eq!(
            ended
                .iter()
                .filter(|e| matches!(e, Event::BattleEnded { .. }))
                .count(),
            1,
            "{}: one end is told",
            f.name
        );
    }
}

#[test]
fn fliers_fight_on_the_sea_without_a_ship() {
    use f4x_core::map::Position;
    use f4x_def::map::Plane;
    use f4x_def::rules::MovementType;
    let content = crate::support::content();
    let flier = content
        .rules
        .units
        .iter()
        .find(|(_, d)| {
            d.movement == MovementType::Flying
                && d.stats
                    .get(&Stat::Melee)
                    .is_some_and(|m| *m > HalfInt::ZERO)
        })
        .map(|(id, _)| id)
        .expect("a flying unit with a melee attack");
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let ids = w.wizards();
        let (a, b) = (ids[0], ids[1]);
        let (width, height) = {
            let map = w.map().expect("a map");
            (map.width(), map.height())
        };
        let sea = |w: &World, x: u32, y: u32| {
            let at = Position {
                x,
                y,
                plane: Plane::Arcanus,
            };
            (w.units().units_at(at).is_empty()
                && w.economy().city_at(at).is_none()
                && w.economy().terrain_class_at(at) == Some(TerrainClass::Ocean))
            .then_some(at)
        };
        let pair = (0..height).find_map(|y| {
            (0..width.saturating_sub(1)).find_map(|x| Some((sea(&w, x, y)?, sea(&w, x + 1, y)?)))
        });
        let Some((from, to)) = pair else { continue };
        for (owner, pos) in [(a, from), (b, to)] {
            let made = w.apply(Command::CreateUnit {
                owner,
                pos,
                unit: flier,
            });
            assert!(
                made.iter().all(|e| !matches!(e, Event::Rejected(_))),
                "{name}: {made:?}"
            );
        }
        tried += 1;
        let (attacker, defender) = (w.units().units_at(from)[0], w.units().units_at(to)[0]);
        let events = w.apply(Command::BeginBattle {
            attackers: vec![attacker],
            defenders: vec![defender],
        });
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        let battle = w.battle().expect("a battle");
        assert_eq!(battle.winner, None, "{name}: settled at the start");
        for side in [Side::Attacker, Side::Defender] {
            assert!(
                battle.units.iter().any(|u| u.side == side),
                "{name}: no flier of {side:?} fights"
            );
        }
    }
    assert!(tried > 0, "no world had two neighbouring sea squares");
}

/// A ship that cannot sail onto land does not fight there (`is_landlocked_ship`): a stack of
/// nothing else has no one to fight, so the battle is lost as it begins, and it is written back at
/// once, not left open.
#[test]
fn a_side_with_no_one_to_fight_loses_as_the_battle_begins_and_nothing_is_left_open() {
    use f4x_def::rules::MovementType;
    let content = crate::support::content();
    let ship = content
        .rules
        .units
        .iter()
        .find(|(_, d)| d.movement == MovementType::Sailing)
        .map(|(id, _)| id)
        .expect("a ship");
    let mut tried = 0;
    for mut f in faceoffs() {
        let at = f.w.units().unit_position(f.defender).expect("a position");
        f.w.apply(Command::DismissUnit { unit: f.defender });
        let made = f.w.apply(Command::CreateUnit {
            owner: f.b,
            pos: at,
            unit: ship,
        });
        if made.iter().any(|e| matches!(e, Event::Rejected(_))) {
            continue;
        }
        tried += 1;
        f.defender = f.w.units().units_at(at)[0];
        let events = start(&mut f);
        let name = &f.name;
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        assert!(!f.w.in_battle(), "{name}: the battle is left open");
        assert!(
            events.iter().any(|e| matches!(
                e,
                Event::Battle(BattleEvent::Ended {
                    winner: Side::Attacker
                })
            )),
            "{name}: the end is told: {events:?}"
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::BattleEnded { winner, .. } if *winner == f.a))
                .count(),
            1,
            "{name}: the attacker wins once: {events:?}"
        );
    }
    assert!(tried > 0, "no world took a ship on land");
}

#[test]
fn ships_fight_on_the_sea() {
    use f4x_core::map::Position;
    use f4x_def::map::Plane;
    use f4x_def::rules::MovementType;
    let content = crate::support::content();
    let ship = content
        .rules
        .units
        .iter()
        .find(|(_, d)| {
            d.movement == MovementType::Sailing
                && d.stats
                    .get(&Stat::Melee)
                    .is_some_and(|m| *m > HalfInt::ZERO)
        })
        .map(|(id, _)| id)
        .expect("a ship with a melee attack");
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let ids = w.wizards();
        let (a, b) = (ids[0], ids[1]);
        let (width, height) = {
            let map = w.map().expect("a map");
            (map.width(), map.height())
        };
        let sea = |w: &World, x: u32, y: u32| {
            let at = Position {
                x,
                y,
                plane: Plane::Arcanus,
            };
            (w.units().units_at(at).is_empty()
                && w.economy().city_at(at).is_none()
                && w.economy().terrain_class_at(at) == Some(TerrainClass::Ocean))
            .then_some(at)
        };
        let pair = (0..height).find_map(|y| {
            (0..width.saturating_sub(1)).find_map(|x| Some((sea(&w, x, y)?, sea(&w, x + 1, y)?)))
        });
        let Some((from, to)) = pair else { continue };
        for (owner, pos) in [(a, from), (b, to)] {
            let made = w.apply(Command::CreateUnit {
                owner,
                pos,
                unit: ship,
            });
            assert!(
                made.iter().all(|e| !matches!(e, Event::Rejected(_))),
                "{name}: {made:?}"
            );
        }
        tried += 1;
        let (attacker, defender) = (w.units().units_at(from)[0], w.units().units_at(to)[0]);
        let events = w.apply(Command::BeginBattle {
            attackers: vec![attacker],
            defenders: vec![defender],
        });
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        let battle = w.battle().expect("a battle");
        assert_eq!(battle.winner, None, "{name}: settled at the start");
        for side in [Side::Attacker, Side::Defender] {
            assert!(
                battle.units.iter().any(|u| u.side == side),
                "{name}: no ship of {side:?} fights"
            );
        }
    }
    assert!(tried > 0, "no world had two neighbouring sea squares");
}

/// Every unit of `side` in the battle on the table falls, and the next command lets the battle see it.
fn wipe_out(w: &mut Table, side: Side) -> Vec<Event> {
    w.scenario_edit_battle(|b| {
        for u in b.units.iter_mut().filter(|u| u.side == side) {
            u.kill();
            u.status = f4x_battle::unit::Status::Dead;
        }
    });
    w.apply(Command::Battle(BattleCommand::EndTurn))
}

fn told(events: &[Event], wanted: impl Fn(&Event) -> bool) -> bool {
    events.iter().any(wanted)
}

#[test]
fn the_winning_attacker_takes_the_square_and_the_fallen_are_gone() {
    for mut f in faceoffs() {
        let site = f.w.units().unit_position(f.defender).expect("a position");
        let before = f.w.units().all_units().len();
        start(&mut f);
        let events = wipe_out(&mut f.w, Side::Defender);
        assert!(!f.w.in_battle(), "{}: {events:?}", f.name);
        assert!(
            told(
                &events,
                |e| matches!(e, Event::BattleEnded { winner, loser }
                if *winner == f.a && *loser == f.b)
            ),
            "{}: {events:?}",
            f.name
        );
        assert!(
            told(
                &events,
                |e| matches!(e, Event::BattleCasualties { player, units: 1 }
                if *player == f.b)
            ),
            "{}: the loss is told: {events:?}",
            f.name
        );
        assert_eq!(f.w.units().all_units().len(), before - 1, "{}", f.name);
        assert_eq!(
            f.w.units().unit_position(f.attacker),
            Some(site),
            "{}: the winner did not move in",
            f.name
        );
        assert!(
            told(
                &events,
                |e| matches!(e, Event::UnitsMoved { to, .. } if *to == site)
            ),
            "{}: {events:?}",
            f.name
        );
    }
}

#[test]
fn the_winning_defender_stays_and_the_fallen_attacker_is_gone() {
    for mut f in faceoffs() {
        let (home, site) = (
            f.w.units().unit_position(f.attacker).expect("a position"),
            f.w.units().unit_position(f.defender).expect("a position"),
        );
        start(&mut f);
        let events = wipe_out(&mut f.w, Side::Attacker);
        assert!(!f.w.in_battle(), "{}", f.name);
        assert!(
            told(
                &events,
                |e| matches!(e, Event::BattleEnded { winner, .. } if *winner == f.b)
            ),
            "{}: {events:?}",
            f.name
        );
        assert_eq!(
            f.w.units().unit_position(f.defender),
            Some(site),
            "{}",
            f.name
        );
        assert!(
            f.w.units().unit_position(f.attacker).is_none(),
            "{}: the fallen attacker is still in the game at {home:?}",
            f.name
        );
        assert!(
            !told(&events, |e| matches!(e, Event::UnitsMoved { .. })),
            "{}: a defence that held moved: {events:?}",
            f.name
        );
    }
}

#[test]
fn a_survivor_keeps_the_damage_it_took_in_the_fight() {
    for mut f in faceoffs() {
        start(&mut f);
        let lost = f.w.battle().expect("a battle").units[f
            .w
            .battle()
            .expect("a battle")
            .units
            .iter()
            .position(|u| u.side == Side::Attacker)
            .expect("a unit")]
        .lost();
        assert_eq!(lost, 0, "{}: a unit begins whole", f.name);
        f.w.scenario_edit_battle(|b| {
            let i = b
                .units
                .iter()
                .position(|u| u.side == Side::Attacker)
                .expect("a unit");
            b.units[i].set_lost(1);
        });
        wipe_out(&mut f.w, Side::Defender);
        let (now, max) = f.w.units().unit_hits(f.attacker);
        assert_eq!(now + 1, max, "{}: one hit point of damage stays", f.name);
    }
}

#[test]
fn units_that_flee_may_be_lost_unless_the_flight_is_safe() {
    for safe in [true, false] {
        let (mut tried, mut lost_all) = (0, 0);
        for mut f in faceoffs() {
            let at = f.w.units().unit_position(f.attacker).expect("a position");
            let kind = f.w.units().unit_kind_id(f.attacker).expect("a kind");
            // A stack of six on the attacker's square.
            let mut stack = vec![f.attacker];
            for _ in 0..5 {
                f.w.apply(Command::CreateUnit {
                    owner: f.a,
                    pos: at,
                    unit: kind,
                });
            }
            stack.extend(
                f.w.units()
                    .units_at(at)
                    .into_iter()
                    .filter(|&u| u != f.attacker && f.w.units().unit_owner(u) == Some(f.a)),
            );
            let n = stack.len();
            f.w.scenario_set_safe_flee(safe);
            let events = f.w.apply(Command::BeginBattle {
                attackers: stack.clone(),
                defenders: vec![f.defender],
            });
            assert_eq!(refusal(&events), None, "{}", f.name);
            let events = f.w.apply(Command::Battle(BattleCommand::Flee));
            assert!(!f.w.in_battle(), "{}", f.name);
            let alive = stack
                .iter()
                .filter(|&&u| f.w.units().unit_position(u).is_some())
                .count();
            let reported: u32 = events
                .iter()
                .filter_map(|e| match e {
                    Event::UnitsLostFleeing { player, units } if *player == f.a => Some(*units),
                    _ => None,
                })
                .sum();
            assert_eq!(
                alive + reported as usize,
                n,
                "{}: safe {safe}: {events:?}",
                f.name
            );
            if safe {
                assert_eq!(reported, 0, "{}: a safe flight lost units", f.name);
            }
            tried += 1;
            lost_all += reported;
        }
        assert!(tried > 0);
        assert!(
            safe || lost_all > 0,
            "no unit was lost in any flight over {tried} worlds"
        );
    }
}

#[test]
fn an_attacker_that_wins_at_a_city_takes_it() {
    let mut tried = 0;
    for mut f in faceoffs() {
        let race = {
            let c = f.w.economy().cities_of(f.b)[0].0;
            f.w.economy().city_race(c)
        };
        let at = f.w.units().unit_position(f.attacker).expect("a position");
        let kind = f.w.units().unit_kind_id(f.attacker).expect("a kind");
        // A city of b on a square next to the attacker, with a unit of b in it.
        let Some(site) = around(&f.w, at).into_iter().find(|&q| {
            f.w.units().units_at(q).is_empty()
                && f.w.economy().city_at(q).is_none()
                && f.w.economy().terrain_class_at(q) == Some(TerrainClass::Grassland)
        }) else {
            continue;
        };
        let city = f.w.scenario_found_city(f.b, site, "Fallen", race, 3);
        f.w.apply(Command::CreateUnit {
            owner: f.b,
            pos: site,
            unit: kind,
        });
        let guard = f.w.units().units_at(site)[0];
        tried += 1;
        let events = f.w.apply(Command::BeginBattle {
            attackers: vec![f.attacker],
            defenders: vec![guard],
        });
        assert_eq!(refusal(&events), None, "{}: {events:?}", f.name);
        let events = wipe_out(&mut f.w, Side::Defender);
        assert_eq!(
            f.w.economy().city_owner(city),
            Some(f.a),
            "{}: {events:?}",
            f.name
        );
        assert!(
            told(
                &events,
                |e| matches!(e, Event::CityCaptured { from, to, .. }
                if *from == f.b && *to == f.a)
            ),
            "{}: {events:?}",
            f.name
        );
        assert_eq!(
            f.w.units().unit_position(f.attacker),
            Some(site),
            "{}",
            f.name
        );
    }
    assert!(tried > 0, "no world had room for a city");
}

#[test]
fn a_city_that_holds_stays_with_its_owner() {
    let mut tried = 0;
    for mut f in faceoffs() {
        let race = {
            let c = f.w.economy().cities_of(f.b)[0].0;
            f.w.economy().city_race(c)
        };
        let at = f.w.units().unit_position(f.attacker).expect("a position");
        let kind = f.w.units().unit_kind_id(f.attacker).expect("a kind");
        let Some(site) = around(&f.w, at).into_iter().find(|&q| {
            f.w.units().units_at(q).is_empty()
                && f.w.economy().city_at(q).is_none()
                && f.w.economy().terrain_class_at(q) == Some(TerrainClass::Grassland)
        }) else {
            continue;
        };
        let city = f.w.scenario_found_city(f.b, site, "Held", race, 3);
        f.w.apply(Command::CreateUnit {
            owner: f.b,
            pos: site,
            unit: kind,
        });
        let guard = f.w.units().units_at(site)[0];
        tried += 1;
        f.w.apply(Command::BeginBattle {
            attackers: vec![f.attacker],
            defenders: vec![guard],
        });
        let events = wipe_out(&mut f.w, Side::Attacker);
        assert_eq!(
            f.w.economy().city_owner(city),
            Some(f.b),
            "{}: {events:?}",
            f.name
        );
        assert!(
            !told(&events, |e| matches!(e, Event::CityCaptured { .. })),
            "{}",
            f.name
        );
    }
    assert!(tried > 0, "no world had room for a city");
}

#[test]
fn an_auto_resolved_battle_is_begun_and_ended_and_leaves_nothing_open() {
    for mut f in faceoffs() {
        let events = f.w.apply(Command::AutoResolve {
            attackers: vec![f.attacker],
            defenders: vec![f.defender],
            mana_budget: None,
        });
        assert_eq!(refusal(&events), None, "{}: {events:?}", f.name);
        assert!(!f.w.in_battle(), "{}", f.name);
        assert!(
            told(&events, |e| matches!(e, Event::BattleStarted { .. })),
            "{}",
            f.name
        );
        assert_eq!(
            events
                .iter()
                .filter(|e| matches!(e, Event::BattleEnded { .. }))
                .count(),
            1,
            "{}: {events:?}",
            f.name
        );
    }
}

#[test]
fn the_forecast_weighs_the_strongest_units_and_is_even_against_itself() {
    use f4x_def::rules::forecast::Forecast;
    for f in faceoffs() {
        let (own, enemy) = (&[f.attacker][..], &[f.defender][..]);
        assert!(
            f.w.side_worth(own) > 0.0,
            "{}: a spearman is worth nothing",
            f.name
        );
        assert_eq!(f.w.side_worth(&[]), 0.0, "{}", f.name);
        // A side of one against a side of the same kind is even.
        assert_eq!(
            f.w.combat_forecast(own, enemy),
            Some(Forecast::Even),
            "{}",
            f.name
        );
        // More of the same is stronger, and the other way round weaker.
        let two = [f.attacker, f.attacker];
        assert!(f.w.side_worth(&two) >= f.w.side_worth(own), "{}", f.name);
        // Nothing against nothing says nothing.
        assert_eq!(f.w.combat_forecast(&[], &[]), None, "{}", f.name);
        assert_eq!(
            f.w.combat_forecast(own, &[]),
            Some(Forecast::OtherOutmatched),
            "{}",
            f.name
        );
        assert_eq!(
            f.w.combat_forecast(&[], enemy),
            Some(Forecast::CompletelyOutmatched),
            "{}",
            f.name
        );
    }
}

/// The battle units of a side, by id.
fn ids(w: &Table, side: Side) -> Vec<usize> {
    w.battle()
        .expect("a battle")
        .units
        .iter()
        .filter(|u| u.side == side)
        .map(|u| u.id)
        .collect()
}

fn mana(w: &World, p: PlayerId) -> HalfInt {
    w.player(p).expect("a player").treasury().mana
}

/// A face-off whose attacking wizard knows Fire Bolt and Heroism and has mana to spend.
fn casters() -> Vec<Faceoff> {
    faceoffs()
        .into_iter()
        .map(|mut f| {
            for spell in [82 /* fire_bolt */, 129 /* heroism */] {
                let id =
                    f.w.content()
                        .rules
                        .spells
                        .id_numbered(spell)
                        .expect("a spell");
                assert!(f.w.cheat_learn_spell(f.a, id));
            }
            f.w.treasury_mut(f.a).expect("a treasury").mana = HalfInt::from_int(200);
            start(&mut f);
            f
        })
        .collect()
}

fn spell(w: &World, number: u16) -> f4x_core::rules::SpellId {
    w.content()
        .rules
        .spells
        .id_numbered(number)
        .expect("a spell")
}

fn cast(w: &mut Table, number: u16, aim: SpellAim, mana: u32) -> Vec<Event> {
    let spell = spell(w, number);
    w.apply(Command::Battle(BattleCommand::Cast { spell, aim, mana }))
}

#[test]
fn a_battle_spell_is_paid_from_the_reserve_and_once_a_turn() {
    for mut f in casters() {
        let foe = ids(&f.w, Side::Defender)[0];
        let before = mana(&f.w, f.a);
        let events = cast(&mut f.w, 82 /* fire_bolt */, SpellAim::Unit(foe), 5);
        assert_eq!(battle_error(&events), None, "{}: {events:?}", f.name);
        let paid = events
            .iter()
            .find_map(|e| match e {
                Event::Battle(BattleEvent::SpellCast { mana, .. }) => Some(*mana),
                _ => None,
            })
            .unwrap_or_else(|| panic!("{}: the cast is not told: {events:?}", f.name));
        assert!(paid > HalfInt::ZERO, "{}: a cast was free", f.name);
        assert_eq!(mana(&f.w, f.a), before - paid, "{}: the reserve", f.name);
        // A second spell in the same turn is refused, and costs nothing.
        let left = mana(&f.w, f.a);
        let again = cast(&mut f.w, 83, SpellAim::Unit(foe), 5);
        assert_eq!(
            battle_error(&again),
            Some(BattleError::Spell(SpellError::AlreadyCast)),
            "{}: {again:?}",
            f.name
        );
        assert_eq!(mana(&f.w, f.a), left, "{}", f.name);
    }
}

#[test]
fn a_battle_spell_on_the_wrong_target_or_not_known_is_refused_and_costs_nothing() {
    for mut f in casters() {
        let (mine, foe) = (ids(&f.w, Side::Attacker)[0], ids(&f.w, Side::Defender)[0]);
        let before = (mana(&f.w, f.a), state(&f.w));
        // Fire Bolt names an enemy unit, Heroism an own one.
        for (number, aim) in [
            (83, SpellAim::Unit(mine)),
            (130, SpellAim::Unit(foe)),
            (
                83,
                SpellAim::Tile(f.w.battle().expect("a battle").units[mine].cell),
            ),
        ] {
            let events = cast(&mut f.w, number, aim, 5);
            assert!(
                matches!(battle_error(&events), Some(BattleError::Spell(_))),
                "{}: spell {number}: {events:?}",
                f.name
            );
        }
        // A spell of the content the wizard does not know.
        let unknown =
            f.w.content()
                .rules
                .spells
                .iter()
                .find(|(id, d)| {
                    d.contexts.contains(&CastContext::Battle)
                        && !f.w.wizard(f.a).expect("a wizard").known().contains(id)
                })
                .map(|(_, d)| d.num)
                .expect("a battle spell the wizard does not know");
        let events = cast(&mut f.w, unknown, SpellAim::Unit(foe), 5);
        assert_eq!(
            battle_error(&events),
            Some(BattleError::Spell(SpellError::NotKnown)),
            "{}: {events:?}",
            f.name
        );
        assert_eq!(
            (mana(&f.w, f.a), state(&f.w)),
            before,
            "{}: a refused cast changed the game",
            f.name
        );
        // And the wizard can still cast after all that.
        let events = cast(&mut f.w, 82 /* fire_bolt */, SpellAim::Unit(foe), 5);
        assert_eq!(battle_error(&events), None, "{}: {events:?}", f.name);
    }
}

#[test]
fn the_wizard_of_the_side_to_play_casts_and_the_other_waits() {
    for mut f in casters() {
        // The defender's wizard knows no spell here, but the turn is the point: it is the
        // attacker's, and after it ends the defender's, and the attacker's cast is not allowed.
        let mine = ids(&f.w, Side::Attacker)[0];
        f.w.apply(Command::Battle(BattleCommand::EndTurn));
        assert_eq!(
            f.w.battle().expect("a battle").active,
            Side::Defender,
            "{}",
            f.name
        );
        let before = mana(&f.w, f.a);
        let events = cast(&mut f.w, 130, SpellAim::Unit(mine), 0);
        assert!(
            matches!(battle_error(&events), Some(BattleError::Spell(_))),
            "{}: the wizard cast on the other side's turn: {events:?}",
            f.name
        );
        assert_eq!(mana(&f.w, f.a), before, "{}", f.name);
    }
}

/// `n` more units of the kind of `f.defender`, on its square, owned by `owner`.
fn crowd(f: &mut Faceoff, owner: PlayerId, n: usize) -> Vec<hecs::Entity> {
    let at = f.w.units().unit_position(f.defender).expect("a position");
    let kind = f.w.units().unit_kind_id(f.defender).expect("a kind");
    for _ in 0..n {
        f.w.apply(Command::CreateUnit {
            owner,
            pos: at,
            unit: kind,
        });
    }
    f.w.units()
        .units_at(at)
        .into_iter()
        .filter(|&u| f.w.units().unit_owner(u) == Some(owner))
        .collect()
}

#[test]
fn the_winner_gains_experience_and_fame_for_the_kills_and_the_loser_loses_fame() {
    for mut f in faceoffs() {
        let renown = f.w.content().rules.config.renown.clone();
        let owner = f.b;
        let stack = crowd(&mut f, owner, renown.fame_kills);
        assert!(stack.len() >= renown.fame_kills, "{}", f.name);
        let (xp, fame_a, fame_b) = (
            f.w.units().unit_experience(f.attacker),
            f.w.fame(f.a),
            f.w.fame(f.b),
        );
        let events = f.w.apply(Command::BeginBattle {
            attackers: vec![f.attacker],
            defenders: stack.clone(),
        });
        assert_eq!(refusal(&events), None, "{}: {events:?}", f.name);
        let events = wipe_out(&mut f.w, Side::Defender);
        assert_eq!(
            f.w.units().unit_experience(f.attacker),
            xp + stack.len() as u32 * renown.xp_per_kill,
            "{}: experience for each kill",
            f.name
        );
        assert_eq!(f.w.fame(f.a), fame_a + 1, "{}: the winner's fame", f.name);
        // Global fame never falls below 0 (wiki article "Fame"), and a wizard starts with none.
        assert_eq!(
            f.w.fame(f.b),
            (fame_b - 1).max(0),
            "{}: the loser's fame",
            f.name
        );
        assert!(
            told(
                &events,
                |e| matches!(e, Event::BattleSpoils { player, fame: 1, loser_fame: -1, .. }
                if *player == f.a)
            ),
            "{}: {events:?}",
            f.name
        );
    }
}

#[test]
fn a_win_over_fewer_than_the_kills_for_fame_gives_experience_and_no_fame() {
    for mut f in faceoffs() {
        let renown = f.w.content().rules.config.renown.clone();
        let (xp, fame_a) = (f.w.units().unit_experience(f.attacker), f.w.fame(f.a));
        start(&mut f);
        wipe_out(&mut f.w, Side::Defender);
        assert!(
            renown.fame_kills > 1,
            "the content wants a single kill to give fame"
        );
        assert_eq!(
            f.w.units().unit_experience(f.attacker),
            xp + renown.xp_per_kill,
            "{}",
            f.name
        );
        assert_eq!(f.w.fame(f.a), fame_a, "{}", f.name);
    }
}

#[test]
fn monsters_that_win_get_nothing_and_a_city_they_beat_is_wrecked_not_taken() {
    use f4x_core::player::MONSTERS;
    let mut tried = 0;
    for mut f in faceoffs() {
        let race = {
            let c = f.w.economy().cities_of(f.b)[0].0;
            f.w.economy().city_race(c)
        };
        let at = f.w.units().unit_position(f.attacker).expect("a position");
        let kind = f.w.units().unit_kind_id(f.attacker).expect("a kind");
        let Some(site) = around(&f.w, at).into_iter().find(|&q| {
            f.w.units().units_at(q).is_empty()
                && f.w.economy().city_at(q).is_none()
                && f.w.economy().terrain_class_at(q) == Some(TerrainClass::Grassland)
        }) else {
            continue;
        };
        let city = f.w.scenario_found_city(f.b, site, "Prey", race, 3);
        for (owner, pos) in [(f.b, site), (MONSTERS, at)] {
            f.w.apply(Command::CreateUnit {
                owner,
                pos,
                unit: kind,
            });
        }
        let guard = f.w.units().units_at(site)[0];
        let beast =
            f.w.units()
                .units_at(at)
                .into_iter()
                .find(|&u| f.w.units().unit_owner(u) == Some(MONSTERS))
                .expect("a monster");
        tried += 1;
        let events = f.w.apply(Command::BeginBattle {
            attackers: vec![beast],
            defenders: vec![guard],
        });
        assert_eq!(refusal(&events), None, "{}: {events:?}", f.name);
        let events = wipe_out(&mut f.w, Side::Defender);
        assert!(
            !told(&events, |e| matches!(e, Event::BattleSpoils { .. })),
            "{}",
            f.name
        );
        assert!(
            !told(&events, |e| matches!(e, Event::CityCaptured { .. })),
            "{}",
            f.name
        );
        assert!(
            told(
                &events,
                |e| matches!(e, Event::CityRampaged { owner, .. } if *owner == f.b)
            ),
            "{}: {events:?}",
            f.name
        );
        assert!(
            f.w.economy().city_owner(city).is_none_or(|o| o == f.b),
            "{}: the monsters own the city",
            f.name
        );
        assert!(
            f.w.units().unit_position(beast).is_none_or(|p| p != site),
            "{}: the monsters moved into the city",
            f.name
        );
    }
    assert!(tried > 0, "no world had room for a city");
}

#[test]
fn defenders_beyond_the_nine_sit_the_fight_out_and_flee_when_it_is_lost() {
    for mut f in faceoffs() {
        let side = f.w.max_battle_side();
        let site = f.w.units().unit_position(f.defender).expect("a position");
        let owner = f.b;
        let stack = crowd(&mut f, owner, side + 3);
        assert!(stack.len() > side, "{}", f.name);
        // The attacker names the whole stack: only `side` of them fight.
        f.w.apply(Command::BeginBattle {
            attackers: vec![f.attacker],
            defenders: stack.clone(),
        });
        let fighting = ids(&f.w, Side::Defender).len();
        assert_eq!(fighting, side, "{}: the strongest {side} fight", f.name);
        wipe_out(&mut f.w, Side::Defender);
        // The attacker won and took the square: those who sat it out ran or were lost.
        let left_on_site =
            f.w.units()
                .units_at(site)
                .into_iter()
                .filter(|&u| f.w.units().unit_owner(u) == Some(f.b))
                .count();
        assert_eq!(
            left_on_site, 0,
            "{}: defenders stayed on a lost square",
            f.name
        );
        assert_eq!(
            f.w.units().unit_position(f.attacker),
            Some(site),
            "{}: the winner did not take the square",
            f.name
        );
    }
}

#[test]
fn defenders_that_flee_may_run_onto_a_full_square() {
    let mut ran = 0;
    for mut f in faceoffs() {
        let side = f.w.max_battle_side();
        let site = f.w.units().unit_position(f.defender).expect("a position");
        let attacked_from = f.w.units().unit_position(f.attacker).expect("a position");
        let owner = f.b;
        let kind = f.w.units().unit_kind_id(f.defender).expect("a kind");
        // Every square the benched defenders could run to is filled to the limit.
        let near: Vec<_> = around(&f.w, site)
            .into_iter()
            .filter(|&p| {
                p != attacked_from
                    && f.w.economy().city_at(p).is_none()
                    && f.w.economy().feature_entity_at(p).is_none()
                    && f.w.economy().terrain_class_at(p) != Some(TerrainClass::Ocean)
                    && f.w.units().units_at(p).is_empty()
            })
            .collect();
        for &p in &near {
            for _ in 0..f.w.tile_limit(p) {
                f.w.apply(Command::CreateUnit {
                    owner,
                    pos: p,
                    unit: kind,
                });
            }
        }
        let stack = crowd(&mut f, owner, 2 * side);
        f.w.apply(Command::BeginBattle {
            attackers: vec![f.attacker],
            defenders: stack.clone(),
        });
        let events = wipe_out(&mut f.w, Side::Defender);
        // The benched defenders that got away stand on a full square, now over the limit.
        for &u in &stack {
            if let Some(at) = f.w.units().unit_position(u) {
                assert!(near.contains(&at), "{}: at {at:?}: {events:?}", f.name);
                assert!(
                    f.w.units().units_at(at).len() > f.w.tile_limit(at),
                    "{}",
                    f.name
                );
                ran += 1;
            }
        }
    }
    assert!(ran > 0, "no defender got away in any world");
}

#[test]
fn all_the_drained_dead_rise_on_the_winners_square_however_full_it_is() {
    let mut tried = 0;
    for mut f in faceoffs() {
        let side = f.w.max_battle_side();
        let site = f.w.units().unit_position(f.defender).expect("a position");
        let from = f.w.units().unit_position(f.attacker).expect("a position");
        let (a, owner) = (f.a, f.b);
        let kind = f.w.units().unit_kind_id(f.attacker).expect("a kind");
        // The defenders fill their square to the limit; a full side attacks them.
        let held = f.w.tile_limit(site) - 1;
        let defenders = crowd(&mut f, owner, held);
        for _ in f.w.units().units_at(from).len()..side {
            f.w.apply(Command::CreateUnit {
                owner: a,
                pos: from,
                unit: kind,
            });
        }
        let attackers: Vec<_> = f.w.units().units_at(from);
        f.w.apply(Command::BeginBattle {
            attackers: attackers.clone(),
            defenders: defenders.clone(),
        });
        // Every attacker dies drained of life.
        f.w.scenario_edit_battle(|b| {
            for u in b.units.iter_mut().filter(|u| u.side == Side::Attacker) {
                u.kill();
                u.status = f4x_battle::unit::Status::Dead;
                u.damage_kinds = [0, 1, 0];
            }
        });
        let events = f.w.apply(Command::Battle(BattleCommand::EndTurn));
        assert!(
            told(
                &events,
                |e| matches!(e, Event::UndeadRaised { player, units, .. }
                if *player == owner && *units as usize == attackers.len())
            ),
            "{}: {events:?}",
            f.name
        );
        let lost = f.w.units().departed_units(a);
        for &u in &attackers {
            assert_eq!(f.w.units().unit_owner(u), Some(owner), "{}", f.name);
            assert_eq!(f.w.units().unit_position(u), Some(site), "{}", f.name);
            // Whoever lost it has it down as slain, though it fights on for the other side.
            let serial = f.w.units().serial_of(u);
            assert!(
                lost.iter()
                    .any(|d| d.serial == serial && d.how == Departure::Slain),
                "{}: {lost:?}",
                f.name
            );
        }
        assert!(
            f.w.units().units_at(site).len() > f.w.tile_limit(site),
            "{}",
            f.name
        );
        tried += 1;
    }
    assert!(tried > 0, "no world had room for a battle");
}

/// Two neighbouring empty squares of a world: one for which `first` holds and a sea square.
fn beside_the_sea(
    w: &World,
    first: TerrainClass,
) -> Option<(f4x_core::map::Position, f4x_core::map::Position)> {
    let map = w.map()?;
    let empty = |at: f4x_core::map::Position, class: TerrainClass| {
        w.units().units_at(at).is_empty()
            && w.economy().city_at(at).is_none()
            && w.economy().lair_at(at).is_none()
            && w.economy().terrain_class_at(at) == Some(class)
    };
    for y in 0..map.height() {
        for x in 0..map.width() {
            let from = f4x_core::map::Position {
                x,
                y,
                plane: f4x_def::map::Plane::Arcanus,
            };
            if !empty(from, first) {
                continue;
            }
            let to = around(w, from)
                .into_iter()
                .find(|&to| empty(to, TerrainClass::Ocean));
            if let Some(to) = to {
                return Some((from, to));
            }
        }
    }
    None
}

/// The units of a kind that moves so, with a melee attack, no places for passengers unless it
/// sails, and no ability that takes it over water by itself.
fn kind_moving(movement: f4x_def::rules::MovementType) -> f4x_def::rules::UnitId {
    use f4x_def::rules::unit_flag::UnitFlag;
    let content = crate::support::content();
    let found = content
        .rules
        .units
        .iter()
        .find(|(_, d)| {
            d.movement == movement
                && d.stats
                    .get(&Stat::Melee)
                    .is_some_and(|m| *m > HalfInt::ZERO)
                && !d.abilities.iter().any(|&a| {
                    let flags = &content.rules.abilities.get(a).flags;
                    [
                        UnitFlag::Flies,
                        UnitFlag::WaterWalking,
                        UnitFlag::NonCorporeal,
                        UnitFlag::WindWalking,
                    ]
                    .iter()
                    .any(|f| flags.contains(f))
                })
        })
        .map(|(id, _)| id);
    found.expect("such a unit")
}

fn make(
    w: &mut Table,
    owner: PlayerId,
    pos: f4x_core::map::Position,
    unit: f4x_def::rules::UnitId,
) -> hecs::Entity {
    let before = w.units().units_at(pos);
    let made = w.apply(Command::CreateUnit { owner, pos, unit });
    assert!(
        made.iter().all(|e| !matches!(e, Event::Rejected(_))),
        "{made:?}"
    );
    w.units()
        .units_at(pos)
        .into_iter()
        .find(|u| !before.contains(u))
        .expect("the unit made")
}

/// Land units cannot attack a ship from the shore, alone or beside a flier: the attack is refused
/// and nobody is lost. The flier attacks by itself.
#[test]
fn land_units_cannot_attack_onto_the_sea() {
    use f4x_def::rules::MovementType;
    let walker = kind_moving(MovementType::Walking);
    let flier = kind_moving(MovementType::Flying);
    let ship = kind_moving(MovementType::Sailing);
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let ids = w.wizards();
        let (a, b) = (ids[0], ids[1]);
        let Some((shore, sea)) = beside_the_sea(&w, TerrainClass::Grassland) else {
            continue;
        };
        let target = make(&mut w, b, sea, ship);
        let soldier = make(&mut w, a, shore, walker);
        let wings = make(&mut w, a, shore, flier);
        tried += 1;
        for attackers in [vec![soldier], vec![soldier, wings]] {
            let begun = w.apply(Command::BeginBattle {
                attackers: attackers.clone(),
                defenders: vec![target],
            });
            let resolved = w.apply(Command::AutoResolve {
                attackers,
                defenders: vec![target],
                mana_budget: None,
            });
            for events in [begun, resolved] {
                assert_eq!(
                    refusal(&events),
                    Some(BattleStartError::CannotReach),
                    "{name}: {events:?}"
                );
            }
            assert!(!w.in_battle(), "{name}");
        }
        let there = w.units().all_units();
        for u in [soldier, wings, target] {
            assert!(there.contains(&u), "{name}: a unit was lost");
        }
        assert_eq!(
            w.attackers_reaching(&[soldier, wings], sea),
            [wings],
            "{name}"
        );
        let events = w.apply(Command::BeginBattle {
            attackers: vec![wings],
            defenders: vec![target],
        });
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
    }
    assert!(tried > 0, "no world had a shore");
}

/// A walker that walks on water, or is made non-corporeal, attacks a ship from the shore, takes
/// part in the fight and can move on the water there.
#[test]
fn water_walkers_and_wraiths_fight_on_the_sea() {
    use f4x_def::rules::MovementType;
    let content = crate::support::content();
    let walker = kind_moving(MovementType::Walking);
    let ship = kind_moving(MovementType::Sailing);
    for spell in ["water_walking", "wraith_form"] {
        let spell = content
            .rules
            .spells
            .iter()
            .find(|(_, d)| d.id == spell)
            .map(|(id, _)| id)
            .expect("the spell");
        let mut tried = 0;
        for (name, mut w) in worlds() {
            let ids = w.wizards();
            let (a, b) = (ids[0], ids[1]);
            let Some((shore, sea)) = beside_the_sea(&w, TerrainClass::Grassland) else {
                continue;
            };
            let target = make(&mut w, b, sea, ship);
            let soldier = make(&mut w, a, shore, walker);
            assert!(w.cheat_enchant_unit(soldier, spell, a), "{name}");
            tried += 1;
            let events = w.apply(Command::BeginBattle {
                attackers: vec![soldier],
                defenders: vec![target],
            });
            assert_eq!(refusal(&events), None, "{name}: {events:?}");
            let battle = w.battle().expect("a battle");
            assert_eq!(battle.winner, None, "{name}: settled at the start");
            let fighter = battle
                .units
                .iter()
                .find(|u| u.side == Side::Attacker && u.source.is_some())
                .expect("the walker fights");
            let (x, y) = fighter.cell;
            assert!(
                (-1..=1).any(|dy| (-1..=1).any(|dx| {
                    (dx, dy) != (0, 0)
                        && battle
                            .map
                            .enter_cost_as((x + dx, y + dy), fighter.mover())
                            .is_some()
                })),
                "{name}: the walker cannot move on the sea"
            );
        }
        assert!(tried > 0, "no world had a shore");
    }
}

/// The units aboard a ship attack another at sea with their ship, not on their own.
#[test]
fn passengers_attack_at_sea_only_with_their_ship() {
    use f4x_def::rules::MovementType;
    let walker = kind_moving(MovementType::Walking);
    let ship = kind_moving(MovementType::Sailing);
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let ids = w.wizards();
        let (a, b) = (ids[0], ids[1]);
        let Some((shore, from)) = beside_the_sea(&w, TerrainClass::Grassland) else {
            continue;
        };
        let next = around(&w, from).into_iter().find(|&at| {
            w.units().units_at(at).is_empty()
                && w.economy().city_at(at).is_none()
                && w.economy().terrain_class_at(at) == Some(TerrainClass::Ocean)
        });
        let Some(to) = next else { continue };
        let target = make(&mut w, b, to, ship);
        let own = make(&mut w, a, from, ship);
        let soldier = make(&mut w, a, shore, walker);
        let boarded = w.apply(Command::MoveStack {
            units: vec![soldier],
            to: from,
        });
        assert_eq!(
            w.economy().carrier_of(soldier),
            Some(own),
            "{name}: {boarded:?}"
        );
        tried += 1;
        let alone = w.apply(Command::BeginBattle {
            attackers: vec![soldier],
            defenders: vec![target],
        });
        assert_eq!(
            refusal(&alone),
            Some(BattleStartError::CannotReach),
            "{name}: {alone:?}"
        );
        let together = w.apply(Command::BeginBattle {
            attackers: vec![own, soldier],
            defenders: vec![target],
        });
        assert_eq!(refusal(&together), None, "{name}: {together:?}");
    }
    assert!(tried > 0, "no world had two neighbouring sea squares");
}

/// A ship cannot attack the land, alone or with its passengers: the attack is refused and nobody
/// is lost. The passengers attack by themselves, and a ship made non-corporeal attacks too.
#[test]
fn ships_cannot_attack_the_land() {
    use f4x_def::rules::MovementType;
    let content = crate::support::content();
    let walker = kind_moving(MovementType::Walking);
    let ship = kind_moving(MovementType::Sailing);
    let wraith = content
        .rules
        .spells
        .iter()
        .find(|(_, d)| d.id == "wraith_form")
        .map(|(id, _)| id)
        .expect("the spell");
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let ids = w.wizards();
        let (a, b) = (ids[0], ids[1]);
        // Two land squares by one sea square, of whatever kind of land the coast has.
        let coast = [
            TerrainClass::Grassland,
            TerrainClass::Forest,
            TerrainClass::Hills,
            TerrainClass::Desert,
            TerrainClass::Tundra,
            TerrainClass::Swamp,
        ]
        .into_iter()
        .find_map(|class| {
            let (shore, sea) = beside_the_sea(&w, class)?;
            let start = around(&w, sea).into_iter().find(|&at| {
                at != shore
                    && w.units().units_at(at).is_empty()
                    && w.economy().city_at(at).is_none()
                    && w.economy().lair_at(at).is_none()
                    && w.economy()
                        .terrain_class_at(at)
                        .is_some_and(|c| c != TerrainClass::Ocean)
            })?;
            Some((shore, sea, start))
        });
        let Some((shore, sea, start)) = coast else {
            continue;
        };
        let target = make(&mut w, b, shore, walker);
        let own = make(&mut w, a, sea, ship);
        let soldier = make(&mut w, a, start, walker);
        let boarded = w.apply(Command::MoveStack {
            units: vec![soldier],
            to: sea,
        });
        assert_eq!(
            w.economy().carrier_of(soldier),
            Some(own),
            "{name}: {boarded:?}"
        );
        tried += 1;
        for attackers in [vec![own], vec![own, soldier]] {
            let events = w.apply(Command::AutoResolve {
                attackers,
                defenders: vec![target],
                mana_budget: None,
            });
            assert_eq!(
                refusal(&events),
                Some(BattleStartError::CannotReach),
                "{name}: {events:?}"
            );
        }
        let there = w.units().all_units();
        for u in [own, soldier, target] {
            assert!(there.contains(&u), "{name}: a unit was lost");
        }
        assert_eq!(
            w.attackers_reaching(&[own, soldier], shore),
            [soldier],
            "{name}"
        );
        assert_eq!(w.check_attack(&[soldier], &[target]), Ok(()), "{name}");
        assert!(w.cheat_enchant_unit(own, wraith, a), "{name}");
        assert_eq!(w.check_attack(&[own], &[target]), Ok(()), "{name}");
    }
    assert!(tried > 0, "no world had a coast with two land squares");
}

/// The corners (least and greatest x and y) of each ship's deck: no two decks touch, not even
/// at a corner.
fn deck_rectangles(map: &f4x_battle::map::BattleMap) -> Vec<((i32, i32), (i32, i32))> {
    use f4x_battle::map::layout;
    let mut left: std::collections::BTreeSet<(i32, i32)> = (0..layout::H)
        .flat_map(|y| (0..layout::W).map(move |x| (x, y)))
        .filter(|&c| map.is_ship_deck(c))
        .collect();
    let mut out = Vec::new();
    while let Some(first) = left.pop_first() {
        let mut ship = vec![first];
        let mut next = 0;
        while let Some(&(x, y)) = ship.get(next) {
            next += 1;
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if left.remove(&(x + dx, y + dy)) {
                        ship.push((x + dx, y + dy));
                    }
                }
            }
        }
        let (mut low, mut high) = (first, first);
        for (x, y) in ship {
            low = (low.0.min(x), low.1.min(y));
            high = (high.0.max(x), high.1.max(y));
        }
        out.push((low, high));
    }
    out
}

/// A full stack at sea on each side, of ships, the soldiers they carry, a flier, a swimmer and a
/// walker that walks on water: every one of them is in the battle, the carried soldiers on a deck
/// and the others on a square they can stand on.
#[test]
fn everyone_who_can_be_at_sea_enters_the_battle() {
    use f4x_def::rules::{MovementType, UnitId};
    let content = crate::support::content();
    let walker = kind_moving(MovementType::Walking);
    let flier = kind_moving(MovementType::Flying);
    let swimmer = kind_moving(MovementType::Swimming);
    let water_walking = content
        .rules
        .spells
        .iter()
        .find(|(_, d)| d.id == "water_walking")
        .map(|(id, _)| id)
        .expect("the spell");
    let fleet = [
        UnitId::new(38 /* warship */),
        UnitId::new(36 /* galley */),
        UnitId::new(35 /* trireme */),
    ];
    const CARRIED: usize = 3;
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let ids = w.wizards();
        let (a, b) = (ids[0], ids[1]);
        let Some((shore, first)) = beside_the_sea(&w, TerrainClass::Grassland) else {
            continue;
        };
        let second = around(&w, first).into_iter().find(|&at| {
            w.units().units_at(at).is_empty()
                && w.economy().city_at(at).is_none()
                && w.economy().terrain_class_at(at) == Some(TerrainClass::Ocean)
        });
        let Some(second) = second else { continue };
        // Each side gathers on the first sea square; the defenders are then set on the second.
        let mut stacks = Vec::new();
        for owner in [b, a] {
            let mut stack: Vec<_> = fleet
                .iter()
                .map(|&ship| make(&mut w, owner, first, ship))
                .collect();
            let soldiers: Vec<_> = (0..CARRIED)
                .map(|_| make(&mut w, owner, shore, walker))
                .collect();
            let strider = make(&mut w, owner, shore, walker);
            assert!(
                w.cheat_enchant_unit(strider, water_walking, owner),
                "{name}"
            );
            let walking: Vec<_> = soldiers.iter().copied().chain([strider]).collect();
            for unit in walking {
                let moved = w.apply(Command::MoveStack {
                    units: vec![unit],
                    to: first,
                });
                assert_eq!(
                    w.units().unit_position(unit),
                    Some(first),
                    "{name}: {moved:?}"
                );
                stack.push(unit);
            }
            stack.push(make(&mut w, owner, first, flier));
            stack.push(make(&mut w, owner, first, swimmer));
            for &s in &soldiers {
                assert!(w.economy().carrier_of(s).is_some(), "{name}: not aboard");
            }
            if owner == b {
                for &u in &stack {
                    w.cheat_move_unit(u, second);
                }
            }
            stacks.push(stack);
        }
        let (defenders, attackers) = (stacks[0].clone(), stacks[1].clone());
        assert_eq!(attackers.len(), w.max_battle_side(), "{name}: a full side");
        tried += 1;
        let events = w.apply(Command::BeginBattle {
            attackers,
            defenders,
        });
        assert_eq!(refusal(&events), None, "{name}: {events:?}");
        let battle = w.battle().expect("a battle");
        let mut squares = std::collections::BTreeSet::new();
        let ships = deck_rectangles(&battle.map);
        assert!(!ships.is_empty(), "{name}: no decks");
        for side in [Side::Attacker, Side::Defender] {
            let units: Vec<_> = battle.units.iter().filter(|u| u.side == side).collect();
            let kinds: Vec<_> = units.iter().map(|u| u.unit_id).collect();
            assert_eq!(
                units.len(),
                w.max_battle_side(),
                "{name}: of {side:?} only {kinds:?} fight"
            );
            // The carried soldiers (the walkers that do not walk on water) stand on decks.
            let aboard = units
                .iter()
                .filter(|u| {
                    u.unit_id == Some(walker) && !u.sails && battle.map.is_ship_deck(u.cell)
                })
                .count();
            assert!(aboard >= CARRIED, "{name} {side:?}: {aboard} on a deck");
            for u in units {
                assert!(squares.insert(u.cell), "{name}: two units on {:?}", u.cell);
                if !battle.map.is_ship_deck(u.cell) {
                    // Nor where a hull's picture covers the water: at its narrow ends and
                    // along its sides.
                    let (x, y) = u.cell;
                    assert!(
                        ships.iter().all(|(low, high)| {
                            x < low.0 - 1 || x > high.0 + 1 || y < low.1 - 1 || y > high.1 + 1
                        }),
                        "{name} {side:?}: {:?} stands under or beside a hull at {:?}",
                        u.unit_id,
                        u.cell
                    );
                    assert!(
                        battle.map.enter_cost_as(u.cell, u.mover()).is_some(),
                        "{name} {side:?}: {:?} cannot stand on {:?}",
                        u.unit_id,
                        u.cell
                    );
                }
            }
        }
    }
    assert!(tried > 0, "no world had two sea squares by a shore");
}

#[test]
fn a_saved_battle_that_names_a_spell_the_content_lacks_is_refused_as_such() {
    let unknown = f4x_core::rules::SpellId::new(u16::MAX);
    let mut f = faceoffs().remove(0);
    start(&mut f);
    assert!(f.w.battle().is_some(), "{}: the battle is open", f.name);
    let saved = f.w.snapshot();
    type Edit = fn(&mut f4x_battle::battle::Battle, f4x_core::rules::SpellId);
    let edits: [(&str, Edit); 2] = [
        ("an enchantment of a unit", |b, s| {
            b.units[0].sheet_mut().enchantments.push(s)
        }),
        ("a spell a unit casts", |b, s| {
            b.units[0].casting.innate.push(s)
        }),
    ];
    for (what, edit) in edits {
        let mut s = saved.clone();
        let battle = &mut s.battle.as_mut().expect("the battle is saved").battle;
        edit(battle, unknown);
        match s.restore(crate::support::content()) {
            Err(f4x_core::world::save::LoadError::UnknownId("spell", n)) => {
                assert_eq!(n, u16::MAX.to_string(), "{what}")
            }
            other => panic!("{what}: {:?}", other.map(|_| "it loaded")),
        }
    }
}

#[test]
fn the_facts_of_a_world_say_what_the_world_holds() {
    for f in faceoffs() {
        let facts =
            f.w.battle_facts(&[f.attacker], &[f.defender])
                .unwrap_or_else(|e| panic!("{}: {e:?}", f.name));
        let site = f.w.units().unit_position(f.defender).expect("a position");
        assert_eq!(
            (facts.attackers.player, facts.defenders.player, facts.site),
            (f.a, f.b, site),
            "{}",
            f.name
        );
        for (side, unit) in [
            (&facts.attackers, f.attacker),
            (&facts.defenders, f.defender),
        ] {
            assert_eq!(side.units.len(), 1, "{}", f.name);
            let def = f.w.units().unit_def(unit).expect("a definition");
            let got = &side.units[0];
            assert_eq!(got.unit_id.num(), def.num, "{}: the kind", f.name);
            assert_eq!(
                got.figures as i32,
                f.w.units().unit_stat(unit, Stat::Figures).max(1),
                "{}: the figures",
                f.name
            );
            assert_eq!(got.lost, 0, "{}: a fresh unit has no wounds", f.name);
            assert_eq!(got.carrier, None, "{}", f.name);
        }
        assert_eq!(
            facts.ground.terrain,
            f.w.economy().terrain_class_at(site),
            "{}",
            f.name
        );
        assert!(facts.ground.city.is_none(), "{}: no city here", f.name);
        for (side, player) in [(&facts.attackers, f.a), (&facts.defenders, f.b)] {
            let caster = side.caster.expect("a wizard casts");
            assert_eq!(
                caster.mana,
                mana(&f.w, player),
                "{}: the reserve the wizard brings",
                f.name
            );
        }
        assert_eq!(
            facts.seed, 0,
            "{}: the seed is the battle's to draw",
            f.name
        );
    }
}

#[test]
fn the_facts_of_a_city_say_its_people_its_walls_and_its_race() {
    let mut tried = 0;
    for mut f in faceoffs() {
        let at = f.w.units().unit_position(f.attacker).expect("a position");
        let kind = f.w.units().unit_kind_id(f.attacker).expect("a kind");
        let race = {
            let c = f.w.economy().cities_of(f.b)[0].0;
            f.w.economy().city_race(c)
        };
        let Some(site) = around(&f.w, at).into_iter().find(|&q| {
            f.w.units().units_at(q).is_empty()
                && f.w.economy().city_at(q).is_none()
                && f.w.economy().terrain_class_at(q) == Some(TerrainClass::Grassland)
        }) else {
            continue;
        };
        let city = f.w.scenario_found_city(f.b, site, "Held", race, 3);
        f.w.apply(Command::CreateUnit {
            owner: f.b,
            pos: site,
            unit: kind,
        });
        let guard = f.w.units().units_at(site)[0];
        tried += 1;
        let facts =
            f.w.battle_facts(&[f.attacker], &[guard])
                .unwrap_or_else(|e| panic!("{}: {e:?}", f.name));
        let got = facts.ground.city.expect("the city is on the ground");
        assert_eq!(
            got.population,
            f.w.city_population(city).figures,
            "{}",
            f.name
        );
        assert_eq!(
            got.fortress,
            f.w.economy().is_fortress_city(city),
            "{}",
            f.name
        );
        assert_eq!(
            got.walled,
            f.w.economy()
                .city_has_building(city, f4x_core::rules::BuildingId::new(32 /* city_walls */)),
            "{}",
            f.name
        );
        assert!(!got.wall_of_fire && !got.wall_of_darkness, "{}", f.name);
        assert_eq!(facts.eternal_night, None, "{}", f.name);
    }
    assert!(tried > 0, "no world had room for a city");
}

#[test]
fn the_battle_prices_each_spell_as_the_world_does_and_holds_the_reserve_the_game_gave() {
    for f in casters() {
        let battle = f.w.battle().expect("a battle");
        for (side, player) in [(Side::Attacker, f.a), (Side::Defender, f.b)] {
            assert_eq!(
                battle.mana_of(side),
                Some(mana(&f.w, player)),
                "{}: the reserve the wizard brings",
                f.name
            );
            let listed = battle.battle_spells(side);
            assert!(
                side == Side::Defender || !listed.is_empty(),
                "{}: a wizard with spells",
                f.name
            );
            for s in listed {
                assert_eq!(
                    s.cost,
                    f.w.casting_cost(player, s.spell, true),
                    "{}: the price of spell {}",
                    f.name,
                    s.spell.num()
                );
            }
        }
    }
}

#[test]
fn a_computer_wizards_heroes_gain_experience_by_its_levels_share_and_its_other_units_do_not() {
    use f4x_core::rules::UnitKind;
    for mut f in faceoffs() {
        let Some(hero_kind) =
            f.w.content()
                .rules
                .units
                .iter()
                .find(|(_, d)| d.kind == UnitKind::Hero && d.level_path.is_some())
                .map(|(id, _)| id)
        else {
            continue;
        };
        // The first wizard is the computer's, the second the human.
        f.w.set_human(Some(f.b));
        f.w.scenario_change_settings(|g| g.ai.hero_xp_percent = 250);
        f.w.apply_wizard_settings();
        let at = f.w.units().unit_position(f.attacker).expect("a position");
        let events = f.w.apply(Command::CreateUnit {
            owner: f.a,
            pos: at,
            unit: hero_kind,
        });
        if events.iter().any(|e| matches!(e, Event::Rejected(_))) {
            continue;
        }
        let hero =
            f.w.units()
                .units_at(at)
                .into_iter()
                .find(|&u| f.w.units().unit_kind_id(u) == Some(hero_kind) && u != f.attacker)
                .expect("the hero stands there");
        let per_kill = f.w.content().rules.config.renown.xp_per_kill;
        let (soldier_xp, hero_xp) = (
            f.w.units().unit_experience(f.attacker),
            f.w.units().unit_experience(hero),
        );
        let events = f.w.apply(Command::BeginBattle {
            attackers: vec![f.attacker, hero],
            defenders: vec![f.defender],
        });
        assert_eq!(refusal(&events), None, "{}: {events:?}", f.name);
        wipe_out(&mut f.w, Side::Defender);
        assert_eq!(
            f.w.units().unit_experience(f.attacker),
            soldier_xp + per_kill,
            "{}: a soldier's experience is the same",
            f.name
        );
        assert_eq!(
            f.w.units().unit_experience(hero),
            hero_xp + per_kill * 250 / 100,
            "{}: a hero's share is the level's",
            f.name
        );
        return;
    }
    panic!("no world could make a hero fight");
}
