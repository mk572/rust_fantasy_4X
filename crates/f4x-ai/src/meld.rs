//! A spirit goes to the nearest open magic node it can reach and melds with it (`Role::Meld`).
//! A node is open when it is not warped, not already the wizard's, and has no guards standing on
//! it (a guarded one is a site to clear first, `site.rs`). The spirit travels with an escort when
//! the city it leaves has a soldier to spare (`escort::walk`).
//!
//! The spirit that melds is used up. One that stands still on its way for a few turns drops the
//! order, is logged with the cause, and takes another node; nothing is held against the node.

use crate::lever::Levered;
use crate::roles::Role;
use crate::Ai;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::world::{Command, Event};
use f4x_master::Seat;

/// Whether the unit is a spirit that can meld.
pub fn is_melder(view: &PlayerView, unit: hecs::Entity) -> bool {
    view.unit_can_meld(unit)
}

/// The squares of nodes a spirit can meld with.
pub(crate) fn open_nodes(ai: &Ai, view: &PlayerView) -> Vec<Position> {
    let me = ai.player;
    let mut nodes: Vec<Position> = view
        .nodes()
        .into_iter()
        .filter(|n| !n.warped && n.owner != Some(me) && !view.has_lair(n.pos))
        .map(|n| n.pos)
        .collect();
    nodes.sort_by_key(|p| (p.plane as u8, p.y, p.x));
    nodes
}

/// Whether the wizard wants a spirit now and has none: a node is open, or a raid is out to clear
/// one, so a spirit should be ready to meld when it is done.
pub(crate) fn spirit_wanted(ai: &Ai, view: &PlayerView, round: u32) -> bool {
    if view.my_units().into_iter().any(|u| is_melder(view, u)) {
        return false;
    }
    if !open_nodes(ai, view).is_empty() {
        return true;
    }
    // Early in the game a spirit is the best scout there is: it flies over what a soldier cannot
    // cross, and it is cheap (`scout.rs` recruits it).
    if crate::phase::phase(view, round) == crate::phase::Phase::Build
        && crate::scout::search_scouts(ai, view).is_empty()
    {
        return true;
    }
    let raided = view.tasks().roles.objectives(Role::Raid);
    view.nodes()
        .into_iter()
        .any(|n| n.owner != Some(ai.player) && !n.warped && raided.contains(&n.pos))
}

/// Send an idle spirit outside the cities to the nearest own city it can walk to with room for it.
fn go_home(
    ai: &Ai,
    game: &mut Seat,
    spirit: hecs::Entity,
    here: Position,
    events: &mut Vec<Event>,
) {
    let home = {
        let view = game.view();
        let idle = view
            .tasks()
            .roles
            .role_of(view.serial_of(spirit))
            .is_none_or(|r| r == Role::AwaitingOrders);
        if !idle || view.unit_has_order(spirit) || view.city_at(here).is_some() {
            return;
        }
        let max = view.max_tile();
        let held = |p: Position| {
            view.my_units()
                .into_iter()
                .filter(|&u| view.own_position(u) == Some(p))
                .count()
        };
        let mut cities: Vec<(u32, Position)> = view
            .my_cities()
            .into_iter()
            .map(|(_, p)| p)
            .filter(|&p| p.plane == here.plane && held(p) < max)
            .filter(|&p| view.can_reach(&[spirit], p))
            .filter_map(|p| Some((view.distance(here, p)?, p)))
            .collect();
        cities.sort_by_key(|&(d, p)| (d, p.y, p.x));
        cities.first().map(|&(_, p)| p)
    };
    if let Some(to) = home {
        ai.order(
            game,
            Command::GoTo {
                units: vec![spirit],
                to,
            },
            events,
        );
    }
}

