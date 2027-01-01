//! The raid job: parties that clear sites.

use crate::lever::Levered;
use crate::rank::Rank;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::world::serial::Serial;
use f4x_core::world::Event;

use crate::assembly;
use crate::roles::{MusterKind, Role};
use crate::site::{expected_vs, lost_before, unarmed_share};
use crate::view::{distance, party, stack_strength, unit_strength};
use crate::Ai;
use f4x_core::unit::movement::MoveError;
use f4x_core::unit::travel::Travel;
use f4x_master::Seat;

pub fn run(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let alive: Vec<Serial> = {
        let view = game.view();
        view.my_units().iter().map(|&u| view.serial_of(u)).collect()
    };
    ai.write(game)
        .retain_role(Role::Raid, |s| alive.contains(&s));
    let (mut parties, mut done) = {
        let view = game.view();
        let tasks = view.tasks();
        let mut parties: Vec<(Position, Vec<hecs::Entity>)> = Vec::new();
        let mut done: Vec<Serial> = Vec::new();
        for u in view.my_units() {
            let serial = view.serial_of(u);
            if !tasks.roles.is(serial, Role::Raid) {
                continue;
            }
            let out = view
                .own_position(u)
                .is_some_and(|p| view.city_at(p).is_none());
            match tasks.roles.objective_of(serial, Role::Raid) {
                Some(site) if out => match parties.iter_mut().find(|(t, _)| *t == site) {
                    Some((_, list)) => list.push(u),
                    None => parties.push((site, vec![u])),
                },
                _ => done.push(serial),
            }
        }
        (parties, done)
    };
    parties.retain(|&(site, _)| ai.siege.is_none_or(|s| s.site != site));
    parties.sort_by_key(|(p, _)| (p.plane as u8, p.y, p.x));
    for (site, units) in parties {
        if game.game_over().is_some() {
            return;
        }
        let stays = {
            let view = game.view();
            crate::site::live(&view, site) && worth(ai, &view, &units, site)
        };
        if !(stays && set_off(ai, game, &units, site, events)) {
            let view = game.view();
            done.extend(units.iter().map(|&u| view.serial_of(u)));
        }
    }
    for &s in &done {
        ai.write(game).set_target(s, Role::Raid, None);
    }
    ai.write(game)
        .retain_role(Role::Raid, |s| !done.contains(&s));
    form(ai, game, events);
    crate::siege::run(ai, game, events);
}

fn beside(view: &PlayerView, pos: Position, site: Position) -> bool {
    distance(view, pos, site) == Some(1)
}

fn worth(ai: &Ai, view: &PlayerView, units: &[hecs::Entity], site: Position) -> bool {
    if units.len() < view.levers().sites.site_party {
        return false;
    }
    let band = party(view, units);
    let strength = stack_strength(view, &band) + crate::spellhelper::spell_power(view);
    let needed = expected_vs(view, site, unarmed_share(view, &band));
    strength >= needed * view.levers().attack.attack_force
        && !lost_before(
            &ai.site_losses,
            site,
            strength,
            view.levers().sites.retry_edge,
        )
}

/// Whether the way to `site` was held a short while ago, by a stack of a treaty partner that may not be seen or by
/// stacks on every square around it: the next march would end the same.
fn barred(ai: &Ai, view: &PlayerView, site: Position) -> bool {
    let round = view.round();
    let turns = view.levers().attack.unreachable_turns;
    ai.site_barred
        .iter()
        .any(|&(p, since)| p == site && round.saturating_sub(since) <= turns)
}

fn set_off(
    ai: &mut Ai,
    game: &mut Seat,
    units: &[hecs::Entity],
    site: Position,
    events: &mut Vec<Event>,
) -> bool {
    set_off_why(ai, game, units, site, events).is_ok()
}

