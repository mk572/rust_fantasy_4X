//! Class 9, the unit: what a player sees when a unit walks, flies, swims or sails, runs out of moves, is
//! refilled at the turn and is hurt and healed; why a stack finds no way, a party's pace, and the
//! turn's experience and healing. The costs are worked out here from the content (the
//! terrain table, the movement type of the unit) and compared with what the game charges.

use crate::support::{around, worlds};
use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::{Plane, Position};
use f4x_core::player::{PlayerId, MONSTERS};
use f4x_core::rules::unit_flag::UnitFlag;
use f4x_core::rules::{Ability, Stat, UnitId, UnitKind};
use f4x_core::unit::movement::MoveError;
use f4x_core::unit::pathing::failure::{Blocker, NoPath};
use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, Event, Rejection, World};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::MovementType;

fn refusal(events: &[Event]) -> Option<Rejection> {
    events.iter().find_map(|e| match e {
        Event::Rejected(r) => Some(*r),
        _ => None,
    })
}

/// Whether a unit's movement depends on anything but its movement type and the ground: the abilities that
/// change a step (flying, water walking, forest and mountain walking, pathfinding, no body).
fn plain(w: &World, unit: hecs::Entity) -> bool {
    // A flier flies by its movement type; the flag only repeats it.
    let flies = w
        .units()
        .unit_def(unit)
        .is_some_and(|d| d.movement == MovementType::Flying);
    let changes_a_step = |f: UnitFlag| {
        matches!(
            f,
            UnitFlag::WaterWalking
                | UnitFlag::Pathfinding
                | UnitFlag::Forester
                | UnitFlag::Mountaineer
                | UnitFlag::NonCorporeal
                | UnitFlag::WindWalking
        ) || (f == UnitFlag::Flies && !flies)
    };
    ![
        UnitFlag::Flies,
        UnitFlag::WaterWalking,
        UnitFlag::Pathfinding,
        UnitFlag::Forester,
        UnitFlag::Mountaineer,
        UnitFlag::NonCorporeal,
        UnitFlag::WindWalking,
    ]
    .iter()
    .any(|&f| changes_a_step(f) && w.units().unit_has_flag(unit, f))
}

/// What a step onto `to` costs a plain unit of `movement`, from the content; `Err` when it may not enter.
fn cost(
    w: &World,
    movement: MovementType,
    from: Position,
    to: Position,
) -> Result<HalfInt, MoveError> {
    let map = w.map().expect("a map");
    let terrain = w
        .content()
        .terrains
        .get(
            map.plane(to.plane)
                .get(to.x as i32, to.y as i32)
                .expect("a square"),
        )
        .expect("a terrain");
    let water = terrain.class == TerrainClass::Ocean;
    match movement {
        MovementType::Flying => return Ok(HalfInt::from_int(1)),
        MovementType::Swimming if water => return Ok(HalfInt::from_int(1)),
        // A ship: open to water, and to land only in a city of its owner (the squares tried have none).
        MovementType::Sailing if water => return Ok(HalfInt::from_int(1)),
        MovementType::Sailing => return Err(MoveError::Impassable),
        _ => {}
    }
    if water || !terrain.walkable {
        return Err(MoveError::Impassable);
    }
    let both_roads = map.plane(from.plane).has_road(from.x as i32, from.y as i32)
        && map.plane(to.plane).has_road(to.x as i32, to.y as i32);
    if both_roads {
        // A road halves the step; on Myrror every road is enchanted and the step is free.
        return Ok(if to.plane == f4x_core::map::Plane::Myrror {
            HalfInt::ZERO
        } else {
            HalfInt::HALF
        });
    }
    Ok(HalfInt::from_int(i32::from(terrain.move_cost).max(1)))
}