/// One turn of the spirits.
pub fn run(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let spirits: Vec<hecs::Entity> = {
        let view = game.view();
        let mut spirits: Vec<hecs::Entity> = view
            .my_units()
            .into_iter()
            .filter(|&u| is_melder(&view, u))
            .collect();
        view.sort_by_serial(&mut spirits);
        spirits
    };
    for spirit in spirits {
        let (serial, here, ordered, nodes) = {
            let view = game.view();
            (
                view.serial_of(spirit),
                view.own_position(spirit),
                view.unit_has_order(spirit),
                open_nodes(ai, &view),
            )
        };
        let Some(here) = here else { continue };
        // With no node to go to the spirit is left to the others (a scout, say); one that nobody
        // takes waits in the nearest city it can walk to, not in the field (task 987).
        if nodes.is_empty() && !ai.tasks(game).roles.is(serial, Role::Meld) {
            go_home(ai, game, spirit, here, events);
            continue;
        }
        if ai.write(game).claim(serial, Role::Meld, None).is_err() {
            continue;
        }
        // On an open node: meld.
        if nodes.contains(&here) {
            let _ = ai.send(
                game,
                Command::Meld {
                    units: vec![spirit],
                },
                events,
            );
            ai.write(game).release(serial, Role::Meld);
            continue;
        }
        let target = ai.tasks(game).roles.target_of(serial, Role::Meld);
        // A spirit that has stood still on its order for too long is not getting there: the order
        // is dropped, the refused-order log gets the cause, and another node is chosen this turn.
        // Nothing is remembered against the node (a node that is taken or guarded is not open).
        let stuck = ai.write(game).track(serial, here, ordered);
        let mut skip = None;
        if let (Some(t), true) = (target, stuck >= game.levers().care.meld_patience) {
            ai.note_failure(
                game,
                format!("spirit at {here:?} stood still on its way to {t:?}"),
                format!(
                    "Stuck{}{}",
                    crate::DETAIL_SEPARATOR,
                    game.view().why_no_path(&[spirit], t)
                ),
            );
            ai.order(
                game,
                Command::ClearOrders {
                    units: vec![spirit],
                },
                events,
            );
            ai.write(game).clear_track(serial);
            ai.write(game).release(serial, Role::Meld);
            skip = Some(t);
        } else if ordered && target.is_some_and(|t| nodes.contains(&t)) {
            continue;
        }
        let taken = ai.tasks(game).roles.targets(Role::Meld);
        // The nodes it can walk to, nearest first; the first one the walk planner takes an order for.
        let candidates: Vec<Position> = {
            let view = game.view();
            let mut list: Vec<Position> = nodes
                .iter()
                .copied()
                .filter(|p| p.plane == here.plane && skip != Some(*p))
                .filter(|p| target == Some(*p) || !taken.contains(p))
                .filter(|&p| view.can_reach(&[spirit], p))
                .collect();
            list.sort_by_key(|&p| (view.distance(here, p).unwrap_or(u32::MAX), p.y, p.x));
            list
        };
        let chosen = candidates.into_iter().find(|&node| {
            ai.write(game).claim(serial, Role::Meld, Some(node)).is_ok()
                && crate::escort::walk(ai, game, spirit, node, events)
        });
        if chosen.is_none() {
            ai.write(game).release(serial, Role::Meld);
        }
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types)] // a test builds the world, then plays through a seat (task 906)
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, COAST_CITY, P0};
    use f4x_core::feature::entity::Placement;
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// A node of power 5 on `pos`, with no guards.
    fn node(w: &mut Game, pos: Position) -> Result<(), Box<dyn std::error::Error>> {
        let feature = w
            .content()
            .features
            .id_numbered(20 /* sorcery_node */)
            .ok_or("a node feature")?;
        w.spawn_feature(Placement {
            at: pos,
            feature,
            node: Some(f4x_core::feature::node::Node {
                realm: f4x_def::rules::Realm::Sorcery,
                power: 5,
                aura: vec![(pos.x, pos.y)],
                guardian: false,
                warped: false,
                warper: None,
            }),
            lair: None,
            guards: Vec::new(),
        });
        Ok(())
    }

    fn world() -> Result<(Game, hecs::Entity), Box<dyn std::error::Error>> {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.explore(P0, at(7, 6), f4x_def::half_int::HalfInt::from_int(5));
        node(&mut w, at(6, 6))?;
        let spirit = spawn(
            &mut w,
            P0,
            at(COAST_CITY.0, COAST_CITY.1),
            154, /* magic_spirit */
            1,
        )[0];
        w.balance_farmers(P0);
        Ok((w, spirit))
    }

    #[test]
    fn a_spirit_walks_to_the_open_node_and_melds_with_it() -> TestResult {
        let (mut w, spirit) = world()?;
        let mut ai = Ai::new(P0);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let serial = PlayerView::new(&w, P0).serial_of(spirit);
        assert_eq!(ai.tasks(&w).roles.role_of(serial), Some(Role::Meld));
        assert_eq!(
            ai.tasks(&w).roles.target_of(serial, Role::Meld),
            Some(at(6, 6))
        );
        assert!(PlayerView::new(&w, P0).unit_has_order(spirit));
        // Once on the node it melds and is used up (the spirit is put there: the test wizard has
        // no mana to keep it through a turn).
        w.cheat_move_unit(spirit, at(6, 6));
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let node = w.economy().node_at(at(6, 6)).ok_or("the node")?;
        assert_eq!(node.owner, Some(P0), "the node is the wizard's");
        assert!(!ai.tasks(&w).roles.any(Role::Meld));
        Ok(())
    }

    #[test]
    fn a_spirit_that_stands_still_takes_another_node_and_holds_nothing_against_the_first(
    ) -> TestResult {
        let (mut w, spirit) = world()?;
        node(&mut w, at(5, 6))?;
        let mut ai = Ai::new(P0);
        ai.record_refusals(true);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let serial = PlayerView::new(&w, P0).serial_of(spirit);
        let first = ai
            .tasks(&w)
            .roles
            .target_of(serial, Role::Meld)
            .ok_or("it has a node")?;
        // The turns pass and the spirit does not move.
        for _ in 0..=w.levers().care.meld_patience {
            run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        }
        let now = ai
            .tasks(&w)
            .roles
            .target_of(serial, Role::Meld)
            .ok_or("it has a node again")?;
        assert_ne!(now, first, "another node");
        let view = PlayerView::new(&w, P0);
        assert!(
            open_nodes(&ai, &view).contains(&first),
            "the first stays open"
        );
        let said: Vec<String> = ai.take_refusals().into_iter().map(|r| r.reason).collect();
        assert!(said.iter().any(|r| r.starts_with("Stuck")), "{said:?}");
        Ok(())
    }

    #[test]
    fn a_wizard_with_no_open_node_leaves_the_spirit_alone() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let spirit = spawn(&mut w, P0, at(COAST_CITY.0, COAST_CITY.1), 154, 1)[0];
        let mut ai = Ai::new(P0);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let serial = PlayerView::new(&w, P0).serial_of(spirit);
        assert!(!ai.tasks(&w).roles.has_role(serial));
        assert!(
            !PlayerView::new(&w, P0).unit_has_order(spirit),
            "in a city it stays"
        );
        Ok(())
    }

    #[test]
    fn a_spirit_with_no_open_node_out_in_the_field_goes_to_a_city() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let city = at(COAST_CITY.0, COAST_CITY.1);
        let spirit = spawn(&mut w, P0, at(COAST_CITY.0 - 2, COAST_CITY.1), 154, 1)[0];
        let mut ai = Ai::new(P0);
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let view = PlayerView::new(&w, P0);
        assert!(
            view.own_position(spirit) == Some(city) || view.unit_has_order(spirit),
            "the spirit is in the city or on its way"
        );
        Ok(())
    }
}
