//! Taking a guarded tower no single stack can take (`docs/ai-design.md` 4): several stacks gather beside
//! it and attack one after another in the same turn. Guards that fall stay dead; their wounds heal.

use crate::assembly;
use crate::lever::Levered;
use crate::rank::Rank;
use crate::roles::Role;
use crate::site::{expected_vs, live, unarmed_share};
use crate::view::{distance, unit_strength};
use crate::Ai;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::unit::travel::Travel;
use f4x_core::world::serial::Serial;
use f4x_core::world::Event;
use f4x_master::Seat;

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Siege {
    pub site: Position,
    since: u32,
    /// What the guards were worth when it began.
    guards: f32,
    /// What the besiegers were worth then.
    force: f32,
    /// The turn the attack began.
    storm: Option<u32>,
}

/// What stacks that attack one after another are worth against one enemy: each does harm in proportion to
/// the square of its strength, so the squares add up.
fn in_waves(each: &[f32], stack: usize) -> f32 {
    each.chunks(stack.max(1))
        .map(|wave| wave.iter().sum::<f32>().powi(2))
        .sum::<f32>()
        .sqrt()
}

fn strengths(view: &PlayerView, units: &[hecs::Entity]) -> Vec<f32> {
    let mut each: Vec<f32> = units.iter().map(|&u| unit_strength(view, u)).collect();
    each.sort_by(|a, b| b.rank_cmp(a));
    each
}

fn worth(view: &PlayerView, units: &[hecs::Entity]) -> f32 {
    in_waves(&strengths(view, units), view.max_battle_side())
}

fn needed(ai: &Ai, view: &PlayerView, site: Position, units: &[hecs::Entity]) -> f32 {
    let lost = ai
        .site_losses
        .iter()
        .find(|&&(p, _)| p == site)
        .map_or(0.0, |&(_, lost)| lost * view.levers().sites.retry_edge);
    (expected_vs(view, site, unarmed_share(view, units)) * view.levers().attack.attack_force)
        .max(lost)
}

fn squares(view: &PlayerView, site: Position) -> Vec<Position> {
    crate::military::neighbours(view, site)
        .into_iter()
        .filter(|&p| {
            view.hostile_at(p).is_none_or(|u| u.is_empty())
                && view.city_at(p).is_none()
                && !view.has_lair(p)
        })
        .collect()
}

/// The squares beside the site some of the units get to.
fn places(
    view: &PlayerView,
    travel: &Travel,
    site: Position,
    units: &[hecs::Entity],
) -> Vec<Position> {
    let mut found = squares(view, site);
    found.retain(|&p| travel.any_gets_to(view, units, &[p]));
    found
}

fn members(view: &PlayerView, site: Position) -> Vec<hecs::Entity> {
    let tasks = view.tasks();
    view.my_units()
        .into_iter()
        .filter(|&u| tasks.roles.objective_of(view.serial_of(u), Role::Raid) == Some(site))
        .collect()
}

/// The soldiers of `free` that join `held` before the site: the strongest within the shortest distance that
/// holds enough of them.
fn force_for(
    ai: &Ai,
    view: &PlayerView,
    travel: &Travel,
    site: Position,
    held: &[hecs::Entity],
    free: &[hecs::Entity],
) -> Option<Vec<hecs::Entity>> {
    let party = view.levers().sites.site_party;
    let goal = needed(ai, view, site, if held.is_empty() { free } else { held });
    if held.len() >= party && worth(view, held) >= goal {
        return Some(held.to_vec());
    }
    let beside = squares(view, site);
    let mut able: Vec<(u32, f32, hecs::Entity)> = free
        .iter()
        .copied()
        .filter(|&u| travel.any_gets_to(view, &[u], &beside))
        .filter_map(|u| {
            let far = distance(view, view.own_position(u)?, site)?;
            Some((far, unit_strength(view, u), u))
        })
        .collect();
    able.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then(b.1.rank_cmp(&a.1))
            .then(view.serial_of(a.2).cmp(&view.serial_of(b.2)))
    });
    let side = view.max_battle_side();
    let own = strengths(view, held);
    let enough = |more: &[(u32, f32, hecs::Entity)]| {
        let mut each = own.clone();
        each.extend(more.iter().map(|&(_, s, _)| s));
        each.sort_by(|a, b| b.rank_cmp(a));
        each.len() >= party && in_waves(&each, side) >= goal
    };
    let fewest = |able: &[(u32, f32, hecs::Entity)]| {
        let (mut low, mut high) = (0, able.len());
        while low < high {
            let middle = (low + high) / 2;
            if enough(&able[..middle]) {
                high = middle;
            } else {
                low = middle + 1;
            }
        }
        high
    };
    if !enough(&able) {
        return None;
    }
    able.truncate(fewest(&able));
    able.sort_by(|a, b| {
        b.1.rank_cmp(&a.1)
            .then(view.serial_of(a.2).cmp(&view.serial_of(b.2)))
    });
    able.truncate(fewest(&able));
    let mut force = held.to_vec();
    force.extend(able.into_iter().map(|(.., u)| u));
    Some(force)
}

