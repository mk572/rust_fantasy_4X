//! Unit stats cached for a computer wizard's turn.

use crate::city::economy::CityEconomy;
use crate::fast::FastMap;
use crate::map::layer::{Layer, Size};
use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::Ability;
use crate::unit::pathing::grid::{CachedGrid, GridKey};
use f4x_def::rules::stats::Modifier;
use std::cell::RefCell;
use std::rc::Rc;

/// What a unit can do, and what the global rules add to its stats.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Nature {
    pub(crate) abilities: Rc<Vec<Ability>>,
    pub(crate) global: Rc<Vec<Modifier>>,
}

#[derive(Default)]
struct Kept {
    ecs: usize,
    paused: u32,
    modifiers: FastMap<hecs::Entity, Rc<Vec<Modifier>>>,
    natures: FastMap<hecs::Entity, Nature>,
    power: FastMap<hecs::Entity, f32>,
    player: Option<PlayerId>,
    hostile: Option<Rc<Register>>,
    grids: FastMap<GridKey, Rc<CachedGrid>>,
    economies: FastMap<hecs::Entity, Option<CityEconomy>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Register {
    flags: [Layer<u8>; 2],
}

impl Register {
    pub const HOSTILE: u8 = 1;
    pub const GUARDED: u8 = 2;

    pub fn new(width: u32, height: u32) -> Self {
        let plane = Layer::new(Size::new(width, height), 0);
        Self {
            flags: [plane.clone(), plane],
        }
    }

    pub fn add(&mut self, p: Position, flag: u8) {
        if let Some(flags) = self.flags[p.plane.index()].get_mut(p.x, p.y) {
            *flags |= flag;
        }
    }

    pub fn flags_at(&self, p: Position) -> u8 {
        self.flags[p.plane.index()].at(p).copied().unwrap_or(0)
    }

    pub fn contains(&self, p: &Position) -> bool {
        self.flags_at(*p) & Self::HOSTILE != 0
    }
}

impl Kept {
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

pub(crate) fn arm(ecs: &hecs::World, player: PlayerId) {
    KEPT.with(|k| {
        *k.borrow_mut() = Some(Kept {
            ecs: address(ecs),
            player: Some(player),
            ..Kept::default()
        })
    });
}

#[must_use]
pub(crate) struct Paused;

pub(crate) fn pause() -> Paused {
    KEPT.with(|k| {
        if let Some(kept) = k.borrow_mut().as_mut() {
            kept.paused += 1;
            kept.economies.clear();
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

pub(crate) fn disarm() {
    KEPT.with(|k| *k.borrow_mut() = None);
}

pub(crate) fn clear() {
    KEPT.with(|k| {
        if let Some(kept) = k.borrow_mut().as_mut() {
            kept.modifiers.clear();
            kept.natures.clear();
            kept.power.clear();
            kept.hostile = None;
            kept.grids.clear();
            kept.economies.clear();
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

pub(crate) fn nature(ecs: &hecs::World, unit: hecs::Entity) -> Option<Nature> {
    KEPT.with(|k| {
        let k = k.borrow();
        let kept = k.as_ref().filter(|kept| kept.serves_units(ecs))?;
        kept.natures.get(&unit).cloned()
    })
}

pub(crate) fn keep_nature(ecs: &hecs::World, unit: hecs::Entity, nature: &Nature) {
    KEPT.with(|k| {
        if let Some(kept) = k
            .borrow_mut()
            .as_mut()
            .filter(|kept| kept.serves_units(ecs))
        {
            kept.natures.insert(unit, nature.clone());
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

/// Whether what is kept of this world holds now: no command is halfway.
pub(crate) fn serving(ecs: &hecs::World) -> bool {
    KEPT.with(|k| {
        k.borrow()
            .as_ref()
            .is_some_and(|kept| kept.serves_units(ecs))
    })
}

pub(crate) fn keeping(ecs: &hecs::World, player: PlayerId) -> bool {
    KEPT.with(|k| {
        k.borrow()
            .as_ref()
            .is_some_and(|kept| kept.ecs == address(ecs) && kept.player == Some(player))
    })
}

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

pub(crate) fn checking_cities() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    cfg!(debug_assertions) || *ON.get_or_init(|| std::env::var_os("F4X_CHECK_CITIES").is_some())
}

pub(crate) fn checking() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("F4X_CHECK_UNITS").is_some())
}
