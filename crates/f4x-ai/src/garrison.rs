//! How many units stand in a city: what its defence wants (`wanted_strength`, `post`), the
//! late-game dismissal of cheap units (`thin_out`). Sending soldiers to a
//! city that holds too little is `reinforce.rs`.
//!
//! Tests: below, on the shipped content, with a second city.

use crate::lever::Levered;
use crate::rank::Rank;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::world::{Command, Event};

use crate::view::{base_garrison, garrison_wanted, is_fighter, unit_strength};
use crate::Ai;
use f4x_master::Seat;

/// How many units the AI lets stand on `at`: what a square lets in (the game's `tile_limit`).
pub fn city_cap(view: &PlayerView, at: Position) -> usize {
    view.tile_limit(at)
}

/// The strength an average soldier of the wizard has: the unit the defence wanted of a city is
/// counted in.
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

/// What share of the peace-time defence a wizard in `phase` keeps (task 645): while it builds, a
/// young city is held by little and the gold goes to settlers and buildings (`build_garrison`).
fn phase_factor(view: &PlayerView, phase: crate::phase::Phase) -> f32 {
    match phase {
        crate::phase::Phase::Build => view.levers().garrison.build_garrison,
        crate::phase::Phase::Secure | crate::phase::Phase::Win => 1.0,
    }
}

/// The defence strength a city wants: the soldiers `garrison_wanted` asks for, each of the
/// strength of an average soldier of the wizard (so a few strong units or many weak ones meet it
/// alike). A city with no enemy near it (the base count) wants the share its phase gives; a
/// city near the border keeps what the border asks.
pub fn wanted_strength(view: &PlayerView, at: Position, round: u32) -> f32 {
    wanted_share(view, at, round) * typical_strength(view)
}

/// How many average soldiers a city wants: `garrison_wanted`, less the share a building wizard
/// does not keep in a city with no enemy near it. The autobuilder counts the same.
pub fn wanted_share(view: &PlayerView, at: Position, round: u32) -> f32 {
    let wanted = garrison_wanted(view, at);
    let base = base_garrison(view, at);
    if wanted != base {
        // Late in the game a city near a foe keeps less of what the border asks beyond its peace
        // garrison (`late_garrison_cut`), so more soldiers march.
        let cut = view.levers().planning.late_garrison_cut * crate::phase::boldness(view, round);
        return wanted as f32 - cut * wanted.saturating_sub(base) as f32;
    }
    // While the wizard builds up, a city with no enemy near it holds the share of its defence the
    // phase gives; above one soldier the share is rounded down to whole soldiers: the two units a
    // wizard starts with are one garrison and one scout, not two garrisons (and `reinforce.rs` does
    // not call the scout back to make up the difference).
    let share = wanted as f32 * phase_factor(view, crate::phase::phase(view, round));
    if share > 1.0 {
        share.floor()
    } else {
        share
    }
}

/// The soldiers of `at` that are its garrison (`Role::Garrison`): the slow, defensive units
/// first, a hero or a fast unit only when nothing else makes the strength wanted. The others of
/// the city are free for the dispatcher's jobs (task 645).
///
/// A city with rebels keeps its police first (task 730): only normal units and heroes keep order,
/// half a rebel each (`UnitView::is_garrison`), so the normal units that stand in it stay (up to
/// what a battle side holds, the most that calms it) and a fantastic creature, however strong,
/// does not take their place. Heroes keep order too but are the first to be sent off.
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
    // The units the city's order needs: the normal units, while it has rebels.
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

/// Late in the game the cheap units (spearmen, swordsmen) are let go: they cost gold and food, take
/// room in the city's stack and fight no tower or city. A city keeps at least what it wants and the
/// stronger units; the weakest low-tier ones beyond that are dismissed. Not in a threatened city, and
/// not a unit with a task.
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
#[allow(clippy::disallowed_types)] // a test builds the world, then plays through a seat (task 906)
mod tests {
    use super::*;
    use crate::testworld::{at, game, spawn, COAST_CITY, INLAND_CITY, P0};
    use f4x_core::wizard::fortress::{Fortress, SummonAt};
    use f4x_core::world::World;
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// Player 0 with a city on the coast and a second one inland, and its circle on the coast.
    fn two_cities() -> Result<Game, Box<dyn std::error::Error>> {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let events = w.command(Command::FoundCity {
            owner: P0,
            pos: at(INLAND_CITY.0, INLAND_CITY.1),
            name: "Inland".into(),
            race: w.content().rules.races.id_numbered(8),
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
        // Wanted is one at peace and a spare: two stay, and they are the better of the cheap.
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

    /// The rate of tax that stirs the most unrest, whatever the rules table holds.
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
        // On the gentlest tax nothing stirs, and the garrison is what defence wants: not everyone.
        w.command(Command::SetTaxRate {
            player: P0,
            rate: 0,
        });
        assert_eq!(rebels(&w)?, 0);
        assert!(kept(&w).len() < all.len(), "{:?}", kept(&w));
        // With rebels the normal units stay: they keep order, half a rebel each.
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

    /// A wizard that is still building holds its cities with less than one that has settled; a
    /// city near an enemy asks the same in both.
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
}
