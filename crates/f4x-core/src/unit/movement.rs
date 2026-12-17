//! Overland movement: what a step costs each unit, moving stacks, shifting planes.
//!
//! Costs are in moves, a road step half a move. A unit with moves left may always take a step, even when
//! the step costs more than it has left (it just ends with none).
//!
//! Tests: `tests/it/c9_unit.rs`, `tests/it/c9_city.rs` (the gates).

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
    /// A listed unit does not exist, is not on the first unit's tile, or is not the
    /// mover's own.
    BadSelection,
    NotAdjacent,
    OffMap,
    /// A unit in the stack cannot enter that terrain.
    Impassable,
    NoMovesLeft,
    StackFull,
    /// The ships have no free places for the land units that would board.
    NoRoom,
    /// No tower here, or a unit lacks planar travel.
    CannotShiftPlane,
    /// The stack is not in a city with an Earth Gate, or the target has none (or is not the
    /// same wizard's city on the same plane).
    NoGate,
    /// A Spell Ward on the city at the target bars a fantastic creature of the realm it guards.
    Warded,
    /// The square holds a wizard the mover has a pact or an alliance with: the treaty has to be
    /// broken first (`DiplomacyCommand::BreakTreaty`); the game never breaks it for the mover.
    Treaty,
    /// A standing order walked at the end of a turn would attack: units never do so by
    /// themselves.
    WouldFight,
}

impl MoveError {
    /// The key of its sentence in `content/text`.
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

/// What a step into a tile leads to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Free,
    /// Hostile units or a hostile city: moving there starts a fight.
    Hostile(Vec<hecs::Entity>),
    /// A guarded site (tower, node or encounter site): nothing moved; its guards must be
    /// fought first. Holds the lair's index.
    Site(hecs::Entity),
}

pub(crate) const FULL_MOVE: HalfInt = HalfInt::from_int(1);
/// What a step along a road costs.
pub(crate) const ROAD_MOVE: HalfInt = HalfInt::HALF;

pub(crate) fn adjacent(width: u32, a: Position, b: Position) -> bool {
    if a.plane != b.plane || a == b {
        return false;
    }
    let dx = a.x.abs_diff(b.x);
    dx.min(width - dx) <= 1 && a.y.abs_diff(b.y) <= 1
}

/// Abilities that one unit shares with everyone stacked with it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct StackTraits {
    /// A wind-walking unit carries the whole stack through the air.
    pub flies: bool,
    /// Every unit crosses any land at road speed.
    pub pathfinding: bool,
    /// Every unit crosses forests for one move.
    pub forester: bool,
    /// Every unit crosses hills and mountains for one move.
    pub mountaineer: bool,
    /// The stack has a ship, which carries its land units over the sea.
    pub sea_lift: bool,
}

/// What it costs to enter a square: see [`Economy::step_entry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum StepEntry {
    /// The cost whatever the road.
    Flat(HalfInt),
    /// The cost of land; a road between the squares replaces it.
    Land(HalfInt),
}

/// A unit's side of a step's cost: see [`Economy::step_profile`].
pub struct StepProfile<'a> {
    /// The unit's owner, looked up once for the many steps a search costs.
    owner: Option<PlayerId>,
    def: &'a crate::rules::UnitDef,
    abilities: Vec<Ability>,
    /// The abilities the costs ask about, looked up once.
    flags: StepFlags,
}

/// The abilities a step's cost depends on, read off the unit's list once per search.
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
    /// What the profile's costs depend on: the definition's number and the abilities.
    pub(crate) fn signature(&self) -> (u16, Vec<Ability>) {
        let mut abilities = self.abilities.clone();
        abilities.sort();
        (self.def.num, abilities)
    }
}

