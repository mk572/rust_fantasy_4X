//! How many units a city wants in it.

use crate::lever::Levered;
use crate::rank::Rank;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::world::{Command, Event};

use crate::view::{base_garrison, garrison_wanted, is_fighter, unit_strength};
use crate::Ai;
use f4x_master::Seat;

pub fn city_cap(view: &PlayerView, at: Position) -> usize {
    view.tile_limit(at)
}

fn typical_strength(view: &PlayerView) -> f32 {
    let each: Vec<f32> = view
        .my_units()
        .into_iter()
        .filter(|&u| is_fighter(view, u))
        .map(|u| unit_strength(view, u))
        .collect();
    if each.is_empty() {
        return crate::military::LEAST_STRENGTH;
    }
    each.iter().sum::<f32>() / each.len() as f32
}

fn phase_factor(view: &PlayerView, phase: crate::phase::Phase) -> f32 {
    match phase {
        crate::phase::Phase::Build => view.levers().garrison.build_garrison,
        crate::phase::Phase::Secure | crate::phase::Phase::Win => 1.0,
    }
}

pub fn wanted_strength(view: &PlayerView, at: Position, round: u32) -> f32 {
    let usual = wanted_share(view, at, round) * typical_strength(view);
    usual.max(neighbour_guard(view, at))
}

/// What a city needs to stand against the strongest neighbour that no treaty holds back.
pub fn neighbour_guard(view: &PlayerView, at: Position) -> f32 {
    let levers = view.levers().garrison;
    let share = if view.fortress() == Some(at) {
        levers.neighbour_fortress
    } else {
        levers.neighbour_city
    };
    if share <= 0.0 {
        return 0.0;
    }
    strongest_neighbour(view, at) * share
}

/// The strength a city needs to match the whole army of its strongest free neighbour, at most a full stack.
fn strongest_neighbour(view: &PlayerView, at: Position) -> f32 {
    let range = view.levers().shared.rival_range;
    let known = view.known_cities();
    let mut near: Vec<f4x_core::player::PlayerId> = known
        .iter()
        .filter(|&&(_, owner, p)| {
            view.is_diplomat(owner)
                && !view.bound_by_treaty(owner)
                && view.distance(at, p).is_some_and(|d| d <= range)
        })
        .map(|&(_, owner, _)| owner)
        .collect();
    near.sort();
    near.dedup();
    let army = near
        .into_iter()
        .filter_map(|p| view.strength_of(p))
        .map(|s| s.army())
        .fold(0.0, f32::max);
    let full = typical_strength(view) * view.max_battle_side() as f32;
    (army / view.levers().shared.city_defence_factor).min(full)
}

/// Whether the soldiers in the city are too weak for its neighbours.
pub fn is_weak(view: &PlayerView, at: Position) -> bool {
    let wanted = neighbour_guard(view, at);
    wanted > 0.0 && held_by_less(view, at, wanted)
}

fn held_by_less(view: &PlayerView, at: Position, wanted: f32) -> bool {
    let home: Vec<hecs::Entity> = view
        .garrison(at)
        .into_iter()
        .filter(|&u| is_fighter(view, u))
        .collect();
    crate::view::fighting_strength(view, &home) < wanted
}

pub fn wanted_share(view: &PlayerView, at: Position, round: u32) -> f32 {
    let wanted = garrison_wanted(view, at);
    let base = base_garrison(view, at);
    if wanted != base {
        let cut = view.levers().planning.late_garrison_cut * crate::phase::boldness(view, round);
        return wanted as f32 - cut * wanted.saturating_sub(base) as f32;
    }
    let share = wanted as f32 * phase_factor(view, crate::phase::phase(view, round));
    if share > 1.0 {
        share.floor()
    } else {
        share
    }
}