fn set_off_why(
    ai: &mut Ai,
    game: &mut Seat,
    units: &[hecs::Entity],
    site: Position,
    events: &mut Vec<Event>,
) -> Result<(), assembly::MarchError> {
    match assembly::march(ai, game, Role::Raid, units, site, events) {
        Ok(()) => Ok(()),
        Err(why) => {
            let near: Vec<(hecs::Entity, Position)> = {
                let view = game.view();
                units
                    .iter()
                    .filter_map(|&u| Some((u, view.own_position(u)?)))
                    .filter(|&(_, p)| beside(&view, p, site))
                    .collect()
            };
            for &(u, p) in &near {
                assembly::take(ai, game, Role::Raid, &[u], p, site);
            }
            if near.is_empty()
                && !matches!(
                    why,
                    assembly::MarchError::Unreachable
                        | assembly::MarchError::NoWay
                        | assembly::MarchError::NoOpenSquare
                )
            {
                let detail = matches!(why, assembly::MarchError::Refused(_))
                    .then(|| assembly::march_detail(&game.view(), units, site));
                ai.note_failure(
                    game,
                    format!("march to {site:?}"),
                    crate::with_detail(format!("{why:?}"), detail),
                );
            }
            if near.is_empty() {
                if matches!(
                    why,
                    assembly::MarchError::Refused(MoveError::Treaty)
                        | assembly::MarchError::NoOpenSquare
                ) {
                    ai.site_barred.retain(|&(p, _)| p != site);
                    ai.site_barred.push((site, game.view().round()));
                }
                Err(why)
            } else {
                Ok(())
            }
        }
    }
}

fn by_strength(view: &PlayerView, units: &mut [hecs::Entity]) {
    units.sort_by(|&a, &b| {
        unit_strength(view, b)
            .rank_cmp(&unit_strength(view, a))
            .then(view.serial_of(a).cmp(&view.serial_of(b)))
    });
}

pub fn form(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) -> bool {
    release(ai, game, events);
    let mut free = crate::dispatch::soldiers(&game.view(), |roles, s| roles.is_free(s));
    let sites: Vec<Position> = {
        let view = game.view();
        let range = view.levers().sites.range;
        let taken: Vec<Position> = view
            .tasks()
            .roles
            .objectives(Role::Raid)
            .into_iter()
            .chain(
                view.tasks()
                    .roles
                    .musters()
                    .into_iter()
                    .filter(|(_, m, _)| m.kind == MusterKind::Raid)
                    .filter_map(|(_, m, _)| m.objective),
            )
            .collect();
        let mut sites: Vec<(u32, Position)> = crate::site::known_sites(&view, &ai.tower_blocked)
            .into_iter()
            .filter(|site| !taken.contains(site) && !barred(ai, &view, *site))
            .filter_map(|site| {
                let nearest = free
                    .iter()
                    .filter_map(|&u| distance(&view, view.own_position(u)?, site))
                    .min()?;
                (nearest <= range).then_some((nearest, site))
            })
            .collect();
        sites.sort_by_key(|&(d, p)| (d, p.plane as u8, p.y, p.x));
        sites.into_iter().map(|(_, p)| p).collect()
    };
    let mut travel = Travel::of(&game.view(), ai.crossing);
    let mut left = false;
    for site in sites {
        if game.game_over().is_some() || free.len() < game.levers().sites.site_party {
            break;
        }
        let in_range: Vec<hecs::Entity> = {
            let view = game.view();
            let range = view.levers().sites.range;
            let mut units: Vec<hecs::Entity> = free
                .iter()
                .copied()
                .filter(|&u| {
                    view.own_position(u)
                        .and_then(|p| distance(&view, p, site))
                        .is_some_and(|d| d <= range)
                })
                .collect();
            by_strength(&view, &mut units);
            if !worth(ai, &view, &units, site) {
                continue;
            }
            units
        };
        let Ok(square) = assembly::beside(ai, game, &mut travel, site, &in_range) else {
            continue;
        };
        let (able, together) = {
            let view = game.view();
            let able: Vec<hecs::Entity> = in_range
                .iter()
                .copied()
                .filter(|&u| {
                    view.own_position(u) == Some(square)
                        || travel.trip(&view, &[u], square).is_some()
                })
                .collect();
            if !worth(ai, &view, &able, site) {
                continue;
            }
            let mut together = crate::military::stacks(&view, able.clone());
            together.retain(|(_, units)| worth(ai, &view, units, site));
            together.sort_by_key(|&(p, _)| (distance(&view, p, site), p.y, p.x));
            (able, together)
        };
        let mut no_way: Vec<hecs::Entity> = Vec::new();
        let gone = together.into_iter().find_map(|(_, mut units)| {
            let view = game.view();
            by_strength(&view, &mut units);
            units.truncate(view.max_battle_side());
            match set_off_why(ai, game, &units, site, events) {
                Ok(()) => Some(units),
                Err(assembly::MarchError::NoWay) => {
                    no_way.extend(&units);
                    None
                }
                Err(_) => None,
            }
        });
        free.retain(|u| !no_way.contains(u));
        let able: Vec<hecs::Entity> = able.into_iter().filter(|u| !no_way.contains(u)).collect();
        let gone = match gone {
            Some(units) => units,
            None => match muster(ai, game, &mut travel, &able, site, square, events) {
                Some(units) => units,
                None => continue,
            },
        };
        free.retain(|u| !gone.contains(u));
        left = true;
    }
    left
}

