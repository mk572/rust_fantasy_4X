//! Wounded units rest.

use crate::lever::Levered;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::world::serial::Serial;
use f4x_core::world::{Command, Event};

use crate::roles::Role;
use crate::view::{distance, is_fighter};
use crate::Ai;
use f4x_master::Seat;

pub(crate) fn needs_rest(view: &PlayerView, unit: hecs::Entity) -> bool {
    let (hits, max) = view.unit_hits(unit);
    max > 0 && hits * 100 < max * view.levers().care.rest_percent
}

#[derive(Debug, Clone, Copy)]
struct Choice {
    to: Position,
    healer: Option<Serial>,
}

pub fn run(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let me = ai.player;
    let (mended, wounded): (Vec<hecs::Entity>, Vec<hecs::Entity>) = {
        let view = game.view();
        let tasks = view.tasks();
        let (mut mended, mut wounded) = (Vec::new(), Vec::new());
        for u in view.my_units() {
            let serial = view.serial_of(u);
            let role = tasks.roles.role_of(serial);
            if !needs_rest(&view, u) {
                if role == Some(Role::Rest) {
                    mended.push(u);
                }
                continue;
            }
            let busy = role.is_some_and(|r| {
                !(r.is_base() || matches!(r, Role::Raid | Role::March | Role::Rest))
            });
            let sheltered = role != Some(Role::Rest)
                && view.own_position(u).is_some_and(|p| {
                    view.city_at(p)
                        .is_some_and(|c| view.city_owner(c) == Some(me))
                });
            if is_fighter(&view, u) && !busy && !sheltered {
                wounded.push(u);
            }
        }
        (mended, wounded)
    };
    for unit in mended {
        let serial = game.view().serial_of(unit);
        ai.write(game).release(serial, Role::Rest);
        ai.order(game, Command::ClearOrders { units: vec![unit] }, events);
    }
    for unit in wounded {
        let Some(choice) = choose(&game.view(), unit) else {
            continue;
        };
        rest(ai, game, unit, choice, events);
    }
}

fn rest(ai: &mut Ai, game: &mut Seat, unit: hecs::Entity, choice: Choice, events: &mut Vec<Event>) {
    let (serial, at, ordered) = {
        let view = game.view();
        (
            view.serial_of(unit),
            view.own_position(unit),
            view.unit_has_order(unit),
        )
    };
    let same = {
        let tasks = ai.tasks(game);
        tasks.roles.target_of(serial, Role::Rest) == Some(choice.to)
            && tasks.roles.with_of(serial) == choice.healer
    };
    if same && (ordered || at == Some(choice.to)) {
        return;
    }
    ai.write(game).release_many(&[serial], Role::Raid);
    ai.write(game).release_many(&[serial], Role::March);
    if ai
        .write(game)
        .claim(serial, Role::Rest, Some(choice.to))
        .is_err()
    {
        return;
    }
    ai.write(game).unboard(serial);
    if let Some(healer) = choice.healer {
        ai.write(game).tie(serial, healer);
    }
    if ordered {
        ai.order(game, Command::ClearOrders { units: vec![unit] }, events);
    }
    if at == Some(choice.to) {
        return;
    }
    if let Err(why) = ai.walk(game, vec![unit], events) {
        if let (false, Some(here)) = (why.is_no_room(), at) {
            ai.write(game).unboard(serial);
            ai.write(game).set_target(serial, Role::Rest, Some(here));
        }
    }
}

fn choose(view: &PlayerView, unit: hecs::Entity) -> Option<Choice> {
    let at = view.own_position(unit)?;
    let care = view.levers().care;
    let enemies = enemies_around(view, at, care.rest_enemy_near);
    let gap = |p: Position| {
        enemies
            .iter()
            .filter_map(|&e| distance(view, p, e))
            .min()
            .unwrap_or(u32::MAX)
    };
    let here = gap(at);
    let safer = |p: Position| enemies.is_empty() || gap(p) > here;
    let mut reached = crate::view::ReachCache::default();
    let mut open = |p: Position| {
        p == at || (view.garrison(p).len() < view.max_tile() && reached.can_reach(view, &[unit], p))
    };
    let near = |p: Position| distance(view, at, p).map(|d| (d, p.y, p.x));
    let healer = view
        .my_units()
        .into_iter()
        .filter(|&u| u != unit && view.unit_is_healer(u) && !needs_rest(view, u))
        .filter_map(|u| Some((view.own_position(u)?, view.serial_of(u))))
        .filter(|&(p, _)| near(p).is_some_and(|k| k.0 <= care.healer_range))
        .filter(|&(p, _)| safer(p) && open(p))
        .min_by_key(|&(p, s)| (near(p), s));
    if let Some((to, serial)) = healer {
        return Some(Choice {
            to,
            healer: Some(serial),
        });
    }
    let city = view
        .my_cities()
        .into_iter()
        .map(|(_, p)| p)
        .filter(|&p| near(p).is_some_and(|k| k.0 <= care.rest_city_range))
        .filter(|&p| safer(p) && open(p))
        .min_by_key(|&p| near(p));
    let to = match city {
        Some(city) => city,
        None if enemies.is_empty() => at,
        None => out_of_range(view, at, care.rest_enemy_near, &mut open).unwrap_or(at),
    };
    Some(Choice { to, healer: None })
}

