//! A small two-island world for the AI's unit tests.

use f4x_core::feature::entity::Placement;
use f4x_core::feature::lair::Lair;
use f4x_core::map::{Grid, Map, Plane, Position};
use f4x_core::player::PlayerId;
use f4x_def::content::Content;
use f4x_master::Game;

use f4x_core::world::testutil::Table;
use f4x_core::world::{Command, World};

pub const P0: PlayerId = PlayerId(0);
pub const P1: PlayerId = PlayerId(1);

const WIDTH: u32 = 40;
const HEIGHT: u32 = 14;
const WEST: std::ops::RangeInclusive<u32> = 3..=10;
const EAST: std::ops::RangeInclusive<u32> = 28..=35;
const ROWS: std::ops::RangeInclusive<u32> = 3..=10;

pub use f4x_def::testdir::shipped;

pub fn levers() -> &'static f4x_def::rules::ai_strategy::StrategyAiRules {
    &shipped().rules.ai_strategy
}

pub fn content() -> std::sync::Arc<Content> {
    shipped().clone()
}

pub fn fresh_game() -> Result<Game, Box<dyn std::error::Error>> {
    Ok(scripted(Game::from(f4x_newgame::setup::new_game(
        shipped(),
        &f4x_newgame::setup::NewGame {
            seed: 7,
            ..Default::default()
        },
    )?)))
}

fn scripted(mut game: Game) -> Game {
    game.set_battle_brain(Some(f4x_ai::battle::brain()));
    game
}

pub fn at(x: u32, y: u32) -> Position {
    Position {
        plane: Plane::Arcanus,
        x,
        y,
    }
}

pub const COAST_CITY: (u32, u32) = (10, 6);
pub const INLAND_CITY: (u32, u32) = (6, 6);
pub const ENEMY_CITY: (u32, u32) = (28, 6);

pub fn game(city0: (u32, u32), race: u16) -> Game {
    game_seeded(city0, race, 7)
}

pub fn game_rival_across(city0: (u32, u32), race: u16) -> Game {
    build_game(city0, race, 7, Plane::Myrror, &[])
}

pub fn game_seeded(city0: (u32, u32), race: u16, seed: u64) -> Game {
    build_game(city0, race, seed, Plane::Arcanus, &[])
}

pub fn game_with_rivers(city0: (u32, u32), race: u16, rivers: &[(u32, u32)]) -> Game {
    build_game(city0, race, 7, Plane::Arcanus, rivers)
}

pub fn game_with_strait(city0: (u32, u32), race: u16) -> Game {
    build_game_in(city0, race, 7, Plane::Arcanus, &[], true)
}

fn build_game(
    city0: (u32, u32),
    race: u16,
    seed: u64,
    rival_plane: Plane,
    rivers: &[(u32, u32)],
) -> Game {
    build_game_in(city0, race, seed, rival_plane, rivers, false)
}

fn build_game_in(
    city0: (u32, u32),
    race: u16,
    seed: u64,
    rival_plane: Plane,
    rivers: &[(u32, u32)],
    strait: bool,
) -> Game {
    let content = content();
    let ocean = content.terrains.id_numbered(8 /* ocean */).expect("ocean");
    let grass = content
        .terrains
        .id_numbered(4 /* grassland */)
        .expect("grassland");
    let build = |rivers: &[(u32, u32)]| {
        let mut grid = Grid::new(WIDTH, HEIGHT, ocean);
        for y in ROWS {
            for x in WEST.chain(EAST) {
                grid.set(x, y, grass);
            }
            if strait {
                for x in (*WEST.end() + 1)..*EAST.start() - 1 {
                    grid.set(x, y, grass);
                }
            }
        }
        for &(x, y) in rivers {
            grid.set_river(x, y, true);
        }
        grid
    };
    let race_id = content
        .rules
        .races
        .id_numbered(race)
        .expect("the race exists");
    let mut world = Table::empty(seed);
    world.set_content(content);
    world.scenario_change_settings(|s| {
        s.rules.max_tile = f4x_core::world::setting::DEFAULT_MAX_TILE
    });
    world.set_map(Map::new(build(rivers), build(&[])));
    world.add_player(P0, "West");
    world.add_player(P1, "East");
    for (owner, (x, y), name) in [(P0, city0, "Westport"), (P1, ENEMY_CITY, "Eastport")] {
        let events = world.apply(Command::FoundCity {
            owner,
            pos: Position {
                plane: if owner == P1 {
                    rival_plane
                } else {
                    Plane::Arcanus
                },
                ..at(x, y)
            },
            name: name.into(),
            race: Some(race_id),
            population: 8,
        });
        assert!(
            !events
                .iter()
                .any(|e| matches!(e, f4x_core::world::Event::Rejected(_))),
            "city {name} not founded: {events:?}"
        );
    }
    scripted(Game::from(world))
}