pub(crate) fn release(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    if !ai.tasks(game).roles.any_muster(MusterKind::Raid) {
        return;
    }
    let musters = ai.tasks(game).roles.musters();
    for (party, muster, members) in musters {
        if muster.kind != MusterKind::Raid {
            continue;
        }
        let (over, there, idle) = {
            let view = game.view();
            let alive: Vec<_> = members.iter().filter_map(|&s| view.my_unit(s)).collect();
            let mut there: Vec<_> = alive
                .iter()
                .copied()
                .filter(|&u| view.own_position(u) == Some(muster.rally))
                .collect();
            let over = there.len() == alive.len()
                || game.view().round().saturating_sub(muster.since)
                    > view.levers().sites.muster_turns;
            by_strength(&view, &mut there);
            there.truncate(view.max_battle_side());
            let idle: Vec<hecs::Entity> = alive
                .into_iter()
                .filter(|&u| !view.unit_has_order(u) && view.own_position(u) != Some(muster.rally))
                .collect();
            (over, there, idle)
        };
        if over {
            ai.write(game).end_muster(party);
            let Some(site) = muster.objective else {
                continue;
            };
            let enough = {
                let view = game.view();
                crate::site::live(&view, site) && worth(ai, &view, &there, site)
            };
            if enough {
                set_off(ai, game, &there, site, events);
            }
            continue;
        }
        for u in idle {
            crate::go_on(assembly::send(ai, game, &[u], muster.rally, events));
        }
    }
}

