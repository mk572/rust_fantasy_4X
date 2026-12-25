//! Clearing guarded sites, by the human's rules (`docs/design.md` 8).

use crate::lever::Levered;
use f4x_core::map::{Plane, Position};
use f4x_core::player::view::PlayerView;

use crate::assault::guard_strength;
use crate::view::unit_strength;

fn apparent(view: &PlayerView, site: Position) -> f32 {
    view.lair_apparent(site).map_or(0.0, |s| s as f32)
}

pub(crate) fn expected(view: &PlayerView, site: Position) -> f32 {
    guard_strength(view, site).unwrap_or_else(|| apparent(view, site))
}

pub(crate) fn lost_before(
    losses: &[(Position, f32)],
    site: Position,
    strength: f32,
    retry_edge: f32,
) -> bool {
    losses
        .iter()
        .any(|&(p, lost)| p == site && strength < lost * retry_edge)
}

pub(crate) fn expected_vs(view: &PlayerView, site: Position, unarmed: f32) -> f32 {
    match crate::assault::guard_parts(view, site) {
        Some((all, immune)) => {
            all + immune * unarmed * (1.0 / view.levers().sites.immune_discount - 1.0)
        }
        None => apparent(view, site),
    }
}

pub(crate) fn unarmed_share(view: &PlayerView, units: &[hecs::Entity]) -> f32 {
    let total: f32 = units.iter().map(|&u| unit_strength(view, u)).sum();
    if total <= 0.0 {
        return 0.0;
    }
    let normal: f32 = units
        .iter()
        .filter(|&&u| !view.unit_has_magical_weapon(u))
        .map(|&u| unit_strength(view, u))
        .sum();
    normal / total * (1.0 - crate::spellhelper::arming_share(view, units.len()))
}

pub(crate) fn live(view: &PlayerView, p: Position) -> bool {
    view.has_lair(p) && view.towers().iter().all(|&(t, intact)| t != p || intact)
}

pub(crate) fn open(view: &PlayerView, p: Position) -> bool {
    live(view, p) && !view.hostile_at(p).is_some_and(|u| !u.is_empty())
}

pub(crate) fn known_sites(view: &PlayerView, blocked: &[f4x_core::map::Plane]) -> Vec<Position> {
    let towers = view.towers();
    let mut found: Vec<Position> = view
        .lair_sites()
        .into_iter()
        .filter(|&p| live(view, p) && towers.iter().all(|&(t, _)| (t.x, t.y) != (p.x, p.y)))
        .collect();
    found.extend(
        towers
            .iter()
            .filter(|&&(p, intact)| intact && !blocked.contains(&p.plane))
            .map(|&(p, _)| p),
    );
    found.sort_by_key(|&p| (p.plane as u8, p.y, p.x));
    found
}

pub(crate) fn blocked_planes(
    view: &PlayerView,
    unreachable: &[Position],
    naval_target: Option<Position>,
) -> Vec<Plane> {
    let mut planes: Vec<Plane> = Vec::new();
    for (_, owner, p) in view.known_cities() {
        if view.is_rival_wizard(owner)
            && (!unreachable.contains(&p) || naval_target == Some(p))
            && !planes.contains(&p.plane)
        {
            planes.push(p.plane);
        }
    }
    planes
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn_tower, COAST_CITY, P0};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn an_unseen_site_is_judged_by_how_it_looks_and_a_fought_one_by_its_guards() -> TestResult {
        use crate::testworld::spawn_site_looking;
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let guards = vec![(f4x_def::rules::UnitId::new(164 /* great_drake */), 2)];
        let (unseen, fought) = (at(12, 6), at(14, 6));
        spawn_site_looking(&mut w, unseen, guards.clone(), Vec::new(), Some(7))?;
        spawn_site_looking(&mut w, fought, guards, vec![P0], Some(7))?;
        w.reveal_map(P0);
        let view = PlayerView::new(&w, P0);
        assert_eq!(expected(&view, unseen), 7.0);
        assert_eq!(expected_vs(&view, unseen, 1.0), 7.0);
        assert!(expected(&view, fought) > 7.0);
        Ok(())
    }

    #[test]
    fn a_tower_is_left_alone_while_a_rival_city_that_can_be_walked_to_is_on_its_plane() -> TestResult
    {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn_tower(&mut w, at(33, 9), true)?;
        w.reveal_map(P0);
        let view = PlayerView::new(&w, P0);
        let rival = at(28, 6);
        let blocked = blocked_planes(&view, &[], None);
        assert_eq!(blocked, vec![rival.plane]);
        assert!(!known_sites(&view, &blocked).contains(&at(33, 9)));
        assert!(blocked_planes(&view, &[rival], None).is_empty());
        assert_eq!(
            blocked_planes(&view, &[rival], Some(rival)),
            vec![rival.plane]
        );
        assert!(known_sites(&view, &[]).contains(&at(33, 9)));
        Ok(())
    }
}
