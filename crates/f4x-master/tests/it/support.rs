//! Test support: the fresh games of core, as worlds and as a [`Game`].

use f4x_core::map::terrain::TerrainClass;
use f4x_core::map::Position;
use f4x_core::player::PlayerId;
use f4x_core::world::testutil::sweep::around;
use f4x_core::world::testutil::{fresh, shipped, Table, FRESH_WORLDS};
use f4x_core::world::{Command, Event, World};
use f4x_def::half_int::HalfInt;
use f4x_def::rules::{UnitId, UnitKind};
use f4x_master::Game;

pub fn games() -> Vec<(String, Game)> {
    FRESH_WORLDS
        .iter()
        .map(|&(w, s)| {
            let world = fresh(w, s).unwrap_or_else(|e| panic!("{e}"));
            (format!("{w} wizards, seed {s}"), Game::from(world))
        })
        .collect()
}

pub fn content() -> std::sync::Arc<f4x_def::content::Content> {
    shipped()
}

pub fn text(w: &World) -> String {
    w.snapshot().to_text().expect("a game writes as text")
}

pub fn busy_round(game: &mut Game, limit: usize) -> Vec<Event> {
    let mut events = Vec::new();
    for u in game.units().all_units().into_iter().take(limit) {
        let Some(at) = game.units().unit_position(u) else {
            continue;
        };
        for to in around(game.world(), at) {
            let out = game.command(Command::MoveStack { units: vec![u], to });
            let refused = out.iter().any(|e| matches!(e, Event::Rejected(_)));
            events.extend(out);
            if !refused {
                break;
            }
        }
    }
    events.extend(game.play_round());
    events
}

pub fn worlds() -> Vec<(String, Table)> {
    FRESH_WORLDS
        .iter()
        .map(|&(w, s)| {
            let world = fresh(w, s).unwrap_or_else(|e| panic!("{e}"));
            (format!("{w} wizards, seed {s}"), world)
        })
        .collect()
}

#[derive(Debug, Clone, PartialEq)]
pub struct State {
    game: f4x_core::world::save::Snapshot,
    draws: u64,
}

impl State {
    pub fn save(&self) -> &f4x_core::world::save::Snapshot {
        &self.game
    }
}

pub fn state(game: &Game) -> State {
    State {
        game: game.snapshot(),
        draws: game.draws(),
    }
}

/// Entity handles are blanked: a loaded game numbers its entities afresh.
pub fn shape(events: &[Event]) -> String {
    let text = format!("{events:?}");
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < chars.len() {
        let start = i;
        while i < chars.len() && chars[i].is_ascii_digit() {
            i += 1;
        }
        if i > start && i < chars.len() && chars[i] == 'v' {
            let mut j = i + 1;
            while j < chars.len() && chars[j].is_ascii_digit() {
                j += 1;
            }
            if j > i + 1 && !chars[start.saturating_sub(1)].is_alphanumeric() {
                out.push('E');
                i = j;
                continue;
            }
        }
        i = start;
        out.push(chars[i]);
        i += 1;
    }
    out
}

pub fn a_change_that_can_be_taken_back(game: &mut Game) -> Option<String> {
    let player = game
        .player_ids()
        .into_iter()
        .find(|&p| !game.is_neutral_player(p) && game.wizard(p).is_some())?;
    let before = text(game.world());
    for rate in 0..=10u8 {
        let out = game.command(Command::SetTaxRate { player, rate });
        if !out.iter().any(|e| matches!(e, Event::Rejected(_))) && text(game.world()) != before {
            return Some(before);
        }
    }
    None
}

pub fn all_farm(game: &mut Game) {
    for (city, ..) in game.economy().cities() {
        game.command(Command::SetFarmers {
            city,
            farmers: u32::MAX,
        });
    }
}

pub struct Field {
    pub game: Game,
    pub a: PlayerId,
    pub b: PlayerId,
    pub attackers: Vec<hecs::Entity>,
    pub defenders: Vec<hecs::Entity>,
}

pub fn field() -> Field {
    let (_, mut game) = games().remove(0);
    let wizards: Vec<PlayerId> = game
        .turn_players()
        .iter()
        .copied()
        .filter(|&p| game.is_wizard(p))
        .collect();
    let (a, b) = (wizards[0], wizards[1]);
    game.world_mut().set_human(Some(b));
    game.world_mut().apply_wizard_settings();
    let map = game.map().expect("a map");
    let free = |p: Position| {
        game.units().units_at(p).is_empty()
            && game.economy().terrain_class_at(p) == Some(TerrainClass::Grassland)
            && game.economy().city_at(p).is_none()
    };
    let plane = game
        .units()
        .player_units(a)
        .first()
        .and_then(|&u| game.units().unit_position(u))
        .expect("a unit")
        .plane;
    let (here, there) = (1..map.height() - 1)
        .flat_map(|y| (1..map.width() - 1).map(move |x| Position { x, y, plane }))
        .map(|p| (p, Position { x: p.x + 1, ..p }))
        .find(|&(p, q)| free(p) && free(q))
        .expect("two squares of grassland");
    let normal = game.content().rules.units.defs().iter();
    let kind = normal
        .filter(|d| d.kind == UnitKind::Normal && d.race.is_some())
        .map(|d| UnitId::new(d.num))
        .next()
        .expect("a unit of a race");
    let mut stack = |owner, pos| -> Vec<hecs::Entity> {
        (0..2)
            .map(|_| game.world_mut().spawn_unit(owner, pos, kind))
            .collect()
    };
    let attackers = stack(a, here);
    let defenders = stack(b, there);
    Field {
        game,
        a,
        b,
        attackers,
        defenders,
    }
}

pub fn wizards(w: &World) -> Vec<PlayerId> {
    w.player_ids()
        .into_iter()
        .filter(|&p| !w.is_neutral_player(p) && w.wizard(p).is_some())
        .collect()
}

pub fn gold(w: &World, p: PlayerId) -> HalfInt {
    w.player(p).expect("a player").treasury().gold
}

pub fn mana(w: &World, p: PlayerId) -> HalfInt {
    w.player(p).expect("a player").treasury().mana
}

pub fn idle_cities(w: &mut World) {
    for (city, _, _) in w.economy().cities() {
        w.scenario_clear_production(city);
    }
}
