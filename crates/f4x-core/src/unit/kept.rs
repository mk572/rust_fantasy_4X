//! What a unit's stats are made of, and its strength, kept for the length of a computer wizard's
//! turn.
//!
//! A stat asks for every modifier of the unit (abilities, level, hero, spells, items, temporary
//! effects, global spells), and the AI asks for several stats of the same units again and again.
//! None of it changes between two commands the wizard sends, so the modifiers and the abilities of
//! a unit are worked out once and shared until a command that may change them.
//!
//! The cache is armed by [`crate::world::World::keep_for_turn`] for the world of that game only and
//! is dropped after the turn; a `UnitView` over any other world (a battle, a copy) never sees it.
//! The values of units are for reading between commands. While the world changes they are set
//! aside ([`pause`]): a command raises experience, casts spells and the like, and the rules that
//! follow in the same command must see the unit as it now is.
//!
//! It is emptied by [`crate::world::World`]'s `execute` after every command except the ones named
//! harmless in `map::vision::VisionEffect` (a walk changes where a unit stands, and nothing a
//! unit's modifiers or abilities are made of depends on that). `F4X_CHECK_UNITS=1` works every hit
//! out again and panics when the kept one differs.
//!
//! The figures of the player's cities are kept too (task 902), but only until the next change of
//! the world, a walk included: they are dropped when one begins. `Command::Task` is no change
//! here (it writes the unit tasks only, and skips the pause). So are the city on each square and the list of the cities. Dev and test builds, and
//! `F4X_CHECK_CITIES=1`, work every hit out again and panic when the kept one differs.

use crate::city::economy::CityEconomy;
use crate::fast::FastMap;
use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::Ability;
use crate::unit::pathing::grid::{CachedGrid, GridKey};
use f4x_def::rules::stats::Modifier;
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
struct Kept {
    /// The address of the world the cache is for.
    ecs: usize,
    /// How many changes of the world are under way: while any is, no unit value is read or kept.
    paused: u32,
    modifiers: FastMap<hecs::Entity, Rc<Vec<Modifier>>>,
    abilities: FastMap<hecs::Entity, Rc<Vec<Ability>>>,
    /// `UnitView::unit_power`: made of nothing but the two above, the unit's level and the
    /// content, and asked for over and over when the AI weighs its army.
    power: FastMap<hecs::Entity, f32>,
    /// The player whose turn it is, and the squares where something hostile to it stands
    /// (`Economy::hostile_squares`): its own commands are the only changes, and walking its own
    /// units does not change them.
    player: Option<PlayerId>,
    hostile: Option<Rc<Register>>,
    /// `Economy::sailing_units`: the units that sail (every player's), asked by every search of a
    /// walking stack. Only the list is kept, a ship's square and owner are read when asked: the
    /// list changes when a unit is made or its kind changes, which is no walk.
    sailing: Option<Rc<Vec<hecs::Entity>>>,
    /// The grids of stacks (`World::stack_grid`): roads, terrain, cities and the ships' room are
    /// what they are made of, and none of them changes by a walk except the room, which each
    /// entry remembers.
    grids: FastMap<GridKey, Rc<CachedGrid>>,
    /// `World::kept_city_economy`: the figures of a city as it is, which the AI asks for again
    /// and again within one command (task 902). Any change of the world may change them, so
    /// they are dropped when one begins ([`pause`]), walks included.
    economies: FastMap<hecs::Entity, Option<CityEconomy>>,
    /// `Economy::city_at`: the city on each square, made when first asked and dropped with the
    /// economies.
    city_squares: Option<Rc<FastMap<Position, hecs::Entity>>>,
    /// `Economy::city_rows`: every city with its square and owner, dropped with the economies.
    city_rows: Option<Rc<Vec<CityRow>>>,
}

/// What stands on each square for the player whose turn is kept, as one byte a square for both
/// planes (`Economy::hostile_squares`): [`Register::HOSTILE`] where something hostile to the
/// player stands (a unit of another player, or a city of one), [`Register::GUARDED`] where an
/// intact lair has monsters on it. A path search reads the byte of the square number it is on,
/// with no hashing and no turning the number back into a position.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Register {
    width: u32,
    squares: usize,
    flags: Vec<u8>,
}

impl Register {
    pub const HOSTILE: u8 = 1;
    pub const GUARDED: u8 = 2;

    /// An empty register for a map of this size.
    pub fn new(width: u32, height: u32) -> Self {
        let squares = (width * height) as usize;
        Self {
            width,
            squares,
            flags: vec![0; squares * 2],
        }
    }

    fn at(&self, p: Position) -> Option<usize> {
        (p.x < self.width && (p.y as usize) * (self.width as usize) + (p.x as usize) < self.squares)
            .then(|| p.plane.index() * self.squares + (p.y * self.width + p.x) as usize)
    }

    /// Add `flag` to the square.
    pub fn add(&mut self, p: Position, flag: u8) {
        if let Some(i) = self.at(p) {
            self.flags[i] |= flag;
        }
    }

