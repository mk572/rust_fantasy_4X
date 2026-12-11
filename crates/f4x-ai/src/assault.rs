//! What the attacks on sites (`attack.rs`) and the site job (`site.rs`) share: the strength of a
//! site's guards, and the assault fought out. (The independent cities have no AI of their own: the
//! neutral player of each race plays as any AI does, task 522.)

use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::world::{Command, Event};

use crate::lever::Levered;
use crate::Ai;
use f4x_master::Seat;

/// How strong the guards of a site are, as `unit_strength` measures units, when the player has
/// fought for the site once; `None` when it does not know them.
pub(crate) fn guard_strength(view: &PlayerView, site: Position) -> Option<f32> {
    guard_parts(view, site).map(|(all, _)| all)
}

/// The guards of a site as [`guard_strength`] measures them, and of that the part with weapon
/// immunity (`weapon_immunity`, 72): normal weapons barely hurt those.
pub(crate) fn guard_parts(view: &PlayerView, site: Position) -> Option<(f32, f32)> {
    let rules = &view.content().rules;
    let guards = view.lair_guards(site)?;
    let (mut all, mut immune) = (0.0, 0.0);
    for (id, n) in &guards {
        let def = rules.units.get(*id);
        let worth = rules.unit_worth(def, 0) * *n as f32;
        all += worth;
        if def.abilities.contains(&f4x_core::rules::Ability::new(
            72, /* weapon_immunity */
        )) {
            immune += worth;
        }
    }
    Some((all, immune))
}

/// Assault the site with the units that still have moves. The battle is begun; the game fights it
/// out, or the master does when the turn is deferred (`Controller::defers_fights`). The strength of
/// the stack that stands on the site unseen when it is too much for the force (task 982): the
/// caller keeps the try as a loss.
pub(crate) fn assault(
    ai: &mut Ai,
    game: &mut Seat,
    units: &[hecs::Entity],
    site: Position,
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
    // The guards cannot be seen from outside: a site that has none left refuses, and the stack
    // then walks onto it (below).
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
        // A site nobody guards (the guards cannot be seen from outside) is not fought for: the
        // stack walks onto it and takes the treasure.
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
    // Beside it the stack steps on itself, as a player does: onto an empty site it walks in; a
    // stack the force cannot see (Invisibility: guards that came out of hiding after a fight) is
    // named by the game as the defenders, and fought when the force is enough (task 982). A
    // standing order would stop in front of it every turn.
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
    if ours < theirs * game.view().levers().attack.attack_force {
        return Some(ours);
    }
    crate::military::engage(ai, game, fighters, defenders, events);
    None
}
