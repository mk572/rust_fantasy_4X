//! Ships to another land mass (`docs/ai-design.md` 4).

use crate::rank::Rank;
use f4x_core::city::production::{ProductionError, ProductionItem};
use f4x_core::diplomacy::{DiplomacyCommand, Treaty};
use f4x_core::map::Position;
use f4x_core::player::view::PlayerView;
pub(crate) use f4x_core::unit::voyage::landing;
use f4x_core::world::serial::Serial;
use f4x_core::world::{Command, Event};
use f4x_def::rules::{BuildingId, Rules, UnitId};

use crate::view::{is_coastal, is_fighter, is_ship};
use crate::Ai;
use f4x_master::Seat;

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Plan {
    pub target: Position,
    pub land: Position,
    pub sea: Position,
    pub port: Position,
}

pub fn port_item(view: &PlayerView, city: hecs::Entity, big: bool) -> Option<ProductionItem> {
    let rules = &view.content().rules;
    let can = |i: &ProductionItem| view.can_build(city, *i).is_ok();
    let unit = |id: UnitId| {
        rules
            .units
            .try_get(id)
            .map(|_| ProductionItem::Unit(id))
            .filter(can)
    };
    let needs = |id: UnitId| {
        let first = rules.units.try_get(id).map(|_| id);
        first.map_or_else(Vec::new, |u| chain(rules, &rules.units.get(u).requires))
    };
    let (galley, trireme) = (
        rules.config.targets.galley_unit,
        rules.config.targets.trireme_unit,
    );
    let first_of = |list: Vec<BuildingId>| {
        list.into_iter()
            .map(ProductionItem::Building)
            .find(|i| can(i))
    };
    if let Some(ship) = unit(galley) {
        return Some(ship);
    }
    if !big {
        if let Some(item) = unit(trireme).or_else(|| first_of(needs(trireme))) {
            return Some(item);
        }
    }
    let yard = rules
        .units
        .try_get(galley)
        .and_then(|u| u.requires.first().copied());
    let yard_possible = yard.is_some_and(|y| {
        !matches!(
            view.can_build(city, ProductionItem::Building(y)),
            Err(ProductionError::WrongRace
                | ProductionError::NotCoastal
                | ProductionError::WrongTerrain)
        )
    });
    if yard_possible {
        if let Some(item) = first_of(needs(galley)) {
            return Some(item);
        }
    }
    unit(trireme).or_else(|| first_of(needs(trireme)))
}

fn chain(rules: &Rules, wanted: &[BuildingId]) -> Vec<BuildingId> {
    let mut out = wanted.to_vec();
    let mut next = 0;
    while let Some(&b) = out.get(next) {
        let def = rules.buildings.get(b);
        for &need in def.replaces.iter().chain(&def.requires) {
            if !out.contains(&need) {
                out.push(need);
            }
        }
        next += 1;
    }
    out
}

pub(crate) fn is_trireme(view: &PlayerView, item: ProductionItem) -> bool {
    let rules = &view.content().rules;
    matches!(item, ProductionItem::Unit(u)
        if u == rules.config.targets.trireme_unit)
}

fn my_ships(view: &PlayerView) -> Vec<hecs::Entity> {
    let mut ships: Vec<hecs::Entity> = view
        .my_units()
        .into_iter()
        .filter(|&u| is_ship(view, u))
        .collect();
    view.sort_by_serial(&mut ships);
    ships
}

fn is_tower(view: &PlayerView, target: Position) -> bool {
    view.city_at(target).is_none() && view.towers().iter().any(|&(p, _)| p == target)
}

