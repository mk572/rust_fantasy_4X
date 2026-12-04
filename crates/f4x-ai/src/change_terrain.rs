//! Change Terrain (task 642): the AI casts it to put out another wizard's volcano on its land and
//! to feed its cities. The rule (which square first, which squares are left alone) is in
//! `docs/ai-design.md` section 17.
//!
//! Tests: at the end of this file, on the shipped rules.

use f4x_core::city::economy::area_offsets;
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
use f4x_core::rules::exec::Target;
use f4x_def::half_int::HalfInt;
use f4x_def::rules::SpellId;

/// How much a square is wanted for the spell, the more wanted first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Tier {
    /// Another wizard's volcano: it gives them power.
    Volcano,
    /// A desert or a swamp: nothing is lost with it.
    Poor,
    /// A forest, hills or mountains: only for a city at its food limit, when no city has a poor
    /// square left.
    Other,
}

/// The classes a city keeps at least one square of: its buildings and its production want them.
const KEPT: [TerrainClass; 3] = [
    TerrainClass::Forest,
    TerrainClass::Hills,
    TerrainClass::Mountains,
];

fn tier(class: TerrainClass) -> Option<Tier> {
    match class {
        TerrainClass::Desert | TerrainClass::Swamp => Some(Tier::Poor),
        c if KEPT.contains(&c) => Some(Tier::Other),
        // Grassland would turn into forest; the rest cannot be changed.
        _ => None,
    }
}

/// The squares a city works, its own included, nearest first, in a fixed order.
fn worked(view: &PlayerView, city: Position) -> Vec<Position> {
    let mut offsets: Vec<(i32, i32)> = area_offsets().collect();
    // A stable sort: the squares of one distance stay row by row.
    offsets.sort_by_key(|&(dx, dy)| dx.abs().max(dy.abs()));
    offsets
        .into_iter()
        .filter_map(|(dx, dy)| view.shift(city, dx, dy))
        .collect()
}

/// The food the ground of this class gives on the square's plane.
fn food(view: &PlayerView, class: TerrainClass, at: Position) -> HalfInt {
    let terrains = &view.content().terrains;
    terrains
        .first_of_class(class, at.plane)
        .and_then(|id| terrains.get(id))
        .map_or(HalfInt::ZERO, |d| d.food)
}

/// Whether changing the square leaves each of the own cities that work it another square of its
/// class (a river square gives no production, so it does not count as one).
fn spares_the_last(
    view: &PlayerView,
    cities: &[Vec<Position>],
    square: Position,
    class: TerrainClass,
) -> bool {
    cities.iter().filter(|a| a.contains(&square)).all(|area| {
        area.iter().any(|&other| {
            other != square && !view.has_river(other) && view.terrain_class(other) == Some(class)
        })
    })
}

