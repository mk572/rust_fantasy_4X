//! Every unit has one role; an end-of-turn audit.

use crate::view::{is_fighter, is_ship};
use crate::Ai;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::world::serial::Serial;
use f4x_core::world::Event;
use f4x_master::Seat;

pub use f4x_core::unit::task::{Assignment, Crossing, Muster, MusterKind, Registry, Role};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    Soldier,
    Ship,
    Other,
}

#[derive(Debug, Clone)]
pub struct Held {
    pub unit: hecs::Entity,
    pub class: Class,
    pub role: Role,
}

pub fn sync(ai: &mut Ai, game: &mut Seat) -> Vec<Held> {
    let bases = bases(&game.view(), game.round());
    ai.write(game).set_bases(
        bases
            .iter()
            .map(|&(_, _, serial, role, to)| (serial, role, to)),
    );
    let tasks = ai.tasks(game);
    bases
        .into_iter()
        .map(|(unit, class, serial, _, _)| {
            let role = tasks.roles.role_of(serial);
            let role = role.unwrap_or(Role::AwaitingOrders);
            Held { unit, class, role }
        })
        .collect()
}

fn bases(
    view: &PlayerView,
    round: u32,
) -> Vec<(hecs::Entity, Class, Serial, Role, Option<Position>)> {
    let mut out = Vec::new();
    let mut posts: std::collections::HashSet<hecs::Entity> = std::collections::HashSet::new();
    {
        let mut by_city: std::collections::BTreeMap<(u8, i32, i32), (Position, Vec<hecs::Entity>)> =
            std::collections::BTreeMap::new();
        for unit in view.my_units() {
            if is_ship(view, unit) || !is_fighter(view, unit) {
                continue;
            }
            if let Some(at) = view
                .own_position(unit)
                .filter(|&p| view.city_at(p).is_some())
            {
                by_city
                    .entry((at.plane as u8, at.y as i32, at.x as i32))
                    .or_insert_with(|| (at, Vec::new()))
                    .1
                    .push(unit);
            }
        }
        for (at, soldiers) in by_city.into_values() {
            posts.extend(crate::garrison::post(view, at, &soldiers, round));
        }
    }
    for unit in view.my_units() {
        let class = if is_ship(view, unit) {
            Class::Ship
        } else if is_fighter(view, unit) {
            Class::Soldier
        } else {
            Class::Other
        };
        let serial = view.serial_of(unit);
        let ordered = view.unit_has_order(unit);
        let at = view.own_position(unit);
        let city = at.filter(|&p| view.city_at(p).is_some());
        let target = view.unit_destination(unit);
        let (role, to) = match class {
            Class::Soldier if city.is_some() && posts.contains(&unit) => (Role::Garrison, city),
            Class::Ship if !ordered => (Role::TransportFree, None),
            _ if ordered => (Role::MoveTo, target),
            _ => (Role::AwaitingOrders, None),
        };
        out.push((unit, class, serial, role, to));
    }
    out
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub adrift: Vec<hecs::Entity>,
    pub unassigned: u32,
}

pub fn tally(held: &[Held]) -> Tally {
    let mut t = Tally::default();
    for h in held.iter().filter(|h| h.role == Role::AwaitingOrders) {
        match h.class {
            Class::Soldier => t.adrift.push(h.unit),
            _ => t.unassigned += 1,
        }
    }
    t
}

pub fn register(ai: &mut Ai, game: &mut Seat) {
    ai.write(game).tidy_musters();
    sync(ai, game);
}