/// A new plain unit of the movement type at `at`, the first the content has.
fn make_plain(
    w: &mut Table,
    owner: f4x_core::player::PlayerId,
    at: Position,
    movement: MovementType,
) -> Option<hecs::Entity> {
    let defs: Vec<UnitId> = w
        .content()
        .rules
        .units
        .defs()
        .iter()
        .filter(|d| d.movement == movement)
        .map(|d| UnitId::new(d.num))
        .collect();
    for unit in defs {
        w.apply(Command::CreateUnit {
            owner,
            pos: at,
            unit,
        });
        let u = *w.units().all_units().last().expect("a unit");
        if plain(w, u) && w.units().unit_moves_left(u) > HalfInt::ZERO {
            return Some(u);
        }
        w.scenario_remove_unit(u);
    }
    None
}

/// An empty square next to `from` that a move can be tried on: no army, no lair, no city, no other feature.
fn open_neighbours(w: &World, from: Position) -> Vec<Position> {
    around(w, from)
        .into_iter()
        .filter(|&to| {
            w.units().units_at(to).is_empty()
                && w.economy().city_at(to).is_none()
                && w.economy().feature_entity_at(to).is_none()
        })
        .collect()
}

#[test]
fn a_step_costs_what_the_terrain_and_the_movement_of_the_unit_say_or_is_refused() {
    let mut tried = 0;
    let mut refused = 0;
    let mut kinds = std::collections::BTreeSet::new();
    for (name, mut w) in worlds() {
        assert!(
            !w.settings().basic.diagonal_extra_cost,
            "the matrix assumes the plain cost"
        );
        let wizard = w
            .player_ids()
            .into_iter()
            .find(|&p| !w.is_neutral_player(p) && w.wizard(p).is_some())
            .expect("a wizard");
        let from = w.economy().cities_of(wizard)[0].1;
        let defs: Vec<_> = w
            .content()
            .rules
            .units
            .defs()
            .iter()
            .map(|d| (UnitId::new(d.num), d.movement))
            .collect();
        for (unit, movement) in defs {
            for to in open_neighbours(&w, from) {
                w.apply(Command::CreateUnit {
                    owner: wizard,
                    pos: from,
                    unit,
                });
                let u = *w.units().all_units().last().expect("the new unit");
                if !plain(&w, u) || w.units().unit_moves_left(u) == HalfInt::ZERO {
                    w.scenario_remove_unit(u);
                    continue;
                }
                let left = w.units().unit_moves_left(u);
                let events = w.apply(Command::MoveStack { units: vec![u], to });
                tried += 1;
                match (cost(&w, movement, from, to), refusal(&events)) {
                    (Ok(c), None) => {
                        assert_eq!(
                            w.units().unit_position(u),
                            Some(to),
                            "{name}: {unit:?} to {to:?}"
                        );
                        assert_eq!(
                            w.units().unit_moves_left(u),
                            left.saturating_sub(c),
                            "{name}: {unit:?} ({movement:?}) to {to:?}: the cost"
                        );
                        kinds.insert(format!("{movement:?}"));
                    }
                    (Err(why), Some(Rejection::Move(got))) => {
                        refused += 1;
                        assert_eq!(got, why, "{name}: {unit:?} to {to:?}");
                        assert_eq!(w.units().unit_position(u), Some(from));
                        assert_eq!(w.units().unit_moves_left(u), left);
                    }
                    (want, got) => panic!(
                        "{name}: {unit:?} ({movement:?}) to {to:?}: wanted {want:?}, got {got:?}"
                    ),
                }
                w.scenario_remove_unit(u);
            }
        }
    }
    assert!(
        tried > 500 && refused > 100,
        "{tried} moves, {refused} refused"
    );
    for kind in ["Walking", "Flying", "Swimming"] {
        assert!(kinds.contains(kind), "{kind} never moved: {kinds:?}");
    }
}