/// The square to cast on and how much it is wanted. First another wizard's volcano on the land of
/// any own city, the fortress city first. Then the food, for a city that more of it would let
/// grow: a poor square of any such city before any other square, and the other land only of a
/// city whose population has reached what it is fed for. Among cities the one nearest that limit
/// first; in a city the square the spell does most for (`spellhelper::land_worth`) of the
/// `land_candidates` that gain the most food, of equals the one that gains more, then the nearer. Left alone: a river
/// square (it gives its food whatever the ground), corrupted land (it feeds no one after the cast
/// either), the wizard's own volcano, and the last forest, hills or mountains of an own city.
pub(crate) fn choice(view: &PlayerView, spell: SpellId) -> Option<(Tier, Target)> {
    let fortress = view.fortress();
    let mut cities = view.my_cities();
    cities.sort_by_key(|&(c, p)| (Some(p) != fortress, view.serial_of(c)));
    let areas: Vec<Vec<Position>> = cities.iter().map(|&(_, p)| worked(view, p)).collect();
    let volcano = areas
        .iter()
        .flatten()
        .filter(|&&p| {
            view.volcano_owner(p)
                .is_some_and(|owner| view.is_rival_wizard(owner))
        })
        .map(|&p| Target::Tile(p))
        .find(|&t| view.can_aim(spell, Some(t)));
    if let Some(target) = volcano {
        return Some((Tier::Volcano, target));
    }
    // The room each city has to grow, and its place in `areas`.
    let mut hungry: Vec<(u32, usize)> = cities
        .iter()
        .enumerate()
        .filter_map(|(i, &(c, _))| {
            let e = view.city_economy(c)?;
            (e.figures > 0 && e.max_size < view.max_city_size())
                .then(|| (e.max_size.saturating_sub(e.figures), i))
        })
        .collect();
    hungry.sort_unstable();
    [Tier::Poor, Tier::Other].into_iter().find_map(|wanted| {
        hungry
            .iter()
            .filter(|&&(room, _)| wanted == Tier::Poor || room == 0)
            .find_map(|&(_, i)| {
                let mut squares: Vec<(HalfInt, Position)> = areas
                    .get(i)?
                    .iter()
                    .filter_map(|&p| {
                        let class = view.terrain_class(p)?;
                        if tier(class) != Some(wanted)
                            || view.has_river(p)
                            || view.is_corrupted(p)
                            || view.volcano_owner(p).is_some()
                            || (wanted == Tier::Other && !spares_the_last(view, &areas, p, class))
                        {
                            return None;
                        }
                        let after = view.change_terrain_result(p)?;
                        Some((food(view, after, p) - food(view, class, p), p))
                    })
                    .filter(|&(gain, _)| gain > HalfInt::ZERO)
                    .collect();
                // A stable sort: the nearer of two equal gains stays first.
                squares.sort_by_key(|&(gain, _)| std::cmp::Reverse(gain));
                // Of the squares that feed the city more, the one the spell does most for
                // (`spellhelper::land_worth`, task 889); of equals the one that gains more food.
                let mut aimed: Vec<(f32, Target)> = squares
                    .into_iter()
                    .map(|(_, p)| Target::Tile(p))
                    .filter(|&t| view.can_aim(spell, Some(t)))
                    .take(
                        crate::lever::Levered::levers(view)
                            .spell_value
                            .land_candidates as usize,
                    )
                    .map(|t| (crate::spellhelper::land_worth(view, spell, t), t))
                    .collect();
                aimed.sort_by(|a, b| b.0.total_cmp(&a.0));
                aimed.first().map(|&(_, t)| (wanted, t))
            })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testworld::{at, game, COAST_CITY, P0, P1};
    use f4x_core::player::PlayerId;
    use f4x_core::world::{Command, Event};
    use f4x_master::Game;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    const HOME: (u32, u32) = COAST_CITY;

    fn spell() -> Result<SpellId, String> {
        crate::testworld::shipped()
            .rules
            .spells
            .id_numbered(15 /* change_terrain */)
            .ok_or("Change Terrain is shipped".into())
    }

    /// The square `(dx, dy)` away from the home city.
    fn by_home(dx: i32, dy: i32) -> Position {
        at(
            HOME.0.saturating_add_signed(dx),
            HOME.1.saturating_add_signed(dy),
        )
    }

    /// A game with the land of the home city all grassland but for the squares given.
    fn land(squares: &[(Position, TerrainClass)]) -> Result<Game, Box<dyn std::error::Error>> {
        let mut w = game(HOME, 8 /* high_men */);
        w.reveal_map(P0);
        for &(square, class) in squares {
            lay(&mut w, square, class)?;
        }
        Ok(w)
    }

    fn lay(w: &mut Game, square: Position, class: TerrainClass) -> TestResult {
        let terrain = w
            .content()
            .terrains
            .first_of_class(class, square.plane)
            .ok_or("the class is shipped")?;
        w.scenario_set_terrain(square, terrain);
        Ok(())
    }

    /// The home city's population grows to what it is fed for.
    fn fill_home(w: &mut Game) -> TestResult {
        let view = PlayerView::new(w, P0);
        let city = view.city_at(by_home(0, 0)).ok_or("the home city")?;
        let fed = view.city_economy(city).ok_or("an economy")?.max_size;
        assert!(fed < view.max_city_size(), "food is the limit: {fed}");
        w.scenario_set_citizens(city, fed);
        Ok(())
    }

    fn pick(w: &Game) -> Result<Option<(Tier, Position)>, String> {
        let view = PlayerView::new(w, P0);
        Ok(match choice(&view, spell()?) {
            Some((tier, Target::Tile(p))) => Some((tier, p)),
            Some((_, other)) => return Err(format!("not a square: {other:?}")),
            None => None,
        })
    }

    use TerrainClass::{Desert, Forest, Grassland, Hills, Mountains, Swamp};

    #[test]
    fn a_desert_comes_first_then_a_swamp_and_then_the_other_land() -> TestResult {
        let (swamp, desert) = (by_home(-1, 0), by_home(-2, 0));
        let (near_forest, far_forest) = (by_home(0, -1), by_home(-2, 1));
        let mut w = land(&[
            (near_forest, Forest),
            (far_forest, Forest),
            (swamp, Swamp),
            (desert, Desert),
        ])?;
        assert_eq!(pick(&w)?, Some((Tier::Poor, desert)), "gains the most");
        lay(&mut w, desert, Grassland)?;
        assert_eq!(pick(&w)?, Some((Tier::Poor, swamp)));
        lay(&mut w, swamp, Grassland)?;
        fill_home(&mut w)?;
        assert_eq!(pick(&w)?, Some((Tier::Other, near_forest)), "the nearer");
        Ok(())
    }

    #[test]
    fn forests_and_hills_stay_while_the_city_has_room_to_grow() -> TestResult {
        let mut w = land(&[
            (by_home(-1, 0), Forest),
            (by_home(-2, 0), Forest),
            (by_home(0, -1), Hills),
            (by_home(0, 1), Hills),
        ])?;
        assert_eq!(pick(&w)?, None, "room to grow");
        fill_home(&mut w)?;
        assert!(matches!(pick(&w)?, Some((Tier::Other, _))), "at the limit");
        Ok(())
    }

    #[test]
    fn another_wizards_volcano_comes_before_a_desert_whatever_the_citys_size() -> TestResult {
        let (desert, volcano) = (by_home(-1, 0), by_home(-2, 0));
        let mut w = land(&[(desert, Desert)])?;
        w.reveal_map(P1);
        cast_now(&mut w, P1, 98 /* raise_volcano */, volcano)?;
        assert_eq!(pick(&w)?, Some((Tier::Volcano, volcano)));
        let view = PlayerView::new(&w, P0);
        let city = view.city_at(by_home(0, 0)).ok_or("the home city")?;
        let max = view.city_economy(city).ok_or("an economy")?.max_size;
        let max = u8::try_from(max)?;
        w.scenario_change_settings(|s| s.rules.max_city_size = max);
        assert_eq!(pick(&w)?, Some((Tier::Volcano, volcano)), "at the cap");
        cast_now(&mut w, P0, 15 /* change_terrain */, volcano)?;
        assert_eq!(PlayerView::new(&w, P0).volcano_owner(volcano), None);
        Ok(())
    }

    #[test]
    fn land_of_grassland_alone_is_left_as_it_is() -> TestResult {
        assert_eq!(pick(&land(&[])?)?, None);
        Ok(())
    }

    #[test]
    fn the_last_forest_hills_and_mountains_of_a_city_are_kept() -> TestResult {
        let mut w = land(&[
            (by_home(-1, 0), Forest),
            (by_home(-2, 0), Hills),
            (by_home(0, -1), Mountains),
        ])?;
        fill_home(&mut w)?;
        assert_eq!(pick(&w)?, None, "one of each");
        for (second, class) in [
            (by_home(-1, 1), Forest),
            (by_home(-1, -1), Hills),
            (by_home(0, 1), Mountains),
        ] {
            lay(&mut w, second, class)?;
            fill_home(&mut w)?;
            let (tier, square) = pick(&w)?.ok_or("one of a pair can go")?;
            assert_eq!(tier, Tier::Other);
            let view = PlayerView::new(&w, P0);
            assert_eq!(view.terrain_class(square), Some(class), "{class:?}");
            lay(&mut w, second, Grassland)?;
        }
        Ok(())
    }

    #[test]
    fn a_river_square_does_not_count_as_the_citys_other_forest() -> TestResult {
        let (river, dry) = (by_home(-1, 0), by_home(-2, 0));
        let mut w = land(&[(river, Forest), (dry, Forest)])?;
        let mut map = w.map().ok_or("the game has a map")?.clone();
        map.plane_mut(river.plane).set_river(river.x, river.y, true);
        w.set_map(map);
        fill_home(&mut w)?;
        assert_eq!(pick(&w)?, None);
        Ok(())
    }

    #[test]
    fn a_river_corrupted_land_and_an_own_volcano_are_left_alone() -> TestResult {
        let (river, spoiled) = (by_home(-1, 0), by_home(-2, 0));
        let volcano = by_home(0, -1);
        let mut w = land(&[
            (river, Desert),
            (spoiled, Desert),
            (by_home(0, 1), Mountains),
        ])?;
        let mut map = w.map().ok_or("the game has a map")?.clone();
        map.plane_mut(river.plane).set_river(river.x, river.y, true);
        map.plane_mut(spoiled.plane)
            .set_corrupted(spoiled.x, spoiled.y, true);
        w.set_map(map);
        cast_now(&mut w, P0, 98 /* raise_volcano */, volcano)?;
        assert_eq!(PlayerView::new(&w, P0).volcano_owner(volcano), Some(P0));
        fill_home(&mut w)?;
        // The volcano is mountains too, so the other mountains are not the city's last.
        assert_eq!(pick(&w)?, Some((Tier::Other, by_home(0, 1))));
        Ok(())
    }

    #[test]
    fn a_city_that_can_grow_no_further_is_given_no_more_food() -> TestResult {
        let mut w = land(&[(by_home(-1, 0), Desert)])?;
        assert!(pick(&w)?.is_some());
        let view = PlayerView::new(&w, P0);
        let (city, _) = view.my_cities()[0];
        let max = view.city_economy(city).ok_or("an economy")?.max_size;
        let max = u8::try_from(max)?;
        w.scenario_change_settings(|s| s.rules.max_city_size = max);
        assert_eq!(pick(&w)?, None);
        Ok(())
    }

    #[test]
    fn a_desert_of_any_city_comes_before_the_other_land_of_a_city_nearer_its_food_limit(
    ) -> TestResult {
        let second = (3, 8);
        let desert = at(second.0 - 1, second.1);
        let mut w = land(&[(by_home(-1, 0), Forest), (by_home(-2, 0), Forest)])?;
        let events = w.command(Command::FoundCity {
            owner: P0,
            pos: at(second.0, second.1),
            name: "Second".into(),
            race: w.content().rules.races.id_numbered(8),
            population: 1,
        });
        assert!(
            !events.iter().any(|e| matches!(e, Event::Rejected(_))),
            "{events:?}"
        );
        w.reveal_map(P0);
        lay(&mut w, desert, Desert)?;
        let view = PlayerView::new(&w, P0);
        let spare = |p: (u32, u32)| {
            let city = view.city_at(at(p.0, p.1))?;
            let e = view.city_economy(city)?;
            Some(e.max_size.saturating_sub(e.figures))
        };
        assert!(
            spare(HOME).ok_or("home")? < spare(second).ok_or("second")?,
            "the home city is nearer its limit"
        );
        assert_eq!(pick(&w)?, Some((Tier::Poor, desert)));
        Ok(())
    }

    /// The wizard casts the spell on the square, paid at once.
    fn cast_now(w: &mut Game, caster: PlayerId, number: u16, square: Position) -> TestResult {
        let id = w
            .content()
            .rules
            .spells
            .id_numbered(number)
            .ok_or("the spell is shipped")?;
        w.cheat_learn_spell(caster, id);
        w.treasury_mut(caster).ok_or("a treasury")?.mana = HalfInt::from_int(10_000);
        w.scenario_casting_with(caster, id, 0, 0);
        let events = w.command(Command::ResolveCast {
            player: caster,
            target: Target::Tile(square),
        });
        assert!(
            !events.iter().any(|e| matches!(e, Event::Rejected(_))),
            "{events:?}"
        );
        Ok(())
    }
}