pub fn audit(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let me = ai.player;
    ai.write(game).tidy_musters();
    let unregistered = {
        let view = game.view();
        let tasks = view.tasks();
        view.my_units()
            .into_iter()
            .filter(|&u| tasks.roles.get(view.serial_of(u)).is_none())
            .count() as u32
    };
    let counted = tally(&sync(ai, game));
    let reset = std::mem::take(&mut ai.missions_reset);
    let (waiting, bridges, waiting_bridge) = {
        let tasks = ai.tasks(game);
        (
            tasks.roles.waiting_for_ship().len() as u32,
            tasks.roles.count(Role::Bridge) as u32,
            tasks.roles.needing(Crossing::Bridge).len() as u32,
        )
    };
    if counted.adrift.is_empty()
        && counted.unassigned == 0
        && unregistered == 0
        && reset == 0
        && waiting == 0
        && bridges == 0
        && waiting_bridge == 0
    {
        return;
    }
    events.push(Event::RolesAudited {
        player: me,
        adrift: counted.adrift.len() as u32,
        unassigned: counted.unassigned,
        unregistered,
        reset,
        waiting,
        bridges,
        waiting_bridge,
    });
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, spawn_tower, COAST_CITY, P0};
    use f4x_core::world::Command;
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_sync_that_finds_nothing_new_writes_no_base_role() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, at(8, 6), 104 /* high_men_spearmen */, 3);
        let mut ai = Ai::new(P0);
        let writes = |w: &mut Game, ai: &mut Ai| -> Result<usize, &'static str> {
            w.start_recording();
            sync(ai, &mut Seat::new(w, P0));
            let replay = w.stop_recording().ok_or("a recording")?;
            Ok(replay.entries.len())
        };
        assert_eq!(writes(&mut w, &mut ai)?, 1, "all of them at once");
        assert_eq!(writes(&mut w, &mut ai)?, 0, "nothing has changed");
        spawn(&mut w, P0, at(8, 6), 104 /* high_men_spearmen */, 1);
        assert_eq!(writes(&mut w, &mut ai)?, 1, "the new unit");
        Ok(())
    }

    #[test]
    fn a_lone_soldier_outside_a_city_is_counted_and_left_where_it_stands() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let tower = at(8, 6);
        spawn_tower(&mut w, tower, false)?;
        w.reveal_map(P0);
        let lone = spawn(&mut w, P0, tower, 104 /* high_men_spearmen */, 1);
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        audit(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::RolesAudited { adrift: 1, .. })),
            "{events:?}"
        );
        let view = PlayerView::new(&w, P0);
        assert!(lone.iter().all(|&u| !view.unit_has_order(u)));
        assert!(events.iter().all(|e| !matches!(e, Event::Rejected(_))));
        let held = sync(&mut ai, &mut Seat::new(&mut w, P0));
        let roles = held.iter().find(|h| h.unit == lone[0]).map(|h| h.role);
        assert_eq!(roles, Some(Role::AwaitingOrders));
        Ok(())
    }

    #[test]
    fn a_unit_with_a_list_a_city_or_an_order_is_not_adrift() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let home = spawn(&mut w, P0, at(COAST_CITY.0, COAST_CITY.1), 104, 1);
        let scout = spawn(&mut w, P0, at(8, 6), 104, 1);
        let mut ai = Ai::new(P0);
        let serial = PlayerView::new(&w, P0).serial_of(scout[0]);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(serial, Role::Scout, None);
        let held = sync(&mut ai, &mut Seat::new(&mut w, P0));
        let counted = tally(&held);
        assert!(counted.adrift.is_empty(), "{held:?}");
        let roles_of = |u: hecs::Entity| held.iter().find(|h| h.unit == u).map(|h| h.role);
        assert_eq!(roles_of(home[0]), Some(Role::Garrison));
        assert_eq!(roles_of(scout[0]), Some(Role::Scout));
        Ok(())
    }

    #[test]
    fn soldiers_with_no_city_in_reach_await_orders_where_they_stand() -> TestResult {
        use crate::testworld::ENEMY_CITY;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let far = {
            let view = PlayerView::new(&w, P0);
            crate::naval::landing(&view, at(ENEMY_CITY.0, ENEMY_CITY.1))
                .ok_or("a shore tile near the far city")?
                .0
        };
        let stranded = spawn(&mut w, P0, far, 104 /* high_men_spearmen */, 2);
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        audit(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert!(ai.tasks(&w).roles.members(Role::Reinforce).is_empty());
        let held = sync(&mut ai, &mut Seat::new(&mut w, P0));
        let view = PlayerView::new(&w, P0);
        for &u in &stranded {
            let roles = held.iter().find(|h| h.unit == u).map(|h| h.role);
            assert_eq!(roles, Some(Role::AwaitingOrders));
            assert!(!view.unit_has_order(u));
        }
        Ok(())
    }

    #[test]
    fn ships_settlers_and_other_units_are_in_the_table_too() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let port = at(COAST_CITY.0, COAST_CITY.1);
        let ship = spawn(&mut w, P0, port, 36 /* galley */, 1)[0];
        let other = spawn(&mut w, P0, at(8, 6), 111 /* high_men_settlers */, 1)[0];
        let mut ai = Ai::new(P0);
        let held = sync(&mut ai, &mut Seat::new(&mut w, P0));
        let of = |u: hecs::Entity| held.iter().find(|h| h.unit == u).cloned();
        let ship_held = of(ship).ok_or("the ship is in the table")?;
        assert_eq!(
            (ship_held.class, ship_held.role),
            (Class::Ship, Role::TransportFree)
        );
        let other_held = of(other).ok_or("the settlers are in the table")?;
        assert_eq!(other_held.class, Class::Other);
        assert_eq!(other_held.role, Role::AwaitingOrders);
        assert_eq!(tally(&held).unassigned, 1);
        Ok(())
    }

    fn serial(n: u64) -> f4x_core::world::serial::Serial {
        f4x_core::world::serial::Serial(n)
    }

    #[test]
    fn a_muster_holds_its_members_to_one_rally_and_ends_as_one() {
        let mut r = Registry::default();
        let (a, b, c) = (serial(1), serial(2), serial(3));
        let rally = Position {
            plane: f4x_core::map::Plane::Arcanus,
            x: 4,
            y: 5,
        };
        assert_eq!(r.claim(c, Role::Raid, 1, None), Ok(()));
        let party = r
            .begin_muster(MusterKind::Raid, rally, Some(rally), &[a, b, c], 7)
            .expect("two units took the role");
        assert_eq!(r.members_of(party), vec![a, b]);
        assert_eq!(r.target_of(a, Role::Muster), Some(rally));
        assert!(r.any_muster(MusterKind::Raid) && !r.any_muster(MusterKind::Campaign));
        assert_eq!(
            r.muster_of(b).map(|(id, m)| (id, m.since)),
            Some((party, 7))
        );
        assert_eq!(r.new_party(), party + 1);
        r.end_muster(party, 8);
        assert_eq!(r.role_of(a), Some(Role::AwaitingOrders));
        assert!(r.musters().is_empty());
        assert_eq!(r.role_of(c), Some(Role::Raid));
    }

    #[test]
    fn the_registry_holds_one_role_per_unit() {
        let mut r = Registry::default();
        let (a, b) = (serial(1), serial(2));
        assert_eq!(r.claim(a, Role::Raid, 3, None), Ok(()));
        assert_eq!(
            r.claim(a, Role::Road, 4, None),
            Err(Role::Raid),
            "a raider is not sent to build a road by a lower claim"
        );
        assert_eq!(r.role_of(a), Some(Role::Raid));
        assert_eq!(r.claim(b, Role::Road, 4, None), Ok(()));
        assert_eq!(
            r.claim(b, Role::Reinforce, 5, None),
            Ok(()),
            "a better role takes over"
        );
        assert_eq!(r.role_of(b), Some(Role::Reinforce));
        assert!(!r.release(b, Role::Road, 6), "it does not hold that role");
        assert!(r.release(b, Role::Reinforce, 6));
        assert!(!r.has_role(b));
        assert_eq!(r.members(Role::Raid), vec![a]);
        assert_eq!(r.assigned(), vec![a]);
    }

    #[test]
    fn a_claim_keeps_a_unit_to_one_role() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let units = spawn(&mut w, P0, at(8, 6), 104 /* high_men_spearmen */, 2);
        let ai = Ai::new(P0);
        let (raider, scout) = {
            let view = PlayerView::new(&w, P0);
            (view.serial_of(units[0]), view.serial_of(units[1]))
        };
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(raider, Role::Raid, None);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(scout, Role::Scout, None);
        assert_eq!(
            ai.write(&mut Seat::new(&mut w, P0))
                .claim(raider, Role::Road, None),
            Err(Role::Raid),
            "a raider is not sent to build a road by the lower claim"
        );
        assert_eq!(
            ai.write(&mut Seat::new(&mut w, P0))
                .claim(scout, Role::Reinforce, None),
            Ok(())
        );
        assert_eq!(ai.tasks(&w).roles.role_of(scout), Some(Role::Reinforce));
        assert_eq!(ai.tasks(&w).roles.role_of(raider), Some(Role::Raid));
    }

    #[test]
    fn units_are_grouped_by_party_and_an_escort_knows_its_charge() {
        let mut r = Registry::default();
        let (settler, guard, other) = (serial(1), serial(2), serial(3));
        for s in [settler, guard, other] {
            let _ = r.claim(s, Role::Settle, 1, None);
        }
        let party = r.new_party();
        r.group(&[settler, guard], Role::Settle, party, None);
        r.group(&[guard], Role::Settle, party, Some(settler));
        assert_eq!(r.members_of(party), vec![settler, guard]);
        assert_eq!(r.with_of(guard), Some(settler));
        assert_eq!(r.party_of(other), None);
        assert_ne!(r.new_party(), party);
        r.release(guard, Role::Settle, 2);
        assert_eq!(r.members_of(party), vec![settler]);
    }

    #[test]
    fn no_unit_is_left_without_a_role() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        spawn(&mut w, P0, at(COAST_CITY.0, COAST_CITY.1), 104, 2);
        spawn(&mut w, P0, at(8, 6), 104, 1);
        spawn(
            &mut w,
            P0,
            at(COAST_CITY.0, COAST_CITY.1),
            36, /* galley */
            1,
        );
        spawn(&mut w, P0, at(9, 6), 111 /* high_men_settlers */, 1);
        let mut ai = Ai::new(P0);
        let held = sync(&mut ai, &mut Seat::new(&mut w, P0));
        let view = PlayerView::new(&w, P0);
        assert_eq!(
            held.len(),
            view.my_units().len(),
            "every unit is in the table"
        );
        Ok(())
    }

    #[test]
    fn a_ship_under_way_is_no_free_transport() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let sea = at(27, 9);
        let ship = spawn(&mut w, P0, sea, 36 /* galley */, 1)[0];
        crate::testworld::set_moves(&mut w, &[ship], 1);
        let ai = Ai::new(P0);
        let to = PlayerView::new(&w, P0)
            .my_cities()
            .first()
            .expect("a city on the coast")
            .1;
        ai.send(
            &mut Seat::new(&mut w, P0),
            Command::GoTo {
                units: vec![ship],
                to,
            },
            &mut Vec::new(),
        )
        .expect("the ship can sail home");
        let view = PlayerView::new(&w, P0);
        assert!(view.unit_has_order(ship), "still on its way");
        let role = (bases(&view, 1).into_iter())
            .find(|b| b.0 == ship)
            .map(|b| (b.3, b.4));
        assert_eq!(role, Some((Role::MoveTo, view.unit_destination(ship))));
    }

    #[test]
    fn every_unit_has_an_explicit_role_with_its_target() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let city = at(COAST_CITY.0, COAST_CITY.1);
        let home = spawn(&mut w, P0, city, 104, 1)[0];
        let walker = spawn(&mut w, P0, city, 104, 1)[0];
        crate::testworld::set_moves(&mut w, &[walker], 1);
        let ship = spawn(&mut w, P0, city, 36 /* galley */, 1)[0];
        let idle = spawn(&mut w, P0, at(8, 6), 111 /* high_men_settlers */, 1)[0];
        let mut events = Vec::new();
        let mut ai = Ai::new(P0);
        ai.send(
            &mut Seat::new(&mut w, P0),
            Command::GoTo {
                units: vec![walker],
                to: at(8, 6),
            },
            &mut events,
        )
        .map_err(|e| format!("{e:?}"))?;
        sync(&mut ai, &mut Seat::new(&mut w, P0));
        let view = PlayerView::new(&w, P0);
        let get = |u: hecs::Entity| ai.tasks(&w).roles.get(view.serial_of(u)).cloned();
        let of = |u: hecs::Entity| get(u).map(|a| (a.role, a.to));
        assert_eq!(of(home), Some((Role::Garrison, Some(city))));
        assert_eq!(of(walker).map(|r| r.0), Some(Role::MoveTo));
        assert!(of(walker).and_then(|r| r.1).is_some());
        assert_eq!(of(ship), Some((Role::TransportFree, None)));
        assert_eq!(of(idle), Some((Role::AwaitingOrders, None)));
        for u in view.my_units() {
            assert!(ai.tasks(&w).roles.has_role(view.serial_of(u)) || get(u).is_some());
        }
        let s = view.serial_of(home);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(s, Role::Raid, None);
        ai.write(&mut Seat::new(&mut w, P0)).release(s, Role::Raid);
        assert_eq!(ai.tasks(&w).roles.role_of(s), Some(Role::AwaitingOrders));
        Ok(())
    }

    #[test]
    fn a_ship_taken_by_a_task_is_space_until_its_load_is_full_then_ready() {
        let mut r = Registry::default();
        let ship = serial(1);
        let to = at(5, 5);
        assert!(r.plan_ship(ship, 1, 2, 1, to, None));
        assert_eq!(r.role_of(ship), Some(Role::TransportSpace));
        assert_eq!(r.target_of(ship, Role::TransportSpace), Some(to));
        assert!(r.plan_ship(ship, 2, 2, 2, to, None));
        assert_eq!(r.role_of(ship), Some(Role::TransportReady));
        assert!(r.plan_ship(ship, 1, 2, 3, to, None));
        assert_eq!(r.role_of(ship), Some(Role::TransportSpace));
        r.depart(ship, to);
        assert_eq!(r.role_of(ship), Some(Role::Transporting));
    }

    #[test]
    fn units_waiting_for_a_ship_are_counted_by_the_audit() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let home = at(COAST_CITY.0, COAST_CITY.1);
        let soldiers = spawn(&mut w, P0, home, 104 /* high_men_spearmen */, 2);
        let mut ai = Ai::new(P0);
        register(&mut ai, &mut Seat::new(&mut w, P0));
        for &u in &soldiers {
            let s = PlayerView::new(&w, P0).serial_of(u);
            let _ = ai
                .write(&mut Seat::new(&mut w, P0))
                .claim(s, Role::March, Some(at(30, 6)));
            ai.write(&mut Seat::new(&mut w, P0))
                .set_crossing(s, Some(Crossing::Sea));
        }
        let mut events = Vec::new();
        audit(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert!(
            events
                .iter()
                .any(|e| matches!(e, Event::RolesAudited { waiting: 2, .. })),
            "{events:?}"
        );
        Ok(())
    }
}
