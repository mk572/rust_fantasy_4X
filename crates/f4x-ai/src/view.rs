//! How the AI weighs strengths, through its [`PlayerView`].

use crate::lever::Levered;
use crate::rank::Rank;
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_def::rules::{MovementType, Stat};

#[derive(Default)]
pub struct ReachCache {
    squares: std::collections::HashMap<(f4x_core::unit::pathing::ReachSignature, Position), bool>,
}

impl ReachCache {
    #[cfg(test)]
    pub fn searches(&self) -> usize {
        self.squares.len()
    }

    pub fn can_reach(&mut self, view: &PlayerView, units: &[hecs::Entity], to: Position) -> bool {
        match view.reach_signature(units) {
            Some(key) => *self
                .squares
                .entry((key, to))
                .or_insert_with(|| view.can_reach(units, to)),
            None => view.can_reach(units, to),
        }
    }
}

pub fn unit_strength(view: &PlayerView, unit: hecs::Entity) -> f32 {
    view.unit_power(unit)
}

pub fn party(view: &PlayerView, units: &[hecs::Entity]) -> Vec<hecs::Entity> {
    let mut party = units.to_vec();
    party.sort_by(|&a, &b| {
        unit_strength(view, b)
            .rank_cmp(&unit_strength(view, a))
            .then(view.serial_of(a).cmp(&view.serial_of(b)))
    });
    party.truncate(view.max_battle_side());
    party
}

pub fn stack_strength(view: &PlayerView, units: &[hecs::Entity]) -> f32 {
    units.iter().map(|&u| unit_strength(view, u)).sum()
}

pub fn fighting_strength(view: &PlayerView, units: &[hecs::Entity]) -> f32 {
    let mut each: Vec<f32> = units.iter().map(|&u| unit_strength(view, u)).collect();
    each.sort_by(|a, b| b.rank_cmp(a));
    each.iter().take(view.max_battle_side()).sum()
}

pub fn is_ship(view: &PlayerView, unit: hecs::Entity) -> bool {
    view.unit_stat(unit, Stat::Transport) > 0
        && view
            .unit_def(unit)
            .is_some_and(|d| d.movement == MovementType::Sailing)
}

pub fn is_coastal(view: &PlayerView, at: Position) -> bool {
    (-1..=1).any(|dy| {
        (-1..=1).any(|dx| {
            view.shift(at, dx, dy)
                .is_some_and(|p| view.terrain_class(p) == Some(TerrainClass::Ocean))
        })
    })
}

pub fn is_fighter(view: &PlayerView, unit: hecs::Entity) -> bool {
    view.unit_def(unit).is_some_and(|d| d.is_fighter())
}

pub fn distance(view: &PlayerView, a: Position, b: Position) -> Option<u32> {
    view.distance(a, b)
}

pub fn base_garrison(view: &PlayerView, at: Position) -> usize {
    let levers = view.levers().garrison;
    if view.fortress() == Some(at) {
        levers.garrison_fortress
    } else {
        levers.garrison_city
    }
}