fn choose_tower_plan(ai: &Ai, view: &PlayerView, coastal: &[Position]) -> Option<Plan> {
    let nothing_known = !view
        .known_cities()
        .iter()
        .any(|&(_, o, _)| view.is_rival_wizard(o));
    if !nothing_known {
        return None;
    }
    let mut towers: Vec<Position> = view
        .towers()
        .into_iter()
        .filter(|&(p, intact)| {
            intact && !ai.naval_bad.contains(&p) && crate::scout::worth_crossing(view, p)
        })
        .map(|(p, _)| p)
        .collect();
    towers.sort_by_key(|p| (p.plane as u8, p.y, p.x));
    for target in towers {
        let walkable = view.my_cities().into_iter().any(|(_, city)| {
            let fighters: Vec<_> = view
                .garrison(city)
                .into_iter()
                .filter(|&u| is_fighter(view, u))
                .collect();
            fighters
                .iter()
                .copied()
                .find(|&u| view.is_walker(u))
                .or(fighters.first().copied())
                .is_some_and(|u| {
                    crate::military::neighbours(view, target)
                        .into_iter()
                        .any(|p| view.hostile_at(p).is_none() && view.can_reach(&[u], p))
                })
        });
        if walkable {
            continue;
        }
        let Some((land, sea)) = landing(view, target) else {
            continue;
        };
        let port = coastal
            .iter()
            .copied()
            .filter(|p| p.plane == sea.plane)
            .min_by_key(|&p| (view.distance(p, sea).unwrap_or(u32::MAX), p.y, p.x));
        if let Some(port) = port {
            return Some(Plan {
                target,
                land,
                sea,
                port,
            });
        }
    }
    None
}

fn landing_plan(
    ai: &Ai,
    view: &PlayerView,
    round: u32,
    coastal: &[Position],
    wanted: impl Fn(f4x_core::player::PlayerId) -> bool,
) -> Option<Plan> {
    let taken = ai.operations();
    let mut targets: Vec<Position> = ai
        .unreachable
        .iter()
        .copied()
        .filter(|t| !ai.naval_bad.contains(t) && !taken.contains(t))
        .collect();
    targets.sort_by(|a, b| {
        let held =
            |t: &Position| crate::military::expected_defence(view, &ai.city_memory, round, *t);
        held(a)
            .rank_cmp(&held(b))
            .then((a.plane as u8, a.y, a.x).cmp(&(b.plane as u8, b.y, b.x)))
    });
    for target in targets {
        let owner = view
            .city_at(target)
            .and_then(|c| view.city_owner(c))
            .filter(|&o| o != view.me() && wanted(o) && crate::attack::may_target(view, o));
        if owner.is_none() {
            continue;
        }
        let Some((land, sea)) = landing(view, target) else {
            continue;
        };
        let port = coastal
            .iter()
            .copied()
            .filter(|p| p.plane == sea.plane)
            .min_by_key(|&p| (view.distance(p, sea).unwrap_or(u32::MAX), p.y, p.x));
        if let Some(port) = port {
            return Some(Plan {
                target,
                land,
                sea,
                port,
            });
        }
    }
    None
}

fn coastal_cities(ai: &Ai, view: &PlayerView) -> Vec<Position> {
    view.my_cities()
        .into_iter()
        .filter(|&(c, p)| {
            is_coastal(view, p)
                && !ai.naval_bad.contains(&p)
                && view.city_economy(c).is_some_and(|e| e.figures > 0)
        })
        .map(|(_, p)| p)
        .collect()
}

fn choose_plan(ai: &Ai, view: &PlayerView, round: u32) -> Option<Plan> {
    let coastal = coastal_cities(ai, view);
    landing_plan(ai, view, round, &coastal, |_| true)
        .or_else(|| choose_tower_plan(ai, view, &coastal))
}

/// One more landing, only on a player at war.
pub(crate) fn next_landing(ai: &Ai, view: &PlayerView, round: u32) -> Option<Plan> {
    let at_war = view.foes_at_war();
    landing_plan(ai, view, round, &coastal_cities(ai, view), |o| {
        at_war.contains(&o)
    })
}