#[test]
fn a_unit_without_moves_cannot_step_and_a_new_turn_gives_them_back() {
    for (name, mut w) in worlds().into_iter().step_by(2) {
        let wizard = w
            .player_ids()
            .into_iter()
            .find(|&p| !w.is_neutral_player(p) && w.wizard(p).is_some())
            .expect("a wizard");
        let units = w.units().player_units(wizard);
        let u = *units.first().expect("a unit");
        let at = w.units().unit_position(u).expect("on the map");
        let max = w.units().unit_max_moves(u);
        assert!(max > HalfInt::ZERO, "{name}: a unit with no moves at all");
        w.scenario_set_moves_left(u, HalfInt::ZERO);
        let to = around(&w, at).into_iter().next().expect("a neighbour");
        assert_eq!(
            refusal(&w.apply(Command::MoveStack { units: vec![u], to })),
            Some(Rejection::Move(MoveError::NoMovesLeft)),
            "{name}"
        );
        assert_eq!(w.units().unit_position(u), Some(at));
        w.start_player_turn(wizard, 2);
        assert_eq!(
            w.units().unit_moves_left(u),
            max,
            "{name}: the moves were not given back"
        );
    }
}

#[test]
fn a_stack_moves_together_and_each_unit_pays_its_own_cost() {
    let mut mixed = 0;
    for (name, mut w) in worlds() {
        let wizard = w
            .player_ids()
            .into_iter()
            .find(|&p| !w.is_neutral_player(p) && w.wizard(p).is_some())
            .expect("a wizard");
        let from = w.economy().cities_of(wizard)[0].1;
        // A walker and a flier together, onto a square that costs the walker more than one move or less.
        for to in open_neighbours(&w, from) {
            let Ok(walk) = cost(&w, MovementType::Walking, from, to) else {
                continue;
            };
            let (Some(a), Some(b)) = (
                make_plain(&mut w, wizard, from, MovementType::Walking),
                make_plain(&mut w, wizard, from, MovementType::Flying),
            ) else {
                continue;
            };
            let (la, lb) = (w.units().unit_moves_left(a), w.units().unit_moves_left(b));
            let events = w.apply(Command::MoveStack {
                units: vec![a, b],
                to,
            });
            assert_eq!(refusal(&events), None, "{name}");
            assert_eq!(w.units().unit_position(a), Some(to));
            assert_eq!(w.units().unit_position(b), Some(to));
            assert_eq!(
                w.units().unit_moves_left(a),
                la.saturating_sub(walk),
                "{name}: the walker"
            );
            assert_eq!(
                w.units().unit_moves_left(b),
                lb.saturating_sub(HalfInt::from_int(1)),
                "{name}: the flier"
            );
            mixed += 1;
            break;
        }
    }
    assert!(mixed >= 2, "{mixed} mixed stacks were moved");
}

/// The moves a new walking unit spends on a move from `from` to `to`; `None` when it does not get there.
fn spent(
    w: &mut Table,
    owner: f4x_core::player::PlayerId,
    from: Position,
    to: Position,
) -> Option<HalfInt> {
    let u = make_plain(w, owner, from, MovementType::Walking)?;
    let left = w.units().unit_moves_left(u);
    w.apply(Command::MoveStack { units: vec![u], to });
    let got = (w.units().unit_position(u) == Some(to))
        .then(|| left.saturating_sub(w.units().unit_moves_left(u)));
    w.scenario_remove_unit(u);
    got
}

#[test]
fn a_step_between_two_river_squares_costs_half_a_move_with_the_river_roads_setting() {
    let mut checked = 0;
    for (name, mut w) in worlds() {
        let wizard = w
            .player_ids()
            .into_iter()
            .find(|&p| !w.is_neutral_player(p) && w.wizard(p).is_some())
            .expect("a wizard");
        let city = w.economy().cities_of(wizard)[0].1;
        for first in open_neighbours(&w, city) {
            // Three squares in a line: the city's neighbour and the one beyond it.
            let beyond = Position {
                x: (2 * first.x + w.map().expect("a map").width() - city.x)
                    % w.map().expect("a map").width(),
                y: (2 * first.y).wrapping_sub(city.y),
                plane: city.plane,
            };
            if beyond.y >= w.map().expect("a map").height()
                || !open_neighbours(&w, first).contains(&beyond)
            {
                continue;
            }
            let (a, b) = (first, beyond);
            for p in [city, a, b] {
                w.scenario_set_road(p, false);
            }
            // Only plain land walks: a river square with the road gone costs its terrain.
            let Some(off) = spent(&mut w, wizard, a, b) else {
                continue;
            };
            w.cheat_set_river(a, true);
            w.cheat_set_river(b, true);
            let still_off = spent(&mut w, wizard, a, b).expect("a move");
            assert_eq!(still_off, off, "{name}: a river changes nothing by itself");
            w.scenario_change_settings(|s| s.rules.river_roads = true);
            let on = spent(&mut w, wizard, a, b).expect("a move");
            assert!(
                on == HalfInt::HALF.min(off),
                "{name}: {a:?} to {b:?} along a river: {on:?} (off: {off:?})"
            );
            // One end off the river: the plain cost again.
            w.cheat_set_river(b, false);
            assert_eq!(
                spent(&mut w, wizard, a, b),
                Some(off),
                "{name}: one bank only"
            );
            checked += 1;
            break;
        }
    }
    assert!(
        checked >= 2,
        "only {checked} worlds had a line of open land"
    );
}

