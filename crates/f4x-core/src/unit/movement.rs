//! Overland movement; a unit with moves left may always take a step.

use crate::city::economy::Economy;
use crate::map::terrain::TerrainClass;
use crate::map::{Plane, Position};
use crate::player::PlayerId;
use crate::rules::unit_flag::{UnitFlag, UnitFlags};
use crate::rules::Ability;

use crate::rules::MovementType;
use crate::unit::{MovesLeft, Unit};
use crate::world::World;
use f4x_def::half_int::HalfInt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveError {
    NoMap,
    NoUnits,
    BadSelection,
    NotAdjacent,
    OffMap,
    Impassable,
    NoMovesLeft,
    StackFull,
    NoRoom,
    CannotShiftPlane,
    NoGate,
    Warded,
    Treaty,
    WouldFight,
}

impl MoveError {
    pub fn key(self) -> &'static str {
        match self {
            Self::NoMap => "refuse_map.move_error_no_map",
            Self::NoUnits => "refuse_map.move_error_no_units",
            Self::BadSelection => "refuse_map.move_error_bad_selection",
            Self::NotAdjacent => "refuse_map.move_error_not_adjacent",
            Self::OffMap => "refuse_map.move_error_off_map",
            Self::Impassable => "refuse_map.move_error_impassable",
            Self::NoMovesLeft => "refuse_map.move_error_no_moves_left",
            Self::StackFull => "refuse_map.move_error_stack_full",
            Self::NoRoom => "refuse_map.move_error_no_room",
            Self::CannotShiftPlane => "refuse_map.move_error_cannot_shift_plane",
            Self::NoGate => "refuse_map.move_error_no_gate",
            Self::Warded => "refuse_map.move_error_warded",
            Self::Treaty => "refuse_map.move_error_treaty",
            Self::WouldFight => "refuse_map.move_error_would_fight",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Free,
    Hostile(Vec<hecs::Entity>),
    Site(hecs::Entity),
}

pub(crate) fn adjacent(width: u32, a: Position, b: Position) -> bool {
    if a.plane != b.plane || a == b {
        return false;
    }
    let dx = a.x.abs_diff(b.x);
    dx.min(width - dx) <= 1 && a.y.abs_diff(b.y) <= 1
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct StackTraits {
    pub flies: bool,
    pub pathfinding: bool,
    pub forester: bool,
    pub mountaineer: bool,
    pub sea_lift: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepEntry {
    Flat(HalfInt),
    Land(HalfInt),
}

pub struct StepProfile<'a> {
    owner: Option<PlayerId>,
    def: &'a crate::rules::UnitDef,
    abilities: Vec<Ability>,
    flags: StepFlags,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct StepFlags {
    non_corporeal: bool,
    flier: bool,
    water_walker: bool,
    pathfinder: bool,
    forester: bool,
    mountaineer: bool,
}

impl StepFlags {
    fn of(flags: UnitFlags) -> Self {
        Self {
            non_corporeal: flags.contains(UnitFlag::NonCorporeal),
            flier: flags.contains(UnitFlag::Flies),
            water_walker: flags.contains(UnitFlag::WaterWalking),
            pathfinder: flags.contains(UnitFlag::Pathfinding),
            forester: flags.contains(UnitFlag::Forester),
            mountaineer: flags.contains(UnitFlag::Mountaineer),
        }
    }
}

impl StepProfile<'_> {
    pub(crate) fn signature(&self) -> (u16, Vec<Ability>) {
        let mut abilities = self.abilities.clone();
        abilities.sort();
        (self.def.num, abilities)
    }
}

impl Economy<'_> {
    pub fn stack_traits(&self, units: &[hecs::Entity]) -> StackTraits {
        let any = |f: UnitFlag| units.iter().any(|&u| self.units().unit_has_flag(u, f));
        StackTraits {
            flies: any(UnitFlag::WindWalking),
            pathfinding: any(UnitFlag::Pathfinding),
            forester: any(UnitFlag::Forester),
            mountaineer: any(UnitFlag::Mountaineer),
            sea_lift: units.iter().any(|&u| self.is_ship(u)),
        }
    }

    pub fn step_cost(
        &self,
        unit: hecs::Entity,
        from: Position,
        to: Position,
        traits: StackTraits,
    ) -> Result<HalfInt, MoveError> {
        self.step_cost_with(&self.step_profile(unit)?, from, to, traits)
    }

    pub fn step_profile(&self, unit: hecs::Entity) -> Result<StepProfile<'_>, MoveError> {
        let def = self.units().unit_def(unit).ok_or(MoveError::BadSelection)?;
        let abilities = self.units().unit_abilities(unit);
        Ok(StepProfile {
            owner: self.units().unit_owner(unit),
            def,
            flags: StepFlags::of(self.units().flags_of(&abilities)),
            abilities,
        })
    }