    /// The flags of a plane, by the number of the square on it (`y * width + x`).
    pub fn plane(&self, plane: crate::map::Plane) -> &[u8] {
        let from = plane.index() * self.squares;
        &self.flags[from..from + self.squares]
    }

    /// Whether something hostile stands on the square.
    pub fn contains(&self, p: &Position) -> bool {
        self.at(*p)
            .is_some_and(|i| self.flags[i] & Self::HOSTILE != 0)
    }
}

/// A city, its square and the entity of its owner (`Economy::city_rows`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct CityRow {
    pub city: hecs::Entity,
    pub at: Position,
    pub owner: hecs::Entity,
}

impl Kept {
    /// Whether the values of units may be read from and put into the cache for this world now.
    fn serves_units(&self, ecs: &hecs::World) -> bool {
        self.paused == 0 && self.ecs == address(ecs)
    }
}

thread_local! {
    static KEPT: RefCell<Option<Kept>> = const { RefCell::new(None) };
}

fn address(ecs: &hecs::World) -> usize {
    ecs as *const hecs::World as usize
}

/// Start keeping for this world.
pub(crate) fn arm(ecs: &hecs::World, player: PlayerId) {
    KEPT.with(|k| {
        *k.borrow_mut() = Some(Kept {
            ecs: address(ecs),
            player: Some(player),
            ..Kept::default()
        })
    });
}

/// Sets the values of units aside until it is dropped (see the module doc).
#[must_use]
pub(crate) struct Paused;

pub(crate) fn pause() -> Paused {
    KEPT.with(|k| {
        if let Some(kept) = k.borrow_mut().as_mut() {
            kept.paused += 1;
            kept.economies.clear();
            kept.city_squares = None;
            kept.city_rows = None;
        }
    });
    Paused
}

impl Drop for Paused {
    fn drop(&mut self) {
        KEPT.with(|k| {
            if let Some(kept) = k.borrow_mut().as_mut() {
                kept.paused = kept.paused.saturating_sub(1);
            }
        });
    }
}

/// Stop keeping.
pub(crate) fn disarm() {
    KEPT.with(|k| *k.borrow_mut() = None);
}

/// Forget what is kept (the world may have changed), and go on keeping.
pub(crate) fn clear() {
    KEPT.with(|k| {
        if let Some(kept) = k.borrow_mut().as_mut() {
            kept.modifiers.clear();
            kept.abilities.clear();
            kept.power.clear();
            kept.hostile = None;
            kept.sailing = None;
            kept.grids.clear();
            kept.economies.clear();
            kept.city_squares = None;
            kept.city_rows = None;
        }
    });
}

pub(crate) fn modifiers(ecs: &hecs::World, unit: hecs::Entity) -> Option<Rc<Vec<Modifier>>> {
    KEPT.with(|k| {
        let k = k.borrow();
        let kept = k.as_ref().filter(|kept| kept.serves_units(ecs))?;
        kept.modifiers.get(&unit).cloned()
    })
}

pub(crate) fn keep_modifiers(ecs: &hecs::World, unit: hecs::Entity, mods: &Rc<Vec<Modifier>>) {
    KEPT.with(|k| {
        if let Some(kept) = k
            .borrow_mut()
            .as_mut()
            .filter(|kept| kept.serves_units(ecs))
        {
            kept.modifiers.insert(unit, mods.clone());
        }
    });
}

pub(crate) fn abilities(ecs: &hecs::World, unit: hecs::Entity) -> Option<Rc<Vec<Ability>>> {
    KEPT.with(|k| {
        let k = k.borrow();
        let kept = k.as_ref().filter(|kept| kept.serves_units(ecs))?;
        kept.abilities.get(&unit).cloned()
    })
}

pub(crate) fn keep_abilities(ecs: &hecs::World, unit: hecs::Entity, list: &Rc<Vec<Ability>>) {
    KEPT.with(|k| {
        if let Some(kept) = k
            .borrow_mut()
            .as_mut()
            .filter(|kept| kept.serves_units(ecs))
        {
            kept.abilities.insert(unit, list.clone());
        }
    });
}

pub(crate) fn power(ecs: &hecs::World, unit: hecs::Entity) -> Option<f32> {
    KEPT.with(|k| {
        let k = k.borrow();
        let kept = k.as_ref().filter(|kept| kept.serves_units(ecs))?;
        kept.power.get(&unit).copied()
    })
}

pub(crate) fn keep_power(ecs: &hecs::World, unit: hecs::Entity, power: f32) {
    KEPT.with(|k| {
        if let Some(kept) = k
            .borrow_mut()
            .as_mut()
            .filter(|kept| kept.serves_units(ecs))
        {
            kept.power.insert(unit, power);
        }
    });
}

/// Whether the turn of `player` is the one being kept.
pub(crate) fn keeping(ecs: &hecs::World, player: PlayerId) -> bool {
    KEPT.with(|k| {
        k.borrow()
            .as_ref()
            .is_some_and(|kept| kept.ecs == address(ecs) && kept.player == Some(player))
    })
}