/// A loaded galley of `owner` on a sea square, and every land square beside it filled to the limit
/// with the owner's units, so that whoever comes ashore comes to a full square.
pub(crate) struct ShipByAFullShore {
    pub(crate) ship: hecs::Entity,
    pub(crate) owner: PlayerId,
    aboard: Vec<hecs::Entity>,
    shore: Vec<Position>,
}

pub(crate) fn ships_by_a_full_shore(w: &mut Table) -> Option<ShipByAFullShore> {
    let owner = w.wizards()[0];
    let (width, height) = {
        let map = w.map().expect("a map");
        (map.width(), map.height())
    };
    let empty = |w: &World, at: Position| {
        w.units().units_at(at).is_empty()
            && w.economy().city_at(at).is_none()
            && w.economy().feature_entity_at(at).is_none()
    };
    let squares = (0..height).flat_map(|y| {
        (0..width).map(move |x| Position {
            x,
            y,
            plane: Plane::Arcanus,
        })
    });
    for sea in squares {
        let ocean = |w: &World, at| w.economy().terrain_class_at(at) == Some(TerrainClass::Ocean);
        if !ocean(w, sea) || !empty(w, sea) {
            continue;
        }
        let near = around(w, sea);
        if !near.iter().all(|&p| empty(w, p)) {
            continue;
        }
        let shore: Vec<Position> = near.into_iter().filter(|&p| !ocean(w, p)).collect();
        let Some(&start) = shore.first() else {
            continue;
        };
        let create = |w: &mut Table, pos, unit: u16| {
            w.apply(Command::CreateUnit {
                owner,
                pos,
                unit: UnitId::new(unit),
            });
            *w.units().all_units().last().expect("the new unit")
        };
        let ship = create(w, sea, 36 /* galley */);
        let room = w.economy().ship_room(ship) as usize;
        let aboard: Vec<hecs::Entity> = (0..room)
            .map(|_| create(w, start, 104 /* high_men_spearmen */))
            .collect();
        let events = w.apply(Command::MoveStack {
            units: aboard.clone(),
            to: sea,
        });
        if refusal(&events).is_some() {
            return None;
        }
        for &p in &shore {
            for _ in w.units().units_at(p).len()..w.tile_limit(p) {
                create(w, p, 104);
            }
        }
        return Some(ShipByAFullShore {
            ship,
            owner,
            aboard,
            shore,
        });
    }
    None
}

#[test]
fn units_whose_ship_is_lost_scramble_ashore_onto_a_full_square() {
    let mut landed = 0;
    for (name, mut w) in worlds() {
        let Some(case) = ships_by_a_full_shore(&mut w) else {
            continue;
        };
        w.scenario_remove_unit(case.ship);
        w.start_player_turn(case.owner, 2);
        for &u in &case.aboard {
            // Some drown on the way (the fleeing odds); the rest are on the shore.
            if let Some(at) = w.units().unit_position(u) {
                assert!(case.shore.contains(&at), "{name}: left at {at:?}");
                assert!(w.units().units_at(at).len() > w.tile_limit(at), "{name}");
                landed += 1;
            }
        }
    }
    assert!(landed > 0, "nobody came ashore in any world");
}