    pub fn step_profiles(&self, units: &[hecs::Entity]) -> Option<Vec<StepProfile<'_>>> {
        units.iter().map(|&u| self.step_profile(u).ok()).collect()
    }

    pub fn distinct_step_profiles<'p>(profiles: Vec<StepProfile<'p>>) -> Vec<StepProfile<'p>> {
        let mut out: Vec<StepProfile<'p>> = Vec::new();
        for p in profiles {
            if !out.iter().any(|q| {
                q.owner == p.owner && q.flags == p.flags && q.def.movement == p.def.movement
            }) {
                out.push(p);
            }
        }
        out
    }

    pub fn step_cost_with(
        &self,
        profile: &StepProfile,
        from: Position,
        to: Position,
        traits: StackTraits,
    ) -> Result<HalfInt, MoveError> {
        let straight = self.straight_step_cost(profile, from, to, traits)?;
        Ok(if self.diagonal_extra && from.x != to.x && from.y != to.y {
            straight + straight.half()
        } else {
            straight
        })
    }

    fn straight_step_cost(
        &self,
        profile: &StepProfile,
        from: Position,
        to: Position,
        traits: StackTraits,
    ) -> Result<HalfInt, MoveError> {
        let step = self.content.rules.config.step;
        let (terrain_cost, flat) = match self.step_entry(profile, to, traits)? {
            StepEntry::Flat(cost) if !step.fliers_use_roads => return Ok(cost),
            StepEntry::Flat(cost) => (cost, true),
            StepEntry::Land(cost) => (cost, false),
        };
        let Some(map) = self.map else {
            return Err(MoveError::NoMap);
        };
        let road = |p: Position| map.plane(p.plane).has_road(p.x as i32, p.y as i32);
        let river = |p: Position| map.plane(p.plane).has_river(p.x as i32, p.y as i32);
        if !(road(from) && road(to)) {
            return Ok(if self.river_roads && !flat && river(from) && river(to) {
                terrain_cost.min(step.road)
            } else {
                terrain_cost
            });
        }
        let magic = |p: Position| {
            p.plane == Plane::Myrror
                || map
                    .plane(p.plane)
                    .has_enchanted_road(p.x as i32, p.y as i32)
        };
        let along = if magic(from) && magic(to) {
            step.enchanted_road
        } else {
            step.road
        };
        Ok(if flat { along.min(terrain_cost) } else { along })
    }

    pub(crate) fn step_entry(
        &self,
        profile: &StepProfile,
        to: Position,
        traits: StackTraits,
    ) -> Result<StepEntry, MoveError> {
        let stack_flies = traits.flies;
        let map = self.map.ok_or(MoveError::NoMap)?;
        let grid = map.plane(to.plane);
        if to.y >= grid.height() || to.x >= grid.width() {
            return Err(MoveError::OffMap);
        }
        let StepProfile {
            owner, def, flags, ..
        } = profile;
        let owner = *owner;
        let terrain = grid
            .get(to.x as i32, to.y as i32)
            .and_then(|t| self.content.terrains.get(t))
            .ok_or(MoveError::OffMap)?;
        let is_water = terrain.class == TerrainClass::Ocean;

        if flags.non_corporeal {
            return Ok(StepEntry::Flat(self.easy_step(48 /* non_corporeal */)));
        }
        if stack_flies
            || def.movement == MovementType::Flying
            || flags.flier
            || (is_water && flags.water_walker)
        {
            return Ok(StepEntry::Flat(self.content.rules.config.step.open));
        }
        match def.movement {
            MovementType::Sailing => {
                return if is_water || self.city_of_owner_at(to, owner) {
                    Ok(StepEntry::Flat(self.content.rules.config.step.open))
                } else {
                    Err(MoveError::Impassable)
                };
            }
            MovementType::Swimming if is_water => {
                return Ok(StepEntry::Flat(self.content.rules.config.step.open))
            }
            _ => {}
        }
        if is_water {
            if traits.sea_lift {
                return Ok(StepEntry::Flat(HalfInt::ZERO));
            }
            return if owner.is_some_and(|o| self.ship_room_at(to, o)) {
                Ok(StepEntry::Flat(self.content.rules.config.step.open))
            } else {
                Err(MoveError::Impassable)
            };
        }
        if !terrain.walkable {
            return Err(MoveError::Impassable);
        }
        let mut cost = HalfInt::from_int(i32::from(terrain.move_cost).max(1));
        if flags.pathfinder || traits.pathfinding {
            cost = cost.min(self.easy_step(49 /* pathfinding */));
        }
        if (flags.forester || traits.forester) && terrain.class.is_forest() {
            cost = cost.min(self.content.rules.config.step.open);
        }
        if (flags.mountaineer || traits.mountaineer)
            && (terrain.class == TerrainClass::Hills || terrain.class.is_mountain())
        {
            cost = cost.min(self.content.rules.config.step.open);
        }
        Ok(StepEntry::Land(cost))
    }

    fn easy_step(&self, ability: u16) -> HalfInt {
        let full = self
            .content
            .rules
            .abilities
            .by_num(ability)
            .is_some_and(|a| a.full_move_step);
        if full {
            self.content.rules.config.step.open
        } else {
            self.content.rules.config.step.road
        }
    }

    pub fn wind_walker(&self, units: &[hecs::Entity]) -> Option<hecs::Entity> {
        units
            .iter()
            .copied()
            .find(|&u| self.units().unit_has_flag(u, UnitFlag::WindWalking))
    }

    pub fn stack_flies(&self, units: &[hecs::Entity]) -> bool {
        units
            .iter()
            .any(|&u| self.units().unit_has_flag(u, UnitFlag::WindWalking))
    }

    /// As the original's `in_tower`: a stack in a tower is on both planes.
    pub fn tower_mirror(&self, pos: Position) -> Option<Position> {
        if !self.is_tower(pos) || self.units().planar_seal_active() {
            return None;
        }
        Some(Position {
            plane: match pos.plane {
                Plane::Arcanus => Plane::Myrror,
                Plane::Myrror => Plane::Arcanus,
            },
            ..pos
        })
    }

    pub fn army_at(&self, pos: Position) -> Vec<hecs::Entity> {
        let mut out = self.units().units_at(pos);
        if let Some(other) = self.tower_mirror(pos) {
            out.extend(self.units().units_at(other));
            self.units().sort_by_serial(&mut out);
        }
        out
    }

    pub fn hostile_at(&self, pos: Position, mover: PlayerId) -> Option<Vec<hecs::Entity>> {
        if crate::unit::kept::keeping(self.ecs, mover)
            && !self.hostile_squares(mover).contains(&pos)
        {
            return None;
        }
        let defenders: Vec<_> = self
            .army_at(pos)
            .into_iter()
            .filter(|&u| self.units().unit_owner(u).is_some_and(|o| o != mover))
            .filter(|&u| !self.units().unit_is_hiding(u))
            .collect();
        let hostile_city = self
            .city_at(pos)
            .is_some_and(|c| self.city_owner(c).is_some_and(|o| o != mover));
        (!defenders.is_empty() || hostile_city).then_some(defenders)
    }

    pub fn full_squares(&self, stack: usize) -> crate::fast::FastSet<Position> {
        let count = self.units().square_counts();
        let towers: Vec<(Position, Position)> = count
            .keys()
            .filter_map(|&p| self.tower_mirror(p).map(|m| (p, m)))
            .collect();
        let mut total = count.clone();
        for (p, m) in towers {
            *total.entry(m).or_default() += count[&p];
        }
        total
            .into_iter()
            .filter(|&(p, n)| n + stack > self.tile_limit(p))
            .map(|(p, _)| p)
            .collect()
    }

    pub fn hostile_squares(&self, mover: PlayerId) -> std::rc::Rc<crate::unit::kept::Register> {
        if let Some(kept) = crate::unit::kept::hostile(self.ecs, mover) {
            if crate::unit::kept::checking() {
                assert_eq!(
                    *kept,
                    self.build_hostile_squares(mover),
                    "kept hostile squares of {mover:?} are stale"
                );
            }
            return kept;
        }
        let set = std::rc::Rc::new(self.build_hostile_squares(mover));
        crate::unit::kept::keep_hostile(self.ecs, mover, &set);
        set
    }

    fn build_hostile_squares(&self, mover: PlayerId) -> crate::unit::kept::Register {
        use crate::unit::kept::Register;
        let (width, height) = self.map.map_or((0, 0), |m| (m.width(), m.height()));
        let mut register = Register::new(width, height);
        for p in self.hostile_set(mover) {
            register.add(p, Register::HOSTILE);
        }
        for p in self.build_guarded_lair_squares() {
            register.add(p, Register::GUARDED);
        }
        register
    }

    fn hostile_set(&self, mover: PlayerId) -> crate::fast::FastSet<Position> {
        let mine = crate::player::find_entity(self.ecs, mover);
        let mut out: crate::fast::FastSet<Position> = self
            .ecs
            .query::<(hecs::Entity, (&Unit, &Position, &crate::player::Owner))>()
            .iter()
            .filter(|(_, (_, _, o))| mine != Some(o.0))
            .map(|(_, (_, p, _))| *p)
            .collect();
        for row in self.city_rows().iter() {
            if mine != Some(row.owner) {
                out.insert(row.at);
            }
        }
        let mirrors: Vec<Position> = out.iter().filter_map(|&p| self.tower_mirror(p)).collect();
        out.extend(mirrors);
        out
    }

    pub(crate) fn check_stack(
        &self,
        units: &[hecs::Entity],
    ) -> Result<(Position, PlayerId), MoveError> {
        let first = *units.first().ok_or(MoveError::NoUnits)?;
        let pos = self
            .units()
            .unit_position(first)
            .ok_or(MoveError::BadSelection)?;
        let owner = self
            .units()
            .unit_owner(first)
            .ok_or(MoveError::BadSelection)?;
        for &u in units {
            if self.units().unit_position(u) != Some(pos)
                || self.units().unit_owner(u) != Some(owner)
            {
                return Err(MoveError::BadSelection);
            }
        }
        Ok((pos, owner))
    }

    fn room_of_ships(&self, units: &[hecs::Entity]) -> u32 {
        units
            .iter()
            .filter(|&&u| self.is_ship(u))
            .map(|&s| self.ship_room(s))
            .sum()
    }

    pub fn can_all_go_to_sea(&self, units: &[hecs::Entity], at: Position) -> bool {
        let traits = self.stack_traits(units);
        let enter = units.iter().all(|&u| {
            self.step_profile(u)
                .is_ok_and(|p| self.step_entry(&p, at, traits).is_ok())
        });
        let boarding = units
            .iter()
            .filter(|&&u| {
                traits.sea_lift
                    && self.needs_ship(u, traits.flies)
                    && !self.carrier_of(u).is_some_and(|c| units.contains(&c))
            })
            .count() as u32;
        enter && boarding <= self.room_of_ships(units)
    }

    pub fn can_all_ships_go_ashore(&self, units: &[hecs::Entity], at: Position) -> bool {
        let traits = self.stack_traits(units);
        units.iter().all(|&u| {
            self.step_profile(u).is_ok_and(|p| {
                p.def.movement != MovementType::Sailing || self.step_entry(&p, at, traits).is_ok()
            })
        })
    }

    pub fn plan_step(
        &self,
        units: &[hecs::Entity],
        to: Position,
    ) -> Result<(Vec<HalfInt>, Entry), MoveError> {
        let (from, owner) = self.check_stack(units)?;
        let map = self.map.ok_or(MoveError::NoMap)?;
        if !adjacent(map.width(), from, to) {
            return Err(MoveError::NotAdjacent);
        }
        let flies = self.stack_traits(units);
        let to_sea = self.is_sea(to);
        let walker = self.wind_walker(units);
        let mut costs = Vec::with_capacity(units.len());
        let mut boarding = 0u32;
        for &u in units {
            let rides = self.carrier_of(u).is_some_and(|c| units.contains(&c));
            let boards = to_sea && flies.sea_lift && self.needs_ship(u, flies.flies) && !rides;
            if rides || boards {
                if boards {
                    boarding += 1;
                }
                costs.push(HalfInt::ZERO);
                continue;
            }
            let left = walker.map_or_else(
                || self.units().unit_moves_left(u),
                |w| self.units().unit_moves_left(w),
            );
            if left == 0 {
                return Err(MoveError::NoMovesLeft);
            }
            costs.push(self.step_cost(u, from, to, flies)?);
        }
        if boarding > 0 && boarding > self.room_of_ships(units) {
            return Err(MoveError::NoRoom);
        }
        if to_sea && !flies.sea_lift {
            let walkers = units
                .iter()
                .filter(|&&u| self.needs_ship(u, flies.flies))
                .count() as u32;
            let room: u32 = self
                .ships_at(to, owner)
                .iter()
                .map(|&s| self.ship_room(s))
                .sum();
            if walkers > room {
                return Err(MoveError::NoRoom);
            }
        }
        if let Some(city) = self.city_at(to) {
            if units.iter().any(|&u| self.ward_bars_creature(city, u)) {
                return Err(MoveError::Warded);
            }
        }
        if let Some(defenders) = self.hostile_at(to, owner) {
            return Ok((costs, Entry::Hostile(defenders)));
        }
        if owner != crate::player::MONSTERS {
            if let Some(lair) = self.lair_at(to) {
                if self
                    .units()
                    .units_at(lair.pos)
                    .into_iter()
                    .any(|u| self.units().unit_is_hiding(u))
                {
                    return Ok((costs, Entry::Site(lair.entity)));
                }
            }
        }
        let present = self.army_at(to).len();
        if present + units.len() > self.tile_limit(to) {
            return Err(MoveError::StackFull);
        }
        Ok((costs, Entry::Free))
    }

    pub fn can_shift_plane(&self, units: &[hecs::Entity]) -> Result<Position, MoveError> {
        let (from, _) = self.check_stack(units)?;
        if self.units().planar_seal_active() {
            return Err(MoveError::CannotShiftPlane);
        }
        self.map.ok_or(MoveError::NoMap)?;
        let on_tower = self.is_tower(from);
        let all_travel = units
            .iter()
            .all(|&u| self.units().unit_has_flag(u, UnitFlag::PlanarTravel))
            || units.iter().any(|&u| self.carries_between_planes(u));
        let (_, owner) = self.check_stack(units)?;
        let on_gate = self.has_gate(from, owner, crate::city::gate::ASTRAL_GATE);
        if !on_tower && !all_travel && !on_gate {
            return Err(MoveError::CannotShiftPlane);
        }
        let other = match from.plane {
            Plane::Arcanus => Plane::Myrror,
            Plane::Myrror => Plane::Arcanus,
        };
        let to = Position {
            plane: other,
            ..from
        };
        if !on_tower && !all_travel && self.city_at(to).is_some() {
            return Err(MoveError::CannotShiftPlane);
        }
        let flies = self.stack_traits(units);
        let free = on_tower && self.tower_mirror(from).is_some();
        for &u in units {
            if !free && self.units().unit_moves_left(u) == 0 {
                return Err(MoveError::NoMovesLeft);
            }
            self.step_cost(u, to, to, flies)
                .map_err(|_| MoveError::CannotShiftPlane)?;
        }
        Ok(to)
    }

    fn carries_between_planes(&self, unit: hecs::Entity) -> bool {
        let abilities = &self.content.rules.abilities;
        let own = self.units().unit_abilities(unit);
        let mut defs = own.iter().filter_map(|&a| abilities.try_get(a));
        defs.any(|d| d.carries_between_planes)
    }

    pub fn tile_limit(&self, at: Position) -> usize {
        if self.is_tower(at) {
            self.max_tile * 2
        } else {
            self.max_tile
        }
    }

    pub(crate) fn is_tower(&self, at: Position) -> bool {
        self.feature_kind_at(at) == Some(crate::feature::def::FeatureKind::Tower)
    }
}