pub(crate) fn feed(w: &mut Game, at: Position) {
    let Some(city) = w.economy().city_at(at) else {
        panic!("no city at {at:?}")
    };
    let Some(owner) = w.economy().city_owner(city) else {
        panic!("no owner at {at:?}")
    };
    let food: Vec<_> = w
        .content()
        .rules
        .buildings
        .iter()
        .filter(|(_, b)| {
            b.effects.iter().any(|r| {
                matches!(r.effect, f4x_def::rules::effects::Effect::Modify { stat, .. }
                    if stat == f4x_def::rules::Stat::CityFood)
            })
        })
        .map(|(id, _)| id)
        .collect();
    for building in food {
        w.scenario_set_building(city, building, true);
    }
    let most = w.economy().city_economy(city).map_or(0, |e| e.max_size);
    w.scenario_set_citizens(city, most);
    w.balance_farmers(owner);
}

pub fn spawn(
    world: &mut World,
    owner: PlayerId,
    pos: Position,
    unit: u16,
    count: usize,
) -> Vec<hecs::Entity> {
    let id = world
        .content()
        .rules
        .units
        .id_numbered(unit)
        .unwrap_or_else(|| panic!("no unit {unit}"));
    (0..count)
        .map(|_| world.spawn_unit(owner, pos, id))
        .collect()
}

/// The number of the slowest unit a city trains that walks: for a way that must take several turns.
pub fn slowest_soldier() -> u16 {
    use f4x_def::rules::{MovementType, UnitKind};
    let units = &shipped().rules.units;
    units
        .iter()
        .map(|(_, d)| d)
        .filter(|d| d.kind == UnitKind::Normal && d.movement == MovementType::Walking)
        .filter(|d| d.hireable && !d.never_built)
        .min_by_key(|d| (d.stats.get(&f4x_def::rules::Stat::Moves), d.num))
        .expect("a unit that walks")
        .num
}

/// Leaves each unit this many moves for the turn, so that a test does not depend on how fast the content
/// makes it.
pub fn set_moves(world: &mut World, units: &[hecs::Entity], moves: i32) {
    for &u in units {
        world.scenario_set_moves_left(u, f4x_def::half_int::HalfInt::from_int(moves));
    }
}

pub fn spawn_site(
    world: &mut World,
    pos: Position,
    guards: Vec<(f4x_def::rules::UnitId, u32)>,
    fought_by: Vec<PlayerId>,
) -> Result<hecs::Entity, &'static str> {
    spawn_site_looking(world, pos, guards, fought_by, None)
}

pub fn spawn_site_looking(
    world: &mut World,
    pos: Position,
    guards: Vec<(f4x_def::rules::UnitId, u32)>,
    fought_by: Vec<PlayerId>,
    apparent: Option<u32>,
) -> Result<hecs::Entity, &'static str> {
    let feature = world
        .content()
        .features
        .id_numbered(13 /* monster_lair */)
        .ok_or("monster_lair is shipped")?;
    Ok(world.spawn_feature(Placement {
        at: pos,
        feature,
        node: None,
        lair: Some(Lair {
            intact: true,
            gold: 300,
            mana: 0,
            items: Vec::new(),
            prisoner: false,
            special: 0,
            fought_by,
            apparent,
        }),
        guards,
    }))
}

pub fn spawn_tower(
    world: &mut World,
    pos: Position,
    intact: bool,
) -> Result<hecs::Entity, &'static str> {
    spawn_tower_looking(world, pos, intact, None)
}

