//! The job board (`docs/ai-design.md` 3), run once at the end of the turn.

use crate::turn::Flow;
use crate::Ai;
use f4x_core::player::view::PlayerView;
use f4x_core::unit::task_walk::Check;
use f4x_core::unit::travel::Travel;
use f4x_core::world::Event;
use f4x_master::Seat;

#[cfg(test)]
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Pool {
    pub soldiers: usize,
    pub others: usize,
    pub ships: usize,
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
pub fn pool(ai: &Ai, world: &f4x_core::world::World) -> Pool {
    use crate::view::{is_fighter, is_ship};
    let view = f4x_core::player::view::PlayerView::new(world, ai.player);
    let mut pool = Pool::default();
    for unit in view.my_units() {
        let serial = view.serial_of(unit);
        if is_ship(&view, unit) {
            pool.ships += usize::from(
                ai.tasks(world)
                    .roles
                    .is(serial, crate::roles::Role::TransportFree),
            );
        } else if ai.tasks(world).roles.is_free(serial) {
            if is_fighter(&view, unit) {
                pool.soldiers += 1;
            } else {
                pool.others += 1;
            }
        }
    }
    pool
}

fn restage(ai: &mut Ai, game: &mut Seat) {
    use crate::assembly::MarchError;
    use crate::roles::Role;
    let lost: Vec<_> = {
        let view = game.view();
        let tasks = view.tasks();
        view.my_units()
            .into_iter()
            .filter_map(|u| {
                let serial = view.serial_of(u);
                let task = tasks.roles.get(serial)?;
                if !matches!(task.role, Role::Raid | Role::March) {
                    return None;
                }
                let objective = tasks.roles.objective_of(serial, task.role)?;
                let here = view.own_position(u)?;
                let arrived =
                    Some(here) == task.to || view.distance(here, objective).is_some_and(|d| d <= 1);
                let walks = view.unit_has_order(u) || task.crossing.is_some();
                (task.objective.is_none() || !(walks || arrived))
                    .then_some((u, serial, task.role, objective))
            })
            .collect()
    };
    for (unit, serial, role, objective) in lost {
        let mut travel = Travel::of(&game.view(), ai.crossing);
        let to = match crate::assembly::beside(ai, game, &mut travel, objective, &[unit]) {
            Ok(square) => Some(square),
            Err(MarchError::Unreachable | MarchError::NoWay) => Some(objective),
            Err(_) => None,
        };
        ai.write(game).stage(serial, role, to, objective);
    }
}

pub fn repair_escorts(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    check(ai, game, Check::Escorts, events);
}

fn check(ai: &Ai, game: &mut Seat, check: Check, events: &mut Vec<Event>) {
    let command = f4x_core::world::Command::CheckTasks {
        player: ai.player,
        check,
        door: ai.crossing,
    };
    crate::go_on(ai.probe(game, command, events));
}

pub fn revalidate(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) -> u32 {
    use crate::roles::Role;
    restage(ai, game);
    let mut unfit_sites = Vec::new();
    let mut ended = Vec::new();
    let held: Vec<_> = {
        let view = game.view();
        let tasks = view.tasks();
        view.my_units()
            .into_iter()
            .filter_map(|u| {
                let serial = view.serial_of(u);
                let task = tasks.roles.get(serial)?;
                if let (Role::Settle, Some(site)) = (task.role, task.to) {
                    let unreached = ai.sites.rebuilt_on(game.view().round())
                        && crate::city_site::site_reach(&view, site).is_none();
                    if unreached {
                        unfit_sites.push(serial);
                    }
                    if view.city_at(site).is_some() {
                        ended.push(crate::settler_fate::SettlerFate::SiteTaken);
                    } else if unreached || !view.can_found_city(site) {
                        ended.push(crate::settler_fate::SettlerFate::SiteUnusable);
                    }
                }
                (!task.role.is_base()).then_some((serial, task.role))
            })
            .collect()
    };
    for fate in ended {
        ai.settler_fates.note(fate);
    }
    check(ai, game, Check::Missions { unfit_sites }, events);
    let count = {
        let tasks = ai.tasks(game);
        held.iter()
            .filter(|&&(s, role)| {
                !tasks.roles.is(s, role) && tasks.roles.is(s, Role::AwaitingOrders)
            })
            .count() as u32
    };
    ai.missions_reset += count;
    count
}

pub(crate) fn soldiers(
    view: &PlayerView,
    role_ok: impl Fn(&crate::roles::Registry, f4x_core::world::serial::Serial) -> bool,
) -> Vec<hecs::Entity> {
    let tasks = view.tasks();
    view.my_units()
        .into_iter()
        .filter(|&u| crate::view::is_fighter(view, u) && view.own_position(u).is_some())
        .filter(|&u| !crate::recover::needs_rest(view, u))
        .filter(|&u| role_ok(&tasks.roles, view.serial_of(u)))
        .collect()
}

fn free_soldiers(view: &PlayerView) -> Vec<hecs::Entity> {
    use crate::roles::{MusterKind, Role};
    soldiers(view, |roles, s| {
        roles.is_free(s) || roles.is(s, Role::Perimeter) || roles.in_muster(s, MusterKind::Campaign)
    })
}

/// It may stop at a battle and resume at the same stage.
pub fn run(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) -> Flow {
    if ai.turn.dispatch == 0 {
        crate::scout::recall_spare_ships(ai, game, events);
        crate::roles::register(ai, game);
        crate::pickup::tidy_unit_registry(ai, game);
        crate::assembly::tidy(ai, game);
        ai.turn.dispatch = 1;
    }
    if ai.turn.dispatch == 1 {
        if crate::attack::run(ai, game, events) == Flow::Fighting {
            return Flow::Fighting;
        }
        ai.turn.dispatch = 2;
    }
    if ai.turn.dispatch == 2 {
        moves(ai, game, events);
        ai.turn.dispatch = 3;
    }
    if ai.turn.dispatch == 3 {
        if crate::attack::run(ai, game, events) == Flow::Fighting {
            return Flow::Fighting;
        }
        ai.turn.dispatch = 4;
    }
    // Monsters have no roles: the audit would count every guard of a site as adrift.
    if ai.player != f4x_core::player::MONSTERS {
        crate::roles::audit(ai, game, events);
        crate::crowd::run(ai, game, events);
    }
    ai.turn.dispatch = 0;
    Flow::Done
}

fn moves(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    if ai.player == f4x_core::player::MONSTERS {
        crate::monster::run(ai, game, events);
        return;
    }
    revalidate(ai, game, events);
    crate::recover::run(ai, game, events);
    crate::garrison::thin_out(ai, game, events);
    let threatened = crate::military::threats(&game.view());
    {
        let free = free_soldiers(&game.view());
        crate::perimeter::run(ai, game, free, &threatened, events);
    }
    crate::reinforce::run(ai, game, &threatened, events);
    crate::expand::settlers(ai, game, events);
    crate::road::run(ai, game, events);
    crate::meld::run(ai, game, events);
    crate::escort::run(ai, game, events);
    repair_escorts(ai, game, events);
    crate::scout::scout(ai, game, events);
    crate::war::run(ai, game, events);
    crate::raid::run(ai, game, events);
    crate::bridge::run(ai, game, events);
    crate::naval::run(ai, game, events);
    crate::pickup::run(ai, game, events);
    crate::scout::spare_ships(ai, game, events);
    ai.retry_blocked(game, events);
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, COAST_CITY, ENEMY_CITY, P0, P1};
    use f4x_master::Game;

    #[test]
    fn the_pool_is_the_soldiers_beyond_the_garrison_and_the_idle_others() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let city = at(COAST_CITY.0, COAST_CITY.1);
        spawn(&mut w, P0, city, 104 /* high_men_spearmen */, 3);
        spawn(&mut w, P0, at(8, 6), 104, 1);
        spawn(&mut w, P0, at(9, 6), 111 /* high_men_settlers */, 1);
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let wanted =
            crate::view::garrison_wanted(&f4x_core::player::view::PlayerView::new(&w, P0), city);
        let counted = pool(&ai, &w);
        assert_eq!(counted.soldiers, 3 - wanted + 1, "{counted:?}");
        assert_eq!(counted.others, 1);
        assert_eq!(counted.ships, 0);
    }

    #[test]
    fn a_waiting_soldier_with_no_job_is_left_where_it_stands() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        spawn(&mut w, P0, at(COAST_CITY.0, COAST_CITY.1), 104, 1);
        let lone = spawn(&mut w, P0, at(8, 6), 104, 1)[0];
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        let view = f4x_core::player::view::PlayerView::new(&w, P0);
        assert!(!view.unit_has_order(lone), "{events:?}");
        assert_eq!(view.own_position(lone), Some(at(8, 6)));
    }

    #[test]
    fn at_war_the_soldiers_gather_for_the_campaign_and_leave_the_lair_alone(
    ) -> Result<(), Box<dyn std::error::Error>> {
        use crate::roles::{MusterKind, Role};
        let build = |war: bool| -> Result<(Game, Ai), Box<dyn std::error::Error>> {
            let mut w = game(COAST_CITY, 8 /* high_men */);
            if war {
                w.make_contact(P0, P1);
                let town = at(4, 4);
                w.command(f4x_core::world::Command::FoundCity {
                    owner: P1,
                    pos: town,
                    name: "Town".into(),
                    race: w.content().rules.races.id_numbered(8 /* high_men */),
                    population: 8,
                });
                w.explore(P0, town, f4x_def::half_int::HalfInt::from_raw(3));
                w.declare_war(P0, P1);
            }
            spawn(
                &mut w,
                P0,
                at(COAST_CITY.0, COAST_CITY.1),
                113, /* high_men_paladins */
                8,
            );
            crate::testworld::spawn_site(
                &mut w,
                at(COAST_CITY.0 - 2, COAST_CITY.1),
                vec![(f4x_def::rules::UnitId::new(174 /* zombies */), 1)],
                Vec::new(),
            )?;
            w.reveal_map(P0);
            Ok((w, Ai::new(P0)))
        };
        let turns = |w: &mut Game, ai: &mut Ai, turns_run: usize| {
            let (mut raided, mut campaigned) = (false, false);
            for _ in 0..turns_run {
                w.balance_farmers(P0);
                run(ai, &mut Seat::new(w, P0), &mut Vec::new());
                raided |= ai.tasks(w).roles.any(Role::Raid);
                campaigned |= ai.tasks(w).roles.any_muster(MusterKind::Campaign)
                    || ai.tasks(w).roles.any(Role::March);
                w.play_round();
            }
            (raided, campaigned)
        };
        let (mut w, mut ai) = build(false)?;
        assert!(turns(&mut w, &mut ai, 6).0, "at peace the soldiers raid");
        let (mut w, mut ai) = build(true)?;
        let (raided, campaigned) = turns(&mut w, &mut ai, 1);
        assert!(!raided, "at war the lair is a distraction");
        assert!(campaigned, "at war the campaign holds them");
        for s in ai.tasks(&w).roles.members(Role::Raid) {
            assert!(!ai.tasks(&w).roles.in_muster(s, MusterKind::Campaign));
        }
        Ok(())
    }

    #[test]
    fn a_unit_whose_mission_is_over_awaits_orders_and_one_that_cannot_walk_waits_for_a_ship() {
        use crate::roles::Role;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let target = at(30, 10);
        let walker = spawn(&mut w, P0, at(9, 6), 104, 1)[0];
        let stopped = spawn(&mut w, P0, at(9, 7), 104, 1)[0];
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let view = f4x_core::player::view::PlayerView::new(&w, P0);
        let (a, b) = (view.serial_of(walker), view.serial_of(stopped));
        assert!(!view.explored(target), "unexplored ground to scout");
        for s in [a, b] {
            let _ = ai
                .write(&mut Seat::new(&mut w, P0))
                .claim(s, Role::Scout, Some(target));
        }
        let mut events = Vec::new();
        ai.send(
            &mut Seat::new(&mut w, P0),
            f4x_core::world::Command::GoTo {
                units: vec![walker],
                to: at(5, 9),
            },
            &mut events,
        )
        .expect("the walker can walk");
        assert_eq!(
            revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut events),
            0
        );
        assert!(ai.tasks(&w).roles.is(a, Role::Scout));
        assert!(ai.tasks(&w).roles.is(b, Role::Scout));
        assert_eq!(ai.tasks(&w).roles.crossing_of(b), None);
        assert_eq!(ai.tasks(&w).roles.crossing_of(a), None);
        w.reveal_map(P0);
        assert_eq!(
            revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut events),
            2
        );
        assert!(!ai.tasks(&w).roles.is(a, Role::Scout));
        assert!(!ai.tasks(&w).roles.is(b, Role::Scout));
        assert_eq!(ai.tasks(&w).roles.crossing_of(b), None);
        let view = f4x_core::player::view::PlayerView::new(&w, P0);
        assert!(!view.unit_has_order(walker));
        assert_eq!(ai.missions_reset, 2);
    }

    #[test]
    fn a_unit_that_lost_its_walk_is_sent_on_to_the_target_in_the_registry() {
        use crate::roles::Role;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let target = at(5, 9);
        let scout = spawn(&mut w, P0, at(9, 7), 104, 1)[0];
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let serial = f4x_core::player::view::PlayerView::new(&w, P0).serial_of(scout);
        assert!(
            !f4x_core::player::view::PlayerView::new(&w, P0).explored(target),
            "unexplored ground to scout"
        );
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(serial, Role::Scout, Some(target));
        let view = f4x_core::player::view::PlayerView::new(&w, P0);
        assert!(!view.unit_has_order(scout), "no walk");
        let mut events = Vec::new();
        assert_eq!(
            revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut events),
            0,
            "not given up"
        );
        assert!(ai.tasks(&w).roles.is(serial, Role::Scout));
        let view = f4x_core::player::view::PlayerView::new(&w, P0);
        assert!(
            view.unit_has_order(scout) || view.own_position(scout) != Some(at(9, 7)),
            "walking again: {events:?}"
        );
    }

    #[test]
    fn a_ship_that_arrived_at_its_scouting_target_keeps_the_role_and_puts_its_party_ashore() {
        use crate::roles::Role;
        use f4x_def::half_int::HalfInt;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let sea = at(27, 9);
        let boat = spawn(&mut w, P0, sea, 36 /* galley */, 1)[0];
        let walker = spawn(&mut w, P0, sea, 104 /* high_men_spearmen */, 1)[0];
        w.explore(P0, sea, HalfInt::from_raw(3));
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let view = f4x_core::player::view::PlayerView::new(&w, P0);
        let (ship, rider) = (view.serial_of(boat), view.serial_of(walker));
        assert!(view.explored(sea), "arriving explored the target");
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(ship, Role::Scout, Some(sea));
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(rider, Role::SeaParty, None);
        ai.sea_scouting = true;
        assert_eq!(
            revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new()),
            0
        );
        assert!(
            ai.tasks(&w).roles.is(ship, Role::Scout),
            "the ship goes on scouting"
        );
        crate::scout::scout(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(
            !ai.tasks(&w).roles.is(rider, Role::SeaParty),
            "the rider went ashore"
        );
        assert_ne!(w.units().unit_position(walker), Some(sea));
    }

    #[test]
    fn a_unit_whose_target_is_on_the_other_plane_is_tagged_with_a_plane_crossing() {
        use crate::roles::{Crossing, Role};
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let mut target = at(5, 9);
        target.plane = f4x_core::map::Plane::Myrror;
        let scout = spawn(&mut w, P0, at(9, 7), 104, 1)[0];
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let view = f4x_core::player::view::PlayerView::new(&w, P0);
        let serial = view.serial_of(scout);
        assert!(!view.explored(target));
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(serial, Role::Scout, Some(target));
        let mut events = Vec::new();
        assert_eq!(
            revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut events),
            0
        );
        assert_eq!(
            ai.tasks(&w).roles.crossing_of(serial),
            Some(Crossing::Plane)
        );
        assert_eq!(
            ai.tasks(&w).roles.needing(Crossing::Plane),
            vec![(serial, target)]
        );
        ai.write(&mut Seat::new(&mut w, P0))
            .set_target(serial, Role::Scout, Some(at(5, 9)));
        assert_eq!(ai.tasks(&w).roles.crossing_of(serial), None);
    }

    #[test]
    fn a_unit_with_planar_travel_shifts_itself_instead_of_waiting_for_a_crossing() {
        use crate::roles::Role;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let mut target = at(5, 9);
        target.plane = f4x_core::map::Plane::Myrror;
        let demon = spawn(&mut w, P0, at(9, 7), 171 /* shadow_demons */, 1)[0];
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let serial = f4x_core::player::view::PlayerView::new(&w, P0).serial_of(demon);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(serial, Role::Scout, Some(target));
        let mut events = Vec::new();
        revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(
            ai.tasks(&w).roles.crossing_of(serial),
            None,
            "no crossing to wait for"
        );
        assert_eq!(
            w.units().unit_position(demon).map(|p| p.plane),
            Some(f4x_core::map::Plane::Myrror),
            "it is across"
        );
    }

    #[test]
    fn a_settler_with_no_walk_to_its_site_waits_for_a_ship_and_keeps_the_site() {
        use crate::roles::{Crossing, Role};
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let site = crate::city_site::scan(&f4x_core::player::view::PlayerView::new(&w, P0))
            .into_iter()
            .find(|s| s.reach == crate::city_site::Reach::Sea)
            .expect("a site over the sea")
            .at;
        let settler = spawn(&mut w, P0, at(9, 7), 111 /* high_men_settlers */, 1)[0];
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let serial = f4x_core::player::view::PlayerView::new(&w, P0).serial_of(settler);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(serial, Role::Settle, Some(site));
        let mut events = Vec::new();
        assert_eq!(
            revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut events),
            0
        );
        assert_eq!(ai.tasks(&w).roles.crossing_of(serial), Some(Crossing::Sea));
        crate::expand::settlers(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(
            ai.tasks(&w).roles.target_of(serial, Role::Settle),
            Some(site),
            "{events:?}"
        );
        assert_eq!(
            ai.tasks(&w).roles.needing(Crossing::Sea),
            vec![(serial, site)]
        );
    }

    #[test]
    fn a_settler_keeps_a_site_it_can_reach_in_the_round_the_sites_are_looked_over() {
        use crate::roles::Role;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let settler = spawn(&mut w, P0, at(9, 7), 111 /* high_men_settlers */, 1)[0];
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let round = w.round();
        let view = f4x_core::player::view::PlayerView::new(&w, P0);
        let site = (ai.sites.refreshed(&view).iter())
            .find(|s| s.reach == crate::city_site::Reach::Land)
            .expect("a site on the land")
            .at;
        let serial = view.serial_of(settler);
        assert!(ai.sites.rebuilt_on(round));
        ai.write(&mut Seat::new(&mut w, P0))
            .claim(serial, Role::Settle, Some(site))
            .expect("a free settler");
        let given_up = revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(given_up, 0);
        assert_eq!(
            ai.tasks(&w).roles.target_of(serial, Role::Settle),
            Some(site)
        );
        assert!(ai.settler_failures().iter().all(|&(_, n)| n == 0));
    }

    #[test]
    fn a_settler_whose_site_a_rival_settled_first_is_given_up_for_that_reason() {
        use crate::roles::Role;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let site = at(ENEMY_CITY.0, ENEMY_CITY.1);
        let settler = spawn(&mut w, P0, at(9, 7), 111 /* high_men_settlers */, 1)[0];
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let serial = f4x_core::player::view::PlayerView::new(&w, P0).serial_of(settler);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(serial, Role::Settle, Some(site));
        assert_eq!(
            revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new()),
            1
        );
        let said: Vec<_> = ai
            .settler_failures()
            .into_iter()
            .filter(|&(_, n)| n > 0)
            .collect();
        assert_eq!(said, [("site settled by someone else", 1)]);
    }

    #[test]
    fn a_settler_whose_site_cannot_take_a_city_loses_the_role_with_the_site() {
        use crate::roles::Role;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let site = at(COAST_CITY.0 + 1, COAST_CITY.1);
        let settler = spawn(&mut w, P0, at(9, 7), 111 /* high_men_settlers */, 1)[0];
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let serial = f4x_core::player::view::PlayerView::new(&w, P0).serial_of(settler);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(serial, Role::Settle, Some(site));
        assert_eq!(
            revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new()),
            1
        );
        assert_eq!(
            ai.tasks(&w).roles.role_of(serial),
            Some(Role::AwaitingOrders)
        );
        assert!(ai.tasks(&w).roles.targets(Role::Settle).is_empty());
    }

    #[test]
    fn an_engineer_and_an_escort_that_lost_their_walk_are_sent_on() {
        use crate::roles::Role;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let site = crate::city_site::scan(&f4x_core::player::view::PlayerView::new(&w, P0))
            .first()
            .expect("a site")
            .at;
        let engineer = spawn(&mut w, P0, at(9, 7), 110 /* high_men_engineers */, 1)[0];
        let charge = spawn(&mut w, P0, at(9, 6), 104, 1)[0];
        let escort = spawn(&mut w, P0, at(7, 6), 104, 1)[0];
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let view = f4x_core::player::view::PlayerView::new(&w, P0);
        let (e, c, s) = (
            view.serial_of(engineer),
            view.serial_of(charge),
            view.serial_of(escort),
        );
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(e, Role::Road, Some(at(5, 9)));
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(c, Role::Settle, Some(site));
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(s, Role::Escort, None);
        ai.write(&mut Seat::new(&mut w, P0))
            .group(&[s], Role::Escort, 1, Some(c));
        let mut events = Vec::new();
        assert_eq!(
            revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut events),
            0
        );
        let view = f4x_core::player::view::PlayerView::new(&w, P0);
        let moved = |u| view.unit_has_order(u) || view.own_position(u) != Some(at(9, 7));
        assert!(moved(engineer), "the engineer walks again");
        assert_eq!(view.own_position(escort), Some(at(7, 6)));
        repair_escorts(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        let view = f4x_core::player::view::PlayerView::new(&w, P0);
        assert!(
            view.unit_has_order(escort) || view.own_position(escort) != Some(at(7, 6)),
            "the escort follows its charge"
        );
        assert!(ai.tasks(&w).roles.is(s, Role::Escort));
    }

    #[test]
    fn a_march_of_an_old_save_is_given_a_square_beside_its_target() {
        use crate::roles::Role;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let target = at(4, 4);
        let unit = spawn(&mut w, P0, at(8, 9), 113 /* high_men_paladins */, 1)[0];
        let mut ai = Ai::new(P0);
        let serial = f4x_core::player::view::PlayerView::new(&w, P0).serial_of(unit);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(serial, Role::March, Some(target));
        revalidate(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let view = f4x_core::player::view::PlayerView::new(&w, P0);
        let tasks = ai.tasks(&w);
        assert_eq!(tasks.roles.objective_of(serial, Role::March), Some(target));
        let from = tasks.roles.target_of(serial, Role::March);
        assert!(
            from.is_some_and(|p| view.distance(p, target) == Some(1)),
            "{from:?}"
        );
        assert!(view.unit_has_order(unit) || view.own_position(unit) != Some(at(8, 9)));
    }
}
