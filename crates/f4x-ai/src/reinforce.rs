//! Soldiers sent to under-defended cities.

use f4x_core::map::Position;
use f4x_core::world::Event;

use crate::roles::Role;
use crate::view::{fighting_strength, is_fighter, unit_strength, ReachCache};
use crate::Ai;
use f4x_master::Seat;

pub fn run(ai: &mut Ai, game: &mut Seat, threatened: &[(Position, f32)], events: &mut Vec<Event>) {
    release(ai, game, threatened);
    keep_home(ai, game, threatened);
    let mut pool = crate::dispatch::soldiers(&game.view(), |roles, s| roles.is_free(s));
    let needs: Vec<(Position, f32)> = {
        let view = game.view();
        let tasks = view.tasks();
        let mut cities: Vec<Position> = view.my_cities().into_iter().map(|(_, p)| p).collect();
        cities.sort_by_key(|p| (p.plane as u8, p.y, p.x));
        cities
            .into_iter()
            .filter_map(|city| {
                let fighters: Vec<hecs::Entity> = view
                    .garrison(city)
                    .into_iter()
                    .filter(|&u| is_fighter(&view, u))
                    .collect();
                let coming: Vec<hecs::Entity> = tasks
                    .roles
                    .members(Role::Reinforce)
                    .into_iter()
                    .filter(|&s| tasks.roles.target_of(s, Role::Reinforce) == Some(city))
                    .filter_map(|s| view.my_unit(s))
                    .filter(|&u| view.own_position(u) != Some(city))
                    .collect();
                let held: f32 = fighters
                    .iter()
                    .chain(&coming)
                    .map(|&u| unit_strength(&view, u))
                    .sum();
                let peace = crate::garrison::wanted_strength(&view, city, game.round()) - held;
                let danger = threatened
                    .iter()
                    .find(|&&(p, _)| p == city)
                    .map_or(0.0, |&(_, short)| short - fighting_strength(&view, &coming));
                let need = peace.max(danger);
                (need > 0.0).then_some((city, need))
            })
            .collect()
    };
    let mut reached = ReachCache::default();
    let mut sent_to: Vec<(Position, usize)> = Vec::new();
    for (city, mut need) in needs {
        let order: Vec<hecs::Entity> = {
            let view = game.view();
            let mut near: Vec<(u32, f4x_core::world::serial::Serial, hecs::Entity)> = pool
                .iter()
                .copied()
                .filter(|&u| view.own_position(u) != Some(city))
                .filter_map(|u| {
                    let d = view.distance(view.own_position(u)?, city)?;
                    Some((d, view.serial_of(u), u))
                })
                .collect();
            near.sort_by_key(|&(d, serial, _)| (d, serial));
            near.into_iter().map(|(_, _, u)| u).collect()
        };
        let (walkers, sailors): (Vec<hecs::Entity>, Vec<hecs::Entity>) = {
            let view = game.view();
            order
                .into_iter()
                .partition(|&u| reached.can_reach(&view, &[u], city))
        };
        let by_sea: Vec<hecs::Entity> = {
            let view = game.view();
            sailors
                .into_iter()
                .filter(|&u| {
                    view.is_walker(u)
                        && crate::view::is_coastal(&view, city)
                        && view.own_position(u).is_some_and(|p| p.plane == city.plane)
                })
                .collect()
        };
        for (unit, sails) in walkers
            .into_iter()
            .map(|u| (u, false))
            .chain(by_sea.into_iter().map(|u| (u, true)))
        {
            if need <= 0.0 {
                break;
            }
            let cap = crate::garrison::city_cap(&game.view(), city);
            let on_the_way = sent_to
                .iter()
                .find(|(p, _)| *p == city)
                .map_or(0, |&(_, n)| n);
            if game.view().garrison(city).len() + on_the_way >= cap {
                break;
            }
            let strength = unit_strength(&game.view(), unit);
            let serial = game.view().serial_of(unit);
            if ai
                .write(game)
                .claim(serial, Role::Reinforce, Some(city))
                .is_err()
            {
                continue;
            }
            if !sails {
                if let Err(why) = ai.walk(game, vec![unit], events) {
                    if !why.is_no_room() {
                        ai.write(game).release(serial, Role::Reinforce);
                        continue;
                    }
                }
            }
            if sails {
                ai.write(game)
                    .set_crossing(serial, Some(crate::roles::Crossing::Sea));
            }
            need -= strength;
            pool.retain(|&u| u != unit);
            match sent_to.iter_mut().find(|(p, _)| *p == city) {
                Some((_, n)) => *n += 1,
                None => sent_to.push((city, 1)),
            }
        }
    }
}