pub fn run(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let me = ai.player;
    {
        let view = game.view();
        if let Some(plan) = ai.naval {
            let enemy = if is_tower(&view, plan.target) {
                view.towers()
                    .iter()
                    .any(|&(p, intact)| p == plan.target && intact)
            } else {
                view.city_at(plan.target)
                    .and_then(|c| view.city_owner(c))
                    .is_some_and(|o| o != me && crate::attack::may_target(&view, o))
            };
            let port = view.city_at(plan.port).and_then(|c| view.city_owner(c)) == Some(me);
            if !enemy || !port {
                ai.naval = None;
            }
        }
        if ai.naval.is_none() && ai.campaign.is_none() {
            ai.naval = choose_plan(ai, &view, game.round());
        }
    }
    sea_scout(ai, game);
    if ai.naval.is_none() {
        return;
    }
    let scouting: Vec<hecs::Entity> = {
        let view = game.view();
        let tasks = view.tasks();
        my_ships(&view)
            .into_iter()
            .filter(|&s| tasks.roles.is_scouting(view.serial_of(s)))
            .collect()
    };
    if !scouting.is_empty() {
        let serials: Vec<Serial> = {
            let view = game.view();
            scouting.iter().map(|&s| view.serial_of(s)).collect()
        };
        ai.write(game)
            .release_many(&serials, crate::roles::Role::Scout);
        ai.write(game).release_role(crate::roles::Role::SeaParty);
        ai.order(game, Command::ClearOrders { units: scouting }, events);
    }
}

pub(crate) fn declare_war_on_city(
    ai: &mut Ai,
    game: &mut Seat,
    target: Position,
    events: &mut Vec<Event>,
) -> bool {
    let me = ai.player;
    let owner = {
        let view = game.view();
        view.city_at(target)
            .and_then(|c| view.city_owner(c))
            .filter(|&o| view.is_diplomat(o))
    };
    let Some(owner) = owner else {
        return true;
    };
    match game.view().treaty_with(owner) {
        Treaty::War => true,
        Treaty::None if !game.view().knows(owner) => true,
        Treaty::None if !crate::attack::may_declare(&game.view(), owner) => false,
        Treaty::None => {
            if ai
                .send(
                    game,
                    Command::Diplomacy(DiplomacyCommand::DeclareWar {
                        player: me,
                        on: owner,
                    }),
                    events,
                )
                .is_ok()
            {
                ai.memory.put().enemy = Some((owner, game.round()));
            }
            true
        }
        Treaty::Pact | Treaty::Alliance => false,
    }
}

fn sea_scout(ai: &mut Ai, game: &mut Seat) {
    let view = game.view();
    let known = view.known_cities();
    let nothing_known = !known.iter().any(|&(_, o, _)| view.is_rival_wizard(o))
        || !known
            .iter()
            .any(|&(_, o, _)| o != ai.player && crate::attack::may_target(&view, o));
    if ai.naval.is_some()
        || ai.campaign.is_some()
        || !ai.nothing_on_foot
        || !nothing_known
        || ai.sea_done
    {
        ai.sea_port = None;
        return;
    }
    if ai.sea_port.is_none() {
        ai.sea_port = view
            .my_cities()
            .into_iter()
            .find(|&(c, p)| {
                is_coastal(&view, p) && view.city_economy(c).is_some_and(|e| e.figures > 0)
            })
            .map(|(_, p)| p);
    }
    if let Some(ship) = my_ships(&view).into_iter().next() {
        let serial = view.serial_of(ship);
        crate::go_on(
            ai.write(game)
                .claim(serial, crate::roles::Role::Scout, None),
        );
        ai.sea_scouting = true;
    }
}

pub(crate) fn release_scouts(ai: &mut Ai, game: &mut Seat, events: &mut Vec<Event>) {
    let ships: Vec<hecs::Entity> = {
        let view = game.view();
        let tasks = view.tasks();
        tasks
            .roles
            .scouting()
            .into_iter()
            .filter_map(|s| view.my_unit(s))
            .filter(|&u| is_ship(&view, u))
            .collect()
    };
    if ships.is_empty() {
        return;
    }
    let serials: Vec<Serial> = {
        let view = game.view();
        ships.iter().map(|&s| view.serial_of(s)).collect()
    };
    ai.write(game)
        .release_many(&serials, crate::roles::Role::Scout);
    ai.write(game).release_role(crate::roles::Role::SeaParty);
    ai.sea_scouting = false;
    ai.order(game, Command::ClearOrders { units: ships }, events);
}

#[cfg(test)]
#[allow(clippy::disallowed_types)]
mod tests {
    use super::*;
    use crate::testworld::{
        at, build, game, plant_forest, spawn, spawn_tower, COAST_CITY, ENEMY_CITY, INLAND_CITY, P0,
        P1,
    };
    use f4x_core::map::terrain::TerrainClass;
    use f4x_core::world::World;
    use f4x_def::half_int::HalfInt;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn port() -> Position {
        at(COAST_CITY.0, COAST_CITY.1)
    }