pub fn spawn_tower_looking(
    world: &mut World,
    pos: Position,
    intact: bool,
    apparent: Option<u32>,
) -> Result<hecs::Entity, &'static str> {
    let feature = world
        .content()
        .features
        .id_numbered(21 /* tower */)
        .ok_or("tower is shipped")?;
    Ok(world.spawn_feature(Placement {
        at: pos,
        feature,
        node: None,
        lair: Some(Lair {
            intact,
            gold: 0,
            mana: 0,
            items: Vec::new(),
            prisoner: false,
            special: 0,
            fought_by: Vec::new(),
            apparent,
        }),
        guards: if intact {
            vec![(f4x_def::rules::UnitId::new(174 /* zombies */), 1)]
        } else {
            Vec::new()
        },
    }))
}

pub fn build(world: &mut World, pos: Position, buildings: &[u16]) {
    let city = world.economy().city_at(pos).expect("a city there");
    for id in buildings {
        let b = world
            .content()
            .rules
            .buildings
            .id_numbered(*id)
            .unwrap_or_else(|| panic!("no building {id}"));
        world.scenario_set_building(city, b, true);
    }
}

pub fn plant_forest(world: &mut World, pos: Position) {
    let forest = world
        .content()
        .terrains
        .first_of_class(f4x_def::map::TerrainClass::Forest, pos.plane)
        .expect("forest");
    assert!(world.cheat_set_terrain(pos, forest));
}

pub fn real_battle(
    ours: &[(u16, f4x_battle::map::Pos)],
    theirs: &[(u16, f4x_battle::map::Pos)],
    seed: u64,
) -> f4x_battle::battle::Battle {
    use f4x_battle::map::BattleMap;
    use f4x_battle::Side;
    let mut w = game_seeded(COAST_CITY, 7, seed);
    let mut spawn_all = |owner: PlayerId, x: u32, list: &[(u16, f4x_battle::map::Pos)]| {
        list.iter()
            .map(|&(number, _)| spawn(&mut w, owner, at(x, 4), number, 1)[0])
            .collect::<Vec<_>>()
    };
    let attackers = spawn_all(P0, 4, ours);
    let defenders = spawn_all(P1, 5, theirs);
    w.command(Command::BeginBattle {
        attackers,
        defenders,
    });
    let mut b = w.battle().expect("a battle began").clone();
    b.map = BattleMap::open(b.content.rules.battle.movement);
    let mut placed = vec![false; b.units.len()];
    let mut order = Vec::new();
    for (side, list) in [(Side::Attacker, ours), (Side::Defender, theirs)] {
        for &(number, cell) in list {
            let kind = w.content().rules.units.id_numbered(number);
            let at = b
                .units
                .iter()
                .position(|u| u.side == side && u.unit_id == kind && !placed[u.id])
                .expect("the battle has the unit");
            placed[at] = true;
            b.units[at].cell = cell;
            order.push(at);
        }
    }
    let mut units: Vec<_> = order.iter().map(|&i| b.units[i].clone()).collect();
    for (id, u) in units.iter_mut().enumerate() {
        u.id = id;
    }
    b.units = units;
    b
}

pub fn learn_a_battle_spell(w: &mut World) -> Result<(), Box<dyn std::error::Error>> {
    let id = w
        .content()
        .rules
        .spells
        .id_numbered(4 /* web */)
        .ok_or("a battle spell is in the content")?;
    let spell = w.content().rules.spells.get(id);
    assert!(spell
        .contexts
        .contains(&f4x_def::rules::CastContext::Battle));
    w.cheat_learn_spell(P0, id);
    w.wizard_mut(P0)
        .ok_or("player 0 is a wizard")?
        .put(Some(f4x_core::wizard::sheet::Skill {
            points: 400,
            left: 10,
        }));
    Ok(())
}

pub fn set_mana(w: &mut World, mana: i32) -> Result<(), Box<dyn std::error::Error>> {
    w.treasury_mut(P0).ok_or("a treasury")?.mana = f4x_def::half_int::HalfInt::from_int(mana);
    Ok(())
}

pub fn fill_west(w: &mut Game) {
    let race = w.content().rules.races.id_numbered(8 /* high_men */);
    for x in 3..=10 {
        for y in 3..=10 {
            w.command(Command::FoundCity {
                owner: P0,
                pos: at(x, y),
                name: format!("C{x}{y}"),
                race,
                population: 5,
            });
        }
    }
}

pub fn tally(w: &mut Game) {
    let round = w.round();
    w.set_round(round);
}
