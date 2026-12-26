//! What the attacks on sites and the site job share.

use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::world::{Command, Event};

use crate::lever::Levered;
use crate::Ai;
use f4x_master::Seat;

pub(crate) fn guard_strength(view: &PlayerView, site: Position) -> Option<f32> {
    guard_parts(view, site).map(|(all, _)| all)
}

pub(crate) fn guard_parts(view: &PlayerView, site: Position) -> Option<(f32, f32)> {
    let rules = &view.content().rules;
    let guards = view.lair_guards(site)?;
    let (mut all, mut immune) = (0.0, 0.0);
    for (id, n) in &guards {
        let def = rules.units.get(*id);
        let worth = rules.unit_worth(def, 0) * *n as f32;
        all += worth;
        if def.abilities.contains(&f4x_core::rules::Ability::new(
            71, /* weapon_immunity */
        )) {
            immune += worth;
        }
    }
    Some((all, immune))
}

pub(crate) fn assault(
    ai: &mut Ai,
    game: &mut Seat,
    units: &[hecs::Entity],
    site: Position,
    storm: bool,
    events: &mut Vec<Event>,
) -> Option<f32> {
    let (fighters, beside) = {
        let view = game.view();
        let fighters: Vec<hecs::Entity> = units
            .iter()
            .copied()
            .filter(|&u| view.unit_moves_left(u) > 0)
            .collect();
        let beside = fighters
            .first()
            .and_then(|&u| view.own_position(u))
            .and_then(|at| view.distance(at, site))
            == Some(1);
        (fighters, beside)
    };
    if fighters.is_empty() {
        return None;
    }
    let sent = ai
        .probe(
            game,
            Command::EnterSite {
                units: fighters.clone(),
                to: site,
            },
            events,
        )
        .is_ok();
    if sent {
        return None;
    }
    if !beside {
        ai.order(
            game,
            Command::GoTo {
                units: fighters,
                to: site,
            },
            events,
        );
        return None;
    }
    let before = events.len();
    ai.order(
        game,
        Command::MoveStack {
            units: fighters.clone(),
            to: site,
        },
        events,
    );
    let defenders = events[before..].iter().find_map(|e| match e {
        Event::AttackRequested { defenders, .. } => Some(defenders.clone()),
        _ => None,
    })?;
    let (ours, theirs) = {
        let view = game.view();
        (
            crate::view::stack_strength(&view, &fighters),
            crate::view::fighting_strength(&view, &defenders),
        )
    };
    if !storm && ours < theirs * game.view().levers().attack.attack_force {
        return Some(ours);
    }
    crate::military::engage(ai, game, fighters, defenders, events);
    None
}