fn muster(
    ai: &mut Ai,
    game: &mut Seat,
    travel: &mut Travel,
    able: &[hecs::Entity],
    site: Position,
    square: Position,
    events: &mut Vec<f4x_core::world::Event>,
) -> Option<Vec<hecs::Entity>> {
    if ai.tasks(game).roles.any_muster(MusterKind::Raid) {
        return None;
    }
    let members: Vec<hecs::Entity> = {
        let view = game.view();
        if crate::phase::phase(&view) == crate::phase::Phase::Build {
            return None;
        }
        let mut members: Vec<_> = able
            .iter()
            .copied()
            .filter(|&u| !view.unit_has_order(u))
            .collect();
        members.truncate(view.max_battle_side());
        if !worth(ai, &view, &members, site) {
            return None;
        }
        members
    };
    let rally = assembly::rally(ai, game, travel, site, square, &members).unwrap_or(square);
    let serials: Vec<Serial> = {
        let view = game.view();
        members.iter().map(|&u| view.serial_of(u)).collect()
    };
    ai.write(game)
        .begin_muster(MusterKind::Raid, rally, Some(site), &serials)?;
    let mut stayed: Vec<Serial> = Vec::new();
    let mut gone: Vec<hecs::Entity> = Vec::new();
    for (u, serial) in members.into_iter().zip(serials) {
        let at = game.view().own_position(u);
        if !ai.tasks(game).roles.is(serial, Role::Muster) {
            continue;
        }
        if at != Some(rally) && assembly::send(ai, game, &[u], rally, events).is_err() {
            stayed.push(serial);
        } else {
            gone.push(u);
        }
    }
    let enough = worth(ai, &game.view(), &gone, site);
    if !enough {
        stayed.extend({
            let view = game.view();
            gone.iter().map(|&u| view.serial_of(u)).collect::<Vec<_>>()
        });
    }
    ai.write(game).release_many(&stayed, Role::Muster);
    ai.write(game).tidy_musters();
    enough.then_some(gone)
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{
        at, game, spawn, spawn_site, spawn_site_looking, spawn_tower, COAST_CITY, P0,
    };
    use crate::view::is_fighter;
    use f4x_core::world::World;
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn world(
        paladins: usize,
        guards: Vec<(f4x_def::rules::UnitId, u32)>,
        known: bool,
    ) -> Result<Game, Box<dyn std::error::Error>> {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.treasury_mut(P0).ok_or("player 0 has a treasury")?.gold =
            f4x_def::half_int::HalfInt::from_int(1_000_000);
        spawn(
            &mut w,
            P0,
            at(10, 6),
            113, /* high_men_paladins */
            paladins,
        );
        spawn_site(
            &mut w,
            at(8, 6),
            guards,
            if known { vec![P0] } else { Vec::new() },
        )?;
        Ok(w)
    }

    fn all_home(w: &World) -> bool {
        w.units()
            .player_units(P0)
            .iter()
            .all(|&u| w.units().unit_position(u) == Some(at(10, 6)))
    }

    fn turns(w: &mut Game, ai: &mut Ai, n: usize) -> Vec<Event> {
        let mut events = Vec::new();
        w.balance_farmers(P0);
        for _ in 0..n {
            crate::attack::run(ai, &mut Seat::new(w, P0), &mut events);
            run(ai, &mut Seat::new(w, P0), &mut events);
            crate::attack::run(ai, &mut Seat::new(w, P0), &mut events);
            w.play_round();
            w.balance_farmers(P0);
        }
        events
    }

    #[test]
    fn a_strong_party_next_to_an_encounter_site_clears_it() -> TestResult {
        let mut w = world(
            5,
            vec![(f4x_def::rules::UnitId::new(174 /* zombies */), 1)],
            false,
        )?;
        let mut ai = Ai::new(P0);
        let events = turns(&mut w, &mut ai, 10);
        let gold: u32 = events
            .iter()
            .filter_map(|e| match e {
                Event::SiteCleared { player, loot, .. } if *player == P0 => Some(loot.gold),
                _ => None,
            })
            .sum();
        assert_eq!(gold, 300, "the hoard is the wizard's");
        assert!(w.economy().lair_at(at(8, 6)).is_none());
        Ok(())
    }

    #[test]
    fn a_party_keeps_the_site_it_is_set_on_while_another_becomes_nearer() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let guards = || vec![(f4x_def::rules::UnitId::new(174 /* zombies */), 1)];
        spawn_site(&mut w, at(4, 4), guards(), Vec::new())?;
        spawn_site(&mut w, at(4, 9), guards(), Vec::new())?;
        w.reveal_map(P0);
        let party = spawn(&mut w, P0, at(6, 7), 113 /* high_men_paladins */, 5);
        let mut ai = Ai::new(P0);
        let members: Vec<Serial> = {
            let view = PlayerView::new(&w, P0);
            party.iter().map(|&u| view.serial_of(u)).collect()
        };
        ai.write(&mut Seat::new(&mut w, P0))
            .assign(crate::roles::Role::Raid, members);
        let raiders = ai.tasks(&w).roles.members(crate::roles::Role::Raid);
        for s in raiders {
            ai.write(&mut Seat::new(&mut w, P0)).set_target(
                s,
                crate::roles::Role::Raid,
                Some(at(4, 4)),
            );
        }
        let mut events = Vec::new();
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
        let here = w
            .units()
            .unit_position(party[0])
            .ok_or("the party is on the map")?;
        assert!(here.y < 7, "it went towards (4, 4), not (4, 9): {here:?}");
        assert!(ai
            .tasks(&w)
            .roles
            .objectives(crate::roles::Role::Raid)
            .iter()
            .all(|&t| t == at(4, 4)));
        Ok(())
    }

    #[test]
    fn a_party_whose_only_site_cannot_be_reached_goes_home_and_the_raid_ends() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn_tower(&mut w, at(30, 9), true)?;
        w.reveal_map(P0);
        let party = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 5);
        let mut ai = Ai::new(P0);
        let members: Vec<Serial> = {
            let view = PlayerView::new(&w, P0);
            party.iter().map(|&u| view.serial_of(u)).collect()
        };
        ai.write(&mut Seat::new(&mut w, P0))
            .assign(crate::roles::Role::Raid, members);
        let mut events = Vec::new();
        for _ in 0..4 {
            run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            w.play_round();
        }
        assert!(
            ai.tasks(&w)
                .roles
                .targets(crate::roles::Role::Raid)
                .is_empty(),
            "no target it can walk to"
        );
        assert!(
            !ai.tasks(&w).roles.any(crate::roles::Role::Raid),
            "the raid ended at the city: {:?}",
            ai.tasks(&w).roles
        );
        Ok(())
    }

    #[test]
    fn a_party_with_no_site_left_ends_the_raid_where_it_stands_on_either_plane() -> TestResult {
        use f4x_core::map::Plane;
        for plane in [Plane::Arcanus, Plane::Myrror] {
            let mut w = game(COAST_CITY, 8 /* high_men */);
            w.reveal_map(P0);
            let spot = Position { plane, ..at(5, 8) };
            let party = spawn(&mut w, P0, spot, 113 /* high_men_paladins */, 4);
            let mut ai = Ai::new(P0);
            ai.record_refusals(true);
            let members: Vec<Serial> = {
                let view = PlayerView::new(&w, P0);
                party.iter().map(|&u| view.serial_of(u)).collect()
            };
            ai.write(&mut Seat::new(&mut w, P0))
                .assign(crate::roles::Role::Raid, members);
            let mut events = Vec::new();
            run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            assert!(
                !ai.tasks(&w).roles.any(crate::roles::Role::Raid),
                "{plane:?}"
            );
            assert!(ai.take_refusals().is_empty(), "{plane:?}: no refused order");
            assert!(
                party
                    .iter()
                    .all(|&u| w.units().unit_position(u) == Some(spot)),
                "{plane:?}: nobody is sent anywhere"
            );
        }
        Ok(())
    }

    #[test]
    fn a_march_that_cannot_be_ordered_says_why() -> TestResult {
        use crate::assembly::{march, MarchError};
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn_tower(&mut w, at(30, 9), true)?;
        w.reveal_map(P0);
        let party = spawn(&mut w, P0, at(5, 8), 113 /* high_men_paladins */, 3);
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        assert_eq!(
            march(
                &mut ai,
                &mut Seat::new(&mut w, P0),
                crate::roles::Role::Raid,
                &party,
                at(30, 9),
                &mut events
            ),
            Err(MarchError::Unreachable),
            "over the sea"
        );
        assert_eq!(
            march(
                &mut ai,
                &mut Seat::new(&mut w, P0),
                crate::roles::Role::Raid,
                &[],
                at(30, 9),
                &mut events
            ),
            Err(MarchError::NoUnits)
        );
        let site = at(3, 3);
        spawn_site(&mut w, site, Vec::new(), Vec::new())?;
        assert_eq!(
            march(
                &mut ai,
                &mut Seat::new(&mut w, P0),
                crate::roles::Role::Raid,
                &party,
                site,
                &mut events
            ),
            Ok(())
        );
        Ok(())
    }

    #[test]
    fn a_weak_party_leaves_a_site_whose_guards_it_knows_to_be_too_strong() -> TestResult {
        const PARTY: usize = 4;
        let content = game(COAST_CITY, 8 /* high_men */);
        let rules = &content.content().rules;
        let one_paladin = rules.unit_worth(
            rules.units.get(f4x_def::rules::UnitId::new(
                113, /* high_men_paladins */
            )),
            0,
        );
        let one_drake = rules.unit_worth(
            rules
                .units
                .get(f4x_def::rules::UnitId::new(164 /* great_drake */)),
            0,
        );
        let guards = (3.0 * PARTY as f32 * one_paladin / one_drake)
            .ceil()
            .max(1.0) as u32;
        let mut w = world(
            PARTY,
            vec![(f4x_def::rules::UnitId::new(164 /* great_drake */), guards)],
            true,
        )?;
        let mut ai = Ai::new(P0);
        turns(&mut w, &mut ai, 4);
        assert!(!ai.tasks(&w).roles.any(crate::roles::Role::Raid));
        assert!(w.economy().lair_at(at(8, 6)).is_some());
        assert!(all_home(&w));
        Ok(())
    }

    #[test]
    fn a_site_a_party_lost_on_is_left_alone_until_a_party_is_much_stronger() -> TestResult {
        let guards = vec![(f4x_def::rules::UnitId::new(104 /* high_men_spearmen */), 1)];
        let mut w = world(4, guards.clone(), true)?;
        let mut ai = Ai::new(P0);
        turns(&mut w, &mut ai, 1);
        assert!(
            ai.tasks(&w).roles.any(crate::roles::Role::Raid),
            "the party goes when nothing is held against the site"
        );
        let mut w = world(4, guards, true)?;
        let mut ai = Ai::new(P0);
        ai.site_losses.push((at(8, 6), f32::MAX / 2.0));
        turns(&mut w, &mut ai, 4);
        assert!(!ai.tasks(&w).roles.any(crate::roles::Role::Raid));
        assert!(w.economy().lair_at(at(8, 6)).is_some());
        assert!(all_home(&w));
        Ok(())
    }

    #[test]
    fn a_party_with_normal_weapons_leaves_guards_that_weapons_barely_hurt_unless_a_spell_arms_it(
    ) -> TestResult {
        use crate::site::{expected_vs, unarmed_share};
        let content = &game(COAST_CITY, 8).content().clone();
        let rules = &content.rules;
        let ability = rules
            .abilities
            .id_numbered(71 /* weapon_immunity */)
            .ok_or("no weapon immunity")?;
        let immune = rules
            .units
            .defs()
            .iter()
            .find(|d| d.abilities.contains(&ability))
            .map(|d| f4x_def::rules::UnitId::new(d.num))
            .ok_or("no unit has weapon immunity")?;
        let mut chosen = None;
        for k in 1..60u32 {
            let w = world(4, vec![(immune, k)], true)?;
            let view = PlayerView::new(&w, P0);
            let party = w.units().player_units(P0);
            let strength = stack_strength(&view, &party);
            let armed =
                expected_vs(&view, at(8, 6), 0.0) * w.levers().attack.attack_force <= strength;
            let unarmed = unarmed_share(&view, &party);
            let blocked =
                expected_vs(&view, at(8, 6), unarmed) * w.levers().attack.attack_force > strength;
            if armed && blocked {
                chosen = Some(k);
            }
        }
        let k = chosen.ok_or("no number of guards is beatable only with magical weapons")?;
        let mut w = world(4, vec![(immune, k)], true)?;
        let mut ai = Ai::new(P0);
        turns(&mut w, &mut ai, 4);
        assert!(
            !ai.tasks(&w).roles.any(crate::roles::Role::Raid),
            "paladins with normal weapons go against guards they cannot hurt"
        );
        let mut w = world(4, vec![(immune, k)], true)?;
        let blade = w
            .content()
            .rules
            .spells
            .id_numbered(93 /* flame_blade */)
            .ok_or("no flame blade")?;
        w.cheat_learn_spell(P0, blade);
        w.wizard_mut(P0)
            .ok_or("no wizard")?
            .get_mut::<f4x_core::wizard::sheet::Skill>()
            .points = 1000;
        w.treasury_mut(P0).ok_or("no treasury")?.mana = f4x_def::half_int::HalfInt::from_int(400);
        let mut ai = Ai::new(P0);
        let said = turns(&mut w, &mut ai, 1);
        assert!(
            said.iter().any(|e| matches!(
                e,
                Event::BattleStarted { attacker, site, .. }
                    if *attacker == P0 && *site == at(8, 6)
            )),
            "the party goes when a spell can arm it: {said:?}"
        );
        Ok(())
    }

    #[test]
    fn a_city_keeps_its_garrison_and_waits_for_a_party() -> TestResult {
        let mut w = world(
            2,
            vec![(f4x_def::rules::UnitId::new(174 /* zombies */), 1)],
            false,
        )?;
        let mut ai = Ai::new(P0);
        turns(&mut w, &mut ai, 4);
        assert!(!ai.tasks(&w).roles.any(crate::roles::Role::Raid));
        assert!(w.economy().lair_at(at(8, 6)).is_some());
        Ok(())
    }

    #[test]
    fn a_raid_does_not_take_the_soldiers_of_a_campaign_muster() -> TestResult {
        let guards = vec![(f4x_def::rules::UnitId::new(174 /* zombies */), 1)];
        let city = at(10, 6);
        let serials = |w: &World| {
            let view = PlayerView::new(w, P0);
            view.garrison(city)
                .into_iter()
                .filter(|&u| is_fighter(&view, u))
                .map(|u| view.serial_of(u))
                .collect::<Vec<_>>()
        };
        let mut w = world(6, guards.clone(), false)?;
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(
            ai.tasks(&w).roles.any(crate::roles::Role::Raid),
            "free soldiers raid"
        );
        let mut w = world(6, guards, false)?;
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let members = serials(&w);
        assert!(ai
            .write(&mut Seat::new(&mut w, P0))
            .begin_muster(
                crate::roles::MusterKind::Campaign,
                city,
                Some(at(4, 4)),
                &members,
            )
            .is_some());
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(
            !ai.tasks(&w).roles.any(crate::roles::Role::Raid),
            "{:?}",
            ai.tasks(&w).roles
        );
        Ok(())
    }

    #[test]
    fn a_site_whose_way_a_treaty_stopped_is_left_alone_for_a_while() -> TestResult {
        let site = at(8, 6);
        for stopped in [false, true] {
            let guards = vec![(f4x_def::rules::UnitId::new(174 /* zombies */), 1)];
            let mut w = world(6, guards, false)?;
            let mut ai = Ai::new(P0);
            if stopped {
                ai.site_barred.push((site, w.round()));
            }
            crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
            run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
            let raided = ai.tasks(&w).roles.any(crate::roles::Role::Raid);
            assert_eq!(raided, !stopped);
            if stopped {
                let last = w.round() + w.levers().attack.unreachable_turns;
                for (round, left) in [(last, true), (last + 1, false)] {
                    w.set_round(round);
                    assert_eq!(barred(&ai, &PlayerView::new(&w, P0), site), left);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn the_survivors_are_free_soldiers_again_where_the_raid_ended() -> TestResult {
        let mut w = world(
            6,
            vec![(f4x_def::rules::UnitId::new(174 /* zombies */), 1)],
            false,
        )?;
        let mut ai = Ai::new(P0);
        turns(&mut w, &mut ai, 14);
        assert!(
            w.economy().lair_at(at(8, 6)).is_none(),
            "the site is cleared"
        );
        assert!(
            !ai.tasks(&w).roles.any(crate::roles::Role::Raid),
            "{:?}",
            ai.tasks(&w).roles
        );
        let view = PlayerView::new(&w, P0);
        assert!(w
            .units()
            .player_units(P0)
            .into_iter()
            .all(|u| ai.tasks(&w).roles.is_free(view.serial_of(u))));
        Ok(())
    }

    #[test]
    fn an_army_in_the_field_with_nothing_to_march_on_raids_the_nearest_tower() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, at(11, 6), 113 /* high_men_paladins */, 6);
        spawn_tower(&mut w, at(8, 6), true)?;
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        assert!(
            form(&mut ai, &mut Seat::new(&mut w, P0), &mut events),
            "{events:?}"
        );
        assert_eq!(ai.tasks(&w).roles.count(crate::roles::Role::Raid), 6);
        Ok(())
    }

    fn field(
        paladins: &[(u32, u32, usize)],
        sites: &[(Position, f32)],
    ) -> Result<(Game, Vec<hecs::Entity>), Box<dyn std::error::Error>> {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.set_round(200);
        w.treasury_mut(P0).ok_or("player 0 has a treasury")?.gold =
            f4x_def::half_int::HalfInt::from_int(1_000_000);
        let mut units = Vec::new();
        for &(x, y, n) in paladins {
            units.extend(spawn(
                &mut w,
                P0,
                at(x, y),
                113, /* high_men_paladins */
                n,
            ));
        }
        let one = unit_strength(&PlayerView::new(&w, P0), units[0]);
        for &(pos, looks) in sites {
            spawn_site_looking(
                &mut w,
                pos,
                vec![(f4x_def::rules::UnitId::new(174 /* zombies */), 1)],
                Vec::new(),
                Some((looks * one) as u32),
            )?;
        }
        w.reveal_map(P0);
        w.balance_farmers(P0);
        Ok((w, units))
    }

    #[test]
    fn the_closest_site_is_taken_first_though_another_is_weaker() -> TestResult {
        let (near, far) = (at(4, 6), at(2, 3));
        let (mut w, _) = field(&[(7, 6, 5)], &[(near, 2.0), (far, 0.5)])?;
        let mut ai = Ai::new(P0);
        assert!(form(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new()));
        let bound = ai.tasks(&w).roles.objectives(Role::Raid);
        assert!(
            !bound.is_empty() && bound.iter().all(|&t| t == near),
            "{bound:?}"
        );
        Ok(())
    }

    #[test]
    fn soldiers_standing_apart_gather_for_a_site_that_needs_them_all() -> TestResult {
        let site = at(3, 6);
        let (mut w, units) = field(&[(8, 4, 2), (8, 9, 2)], &[(site, 3.0)])?;
        let mut ai = Ai::new(P0);
        let mut events = Vec::new();
        assert!(
            form(&mut ai, &mut Seat::new(&mut w, P0), &mut events),
            "{events:?}"
        );
        let musters = ai.tasks(&w).roles.musters();
        assert_eq!(musters.len(), 1, "{:?}", ai.tasks(&w).roles);
        assert_eq!(musters[0].1.objective, Some(site));
        assert_eq!(musters[0].2.len(), units.len());
        assert!(!ai.tasks(&w).roles.any(Role::Raid));
        let mut set_off = false;
        for _ in 0..12 {
            w.play_round();
            w.balance_farmers(P0);
            run(&mut ai, &mut Seat::new(&mut w, P0), &mut events);
            set_off |= ai.tasks(&w).roles.count(Role::Raid) >= 3;
            if set_off {
                break;
            }
        }
        assert!(set_off, "{:?}", ai.tasks(&w).roles);
        let bound = ai.tasks(&w).roles.objectives(Role::Raid);
        assert!(bound.iter().all(|&t| t == site), "{bound:?}");
        Ok(())
    }

    #[test]
    fn no_party_forms_that_would_not_be_enough_for_the_site() -> TestResult {
        let (mut w, units) = field(&[(8, 4, 2), (8, 9, 2)], &[(at(3, 6), 40.0)])?;
        let mut ai = Ai::new(P0);
        assert!(!form(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new()));
        assert!(ai.tasks(&w).roles.musters().is_empty());
        let view = PlayerView::new(&w, P0);
        assert!(units
            .iter()
            .all(|&u| ai.tasks(&w).roles.is_free(view.serial_of(u))));
        Ok(())
    }

    #[test]
    fn a_muster_that_ran_out_of_time_with_too_few_does_not_set_off() -> TestResult {
        let site = at(3, 6);
        let (mut w, units) = field(&[(8, 4, 2), (8, 9, 2)], &[(site, 3.0)])?;
        let mut ai = Ai::new(P0);
        crate::roles::register(&mut ai, &mut Seat::new(&mut w, P0));
        let two: Vec<Serial> = {
            let view = PlayerView::new(&w, P0);
            units[..2].iter().map(|&u| view.serial_of(u)).collect()
        };
        ai.write(&mut Seat::new(&mut w, P0))
            .begin_muster(MusterKind::Raid, at(8, 4), Some(site), &two)
            .ok_or("no muster")?;
        release(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(
            ai.tasks(&w).roles.musters().is_empty(),
            "all of it is there"
        );
        assert!(!ai.tasks(&w).roles.any(Role::Raid), "two are not enough");
        Ok(())
    }
}