impl World {
    /// As the original's `Units_In_Tower`.
    pub(crate) fn claim_tower(&mut self, units: &[hecs::Entity], at: Position) {
        let Some(owner) = units.first().and_then(|&u| self.units().unit_owner(u)) else {
            return;
        };
        if !self.economy().is_tower(at) {
            return;
        }
        if let (Some(tower), Some(player)) = (
            self.economy().feature_entity_at(at),
            self.player_entity(owner),
        ) {
            self.put(tower, crate::player::Owner(player));
        }
        let sealed = self.units().planar_seal_active();
        for plane in Plane::all().filter(|&p| !sealed || p == at.plane) {
            self.fog.explore(
                owner,
                Position { plane, ..at },
                crate::map::fog::sight_for(1),
                self.settings.basic.diagonal_extra_cost,
            );
        }
    }

    pub fn move_stack(&mut self, units: &[hecs::Entity], to: Position) -> Result<Entry, MoveError> {
        let (costs, entry) = self.economy().plan_step(units, to)?;
        if let Entry::Hostile(defenders) = &entry {
            let defender = defenders
                .first()
                .and_then(|&u| self.units().unit_owner(u))
                .or_else(|| {
                    self.economy()
                        .city_at(to)
                        .and_then(|c| self.economy().city_owner(c))
                });
            let mover = self.units().unit_owner(units[0]);
            if mover
                .zip(defender)
                .is_some_and(|(a, d)| self.bound_by_treaty(a, d))
            {
                return Err(MoveError::Treaty);
            }
        }
        if matches!(entry, Entry::Hostile(_) | Entry::Site(_)) {
            return Ok(entry);
        }
        let leader = *units.first().ok_or(MoveError::BadSelection)?;
        let (Some(owner), Some(from)) = (
            self.units().unit_owner(leader),
            self.units().unit_position(leader),
        ) else {
            return Err(MoveError::BadSelection);
        };
        for (&u, cost) in units.iter().zip(costs) {
            let left = self.units().unit_moves_left(u).saturating_sub(cost);
            self.put(u, MovesLeft(left));
            self.put(u, to);
            self.strip::<crate::unit::transport::Bridge>(u);
            let sight = self.units().unit_sight(u);
            self.explore(owner, to, sight);
        }
        if let Some(w) = self.economy().wind_walker(units) {
            let left = self.units().unit_moves_left(w);
            for &u in units.iter().filter(|&&u| u != w) {
                self.put(u, MovesLeft(left));
            }
        }
        self.claim_tower(units, to);
        let mut carried: Vec<hecs::Entity> = Vec::new();
        for &ship in units.iter().filter(|&&u| self.economy().is_ship(u)) {
            for p in self.economy().passengers_of(ship) {
                if !units.contains(&p) && self.units().unit_position(p) == Some(from) {
                    carried.push(p);
                }
            }
        }
        for &p in &carried {
            self.put(p, to);
            crate::unit::ledger::end_order(&self.ecs, p);
        }
        let flies = self.economy().stack_traits(units);
        crate::unit::transport::update_aboard(
            &mut self.ecs,
            self.map.as_ref(),
            &self.content,
            units,
            to,
            flies.flies,
        );
        self.end_hovering(units);
        Ok(Entry::Free)
    }