fn next(ai: &Ai, view: &PlayerView, travel: &Travel) -> Option<Siege> {
    let round = view.round();
    let levers = view.levers();
    let free = crate::dispatch::soldiers(view, |roles, s| roles.is_free(s));
    let every_front = levers.attack.most_fronts * levers.attack.front_soldiers;
    let bound = view.tasks().roles.objectives(Role::Raid);
    let towers = view.towers();
    let open_on = |plane| {
        towers
            .iter()
            .any(|&(p, intact)| !intact && p.plane == plane)
    };
    let mut found: Vec<(usize, Position, f32)> = towers
        .iter()
        .copied()
        .filter(|&(p, intact)| {
            intact
                && !open_on(p.plane)
                && !bound.contains(&p)
                && (!ai.tower_blocked.contains(&p.plane) || free.len() >= every_front)
        })
        .filter_map(|(p, _)| {
            let force = force_for(ai, view, travel, p, &[], &free)?;
            Some((force.len(), p, worth(view, &force)))
        })
        .collect();
    found.sort_by_key(|&(n, p, _)| (n, p.plane as u8, p.y, p.x));
    found.first().map(|&(_, site, force)| Siege {
        site,
        since: round,
        guards: crate::site::expected(view, site),
        force,
        storm: None,
    })
}

/// Whether the siege of this site attacks now, one stack after another.
pub(crate) fn storms(ai: &mut Ai, view: &PlayerView, site: Position) -> bool {
    let round = view.round();
    let Some(siege) = ai.siege.filter(|s| s.site == site) else {
        return false;
    };
    if siege.storm == Some(round) {
        return true;
    }
    let all = members(view, site);
    let here: Vec<hecs::Entity> = all
        .iter()
        .copied()
        .filter(|&u| {
            view.own_position(u)
                .and_then(|p| distance(view, p, site))
                .is_some_and(|d| d <= 1)
                && view.unit_moves_left(u) > 0
        })
        .collect();
    let walking = all.iter().any(|&u| view.unit_has_order(u));
    let ready =
        worth(view, &here) >= needed(ai, view, site, &here) || (!walking && !here.is_empty());
    if ready {
        ai.siege = Some(Siege {
            storm: Some(round),
            ..siege
        });
    }
    ready
}

pub(crate) fn run(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    if game.view().wizard().is_none() {
        return;
    }
    let travel = Travel::of(&game.view(), ai.crossing);
    if ai.siege.is_none() {
        let view = game.view();
        if crate::phase::phase(&view) == crate::phase::Phase::Build {
            return;
        }
        ai.siege = next(ai, &view, &travel);
    }
    let Some(siege) = ai.siege else {
        return;
    };
    let site = siege.site;
    let force = {
        let view = game.view();
        let late = game.view().round().saturating_sub(siege.since)
            > view.levers().planning.plan_timeout_turns;
        let held = members(&view, site);
        let free = crate::dispatch::soldiers(&view, |roles, s| roles.is_free(s));
        (live(&view, site) && !late)
            .then(|| force_for(ai, &view, &travel, site, &held, &free))
            .flatten()
    };
    let Some(force) = force else {
        end(ai, game, siege);
        return;
    };
    gather(ai, game, &travel, site, &force, events);
    if members(&game.view(), site).is_empty() {
        end(ai, game, siege);
        ai.site_losses.push((site, siege.force));
    }
}

fn end(ai: &mut Ai, game: &mut Seat, siege: Siege) {
    ai.siege = None;
    let (bound, held) = {
        let view = game.view();
        let bound: Vec<Serial> = members(&view, siege.site)
            .into_iter()
            .map(|u| view.serial_of(u))
            .collect();
        let held = siege.storm.is_some()
            && live(&view, siege.site)
            && crate::site::expected(&view, siege.site) >= siege.guards;
        (bound, held)
    };
    if held {
        ai.site_losses.retain(|&(p, _)| p != siege.site);
        ai.site_losses.push((siege.site, siege.force));
    }
    ai.write(game).release_many(&bound, Role::Raid);
}