fn enemies_around(view: &PlayerView, at: Position, range: i32) -> Vec<Position> {
    (-range..=range)
        .flat_map(|dy| (-range..=range).map(move |dx| (dx, dy)))
        .filter_map(|(dx, dy)| view.shift(at, dx, dy))
        .filter(|&p| view.hostile_at(p).is_some_and(|units| !units.is_empty()))
        .collect()
}

fn out_of_range(
    view: &PlayerView,
    at: Position,
    range: i32,
    open: &mut impl FnMut(Position) -> bool,
) -> Option<Position> {
    (1..=range * 2).find_map(|ring| {
        (-ring..=ring)
            .flat_map(|dy| (-ring..=ring).map(move |dx| (dx, dy)))
            .filter(|&(dx, dy)| dx.abs().max(dy.abs()) == ring)
            .filter_map(|(dx, dy)| view.shift(at, dx, dy))
            .filter(|&p| {
                view.city_at(p).is_none()
                    && !view.has_lair(p)
                    && enemies_around(view, p, range).is_empty()
            })
            .find(|&p| open(p))
    })
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, COAST_CITY, P0, P1};
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_unit_below_sixty_percent_rests_and_one_above_does_not() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let u = spawn(&mut w, P0, at(5, 5), 113 /* high_men_paladins */, 1)[0];
        assert!(!needs_rest(&PlayerView::new(&w, P0), u));
        let (_, max) = PlayerView::new(&w, P0).unit_hits(u);
        w.scenario_set_hurt(u, max * 2 / 5 + 1);
        assert!(needs_rest(&PlayerView::new(&w, P0), u));
        w.scenario_set_hurt(u, max / 5);
        assert!(!needs_rest(&PlayerView::new(&w, P0), u));
        Ok(())
    }

    #[test]
    fn a_wounded_unit_in_the_field_walks_home_and_drops_its_raid() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let u = spawn(&mut w, P0, at(5, 5), 113 /* high_men_paladins */, 1)[0];
        let (_, max) = PlayerView::new(&w, P0).unit_hits(u);
        w.scenario_set_hurt(u, max * 3 / 4);
        let serial = PlayerView::new(&w, P0).serial_of(u);
        let mut ai = Ai::new(P0);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(serial, crate::roles::Role::Raid, None);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(
            !ai.tasks(&w).roles.any(crate::roles::Role::Raid),
            "the raid is dropped"
        );
        assert!(
            PlayerView::new(&w, P0).unit_has_order(u),
            "it is on its way"
        );
        Ok(())
    }

    #[test]
    fn a_wounded_unit_far_from_every_city_or_over_the_sea_mends_where_it_stands() -> TestResult {
        use crate::testworld::ENEMY_CITY;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let spot = at(ENEMY_CITY.0 + 1, ENEMY_CITY.1 + 2);
        let u = spawn(&mut w, P0, spot, 113 /* high_men_paladins */, 1)[0];
        let (_, max) = PlayerView::new(&w, P0).unit_hits(u);
        w.scenario_set_hurt(u, max * 3 / 4);
        run(
            &mut Ai::new(P0),
            &mut Seat::new(&mut w, P0),
            &mut Vec::new(),
        );
        assert!(
            !PlayerView::new(&w, P0).unit_has_order(u),
            "no retreat that needs a ship or is further than {} squares",
            w.levers().care.rest_city_range
        );
        Ok(())
    }

    #[test]
    fn a_wounded_unit_in_a_city_stays_to_mend() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let city = at(COAST_CITY.0, COAST_CITY.1);
        let u = spawn(&mut w, P0, city, 113 /* high_men_paladins */, 1)[0];
        let (_, max) = PlayerView::new(&w, P0).unit_hits(u);
        w.scenario_set_hurt(u, max * 3 / 4);
        run(
            &mut Ai::new(P0),
            &mut Seat::new(&mut w, P0),
            &mut Vec::new(),
        );
        assert!(!PlayerView::new(&w, P0).unit_has_order(u));
        Ok(())
    }

    #[test]
    fn a_wounded_unit_is_not_sent_to_a_full_city_and_not_ordered_twice() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let city = at(COAST_CITY.0, COAST_CITY.1);
        let u = spawn(&mut w, P0, at(5, 5), 113 /* high_men_paladins */, 1)[0];
        let (_, max) = PlayerView::new(&w, P0).unit_hits(u);
        w.scenario_set_hurt(u, max * 3 / 4);
        let room = PlayerView::new(&w, P0).max_tile();
        spawn(&mut w, P0, city, 104 /* high_men_spearmen */, room);
        run(
            &mut Ai::new(P0),
            &mut Seat::new(&mut w, P0),
            &mut Vec::new(),
        );
        assert!(
            !PlayerView::new(&w, P0).unit_has_order(u),
            "no room: it stays"
        );
        for _ in 0..3 {
            let last = w.units().units_at(city).pop().ok_or("a unit in the city")?;
            w.cheat_remove_unit(last);
        }
        let mut events = Vec::new();
        let mut ai = Ai::new(P0);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert!(PlayerView::new(&w, P0).unit_has_order(u));
        let before = events.len();
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        assert_eq!(events.len(), before, "the order is not given again");
        Ok(())
    }

    fn wounded(w: &mut Game, spot: Position) -> (hecs::Entity, Serial) {
        let u = spawn(w, P0, spot, 113 /* high_men_paladins */, 1)[0];
        let (_, max) = PlayerView::new(w, P0).unit_hits(u);
        w.scenario_set_hurt(u, max * 3 / 4);
        (u, PlayerView::new(w, P0).serial_of(u))
    }

    fn resting(ai: &Ai, w: &Game, unit: Serial) -> Option<(Position, Option<Serial>)> {
        let tasks = ai.tasks(w);
        let to = tasks.roles.target_of(unit, Role::Rest)?;
        Some((to, tasks.roles.with_of(unit)))
    }

    #[test]
    fn a_wounded_unit_with_nowhere_to_go_rests_where_it_is_until_it_has_mended() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        use crate::testworld::ENEMY_CITY;
        let spot = at(ENEMY_CITY.0 + 1, ENEMY_CITY.1 + 2);
        let (u, serial) = wounded(&mut w, spot);
        let mut ai = Ai::new(P0);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(resting(&ai, &w, serial), Some((spot, None)));
        assert!(!PlayerView::new(&w, P0).unit_has_order(u));
        w.scenario_set_hurt(u, 0);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(!ai.tasks(&w).roles.any(Role::Rest));
    }

    #[test]
    fn a_wounded_unit_goes_to_a_healer_before_a_city_and_follows_it() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let spot = at(7, 6);
        let (u, serial) = wounded(&mut w, spot);
        let healer = spawn(&mut w, P0, at(5, 6), 7 /* healer */, 1)[0];
        let tied = PlayerView::new(&w, P0).serial_of(healer);
        let mut ai = Ai::new(P0);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(resting(&ai, &w, serial), Some((at(5, 6), Some(tied))));
        w.cheat_move_unit(healer, at(5, 8));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(resting(&ai, &w, serial), Some((at(5, 8), Some(tied))));
        let view = PlayerView::new(&w, P0);
        assert!(
            view.own_position(u) == Some(at(5, 8)) || view.unit_destination(u) == Some(at(5, 8))
        );
        Ok(())
    }

    #[test]
    fn a_wounded_unit_with_an_enemy_near_and_no_safer_refuge_gets_out_of_range() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let spot = at(6, 6);
        let enemy = at(8, 6);
        spawn(&mut w, P1, enemy, 104 /* high_men_spearmen */, 1);
        w.make_contact(P0, P1);
        w.declare_war(P0, P1);
        let (_, serial) = wounded(&mut w, spot);
        let mut ai = Ai::new(P0);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let range = w.levers().care.rest_enemy_near;
        let (to, healer) = resting(&ai, &w, serial).ok_or("it rests")?;
        assert_eq!(healer, None);
        let away = PlayerView::new(&w, P0)
            .distance(to, enemy)
            .ok_or("one plane")?;
        assert!(i64::from(away) > i64::from(range), "{to:?}");
        Ok(())
    }

    #[test]
    fn a_wounded_unit_with_an_enemy_near_takes_the_city_that_lies_away_from_it() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let spot = at(7, 6);
        spawn(&mut w, P1, at(5, 6), 104 /* high_men_spearmen */, 1);
        w.make_contact(P0, P1);
        w.declare_war(P0, P1);
        let (_, serial) = wounded(&mut w, spot);
        let mut ai = Ai::new(P0);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let city = at(COAST_CITY.0, COAST_CITY.1);
        assert_eq!(resting(&ai, &w, serial), Some((city, None)));
    }
}