pub fn post(
    view: &PlayerView,
    at: Position,
    soldiers: &[hecs::Entity],
    round: u32,
) -> Vec<hecs::Entity> {
    let wanted = wanted_strength(view, at, round);
    let hero = |u: hecs::Entity| {
        view.unit_def(u)
            .is_some_and(|d| d.kind == f4x_def::rules::UnitKind::Hero)
    };
    let rebels = view
        .city_at(at)
        .and_then(|c| view.city_economy(c))
        .is_some_and(|e| e.rebels > 0);
    let police = |u: hecs::Entity| rebels && view.is_garrison(u) && !hero(u);
    let mut order: Vec<hecs::Entity> = soldiers.to_vec();
    order.sort_by(|&a, &b| {
        let key = |u: hecs::Entity| {
            (
                !police(u),
                hero(u),
                view.unit_stat(u, f4x_def::rules::Stat::Moves) >= view.levers().garrison.fast_moves,
            )
        };
        key(a)
            .cmp(&key(b))
            .then(unit_strength(view, b).rank_cmp(&unit_strength(view, a)))
            .then(view.serial_of(a).cmp(&view.serial_of(b)))
    });
    let mut kept = Vec::new();
    let mut strength = 0.0;
    let mut policing = 0;
    for u in order {
        let needed_for_order = police(u) && policing < view.max_battle_side();
        if strength >= wanted && !needed_for_order {
            break;
        }
        strength += unit_strength(view, u);
        policing += usize::from(needed_for_order);
        kept.push(u);
    }
    kept
}