fn gather(
    ai: &mut Ai,
    game: &mut Seat,
    travel: &Travel,
    site: Position,
    force: &[hecs::Entity],
    events: &mut Vec<Event>,
) {
    let (mut free_places, idle) = {
        let view = game.view();
        let tasks = view.tasks();
        let beside = places(&view, travel, site, force);
        let rooms: Vec<(Position, usize)> = beside
            .iter()
            .map(|&p| {
                let coming = force
                    .iter()
                    .filter(|&&u| {
                        view.own_position(u) != Some(p)
                            && view.unit_has_order(u)
                            && tasks
                                .roles
                                .get(view.serial_of(u))
                                .is_some_and(|t| t.to == Some(p))
                    })
                    .count();
                let there = view.known_army_at(p).len();
                (p, view.max_tile().saturating_sub(there + coming))
            })
            .collect();
        let idle: Vec<(Position, hecs::Entity)> = force
            .iter()
            .filter_map(|&u| Some((view.own_position(u)?, u)))
            .filter(|&(at, u)| !beside.contains(&at) && !view.unit_has_order(u))
            .collect();
        (rooms, idle)
    };
    let here: Vec<(hecs::Entity, Position)> = {
        let view = game.view();
        force
            .iter()
            .filter_map(|&u| Some((u, view.own_position(u)?)))
            .filter(|(_, p)| distance(&view, *p, site) == Some(1))
            .collect()
    };
    for (u, at) in here {
        assembly::take(ai, game, Role::Raid, &[u], at, site);
    }
    for (at, u) in idle {
        let Some(place) = ({
            let view = game.view();
            free_places
                .iter_mut()
                .filter(|(p, room)| *room > 0 && travel.any_gets_to(&view, &[u], &[*p]))
                .min_by_key(|(p, _)| (distance(&view, at, *p), p.y, p.x))
        }) else {
            continue;
        };
        assembly::take(ai, game, Role::Raid, &[u], place.0, site);
        if assembly::send(ai, game, &[u], place.0, events).is_ok() {
            place.1 -= 1;
        } else {
            let serial = game.view().serial_of(u);
            ai.write(game).release_many(&[serial], Role::Raid);
        }
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, spawn_tower_looking, COAST_CITY, P0};
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    const TOWER: (u32, u32) = (8, 6);

    /// Paladins at one square and a tower whose guards look `stacks` times as strong as the best stack of them.
    fn world(paladins: usize, stacks: f32) -> Result<(Game, Ai), Box<dyn std::error::Error>> {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.set_round(w.levers().planning.early_turn);
        let mut looks = 0.0;
        let mut left = paladins;
        for x in 10.. {
            let here = left.min(w.max_tile());
            if here == 0 {
                break;
            }
            let units = spawn(&mut w, P0, at(x, 6), 113 /* high_men_paladins */, here);
            let view = PlayerView::new(&w, P0);
            let best = view.max_battle_side().min(units.len());
            looks = f32::max(looks, strengths(&view, &units[..best]).iter().sum());
            left -= here;
        }
        spawn_tower_looking(
            &mut w,
            at(TOWER.0, TOWER.1),
            true,
            Some((looks * stacks) as u32),
        )?;
        w.reveal_map(P0);
        Ok((w, Ai::new(P0)))
    }

    #[test]
    fn waves_add_up_by_their_squares() {
        assert_eq!(in_waves(&[3.0, 4.0], 1), 5.0);
        assert_eq!(in_waves(&[3.0, 4.0], 2), 7.0);
        assert_eq!(in_waves(&[], 9), 0.0);
    }

    #[test]
    fn idle_stacks_gather_beside_a_tower_too_strong_for_one_of_them() -> TestResult {
        let side = game(COAST_CITY, 8 /* high_men */).max_battle_side();
        let (mut w, mut ai) = world(4 * side, 1.1)?;
        let site = at(TOWER.0, TOWER.1);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(ai.siege.map(|s| s.site), Some(site));
        assert!(ai.tasks(&w).roles.count(Role::Raid) > side);
        Ok(())
    }

    #[test]
    fn a_tower_too_strong_for_all_of_them_is_left_alone() -> TestResult {
        let side = game(COAST_CITY, 8 /* high_men */).max_battle_side();
        let (mut w, mut ai) = world(2 * side, 50.0)?;
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(ai.siege, None);
        assert!(!ai.tasks(&w).roles.any(Role::Raid));
        Ok(())
    }

    #[test]
    fn a_siege_ends_when_the_tower_has_fallen() -> TestResult {
        let side = game(COAST_CITY, 8 /* high_men */).max_battle_side();
        let (mut w, mut ai) = world(4 * side, 1.1)?;
        let site = at(TOWER.0, TOWER.1);
        for _ in 0..12 {
            let mut events = Vec::new();
            crate::attack::run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            crate::raid::run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            crate::attack::run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            w.play_round();
        }
        assert!(!live(&PlayerView::new(&w, P0), site), "the tower is open");
        assert_eq!(ai.siege, None);
        Ok(())
    }
}