#[test]
fn a_ship_let_go_at_sea_drifts_ashore_and_lands_everyone_on_a_full_square() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let Some(case) = ships_by_a_full_shore(&mut w) else {
            continue;
        };
        // Let go for lack of pay: a loaded ship at sea turns neutral and makes for the shore.
        let events = w.apply(Command::ReleaseTroops {
            player: case.owner,
            units: vec![case.ship],
            scrap: Vec::new(),
        });
        assert_eq!(refusal(&events), None, "{name}");
        w.start_player_turn(MONSTERS, 2);
        for &u in &case.aboard {
            let at = w.units().unit_position(u).expect("nobody is lost");
            assert!(case.shore.contains(&at), "{name}: left at {at:?}");
            assert!(w.units().units_at(at).len() > w.tile_limit(at), "{name}");
        }
        tried += 1;
    }
    assert!(tried > 0, "no world had a shore to try");
}

// ---- why a stack has no way, and how fast a party goes ----------------------------------------------

/// The square at the middle of a stretch of open land laid out for a test: every square within
/// `reach` of it grassland, with no city, unit or feature, on the plane of the first city.
fn laid_field(w: &mut Table, reach: i32) -> Option<Position> {
    let plane = w.economy().cities()[0].2.plane;
    let map = w.map().expect("a map");
    let (width, height) = (map.width() as i32, map.height() as i32);
    let block = |at: Position| -> Vec<Position> {
        (-reach..=reach)
            .flat_map(|dx| {
                (-reach..=reach).map(move |dy| Position {
                    x: (at.x as i32 + dx).rem_euclid(width) as u32,
                    y: (at.y as i32 + dy) as u32,
                    plane,
                })
            })
            .collect()
    };
    let middle = (reach..height - reach)
        .flat_map(|y| {
            (0..width).map(move |x| Position {
                x: x as u32,
                y: y as u32,
                plane,
            })
        })
        .find(|&at| {
            block(at).iter().all(|&q| {
                w.units().units_at(q).is_empty()
                    && w.economy().city_at(q).is_none()
                    && w.economy().feature_entity_at(q).is_none()
            })
        })?;
    let grass = w
        .content()
        .terrains
        .first_of_class(TerrainClass::Grassland, plane)
        .expect("grassland");
    for q in block(middle) {
        w.scenario_set_terrain(q, grass);
    }
    Some(middle)
}

fn shifted(w: &World, at: Position, dx: i32, dy: i32) -> Position {
    let width = w.map().expect("a map").width() as i32;
    Position {
        x: (at.x as i32 + dx).rem_euclid(width) as u32,
        y: (at.y as i32 + dy) as u32,
        plane: at.plane,
    }
}