/// The kept hostile squares of `player`, if it is the player whose turn is kept.
pub(crate) fn hostile(ecs: &hecs::World, player: PlayerId) -> Option<Rc<Register>> {
    KEPT.with(|k| {
        let k = k.borrow();
        let kept = k.as_ref().filter(|kept| kept.ecs == address(ecs))?;
        if kept.player != Some(player) {
            return None;
        }
        kept.hostile.clone()
    })
}

pub(crate) fn keep_hostile(ecs: &hecs::World, player: PlayerId, set: &Rc<Register>) {
    KEPT.with(|k| {
        if let Some(kept) = k
            .borrow_mut()
            .as_mut()
            .filter(|kept| kept.ecs == address(ecs) && kept.player == Some(player))
        {
            kept.hostile = Some(set.clone());
        }
    });
}

pub(crate) fn sailing(ecs: &hecs::World) -> Option<Rc<Vec<hecs::Entity>>> {
    KEPT.with(|k| {
        let k = k.borrow();
        let kept = k.as_ref().filter(|kept| kept.ecs == address(ecs))?;
        kept.sailing.clone()
    })
}

pub(crate) fn keep_sailing(ecs: &hecs::World, list: &Rc<Vec<hecs::Entity>>) {
    KEPT.with(|k| {
        if let Some(kept) = k
            .borrow_mut()
            .as_mut()
            .filter(|kept| kept.ecs == address(ecs))
        {
            kept.sailing = Some(list.clone());
        }
    });
}

pub(crate) fn grid(ecs: &hecs::World, key: &GridKey) -> Option<Rc<CachedGrid>> {
    KEPT.with(|k| {
        let k = k.borrow();
        let kept = k.as_ref().filter(|kept| kept.ecs == address(ecs))?;
        kept.grids.get(key).cloned()
    })
}

pub(crate) fn keep_grid(ecs: &hecs::World, key: GridKey, grid: &Rc<CachedGrid>) {
    KEPT.with(|k| {
        if let Some(kept) = k
            .borrow_mut()
            .as_mut()
            .filter(|kept| kept.ecs == address(ecs))
        {
            kept.grids.insert(key, grid.clone());
        }
    });
}

pub(crate) fn city_economy(ecs: &hecs::World, city: hecs::Entity) -> Option<Option<CityEconomy>> {
    KEPT.with(|k| {
        let k = k.borrow();
        let kept = k.as_ref().filter(|kept| kept.serves_units(ecs))?;
        kept.economies.get(&city).cloned()
    })
}

pub(crate) fn keep_city_economy(
    ecs: &hecs::World,
    city: hecs::Entity,
    economy: &Option<CityEconomy>,
) {
    KEPT.with(|k| {
        if let Some(kept) = k
            .borrow_mut()
            .as_mut()
            .filter(|kept| kept.serves_units(ecs))
        {
            kept.economies.insert(city, economy.clone());
        }
    });
}

/// What `slot` of the kept values holds, made by `make` and put there when it holds nothing yet;
/// `None` when nothing is kept for this world now (another world, or a change under way).
fn made_once<T>(
    ecs: &hecs::World,
    slot: fn(&mut Kept) -> &mut Option<Rc<T>>,
    make: impl FnOnce() -> T,
) -> Option<Rc<T>> {
    let kept = KEPT.with(|k| {
        let mut k = k.borrow_mut();
        let kept = k.as_mut().filter(|kept| kept.serves_units(ecs))?;
        Some(slot(kept).clone())
    })?;
    if kept.is_some() {
        return kept;
    }
    // Made with the cache let go: `make` may read other kept values.
    let made = Rc::new(make());
    KEPT.with(|k| {
        if let Some(kept) = k
            .borrow_mut()
            .as_mut()
            .filter(|kept| kept.serves_units(ecs))
        {
            *slot(kept) = Some(made.clone());
        }
    });
    Some(made)
}

/// The city on each square, made by `make` when not kept yet; `None` when nothing is kept for
/// this world now.
pub(crate) fn city_squares(
    ecs: &hecs::World,
    make: impl FnOnce() -> FastMap<Position, hecs::Entity>,
) -> Option<Rc<FastMap<Position, hecs::Entity>>> {
    made_once(ecs, |k| &mut k.city_squares, make)
}

/// Every city with its square and owner, made by `make` when not kept yet; `None` when nothing
/// is kept for this world now.
pub(crate) fn city_rows(
    ecs: &hecs::World,
    make: impl FnOnce() -> Vec<CityRow>,
) -> Option<Rc<Vec<CityRow>>> {
    made_once(ecs, |k| &mut k.city_rows, make)
}

/// Whether every kept city economy is worked out again and compared: always in dev and test
/// builds, with `F4X_CHECK_CITIES` set in a release build (slow).
pub(crate) fn checking_cities() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(debug_assertions) || *ON.get_or_init(|| std::env::var_os("F4X_CHECK_CITIES").is_some())
}

/// Set `F4X_CHECK_UNITS` to work every kept answer out again and compare (slow).
pub(crate) fn checking() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("F4X_CHECK_UNITS").is_some())
}