pub fn thin_out(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let dismissed: Vec<hecs::Entity> = {
        let view = game.view();
        if crate::phase::phase(&view, game.round()) != crate::phase::Phase::Win {
            return;
        }
        let mut out = Vec::new();
        let mine = view.my_units();
        for (_, pos) in view.my_cities() {
            if ai.threatened.contains(&pos) {
                continue;
            }
            let mut fighters: Vec<hecs::Entity> = view
                .garrison(pos)
                .into_iter()
                .filter(|&u| is_fighter(&view, u) && mine.contains(&u))
                .collect();
            let keep = garrison_wanted(&view, pos) + view.levers().garrison.late_spare;
            if fighters.len() <= keep {
                continue;
            }
            fighters.sort_by(|&a, &b| {
                unit_strength(&view, a)
                    .rank_cmp(&unit_strength(&view, b))
                    .then(view.serial_of(a).cmp(&view.serial_of(b)))
            });
            let spare = fighters.len() - keep;
            let tasks = view.tasks();
            out.extend(
                fighters
                    .into_iter()
                    .filter(|&u| {
                        let serial = view.serial_of(u);
                        crate::forge::low_tier(&view, u)
                            && !tasks.roles.is_scouting(serial)
                            && !tasks.roles.is(serial, crate::roles::Role::Raid)
                            && !tasks.roles.is(serial, crate::roles::Role::March)
                            && !tasks.roles.is(serial, crate::roles::Role::SeaParty)
                    })
                    .take(spare),
            );
        }
        out
    };
    for unit in dismissed {
        ai.order(game, Command::DismissUnit { unit }, events);
    }
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, COAST_CITY, INLAND_CITY, P0};
    use f4x_core::wizard::fortress::{Fortress, SummonAt};
    use f4x_core::world::World;
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn two_cities() -> Result<Game, Box<dyn std::error::Error>> {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let events = w.command(Command::FoundCity {
            owner: P0,
            pos: at(INLAND_CITY.0, INLAND_CITY.1),
            name: "Inland".into(),
            race: w.content().rules.races.id_numbered(8 /* high_men */),
            population: 8,
        });
        assert!(!events.iter().any(|e| matches!(e, Event::Rejected(_))));
        let coast = at(COAST_CITY.0, COAST_CITY.1);
        let mut wizard = w.wizard_mut(P0).ok_or("player 0 is a wizard")?;
        wizard.put(Some(Fortress(coast)));
        wizard.put(Some(SummonAt(vec![coast])));
        Ok(w)
    }

    fn held(w: &World, pos: Position) -> usize {
        PlayerView::new(w, P0).garrison(pos).len()
    }

    #[test]
    fn late_in_the_game_the_cheap_units_of_a_full_city_are_let_go_and_the_strong_stay() -> TestResult
    {
        let mut w = two_cities()?;
        let coast = at(COAST_CITY.0, COAST_CITY.1);
        spawn(&mut w, P0, coast, 104 /* high_men_spearmen */, 6);
        let paladins = spawn(&mut w, P0, coast, 113 /* high_men_paladins */, 2);
        w.set_round(400);
        let mut ai = Ai::new(P0);
        thin_out(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        let view = PlayerView::new(&w, P0);
        let left = view.garrison(coast);
        assert!(left.len() < 8, "{} units left", left.len());
        assert!(paladins.iter().all(|p| left.contains(p)));
        assert!(left.len() >= garrison_wanted(&view, coast) + view.levers().garrison.late_spare);
        Ok(())
    }

    #[test]
    fn the_cheap_units_stay_early_in_the_game_and_in_a_threatened_city() -> TestResult {
        let mut w = two_cities()?;
        let coast = at(COAST_CITY.0, COAST_CITY.1);
        spawn(&mut w, P0, coast, 104 /* high_men_spearmen */, 6);
        w.set_round(20);
        let mut ai = Ai::new(P0);
        thin_out(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(held(&w, coast), 6);
        w.set_round(400);
        ai.threatened = vec![coast];
        thin_out(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert_eq!(held(&w, coast), 6);
        Ok(())
    }

    fn harshest_tax(w: &World) -> u8 {
        (w.content().rules.config.tax_unrest_percent.len() - 1) as u8
    }

    #[test]
    fn a_city_with_rebels_keeps_all_its_normal_units_and_one_without_only_what_defence_wants(
    ) -> TestResult {
        let mut w = two_cities()?;
        let inland = at(INLAND_CITY.0, INLAND_CITY.1);
        let spearmen = spawn(&mut w, P0, inland, 104 /* high_men_spearmen */, 8);
        let paladin = spawn(&mut w, P0, inland, 113 /* high_men_paladins */, 1)[0];
        w.set_round(250);
        let all: Vec<hecs::Entity> = spearmen.iter().copied().chain([paladin]).collect();
        let kept = |w: &Game| post(&PlayerView::new(w, P0), inland, &all, w.round());
        let rebels = |w: &World| -> Result<u32, Box<dyn std::error::Error>> {
            let view = PlayerView::new(w, P0);
            let city = view.city_at(inland).ok_or("no city")?;
            Ok(view.city_economy(city).ok_or("no economy")?.rebels)
        };
        w.command(Command::SetTaxRate {
            player: P0,
            rate: 0,
        });
        assert_eq!(rebels(&w)?, 0);
        assert!(kept(&w).len() < all.len(), "{:?}", kept(&w));
        let rate = harshest_tax(&w);
        w.command(Command::SetTaxRate { player: P0, rate });
        assert!(rebels(&w)? > 0, "the harshest tax stirs no unrest");
        let with_rebels = kept(&w);
        assert!(
            all.iter().all(|u| with_rebels.contains(u)),
            "{with_rebels:?}"
        );
        Ok(())
    }

    #[test]
    fn a_building_wizard_wants_less_in_a_quiet_city_than_a_settled_one() -> TestResult {
        let mut w = two_cities()?;
        let inland = at(INLAND_CITY.0, INLAND_CITY.1);
        spawn(&mut w, P0, inland, 104 /* high_men_spearmen */, 1);
        w.set_round(1);
        let building = {
            let view = PlayerView::new(&w, P0);
            assert_eq!(
                crate::phase::phase(&view, w.round()),
                crate::phase::Phase::Build
            );
            wanted_strength(&view, inland, w.round())
        };
        w.set_round(250);
        let settled = {
            let view = PlayerView::new(&w, P0);
            assert_eq!(
                crate::phase::phase(&view, w.round()),
                crate::phase::Phase::Secure
            );
            wanted_strength(&view, inland, w.round())
        };
        assert!(building < settled, "{building} against {settled}");
        Ok(())
    }

    #[test]
    fn a_city_is_weak_beside_a_strong_neighbour_until_a_treaty_or_soldiers_make_it_safe() {
        use crate::testworld::P1;
        use f4x_core::diplomacy::Treaty;
        let weak = |army: usize, treaty: Option<Treaty>| {
            let mut w = crate::diplo_b_stance::tests::pair(1, 8, 20);
            if let Some(treaty) = treaty {
                w.start_treaty(P0, P1, treaty);
            }
            let home = at(COAST_CITY.0, COAST_CITY.1);
            spawn(&mut w, P0, home, 95 /* high_elf_spearmen */, army);
            w.set_round(21);
            let view = PlayerView::new(&w, P0);
            assert!(
                wanted_strength(&view, home, 21) >= neighbour_guard(&view, home),
                "soldiers the city needs do not leave it"
            );
            held_by_less(&view, home, strongest_neighbour(&view, home))
        };
        assert!(weak(0, None), "one soldier against eight");
        assert!(!weak(8, None), "as many as the neighbour");
        assert!(!weak(0, Some(Treaty::Pact)), "a pact holds it back");
    }
}
