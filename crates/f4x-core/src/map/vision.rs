//! What a player can see now.

use crate::city::economy::Economy;
use crate::fast::FastMap;
use crate::map::layer::{Layer, Size};
use crate::map::{Plane, Position};
use crate::player::{Owner, PlayerId};
use crate::rules::unit_flag::UnitFlag;
use crate::unit::{PatrolSeen, Standby, Unit};
use crate::world::serial::Serial;
use f4x_def::half_int::HalfInt;

use crate::rules::stats::compute_half;
use crate::rules::Stat;

impl Economy<'_> {
    pub fn unit_visible_to(&self, unit: hecs::Entity, viewer: PlayerId) -> bool {
        let units = self.units();
        if units.unit_is_hiding(unit) {
            return units.unit_owner(unit) == Some(viewer)
                || units
                    .unit_position(unit)
                    .is_some_and(|at| self.spell_shows_units(at, viewer));
        }
        if units.unit_owner(unit) != Some(viewer) && units.unit_is_stealthy(unit) {
            return false;
        }
        if units.unit_owner(unit) == Some(viewer)
            || units.has_global_effect(
                viewer,
                crate::spell::global_enchantment::GlobalEffect::Clairvoyance,
            )
            || !units.unit_has_flag(unit, UnitFlag::Invisible)
        {
            return true;
        }
        let Some(at) = units.unit_position(unit) else {
            return true;
        };
        let Some(map) = self.map else {
            return true;
        };
        let grid = map.plane(at.plane);
        units.player_units(viewer).into_iter().any(|u| {
            units.unit_has_flag(u, UnitFlag::IllusionImmune)
                && units.unit_position(u).is_some_and(|p| {
                    p.plane == at.plane
                        && HalfInt::from_int(grid.chebyshev((p.x, p.y), (at.x, at.y)) as i32)
                            <= units.unit_sight(u)
                })
        })
    }

    /// Whom each watcher sees of those that count and that it does not know yet.
    pub(crate) fn company_of(
        &self,
        watchers: &[hecs::Entity],
        counts: impl Fn(PlayerId, PlayerId) -> bool,
        known: impl Fn(hecs::Entity) -> Vec<Serial>,
    ) -> Vec<(hecs::Entity, Vec<Serial>)> {
        let Some(map) = self.map else {
            return Vec::new();
        };
        let width = map.width() as i32;
        let units = self.units();
        let watching: Vec<(hecs::Entity, PlayerId, Position)> = watchers
            .iter()
            .filter_map(|&w| Some((w, units.unit_owner(w)?, units.unit_position(w)?)))
            .collect();
        let mut owners: Vec<PlayerId> = watching.iter().map(|w| w.1).collect();
        owners.sort_unstable_by_key(|p| p.0);
        owners.dedup();
        let mut met: Vec<(hecs::Entity, Option<(PlayerId, u64)>)> = Vec::new();
        let standing: Vec<(hecs::Entity, Serial, u64, Position)> =
            self.ecs
                .query::<(hecs::Entity, (&Owner, &Position, &Serial))>()
                .with::<&Unit>()
                .iter()
                .filter_map(|(unit, (owner, &at, &serial))| {
                    let known = match met.iter().find(|m| m.0 == owner.0) {
                        Some(m) => m.1,
                        None => {
                            let known =
                                crate::player::id_of(self.ecs, owner.0).map(|them| {
                                    let wanting = owners.iter().take(64).enumerate().fold(
                                        0,
                                        |bits, (n, &me)| {
                                            bits | u64::from(me != them && counts(me, them)) << n
                                        },
                                    );
                                    (them, wanting)
                                });
                            met.push((owner.0, known));
                            known
                        }
                    };
                    let (_, wanting) = known.filter(|k| k.1 != 0)?;
                    Some((unit, serial, wanting, at))
                })
                .collect();
        if standing.is_empty() {
            return Vec::new();
        }
        watching
            .into_iter()
            .filter_map(|(watcher, owner, at)| {
                let place = owners.iter().position(|&p| p == owner)?;
                let bit = 1u64.checked_shl(u32::try_from(place).ok()?)?;
                let mut sight = None;
                let known = known(watcher);
                let seen: Vec<Serial> = standing
                    .iter()
                    .filter(|&&(other, serial, wanting, p)| {
                        if wanting & bit == 0 || p.plane != at.plane || known.contains(&serial) {
                            return false;
                        }
                        let sight = *sight.get_or_insert_with(|| units.unit_sight(watcher));
                        let east = (p.x as i32 - at.x as i32).rem_euclid(width);
                        crate::map::fog::in_sight(
                            east.min(width - east),
                            p.y as i32 - at.y as i32,
                            sight,
                            self.diagonal_extra,
                        ) && self.unit_visible_to(other, owner)
                    })
                    .map(|&(_, serial, ..)| serial)
                    .collect();
                (!seen.is_empty()).then_some((watcher, seen))
            })
            .collect()
    }

    pub fn city_sight(&self, city: hecs::Entity) -> HalfInt {
        compute_half(
            Stat::CitySight,
            self.content.rules.config.city.sight,
            &self.city_modifiers(city),
        )
    }

    pub fn visibility(&self, player: PlayerId, plane: Plane) -> Layer<bool> {
        self.vision_grid(player, Some(plane)).flags(plane)
    }

    pub fn vision_grid(&self, player: PlayerId, only: Option<Plane>) -> VisionGrid {
        let Some(map) = self.map else {
            return VisionGrid::default();
        };
        let size = Size::new(map.width(), map.height());
        let mut grid = VisionGrid {
            size,
            diagonal_extra: self.diagonal_extra,
            all: false,
            counts: Default::default(),
            sights: FastMap::default(),
        };
        let kept = |e| self.units().has_global_effect(player, e);
        use crate::spell::global_enchantment::GlobalEffect as G;
        if kept(G::NatureAwareness) || kept(G::SeismicMastery) || kept(G::Clairvoyance) {
            grid.all = true;
            return grid;
        }
        for plane in Plane::all() {
            if only.is_none_or(|p| p == plane) {
                grid.counts[plane.index()] = Layer::new(size, 0);
            }
        }
        let units = self.units();
        for unit in units.player_units(player) {
            if let Some(at) = units
                .unit_position(unit)
                .filter(|at| only.is_none_or(|p| p == at.plane))
            {
                let sight = units.unit_sight(unit);
                grid.stamp(at, sight, true);
                grid.sights.insert(unit, (at, sight));
            }
        }
        let owner = crate::player::find_entity(self.ecs, player);
        let rows = self.city_rows();
        let mine: Vec<(hecs::Entity, Position)> = rows
            .iter()
            .filter(|row| only.is_none_or(|p| p == row.at.plane) && Some(row.owner) == owner)
            .map(|row| (row.city, row.at))
            .collect();
        for (entity, at) in mine {
            grid.stamp(at, self.city_sight(entity), true);
        }
        grid
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VisionGrid {
    size: Size,
    diagonal_extra: bool,
    all: bool,
    counts: [Layer<u16>; 2],
    sights: FastMap<hecs::Entity, (Position, HalfInt)>,
}

impl VisionGrid {
    fn stamp(&mut self, at: Position, sight: HalfInt, add: bool) {
        let counts = &mut self.counts[at.plane.index()];
        if counts.is_empty() {
            return;
        }
        let radius = crate::map::fog::squares_seen(sight) as i32;
        for dy in -radius..=radius {
            for dx in (-radius..=radius)
                .filter(|&dx| crate::map::fog::in_sight(dx, dy, sight, self.diagonal_extra))
            {
                if let Some(n) = counts.wrapped_mut(at.x as i32 + dx, at.y as i32 + dy) {
                    *n = if add { *n + 1 } else { n.saturating_sub(1) };
                }
            }
        }
    }

    pub fn sees(&self, at: Position) -> bool {
        if self.all {
            return true;
        }
        self.counts[at.plane.index()].at(at).is_some_and(|&n| n > 0)
    }

    pub fn flags(&self, plane: Plane) -> Layer<bool> {
        if self.all {
            return Layer::new(self.size, true);
        }
        self.counts[plane.index()].map(|&n| n > 0)
    }

    pub(crate) fn tracked_at(&self, unit: hecs::Entity) -> Option<Position> {
        self.sights.get(&unit).map(|&(p, _)| p)
    }

    pub(crate) fn tracked(&self) -> impl Iterator<Item = (hecs::Entity, Position)> + '_ {
        self.sights.iter().map(|(&u, &(p, _))| (u, p))
    }

    pub(crate) fn lift(&mut self, unit: hecs::Entity) -> bool {
        let Some((at, sight)) = self.sights.remove(&unit) else {
            return false;
        };
        if !self.all {
            self.stamp(at, sight, false);
        }
        true
    }

    pub(crate) fn put(&mut self, unit: hecs::Entity, at: Position, sight: HalfInt) {
        if !self.all {
            self.stamp(at, sight, true);
        }
        self.sights.insert(unit, (at, sight));
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VisionEffect {
    None,
    Walk,
    Recount,
}

impl VisionEffect {
    pub(crate) fn of(command: &crate::world::Command) -> Self {
        use crate::world::Command as C;
        match command {
            C::ClearOrders { .. }
            | C::SetStandby { .. }
            | C::SetProduction { .. }
            | C::SetBuildQueue { .. }
            | C::BuyProduction { .. }
            | C::SetFarmers { .. }
            | C::BalanceFarmers { .. }
            | C::Task { .. }
            | C::SetAutoBuild { .. }
            | C::RenameCity { .. }
            | C::SetTaxRate { .. }
            | C::SetGrandVizier { .. }
            | C::SetPowerSplit { .. }
            | C::SetResearch { .. }
            | C::Alchemy { .. }
            | C::RejectOffer { .. }
            | C::CancelCast { .. }
            | C::Diplomacy(_) => Self::None,
            C::MoveStack { .. } | C::GoTo { .. } | C::WalkTasks { .. } | C::CheckTasks { .. } => {
                Self::Walk
            }
            _ => Self::Recount,
        }
    }

    /// Whether a unit may now see somebody it did not see before, or somebody it saw is now an enemy.
    pub(crate) fn may_show_somebody(self, events: &[crate::world::Event]) -> bool {
        let talks = |e: &crate::world::Event| matches!(e, crate::world::Event::Diplomacy(_));
        self != Self::None || events.iter().any(talks)
    }

    pub(crate) fn with_events(self, events: &[crate::world::Event]) -> Self {
        use crate::world::Event as E;
        let harmless = |e: &E| match self {
            Self::None => matches!(
                e,
                E::Rejected(_) | E::Diplomacy(_) | E::OrderOver { .. } | E::ProductionBought { .. }
            ),
            Self::Walk => matches!(
                e,
                E::Rejected(_)
                    | E::Diplomacy(_)
                    | E::OrderFailed { .. }
                    | E::UnitsMoved { .. }
                    | E::AttackRequested { .. }
                    | E::SiteEncounter { .. }
                    | E::OrderOver { .. }
            ),
            Self::Recount => false,
        };
        if events.iter().all(harmless) {
            self
        } else {
            Self::Recount
        }
    }
}

#[derive(Default)]
pub(crate) struct VisionCache {
    player: Option<PlayerId>,
    grid: Option<VisionGrid>,
    /// The version of the occupancy the grid was made or last followed for.
    occupied: u64,
    /// The command on its way only walks units, so the grid can follow them at any time.
    walking: bool,
    /// The walk brought something that may change what a unit sees.
    doubtful: bool,
}

impl crate::world::World {
    pub(crate) fn in_sight_of(
        &self,
        watchers: &[hecs::Entity],
        counts: impl Fn(PlayerId, PlayerId) -> bool,
    ) -> Vec<Serial> {
        let mut seen: Vec<Serial> = self
            .economy()
            .company_of(watchers, counts, |_| Vec::new())
            .into_iter()
            .flat_map(|(_, others)| others)
            .collect();
        seen.sort_unstable();
        seen.dedup();
        seen
    }

    pub(crate) fn end_patrols_on_sight(&mut self) {
        let mut patrols: Vec<hecs::Entity> = self
            .ecs
            .query::<(hecs::Entity, &Standby)>()
            .iter()
            .filter(|(_, s)| **s == Standby::Patrol)
            .map(|(unit, _)| unit)
            .collect();
        if patrols.is_empty() {
            return;
        }
        self.units().sort_by_serial(&mut patrols);
        let known = |unit| {
            let seen = self.ecs.get::<&PatrolSeen>(unit);
            seen.map_or_else(|_| Vec::new(), |k| k.0.clone())
        };
        let sighted = self.economy().company_of(&patrols, |_, _| true, known);
        for (unit, _) in sighted {
            self.strip::<Standby>(unit);
        }
    }

    pub fn keep_for_turn(&self, player: PlayerId) {
        crate::unit::kept::arm(&self.ecs, player);
        *self.vision.borrow_mut() = VisionCache {
            player: Some(player),
            ..VisionCache::default()
        };
    }

    pub fn drop_kept(&self) {
        crate::unit::kept::disarm();
        *self.vision.borrow_mut() = VisionCache::default();
    }

    pub(crate) fn cached_sees(&self, player: PlayerId, at: Position) -> Option<bool> {
        let mut cache = self.vision.borrow_mut();
        if cache.player != Some(player) {
            return None;
        }
        let grid = cache
            .grid
            .get_or_insert_with(|| self.economy().vision_grid(player, None));
        Some(grid.sees(at))
    }

    pub(crate) fn vision_before(&self, effect: VisionEffect) {
        let mut cache = self.vision.borrow_mut();
        cache.walking = effect == VisionEffect::Walk;
        cache.doubtful = false;
    }

    pub(crate) fn doubt_vision(&self) {
        self.vision.borrow_mut().doubtful = true;
    }

    /// What the player sees at this moment, or `None` where the kept grid cannot tell: in the middle of a
    /// command that does more than walk.
    pub(crate) fn current_sees(&self, player: PlayerId, at: Position) -> Option<bool> {
        let mut cache = self.vision.borrow_mut();
        let halfway = !crate::unit::kept::serving(&self.ecs);
        if cache.player != Some(player) || (halfway && (!cache.walking || cache.doubtful)) {
            return None;
        }
        let version = self.occupancy.version;
        let kept = cache.grid.take();
        let is_new = kept.is_none();
        let grid = match kept {
            Some(mut grid) => {
                (cache.occupied == version || self.follow_units(player, &mut grid)).then_some(grid)
            }
            None => None,
        };
        let grid = grid.unwrap_or_else(|| self.economy().vision_grid(player, None));
        if check_vision() && (is_new || cache.occupied != version) {
            self.assert_current(player, &grid);
        }
        cache.occupied = version;
        let sees = grid.sees(at);
        cache.grid = Some(grid);
        Some(sees)
    }

    /// Takes the grid to where the player's units stand now; `false` if one of them is gone.
    fn follow_units(&self, player: PlayerId, grid: &mut VisionGrid) -> bool {
        let units = self.units();
        let now: FastMap<hecs::Entity, Option<Position>> = units
            .player_units(player)
            .into_iter()
            .map(|u| (u, units.unit_position(u)))
            .collect();
        if !grid.tracked().all(|(u, _)| now.contains_key(&u)) {
            return false;
        }
        let moved: Vec<(hecs::Entity, Option<Position>)> = now
            .iter()
            .filter(|&(&u, &at)| at != grid.tracked_at(u))
            .map(|(&u, &at)| (u, at))
            .collect();
        for (u, at) in moved {
            grid.lift(u);
            if let Some(at) = at {
                grid.put(u, at, units.unit_sight(u));
            }
        }
        true
    }

    fn assert_current(&self, player: PlayerId, grid: &VisionGrid) {
        let fresh = self.economy().vision_grid(player, None);
        for plane in Plane::all() {
            assert_eq!(
                grid.flags(plane),
                fresh.flags(plane),
                "kept vision is out of date"
            );
        }
    }

    pub(crate) fn vision_after(&mut self, effect: VisionEffect, events: &[crate::world::Event]) {
        let effect = effect.with_events(events);
        let (Some(player), Some(mut grid)) = ({
            let mut cache = self.vision.borrow_mut();
            cache.walking = false;
            (cache.player, cache.grid.take())
        }) else {
            return;
        };
        let keep = match effect {
            VisionEffect::None => true,
            VisionEffect::Recount => false,
            VisionEffect::Walk => self.follow_units(player, &mut grid),
        };
        if !keep {
            return;
        }
        if check_vision() {
            self.assert_current(player, &grid);
        }
        let mut cache = self.vision.borrow_mut();
        cache.occupied = self.occupancy.version;
        cache.grid = Some(grid);
    }
}

fn check_vision() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("F4X_CHECK_VISION").is_some())
}