impl Economy<'_> {
    /// What a stack's units give each other: flight, pathfinding, forest and mountain walking.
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

    /// Cost for `unit` to step from `from` to the adjacent `to`, with the
    /// abilities its stack shares. With the setting `diagonal_extra_cost` (which also sets how far units see) a diagonal step costs
    /// one and a half times a straight one (1.5 moves on open ground), rounded up.
    pub fn step_cost(
        &self,
        unit: hecs::Entity,
        from: Position,
        to: Position,
        traits: StackTraits,
    ) -> Result<HalfInt, MoveError> {
        self.step_cost_with(&self.step_profile(unit)?, from, to, traits)
    }

    /// What a unit's step costs depend on besides the squares: its definition and its abilities
    /// (its own, its enchantments' and its items'). A search that costs many steps for one unit
    /// takes it once and calls [`Economy::step_cost_with`].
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

    /// The profiles of a stack's units, or `None` when one of them cannot take a step at all.
    pub fn step_profiles(&self, units: &[hecs::Entity]) -> Option<Vec<StepProfile<'_>>> {
        units.iter().map(|&u| self.step_profile(u).ok()).collect()
    }

    /// The profiles that can differ in what a step costs: units of one movement kind with the
    /// same step abilities cost the same, so a stack of twenty spearmen is costed once. The
    /// stack's cost is the worst of these, as of all of them.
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

    /// [`Economy::step_cost`] for a unit whose profile is already at hand.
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
        let terrain_cost = match self.step_entry(profile, to, traits)? {
            StepEntry::Flat(cost) => return Ok(cost),
            StepEntry::Land(cost) => cost,
        };
        let Some(map) = self.map else {
            return Err(MoveError::NoMap);
        };
        let road = |p: Position| map.plane(p.plane).has_road(p.x as i32, p.y as i32);
        let river = |p: Position| map.plane(p.plane).has_river(p.x as i32, p.y as i32);
        if !(road(from) && road(to)) {
            // A river to a river is a road step of half a move, never an enchanted one.
            return Ok(if self.river_roads && river(from) && river(to) {
                terrain_cost.min(ROAD_MOVE)
            } else {
                terrain_cost
            });
        }
        // Roads halve the cost; enchanted roads (all roads on Myrror) make it nothing. The
        // abilities that cap a cost cap it at one move at most, so a road step is not touched.
        let magic = |p: Position| {
            p.plane == Plane::Myrror
                || map
                    .plane(p.plane)
                    .has_enchanted_road(p.x as i32, p.y as i32)
        };
        Ok(if magic(from) && magic(to) {
            HalfInt::ZERO
        } else {
            ROAD_MOVE
        })
    }

    /// What it costs the unit to enter `to`, apart from where it comes from: a flat cost that no
    /// road changes, or the cost of land (with the abilities that cap it), which a road between
    /// the squares replaces.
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

        // Half a move onto any square, water too (a ship with Wraith Form crosses land), and no
        // road helps or hinders it.
        if flags.non_corporeal {
            return Ok(StepEntry::Flat(self.easy_step(48 /* non_corporeal */)));
        }
        if stack_flies
            || def.movement == MovementType::Flying
            || flags.flier
            || (is_water && flags.water_walker)
        {
            return Ok(StepEntry::Flat(FULL_MOVE));
        }
        match def.movement {
            MovementType::Sailing => {
                // The city scan only for a land square: water is open to a ship anyway.
                return if is_water || self.city_of_owner_at(to, owner) {
                    Ok(StepEntry::Flat(FULL_MOVE))
                } else {
                    Err(MoveError::Impassable)
                };
            }
            MovementType::Swimming if is_water => return Ok(StepEntry::Flat(FULL_MOVE)),
            _ => {}
        }
        if is_water {
            // Land units ride a ship in their stack for nothing, or board one at the target.
            if traits.sea_lift {
                return Ok(StepEntry::Flat(HalfInt::ZERO));
            }
            return if owner.is_some_and(|o| self.ship_room_at(to, o)) {
                Ok(StepEntry::Flat(FULL_MOVE))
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
            cost = cost.min(FULL_MOVE);
        }
        if (flags.mountaineer || traits.mountaineer)
            && (terrain.class == TerrainClass::Hills || terrain.class.is_mountain())
        {
            cost = cost.min(FULL_MOVE);
        }
        Ok(StepEntry::Land(cost))
    }

    /// What a step that the ability makes easy costs: half a move, or a whole one where its row
    /// says so (`full_move_step`).
    fn easy_step(&self, ability: u16) -> HalfInt {
        let full = self
            .content
            .rules
            .abilities
            .by_num(ability)
            .is_some_and(|a| a.full_move_step);
        if full {
            FULL_MOVE
        } else {
            ROAD_MOVE
        }
    }

    /// The unit of the stack that carries it through the air (Wind Walking), if any.
    pub fn wind_walker(&self, units: &[hecs::Entity]) -> Option<hecs::Entity> {
        units
            .iter()
            .copied()
            .find(|&u| self.units().unit_has_flag(u, UnitFlag::WindWalking))
    }

    /// Whether any unit in `units` carries its stack through the air.
    pub fn stack_flies(&self, units: &[hecs::Entity]) -> bool {
        units
            .iter()
            .any(|&u| self.units().unit_has_flag(u, UnitFlag::WindWalking))
    }

    /// The same square on the other plane when `pos` is a tower: a stack standing in a tower is
    /// on both planes at once (the original's `in_tower` flag and `Player_Army_At_Square` /
    /// `Enemy_Army_At_Square`, which count such a unit on either plane). None under a Planar
    /// Seal, which cuts the tower off from the other plane.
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

    /// Every unit standing on `pos`, a stack in a tower counted on both of its planes.
    pub fn army_at(&self, pos: Position) -> Vec<hecs::Entity> {
        let mut out = self.units().units_at(pos);
        if let Some(other) = self.tower_mirror(pos) {
            out.extend(self.units().units_at(other));
            self.units().sort_by_serial(&mut out);
        }
        out
    }

    /// Hostile units or city on `pos` from the point of view of `mover`.
    pub fn hostile_at(&self, pos: Position, mover: PlayerId) -> Option<Vec<hecs::Entity>> {
        // While the mover's turn is kept, the squares with something hostile on them are known:
        // any other square answers at once.
        if crate::unit::kept::keeping(self.ecs, mover)
            && !self.hostile_squares(mover).contains(&pos)
        {
            return None;
        }
        let defenders: Vec<_> = self
            .army_at(pos)
            .into_iter()
            .filter(|&u| self.units().unit_owner(u).is_some_and(|o| o != mover))
            // Guards in their lair are met through the site (`Entry::Site`), not as a stack.
            .filter(|&u| !self.units().unit_is_hiding(u))
            .collect();
        let hostile_city = self
            .city_at(pos)
            .is_some_and(|c| self.city_owner(c).is_some_and(|o| o != mover));
        (!defenders.is_empty() || hostile_city).then_some(defenders)
    }

    /// Every square a stack of `stack` units cannot enter because units already stand there up to
    /// the limit of a square (`StackFull`): the counts of the occupancy index, for a search that asks about
    /// many squares. A path through such a square fails at the step into it.
    pub fn full_squares(&self, stack: usize) -> crate::fast::FastSet<Position> {
        let count = self.units().square_counts();
        // A tower holds one stack for both planes.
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

    /// Every square where [`Self::hostile_at`] would find something for `mover`: one pass over the
    /// units and cities, for a search that asks about many squares.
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
        // A player's id belongs to one player entity, so units can be told apart by their owner
        // entity without looking each id up.
        let mine = crate::player::find_entity(self.ecs, mover);
        // A mover that is no player (no entity) owns nothing: every unit is another's.
        let mut out: crate::fast::FastSet<Position> = self
            .ecs
            .query::<(hecs::Entity, (&Unit, &Position, &crate::player::Owner))>()
            .iter()
            .filter(|(_, (_, _, o))| mine != Some(o.0))
            .map(|(_, (_, p, _))| *p)
            .collect();
        // The cities of other players, found by the owner's entity like the units above.
        for row in self.city_rows().iter() {
            if mine != Some(row.owner) {
                out.insert(row.at);
            }
        }
        // A hostile stack in a tower is on both planes.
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

    /// The free places on the ships of the stack.
    fn room_of_ships(&self, units: &[hecs::Entity]) -> u32 {
        units
            .iter()
            .filter(|&&u| self.is_ship(u))
            .map(|&s| self.ship_room(s))
            .sum()
    }

    /// Whether the whole stack could go onto the sea square `at`, where an enemy stands: every
    /// unit crosses water by itself (it flies, swims, sails, walks on water or is
    /// non-corporeal), is carried by a Wind Walker, or is aboard a ship of the stack or has a
    /// place on one.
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

    /// Whether every ship of the stack could go onto the land square `at`: it flies, is
    /// non-corporeal or is carried by a Wind Walker (or the square is a city of its owner).
    pub fn can_all_ships_go_ashore(&self, units: &[hecs::Entity], at: Position) -> bool {
        let traits = self.stack_traits(units);
        units.iter().all(|&u| {
            self.step_profile(u).is_ok_and(|p| {
                p.def.movement != MovementType::Sailing || self.step_entry(&p, at, traits).is_ok()
            })
        })
    }

    /// Check a one-tile move of a stack without doing it: the per-unit costs and
    /// what waits on the target tile.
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
            // Passengers ride for nothing: those already aboard a ship that moves with them,
            // and land units that board a ship of the stack as it sails out.
            let rides = self.carrier_of(u).is_some_and(|c| units.contains(&c));
            let boards = to_sea && flies.sea_lift && self.needs_ship(u, flies.flies) && !rides;
            if rides || boards {
                if boards {
                    boarding += 1;
                }
                costs.push(HalfInt::ZERO);
                continue;
            }
            // A stack with a Wind Walker moves as far as the Wind Walker can.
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
        // A land unit stepping onto a ship waiting at sea needs a place there.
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
                // Only guards that hide are met through the site; a garrison that stands in the
                // open is a hostile stack (above).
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

    /// Whether the stack could change plane where it stands: the tile holds a tower,
    /// or every unit can travel between planes at will.
    pub fn can_shift_plane(&self, units: &[hecs::Entity]) -> Result<Position, MoveError> {
        let (from, _) = self.check_stack(units)?;
        if self.units().planar_seal_active() {
            return Err(MoveError::CannotShiftPlane);
        }
        self.map.ok_or(MoveError::NoMap)?;
        let on_tower = self.is_tower(from);
        let all_travel = units
            .iter()
            .all(|&u| self.units().unit_has_flag(u, UnitFlag::PlanarTravel));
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
        // An Astral Gate only works while it does not lead into another city.
        if !on_tower && !all_travel && self.city_at(to).is_some() {
            return Err(MoveError::CannotShiftPlane);
        }
        // Every unit must be able to stand on the other plane's tile.
        let flies = self.stack_traits(units);
        // In a tower the stack is on both planes already: it needs no move to change.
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

    /// Whether the square holds a tower.
    /// How many units may stand on `at` when a stack walks in: the `max_tile` setting, twice that on a
    /// tower (it joins the planes, so a stack that crosses meets the one already there).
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
    /// A stack that ends a move in a tower becomes its owner, and its player sees the tower
    /// square on both planes (the original's `Units_In_Tower`). Under a Planar Seal the tower is
    /// still claimed, but the other plane stays dark (the wiki: towers can still be liberated,
    /// only plane travel and the view across are lost).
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

    /// Move a stack one tile. Returns the entry result; on `Entry::Hostile` nothing moved.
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
        let owner = self.units().unit_owner(units[0]).expect("checked");
        let from = self.units().unit_position(units[0]).expect("checked");
        for (&u, cost) in units.iter().zip(costs) {
            let left = self.units().unit_moves_left(u).saturating_sub(cost);
            self.put(u, MovesLeft(left));
            self.put(u, to);
            // A ship that sails is no bridge any more.
            let _ = self.ecs.remove_one::<crate::unit::transport::Bridge>(u);
            let sight = self.units().unit_sight(u);
            self.explore(owner, to, sight);
        }
        // The Wind Walker's allowance is the whole stack's: the others have what it has left.
        if let Some(w) = self.economy().wind_walker(units) {
            let left = self.units().unit_moves_left(w);
            for &u in units.iter().filter(|&&u| u != w) {
                self.put(u, MovesLeft(left));
            }
        }
        self.claim_tower(units, to);
        // Passengers follow a ship that sails on without them being selected.
        let mut carried: Vec<hecs::Entity> = Vec::new();
        for &ship in units.iter().filter(|&&u| self.economy().is_ship(u)) {
            for p in self.economy().passengers_of(ship) {
                if !units.contains(&p) && self.units().unit_position(p) == Some(from) {
                    carried.push(p);
                }
            }
        }
        // Passengers carried into a port stay aboard while the ship goes on (a voyage passes
        // through ports); the ship that stops there puts them ashore at the next turn start
        // (`World::unload_in_ports`).
        for &p in &carried {
            self.put(p, to);
            // Where it was to walk, it walks no more: the ship has taken it elsewhere.
            crate::unit::ledger::end_order(&self.ecs, p);
        }
        // Who is aboard what now.
        let flies = self.economy().stack_traits(units);
        crate::unit::transport::update_aboard(
            &mut self.ecs,
            self.map.as_ref(),
            &self.content,
            units,
            to,
            flies.flies,
        );
        Ok(Entry::Free)
    }

    /// A stack in a tower starts a move from the tower square of the plane it is going to: the
    /// tower counts as a starting square on either plane, and the step that follows costs what
    /// any step costs. Nothing happens off a tower, or when `to` is on the stack's plane.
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

    /// Move the stack to the same tile on the other plane, costing one full move.
    pub fn shift_plane(&mut self, units: &[hecs::Entity]) -> Result<Position, MoveError> {
        let to = self.economy().can_shift_plane(units)?;
        let (from, owner) = self.economy().check_stack(units)?;
        // A stack in a tower is on both planes: it changes plane for nothing, and nobody else
        // can be on the square (whoever came first was fought when the other arrived).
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
                let left = self.units().unit_moves_left(u).saturating_sub(FULL_MOVE);
                self.put(u, MovesLeft(left));
            }
            self.put(u, to);
            let sight = self.units().unit_sight(u);
            self.explore(owner, to, sight);
        }
        Ok(to)
    }
}