#[test]
fn a_stack_with_no_way_is_told_why_the_target_the_full_squares_or_where_it_is_cut_off() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let Some(start) = laid_field(&mut w, 4) else {
            continue;
        };
        tried += 1;
        let walker = make_plain(&mut w, p, start, MovementType::Walking).expect("a walker");
        let ocean = w
            .content()
            .terrains
            .first_of_class(TerrainClass::Ocean, start.plane)
            .expect("ocean");
        let why = |w: &World, to| {
            assert!(
                w.find_path(&[walker], to).is_none(),
                "{name}: a way to {to:?}"
            );
            w.why_no_path(&[walker], to)
        };
        assert_eq!(w.why_no_path(&[], start), NoPath::NoUnits, "{name}");
        assert_eq!(
            w.why_no_path(&[walker], start),
            NoPath::AlreadyThere,
            "{name}"
        );
        let across = Position {
            plane: match start.plane {
                Plane::Arcanus => Plane::Myrror,
                Plane::Myrror => Plane::Arcanus,
            },
            ..start
        };
        assert_eq!(why(&w, across), NoPath::OtherPlane, "{name}");
        // The target: water, and a square full of the player's own units.
        let target = shifted(&w, start, 3, 0);
        w.scenario_set_terrain(target, ocean);
        assert_eq!(why(&w, target), NoPath::Target(Blocker::Water), "{name}");
        let grass = w
            .content()
            .terrains
            .first_of_class(TerrainClass::Grassland, start.plane)
            .expect("grassland");
        w.scenario_set_terrain(target, grass);
        let limit = w.max_tile();
        let unit = w
            .units()
            .unit_def(walker)
            .map(|d| UnitId::new(d.num))
            .expect("a kind");
        let crowd: Vec<hecs::Entity> = (0..limit)
            .filter_map(|_| {
                w.apply(Command::CreateUnit {
                    owner: p,
                    pos: target,
                    unit,
                })
                .iter()
                .find_map(|e| match e {
                    Event::UnitCreated { unit, .. } => Some(*unit),
                    _ => None,
                })
            })
            .collect();
        assert_eq!(crowd.len(), limit, "{name}");
        let full = Blocker::Full {
            present: limit as u32,
            limit: limit as u32,
        };
        assert_eq!(w.blocker_at(&[walker], target), Some(full), "{name}");
        // (The search itself does not ask whether the target has room: only the reason does.)
        assert_eq!(
            w.why_no_path(&[walker], target),
            NoPath::Target(full),
            "{name}"
        );
        // Water all round the target but one square, and that one full: a way only through it.
        for &u in &crowd {
            w.scenario_remove_unit(u);
        }
        let gap = shifted(&w, target, -1, 0);
        for dx in -1..=1 {
            for dy in -1..=1 {
                let q = shifted(&w, target, dx, dy);
                if q != target && q != gap {
                    w.scenario_set_terrain(q, ocean);
                }
            }
        }
        for _ in 0..limit {
            w.apply(Command::CreateUnit {
                owner: p,
                pos: gap,
                unit,
            });
        }
        assert_eq!(why(&w, target), NoPath::OnlyThroughFullSquares, "{name}");
        // The gap closed by water too: cut off, with the water beyond the last square reached.
        for u in w.units().units_at(gap) {
            w.scenario_remove_unit(u);
        }
        w.scenario_set_terrain(gap, ocean);
        match why(&w, target) {
            NoPath::CutOff {
                stopped, beyond, ..
            } => {
                assert!(
                    w.find_path(&[walker], stopped).is_some() || stopped == start,
                    "{name}"
                );
                let (square, blocker) = beyond.expect("what stopped it");
                assert_eq!(blocker, Blocker::Water, "{name}: {square:?}");
            }
            other => panic!("{name}: {other:?}"),
        }
    }
    assert!(tried > 0, "no world had open land");
}

#[test]
fn a_party_goes_as_fast_as_its_slowest_unit_unless_one_of_them_carries_the_stack() {
    let mut tried = 0;
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let Some(at) = laid_field(&mut w, 1) else {
            continue;
        };
        tried += 1;
        let walker = make_plain(&mut w, p, at, MovementType::Walking).expect("a walker");
        let flier = make_plain(&mut w, p, at, MovementType::Flying).expect("a flier");
        let abilities = w.content().rules.config.abilities.clone();
        let carrier_kind = w
            .content()
            .rules
            .units
            .defs()
            .iter()
            .find(|d| {
                abilities
                    .stack_carriers
                    .iter()
                    .any(|&a| d.abilities.contains(&a))
            })
            .map(|d| UnitId::new(d.num))
            .expect("a unit that carries a stack");
        let carrier = w
            .apply(Command::CreateUnit {
                owner: p,
                pos: at,
                unit: carrier_kind,
            })
            .iter()
            .find_map(|e| match e {
                Event::UnitCreated { unit, .. } => Some(*unit),
                _ => None,
            })
            .expect("room for the carrier");
        let units = w.units();
        let (slow, fast) = (units.unit_mobility(walker), units.unit_mobility(flier));
        assert_eq!(units.party_mobility(&[]), 0.0, "{name}");
        assert_eq!(units.party_mobility(&[walker]), slow, "{name}");
        assert_eq!(
            units.party_mobility(&[walker, flier]),
            slow.min(fast),
            "{name}: the slowest sets the pace"
        );
        // Flying makes a unit quicker than its moves alone.
        let moves = |u| units.unit_stat(u, Stat::Moves) as f32;
        if abilities.flying_movement_pct > 100 {
            assert!(fast > moves(flier), "{name}");
        }
        // A unit that carries the stack lifts the walker to the pace of a flier of its moves.
        let flying = abilities.flying_movement_pct as f32 / 100.0;
        let carried = units.party_mobility(&[walker, carrier]);
        assert!(carried >= slow.min(units.unit_mobility(carrier)), "{name}");
        assert!(
            carried
                >= (flying * moves(walker))
                    .min(flying * moves(carrier))
                    .min(units.unit_mobility(carrier).max(flying * moves(carrier))),
            "{name}: {carried}"
        );
        if flying * moves(walker) > slow && units.unit_mobility(carrier) > slow {
            assert!(carried > slow, "{name}: carried no faster");
        }
    }
    assert!(tried > 0, "no world had open land");
}