pub fn garrison_wanted(view: &PlayerView, at: Position) -> usize {
    let fortress = view.fortress() == Some(at);
    let base = base_garrison(view, at);
    let levers = view.levers().garrison;
    let range = view.levers().shared.rival_range;
    let enemies = view.foes_at_war();
    if enemies.is_empty() {
        return base;
    }
    let near = view.known_cities().into_iter().any(|(_, owner, p)| {
        enemies.contains(&owner) && view.distance(at, p).is_some_and(|d| d <= range)
    });
    match (near, fortress) {
        (true, true) => levers.garrison_front_fortress,
        (true, false) => levers.garrison_front_city,
        (false, true) => levers.garrison_war_fortress,
        (false, false) => base,
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, COAST_CITY, INLAND_CITY, P0};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn city() -> Position {
        at(COAST_CITY.0, COAST_CITY.1)
    }

    #[test]
    fn a_stronger_unit_has_a_bigger_strength_and_a_stack_adds_up() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let spear = spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 1)[0];
        let paladin = spawn(&mut w, P0, city(), 113 /* high_men_paladins */, 1)[0];
        let view = PlayerView::new(&w, P0);
        let (spear_s, paladin_s) = (unit_strength(&view, spear), unit_strength(&view, paladin));
        assert!(
            spear_s > 0.0 && paladin_s > spear_s,
            "{spear_s} {paladin_s}"
        );
        assert_eq!(
            stack_strength(&view, &[spear, paladin]),
            spear_s + paladin_s
        );
        Ok(())
    }

    #[test]
    fn the_strengths_of_every_unit_and_stack_are_finite_ordered_and_never_lowered() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let nums: Vec<u16> = w
            .content()
            .rules
            .units
            .defs()
            .iter()
            .map(|d| d.num)
            .collect();
        let mut stack: Vec<hecs::Entity> = Vec::new();
        for num in &nums {
            stack.extend(spawn(&mut w, P0, city(), *num, 1));
        }
        assert!(stack.len() > 100, "a unit of every type ({})", stack.len());
        let view = PlayerView::new(&w, P0);
        for &u in &stack {
            let s = unit_strength(&view, u);
            assert!(s.is_finite() && s >= 0.0, "{s}");
        }
        let (mut whole, mut backwards) = (0.0, 0.0);
        let mut grown = 0.0_f32;
        for i in 0..stack.len() {
            let so_far = &stack[..=i];
            let value = stack_strength(&view, so_far);
            assert!(value >= grown, "adding unit {i} lowered the stack");
            assert!(fighting_strength(&view, so_far) <= value * (1.0 + 1e-5));
            grown = value;
            whole = value;
        }
        let mut reversed = stack.clone();
        reversed.reverse();
        for (i, _) in reversed.iter().enumerate() {
            backwards = stack_strength(&view, &reversed[..=i]);
        }
        assert!(
            (whole - backwards).abs() <= whole.abs() * 1e-4,
            "{whole} against {backwards}"
        );
        assert_eq!(
            fighting_strength(&view, &stack).to_bits(),
            fighting_strength(&view, &reversed).to_bits(),
            "what a square puts into a battle does not depend on the order"
        );
        let (a, b) = (party(&view, &stack), party(&view, &reversed));
        assert_eq!(a, b, "the party does not depend on the order");
    }

    #[test]
    fn a_party_is_the_strongest_nine_of_a_stack_and_never_more() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let mut stack = spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 10);
        stack.extend(spawn(
            &mut w,
            P0,
            city(),
            113, /* high_men_paladins */
            2,
        ));
        let view = PlayerView::new(&w, P0);
        let band = party(&view, &stack);
        assert_eq!(band.len(), view.max_battle_side());
        assert!(
            band.len() < stack.len(),
            "a square holds more than a battle"
        );
        let paladin = unit_strength(&view, stack[10]);
        assert!(band[..2]
            .iter()
            .all(|&u| unit_strength(&view, u) == paladin));
        assert_eq!(
            stack_strength(&view, &band),
            fighting_strength(&view, &stack)
        );
        assert_eq!(party(&view, &stack[..3]).len(), 3);
    }

    #[test]
    fn a_stack_fights_with_its_strongest_nine() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let stack = spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 12);
        let view = PlayerView::new(&w, P0);
        let one = unit_strength(&view, stack[0]);
        let near = |a: f32, b: f32| (a - b).abs() <= 1e-4 * b;
        assert!(near(fighting_strength(&view, &stack[..3]), 3.0 * one));
        assert!(
            near(
                fighting_strength(&view, &stack),
                view.max_battle_side() as f32 * one
            ),
            "the rest are a reserve"
        );
    }

    #[test]
    fn only_a_unit_that_fights_on_land_is_a_fighter_and_only_a_carrier_that_sails_is_a_ship() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let spear = spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 1)[0];
        let galley = spawn(&mut w, P0, city(), 36 /* galley */, 1)[0];
        let settlers = spawn(&mut w, P0, city(), 111 /* high_men_settlers */, 1)[0];
        let view = PlayerView::new(&w, P0);
        assert!(is_fighter(&view, spear) && !is_ship(&view, spear));
        assert!(is_ship(&view, galley) && !is_fighter(&view, galley));
        assert!(!is_fighter(&view, settlers) && !is_ship(&view, settlers));
    }

    #[test]
    fn the_cache_gives_the_answer_of_a_search_for_each_stack_and_keeps_one_per_kind() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let spears = spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 3);
        let galley = spawn(&mut w, P0, city(), 36 /* galley */, 1)[0];
        let view = PlayerView::new(&w, P0);
        let mut cache = ReachCache::default();
        let inland = at(INLAND_CITY.0, INLAND_CITY.1);
        let squares = [inland, city(), at(0, 0), at(5, 5)];
        for stack in [&spears[..1], &spears[1..3], &spears[..], &[galley][..]] {
            for &to in &squares {
                for _ in 0..2 {
                    assert_eq!(
                        cache.can_reach(&view, stack, to),
                        view.can_reach(stack, to),
                        "{to:?}"
                    );
                }
            }
        }
        assert_eq!(
            view.reach_signature(&spears[..1]),
            view.reach_signature(&spears[1..2])
        );
        assert_ne!(
            view.reach_signature(&spears[..1]),
            view.reach_signature(&[galley])
        );
    }

    #[test]
    fn the_region_of_a_failed_search_is_what_the_stack_can_walk_to() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let spears = spawn(&mut w, P0, city(), 104 /* high_men_spearmen */, 2);
        let galley = spawn(&mut w, P0, city(), 36 /* galley */, 1)[0];
        let view = PlayerView::new(&w, P0);
        let squares = [
            at(INLAND_CITY.0, INLAND_CITY.1),
            at(0, 0),
            at(5, 5),
            at(8, 8),
        ];
        for stack in [&spears[..1], &spears[..], &[galley][..]] {
            for &to in &squares {
                let region = view.unreached_region(stack, &[to]);
                assert_eq!(region.is_none(), view.reaches_any(stack, &[to]), "{to:?}");
                if let Some(region) = region {
                    assert_eq!(region, view.reachable(stack), "{to:?}");
                    assert!(!region.contains(&to));
                }
            }
        }
    }

    #[test]
    fn five_hundred_units_on_a_few_squares_cost_a_few_searches() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let squares = [
            city(),
            at(INLAND_CITY.0, INLAND_CITY.1),
            at(2, 2),
            at(3, 5),
            at(8, 8),
        ];
        let mut all = Vec::new();
        for &square in &squares {
            all.extend(spawn(
                &mut w, P0, square, 104, /* high_men_spearmen */
                100,
            ));
        }
        assert_eq!(all.len(), 500);
        let view = PlayerView::new(&w, P0);
        let mut cache = ReachCache::default();
        let target = at(6, 3);
        let reached = all
            .iter()
            .filter(|&&u| cache.can_reach(&view, &[u], target))
            .count();
        assert!(reached <= 500);
        assert_eq!(
            cache.searches(),
            squares.len(),
            "one search for each square the units stand on, not one for each unit"
        );
    }

    #[test]
    fn a_square_is_coastal_when_the_sea_touches_it() {
        let w = game(COAST_CITY, 8 /* high_men */);
        let view = PlayerView::new(&w, P0);
        assert!(is_coastal(&view, city()));
        assert!(!is_coastal(&view, at(INLAND_CITY.0, INLAND_CITY.1)));
    }

    #[test]
    fn a_city_keeps_one_fighter_at_home_and_the_fortress_city_two() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let inland = at(INLAND_CITY.0, INLAND_CITY.1);
        assert_eq!(garrison_wanted(&PlayerView::new(&w, P0), city()), 1);
        w.wizard_mut(P0)
            .ok_or("player 0 is a wizard")?
            .put(Some(f4x_core::wizard::fortress::Fortress(city())));
        let view = PlayerView::new(&w, P0);
        assert_eq!(garrison_wanted(&view, city()), 2);
        assert_eq!(garrison_wanted(&view, inland), 1);
        Ok(())
    }
}