    pub fn start_from_tower_on(&mut self, units: &[hecs::Entity], to: Position) {
        let Some(&first) = units.first() else {
            return;
        };
        let Some(from) = self.units().unit_position(first) else {
            return;
        };
        if from.plane == to.plane {
            return;
        }
        let Some(mirror) = self.economy().tower_mirror(from) else {
            return;
        };
        if mirror.plane != to.plane {
            return;
        }
        if units.iter().any(|&u| {
            self.units()
                .unit_position(u)
                .is_none_or(|p| p != from && p != mirror)
        }) {
            return;
        }
        for &u in units {
            self.put(u, mirror);
        }
    }

    pub fn shift_plane(&mut self, units: &[hecs::Entity]) -> Result<Position, MoveError> {
        let to = self.economy().can_shift_plane(units)?;
        let (from, owner) = self.economy().check_stack(units)?;
        let in_tower = self.economy().tower_mirror(from).is_some();
        if !in_tower {
            if self.economy().hostile_at(to, owner).is_some() {
                return Err(MoveError::CannotShiftPlane);
            }
            if self.units().units_at(to).len() + units.len() > self.economy().tile_limit(to) {
                return Err(MoveError::StackFull);
            }
        }
        for &u in units {
            if !in_tower {
                let left = self
                    .units()
                    .unit_moves_left(u)
                    .saturating_sub(self.content.rules.config.step.open);
                self.put(u, MovesLeft(left));
            }
            self.put(u, to);
            let sight = self.units().unit_sight(u);
            self.explore(owner, to, sight);
        }
        Ok(to)
    }
}