fn release(ai: &mut Ai, game: &mut Seat, threatened: &[(Position, f32)]) {
    let done: Vec<_> = {
        let view = game.view();
        let tasks = view.tasks();
        let cities: Vec<Position> = view.my_cities().into_iter().map(|(_, p)| p).collect();
        view.my_units()
            .into_iter()
            .filter_map(|u| {
                let serial = view.serial_of(u);
                let to = tasks.roles.target_of(serial, Role::Reinforce)?;
                let arrived = view.own_position(u) == Some(to);
                let danger = threatened.iter().any(|&(p, _)| p == to);
                (!cities.contains(&to) || (arrived && !danger)).then_some(serial)
            })
            .collect()
    };
    for serial in done {
        ai.write(game).release(serial, Role::Reinforce);
    }
}

fn keep_home(ai: &mut Ai, game: &mut Seat, threatened: &[(Position, f32)]) {
    let free = crate::dispatch::soldiers(&game.view(), |roles, s| roles.is_free(s));
    let staying: Vec<_> = {
        let view = game.view();
        free.into_iter()
            .filter_map(|u| {
                let at = view.own_position(u)?;
                threatened
                    .iter()
                    .any(|&(p, _)| p == at)
                    .then(|| (view.serial_of(u), at))
            })
            .collect()
    };
    for (serial, at) in staying {
        crate::go_on(ai.write(game).claim(serial, Role::Reinforce, Some(at)));
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, COAST_CITY, INLAND_CITY, P0, P1};
    use f4x_core::player::view::PlayerView;
    use f4x_core::world::Command;
    use f4x_master::Game;

    fn run(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
        let threatened = crate::military::threats(&game.view());
        super::run(ai, game, &threatened, events);
    }

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn two_cities(n: usize) -> Result<(Game, Ai), Box<dyn std::error::Error>> {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let events = w.command(Command::FoundCity {
            owner: P0,
            pos: at(INLAND_CITY.0, INLAND_CITY.1),
            name: "Inland".into(),
            race: w.content().rules.races.id_numbered(8 /* high_men */),
            population: 8,
        });
        assert!(!events.iter().any(|e| matches!(e, Event::Rejected(_))));
        spawn(
            &mut w,
            P0,
            at(COAST_CITY.0, COAST_CITY.1),
            104, /* high_men_spearmen */
            n,
        );
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        Ok((w, ai))
    }

    #[test]
    fn an_empty_city_is_sent_a_soldier_from_the_pool_and_only_one() -> TestResult {
        let (mut w, mut ai) = two_cities(4)?;
        let inland = at(INLAND_CITY.0, INLAND_CITY.1);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(ai.tasks(&w).roles.targets(Role::Reinforce), vec![inland]);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(ai.tasks(&w).roles.count(Role::Reinforce), 1);
        Ok(())
    }

    #[test]
    fn a_soldier_that_has_arrived_is_released() -> TestResult {
        let (mut w, mut ai) = two_cities(4)?;
        let inland = at(INLAND_CITY.0, INLAND_CITY.1);
        let unit = spawn(&mut w, P0, inland, 104, 1)[0];
        let serial = PlayerView::new(&w, P0).serial_of(unit);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(serial, Role::Reinforce, Some(inland));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(!ai.tasks(&w).roles.is(serial, Role::Reinforce));
        Ok(())
    }

    fn besieged() -> (Game, Vec<hecs::Entity>) {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, at(10, 6), 104 /* high_men_spearmen */, 1);
        spawn(&mut w, P1, at(8, 6), 105 /* high_men_swordsmen */, 5);
        let spare = spawn(&mut w, P0, at(6, 3), 105, 3);
        w.make_contact(P0, P1);
        w.declare_war(P0, P1);
        (w, spare)
    }

    #[test]
    fn a_stronger_enemy_near_a_city_brings_the_spare_soldiers_into_it() {
        let (mut w, spare) = besieged();
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let view = PlayerView::new(&w, P0);
        for &u in &spare {
            assert!(view.unit_has_order(u));
            assert_eq!(
                ai.tasks(&w)
                    .roles
                    .target_of(view.serial_of(u), Role::Reinforce),
                Some(at(10, 6))
            );
        }
    }

    #[test]
    fn the_free_soldiers_of_a_threatened_city_stay_in_it() {
        let (mut w, _) = besieged();
        let extra = spawn(&mut w, P0, at(10, 6), 105, 2);
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let view = PlayerView::new(&w, P0);
        let held = extra
            .iter()
            .filter(|&&u| {
                ai.tasks(&w).roles.is(view.serial_of(u), Role::Reinforce)
                    || ai.tasks(&w).roles.is(view.serial_of(u), Role::Garrison)
            })
            .count();
        assert_eq!(held, 2);
        assert!(!extra
            .iter()
            .any(|&u| ai.tasks(&w).roles.is_free(view.serial_of(u))));
    }

    fn overseas() -> Result<(Game, Vec<hecs::Entity>), Box<dyn std::error::Error>> {
        use crate::testworld::ENEMY_CITY;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let far = {
            let view = PlayerView::new(&w, P0);
            crate::naval::landing(&view, at(ENEMY_CITY.0, ENEMY_CITY.1))
                .ok_or("a shore on the far island")?
                .0
        };
        let soldiers = spawn(&mut w, P0, far, 104 /* high_men_spearmen */, 2);
        Ok((w, soldiers))
    }

    #[test]
    fn soldiers_across_the_sea_are_tagged_for_a_ship_when_no_walker_is_there() -> TestResult {
        let (mut w, overseas) = overseas()?;
        let city = at(COAST_CITY.0, COAST_CITY.1);
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let view = PlayerView::new(&w, P0);
        let tagged: Vec<_> = overseas
            .iter()
            .filter(|&&u| {
                ai.tasks(&w).roles.crossing_of(view.serial_of(u))
                    == Some(crate::roles::Crossing::Sea)
            })
            .collect();
        assert_eq!(tagged.len(), 1, "one soldier is what the city wants");
        assert_eq!(
            ai.tasks(&w)
                .roles
                .target_of(view.serial_of(*tagged[0]), Role::Reinforce),
            Some(city)
        );
        Ok(())
    }

    #[test]
    fn a_walker_in_reach_is_sent_before_anyone_is_tagged_for_a_ship() -> TestResult {
        let (mut w, overseas) = overseas()?;
        let walker = spawn(&mut w, P0, at(8, 6), 104, 1)[0];
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let view = PlayerView::new(&w, P0);
        assert_eq!(
            ai.tasks(&w)
                .roles
                .target_of(view.serial_of(walker), Role::Reinforce),
            Some(at(COAST_CITY.0, COAST_CITY.1))
        );
        assert_eq!(ai.tasks(&w).roles.crossing_of(view.serial_of(walker)), None);
        assert!(overseas.iter().all(|&u| ai
            .tasks(&w)
            .roles
            .crossing_of(view.serial_of(u))
            .is_none()));
        Ok(())
    }
}