// ---- the turn's experience and healing ------------------------------------------------------------

/// A unit of `kind` for `owner` on `at`.
fn make(w: &mut Table, owner: PlayerId, at: Position, kind: UnitId) -> Option<hecs::Entity> {
    w.apply(Command::CreateUnit {
        owner,
        pos: at,
        unit: kind,
    })
    .iter()
    .find_map(|e| match e {
        Event::UnitCreated { unit, .. } => Some(*unit),
        _ => None,
    })
}

#[test]
fn a_living_normal_unit_gains_the_turns_experience_up_to_the_last_level_and_a_creature_none() {
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let home = w.economy().cities_of(p)[0].1;
        let rules = w.content().rules.clone();
        let per_turn = rules.config.renown.xp_per_turn;
        let soldier = rules
            .units
            .defs()
            .iter()
            .find(|d| d.kind == UnitKind::Normal && d.level_path.is_some())
            .expect("a normal unit");
        let cap = soldier
            .level_path
            .and_then(|path| rules.level_paths.get(path).levels.last().map(|l| l.xp))
            .expect("levels");
        let unit = make(&mut w, p, home, UnitId::new(soldier.num)).expect("room");
        let creature = rules
            .units
            .defs()
            .iter()
            .find(|d| d.kind == UnitKind::Summoned)
            .map(|d| UnitId::new(d.num))
            .expect("a creature");
        let beast = make(&mut w, p, home, creature).expect("room");
        let xp = |w: &World, u| w.units().unit_experience(u);
        let (before, beast_before) = (xp(&w, unit), xp(&w, beast));
        w.start_player_turn(p, 2);
        assert_eq!(xp(&w, unit), before + per_turn, "{name}");
        assert_eq!(
            xp(&w, beast),
            beast_before,
            "{name}: a creature learns nothing"
        );
        w.scenario_set_experience(unit, cap);
        w.start_player_turn(p, 3);
        assert_eq!(xp(&w, unit), cap, "{name}: no more than the last level");
    }
}

/// The mean of what `unit`, hurt by `wound` each time, mends in `turns` turn changes of `p`.
fn mean_heal(w: &mut Table, p: PlayerId, unit: hecs::Entity, wound: u32, turns: u32) -> f32 {
    let mut mended = 0;
    for round in 0..turns {
        w.scenario_set_hurt(unit, wound);
        let events = w.start_player_turn(p, round + 2);
        assert!(
            w.units().unit_position(unit).is_some(),
            "the unit is gone: {events:?}"
        );
        let (left, max) = w.units().unit_hits(unit);
        let healed = wound - (max - left);
        assert!(healed >= 1, "a hurt unit mends at least a point");
        mended += healed;
    }
    mended as f32 / turns as f32
}