    fn enemy() -> Position {
        at(ENEMY_CITY.0, ENEMY_CITY.1)
    }

    fn port_builds(world: &World) -> Option<String> {
        let view = PlayerView::new(world, P0);
        let city = view.city_at(port())?;
        let rules = &view.content().rules;
        Some(match port_item(&view, city, true)? {
            ProductionItem::Building(b) => rules.buildings.get(b).id.clone(),
            ProductionItem::Unit(u) => rules.units.get(u).id.clone(),
            other => format!("{other:?}"),
        })
    }

    #[test]
    fn a_race_with_a_ship_yard_works_up_to_a_galley() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        plant_forest(&mut w, at(COAST_CITY.0 - 1, COAST_CITY.1 - 1));
        assert_eq!(port_builds(&w).as_deref(), Some("ship_wrights_guild"));
        build(&mut w, port(), &[9 /* ship_wrights_guild */]);
        assert_eq!(port_builds(&w).as_deref(), Some("sawmill"));
        build(&mut w, port(), &[12 /* sawmill */]);
        assert_eq!(port_builds(&w).as_deref(), Some("ship_yard"));
        build(&mut w, port(), &[10 /* ship_yard */]);
        assert_eq!(port_builds(&w).as_deref(), Some("galley"));
    }

    #[test]
    fn a_race_without_a_ship_yard_stops_at_the_trireme() {
        let mut w = game(COAST_CITY, 1 /* beastmen */);
        assert_eq!(port_builds(&w).as_deref(), Some("ship_wrights_guild"));
        build(&mut w, port(), &[9 /* ship_wrights_guild */]);
        assert_eq!(port_builds(&w).as_deref(), Some("trireme"));
    }

    #[test]
    fn a_city_away_from_the_sea_is_never_offered_a_ship() -> TestResult {
        let mut w = game(INLAND_CITY, 8 /* high_men */);
        let inland = at(INLAND_CITY.0, INLAND_CITY.1);
        build(
            &mut w,
            inland,
            &[
                9,  /* ship_wrights_guild */
                12, /* sawmill */
                10, /* ship_yard */
            ],
        );
        let view = PlayerView::new(&w, P0);
        let city = view.city_at(inland).ok_or("the city is there")?;
        assert_eq!(port_item(&view, city, true), None);
        Ok(())
    }

    #[test]
    fn a_landing_is_a_shore_square_beside_the_city_and_the_sea_beside_that() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let view = PlayerView::new(&w, P0);
        let (land, sea) = landing(&view, enemy()).ok_or("a landing")?;
        assert_ne!(land, enemy());
        assert_ne!(view.terrain_class(land), Some(TerrainClass::Ocean));
        assert_eq!(view.terrain_class(sea), Some(TerrainClass::Ocean));
        assert_eq!(view.distance(land, sea), Some(1));
        assert!(view.distance(land, enemy()).is_some_and(|d| d <= 2));
        Ok(())
    }

    #[test]
    fn no_landing_is_known_for_ground_the_wizard_has_not_seen() {
        let w = game(COAST_CITY, 8 /* high_men */);
        let view = PlayerView::new(&w, P0);
        assert_eq!(landing(&view, enemy()), None);
    }

    #[test]
    fn the_plan_sails_from_the_coastal_city_to_a_landing_by_the_enemy() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        ai.unreachable.push(enemy());
        let view = PlayerView::new(&w, P0);
        let plan = choose_plan(&ai, &view, w.round()).ok_or("a plan")?;
        assert_eq!(plan.target, enemy());
        assert_eq!(plan.port, port());
        assert_eq!(view.terrain_class(plan.sea), Some(TerrainClass::Ocean));
        assert_ne!(view.terrain_class(plan.land), Some(TerrainClass::Ocean));
        Ok(())
    }

    #[test]
    fn there_is_no_plan_without_a_target_a_coast_or_after_a_failure() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        assert_eq!(choose_plan(&ai, &PlayerView::new(&w, P0), w.round()), None);
        ai.unreachable.push(enemy());
        ai.naval_bad.push(enemy());
        assert_eq!(choose_plan(&ai, &PlayerView::new(&w, P0), w.round()), None);
        ai.naval_bad = vec![port()];
        assert_eq!(choose_plan(&ai, &PlayerView::new(&w, P0), w.round()), None);
        let mut inland = game(INLAND_CITY, 8 /* high_men */);
        inland.reveal_map(P0);
        let mut ai = Ai::new(P0);
        ai.unreachable.push(enemy());
        assert_eq!(
            choose_plan(&ai, &PlayerView::new(&inland, P0), w.round()),
            None
        );
    }

    #[test]
    fn a_guarded_tower_across_the_sea_is_a_target_while_no_rival_is_known() -> TestResult {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let tower = at(33, 9);
        spawn_tower(&mut w, tower, true)?;
        w.explore(P0, tower, HalfInt::from_raw(5));
        let ai = Ai::new(P0);
        let plan =
            choose_plan(&ai, &PlayerView::new(&w, P0), w.round()).ok_or("a plan for the tower")?;
        assert_eq!(plan.target, tower);
        assert_eq!(plan.port, port());
        for plane in f4x_core::map::Plane::all() {
            w.explore(P0, Position { plane, ..tower }, HalfInt::from_raw(5));
        }
        w.reveal_map(P0);
        assert_eq!(choose_plan(&ai, &PlayerView::new(&w, P0), w.round()), None);
        Ok(())
    }

    #[test]
    fn an_idle_ship_scouts_once_no_rival_is_known_and_no_scout_has_land_in_walking_reach() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        let ship = spawn(&mut w, P0, port(), 36 /* galley */, 1)[0];
        let serial = PlayerView::new(&w, P0).serial_of(ship);
        let mut ai = Ai::new(P0);
        ai.nothing_on_foot = true;
        sea_scout(&mut ai, &mut Seat::new(&mut w, P0));
        assert!(ai.sea_scouting);
        assert!(ai.tasks(&w).roles.is_scouting(serial));
    }

    #[test]
    fn no_ship_scouts_while_a_rival_is_known_or_land_is_still_open() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, port(), 36 /* galley */, 1);
        w.reveal_map(P0);
        let mut ai = Ai::new(P0);
        ai.nothing_on_foot = true;
        sea_scout(&mut ai, &mut Seat::new(&mut w, P0));
        assert!(!ai.sea_scouting, "the enemy city is known");
        let mut fresh = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut fresh, P0, port(), 36 /* galley */, 1);
        let mut ai = Ai::new(P0);
        sea_scout(&mut ai, &mut Seat::new(&mut fresh, P0));
        assert!(!ai.sea_scouting, "land scouting is not over");
    }

    #[test]
    fn a_ship_scouts_while_the_only_rival_known_is_one_it_may_not_attack() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        spawn(&mut w, P0, port(), 36 /* galley */, 1);
        w.reveal_map(P0);
        w.make_contact(P0, P1);
        w.start_treaty(P0, P1, f4x_core::diplomacy::Treaty::Pact);
        let mut ai = Ai::new(P0);
        ai.nothing_on_foot = true;
        sea_scout(&mut ai, &mut Seat::new(&mut w, P0));
        assert!(
            ai.sea_scouting,
            "a city of a partner under a pact is no enemy found"
        );
    }

    #[test]
    fn a_sea_scout_is_called_off_once_a_landing_is_planned() {
        let mut w = game(COAST_CITY, 8 /* high_men */);
        w.reveal_map(P0);
        let ship = spawn(&mut w, P0, port(), 36 /* galley */, 1)[0];
        let serial = PlayerView::new(&w, P0).serial_of(ship);
        let mut ai = Ai::new(P0);
        let _ = ai
            .write(&mut Seat::new(&mut w, P0))
            .claim(serial, crate::roles::Role::Scout, None);
        ai.unreachable.push(enemy());
        run(&mut ai, &mut Seat::new(&mut w, P0), &mut Vec::new());
        assert!(ai.naval.is_some());
        assert!(
            !ai.tasks(&w).roles.is_scouting(serial),
            "the ship carries the landing now"
        );
    }
}