#[test]
fn a_hurt_unit_mends_faster_in_its_city_than_in_the_field_and_faster_with_a_healer() {
    for (name, mut w) in worlds() {
        let p = w.wizards()[0];
        let home = w.economy().cities_of(p)[0].1;
        // The normal unit with the most hit points, so that the rates differ by whole points.
        let kinds: Vec<UnitId> = w
            .content()
            .rules
            .units
            .defs()
            .iter()
            .filter(|d| d.kind == UnitKind::Normal && d.movement == MovementType::Walking)
            .map(|d| UnitId::new(d.num))
            .collect();
        let mut best: Option<(u32, hecs::Entity)> = None;
        for kind in kinds {
            let Some(u) = make(&mut w, p, home, kind) else {
                continue;
            };
            let max = w.units().unit_hits(u).1;
            if w.units().unit_is_healer(u)
                || w.units().unit_is_death(u)
                || w.units()
                    .unit_has_ability(u, Ability::new(54 /* regeneration */))
            {
                w.scenario_remove_unit(u);
                continue;
            }
            if best.is_none_or(|(m, _)| max > m) {
                if let Some((_, old)) = best {
                    w.scenario_remove_unit(old);
                }
                best = Some((max, u));
            } else {
                w.scenario_remove_unit(u);
            }
        }
        let (max, unit) = best.expect("a normal unit");
        let wound = max - 1;
        let turns = 60;
        let in_city = mean_heal(&mut w, p, unit, wound, turns);
        let field = open_neighbours(&w, home)
            .into_iter()
            .find(|&q| w.economy().city_at(q).is_none())
            .expect("a square beside the city");
        let grass = w
            .content()
            .terrains
            .first_of_class(TerrainClass::Grassland, field.plane)
            .expect("grassland");
        w.scenario_set_terrain(field, grass);
        w.cheat_move_unit(unit, field);
        let in_field = mean_heal(&mut w, p, unit, wound, turns);
        assert!(
            in_city > in_field,
            "{name}: {in_city} in the city, {in_field} in the field"
        );
        // A healer in the stack adds to what it mends.
        let all: Vec<UnitId> = w
            .content()
            .rules
            .units
            .defs()
            .iter()
            .map(|d| UnitId::new(d.num))
            .collect();
        let mut healer = None;
        for k in all {
            let Some(u) = make(&mut w, p, field, k) else {
                continue;
            };
            if w.units().unit_is_healer(u) {
                healer = Some(u);
                break;
            }
            w.scenario_remove_unit(u);
        }
        let healer = healer.expect("a healer");
        let helped = mean_heal(&mut w, p, unit, wound, turns);
        assert!(
            helped > in_field,
            "{name}: {helped} with a healer, {in_field} without"
        );
        assert!(w.units().unit_hits(healer).0 > 0, "{name}");
    }
}

#[test]
fn a_stream_of_life_heals_a_creature_of_death_only_where_the_rules_say() {
    // The shipped game leaves such creatures alone; Caster of Magic heals them.
    let modded = crate::support::with_mod("caster_of_magic");
    assert!(modded.rules.config.spell_effects.stream_heals_death);
    for (with_mod, games) in [
        (false, worlds()),
        (true, crate::support::mod_worlds("caster_of_magic")),
    ] {
        for (name, mut w) in games {
            let p = w.wizards()[0];
            let (city, home) = w.economy().cities_of(p)[0];
            let born_of_death = w
                .content()
                .rules
                .units
                .defs()
                .iter()
                .find(|d| {
                    d.realm == Some(f4x_core::rules::Realm::Death) && d.kind == UnitKind::Summoned
                })
                .map(|d| UnitId::new(d.num))
                .expect("a creature of Death");
            let unit = make(&mut w, p, home, born_of_death).expect("a unit");
            w.scenario_enchant_city(
                city,
                f4x_core::rules::SpellId::new(147 /* stream_of_life */),
                p,
            );
            let wound = w.units().unit_hits(unit).1 - 1;
            w.scenario_set_hurt(unit, wound);
            w.start_player_turn(p, 2);
            let (left, max) = w.units().unit_hits(unit);
            let hurt = max - left;
            if with_mod {
                assert_eq!(hurt, 0, "{name}: Caster of Magic heals it completely");
            } else {
                assert_eq!(
                    hurt, wound,
                    "{name}: the shipped game heals no creature of Death"
                );
            }
        }
    }
}
