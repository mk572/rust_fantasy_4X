//! The tactical map of a battle: squares, movement costs, city walls.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use f4x_def::map::TerrainClass;

pub mod layout;
pub mod squares;

use f4x_def::half_int::HalfInt;
use f4x_def::rules::battle_ground::Laid;
use f4x_def::rules::battle_number::MovementRules;
use f4x_def::rules::DeploymentRules;
use layout::{Layout, Look, Set, Spec};
use rand::RngExt;
use squares::Squares;

use crate::unit::BattleUnit;

/// The field is 24 by 24; the original's 21 by 22 squares keep their places (`x = 20 - cgx`).
pub const GRID_W: i32 = 24;
pub const GRID_H: i32 = 24;

pub const fn cg_of(pos: Pos) -> (i32, i32) {
    (layout::W - 1 - pos.0, pos.1)
}

pub const fn pos_of_cg(cg: (i32, i32)) -> Pos {
    (layout::W - 1 - cg.0, cg.1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Cell {
    Open,
    Rough,
    Blocked,
    Void,
}

pub type Pos = (i32, i32);

/// The houses' four by four; walls stand `ring` squares out (0 as in the original).
const HOUSES_X0: i32 = 12;
const HOUSES_Y0: i32 = 10;
const HOUSES_SIZE: i32 = 4;

pub const fn city_bounds(ring: u8) -> (i32, i32, i32) {
    let ring = ring as i32;
    (HOUSES_X0 - ring, HOUSES_Y0 - ring, HOUSES_SIZE + 2 * ring)
}

pub const fn is_corner_of(ring: u8, pos: Pos) -> bool {
    let (x0, y0, size) = city_bounds(ring);
    (pos.0 == x0 || pos.0 == x0 + size - 1) && (pos.1 == y0 || pos.1 == y0 + size - 1)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Wall {
    None,
    Standing,
    Broken,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Mover {
    pub flying: bool,
    pub sails: bool,
    pub swims: bool,
    pub through_walls: bool,
    pub ignores_mud: bool,
    pub passes_rock: bool,
    pub forester: bool,
    pub mountaineer: bool,
}

/// Ground that is hard to cross.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum Hard {
    Woods,
    Rocks,
    Swamp,
    River,
}

impl Mover {
    pub fn walker() -> Mover {
        Mover::default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct BattleMap {
    cells: Vec<Cell>,
    costs: Vec<Option<HalfInt>>,
    sail: Vec<Option<HalfInt>>,
    look: Option<Box<Look>>,
    walls: Option<Vec<Wall>>,
    fortress: bool,
    mud: Vec<bool>,
    #[serde(default)]
    ship_deck: Vec<bool>,
    #[serde(default)]
    cliff: Vec<bool>,
    /// What the land's rules made of single squares, over what the map was laid out with.
    #[serde(default)]
    laid: Vec<Option<Laid>>,
    /// The squares that are hard to cross, by what they are.
    #[serde(default)]
    hard: Vec<Option<Hard>>,
    #[serde(default)]
    wall_rules: Option<f4x_def::rules::CityWallRules>,
    movement: MovementRules,
}

impl BattleMap {
    pub fn open(movement: MovementRules) -> Self {
        Self {
            cells: vec![Cell::Open; (GRID_W * GRID_H) as usize],
            costs: vec![Some(movement.open); (GRID_W * GRID_H) as usize],
            sail: vec![None; (GRID_W * GRID_H) as usize],
            look: None,
            walls: None,
            fortress: false,
            mud: vec![false; (GRID_W * GRID_H) as usize],
            ship_deck: vec![false; (GRID_W * GRID_H) as usize],
            cliff: vec![false; (GRID_W * GRID_H) as usize],
            laid: Vec::new(),
            hard: Vec::new(),
            wall_rules: None,
            movement,
        }
    }

    pub fn movement(&self) -> &MovementRules {
        &self.movement
    }

    pub fn city_ring_width(&self) -> u8 {
        self.wall_rules.as_ref().map_or(0, |r| r.ring)
    }

    pub fn city_bounds(&self) -> (i32, i32, i32) {
        city_bounds(self.city_ring_width())
    }

    pub fn city_squares(&self) -> impl Iterator<Item = Pos> {
        let (x0, y0, size) = self.city_bounds();
        (y0..y0 + size).flat_map(move |y| (x0..x0 + size).map(move |x| (x, y)))
    }

    pub fn in_city_area(&self, pos: Pos) -> bool {
        let (x0, y0, size) = self.city_bounds();
        (x0..x0 + size).contains(&pos.0) && (y0..y0 + size).contains(&pos.1)
    }

    pub fn in_city_surround(&self, pos: Pos) -> bool {
        let (x0, y0, size) = self.city_bounds();
        (x0 - 1..=x0 + size).contains(&pos.0)
            && (y0 - 1..=y0 + size).contains(&pos.1)
            && !self.in_city_area(pos)
    }

    pub fn is_wall_site(&self, pos: Pos) -> bool {
        let (x0, y0, size) = self.city_bounds();
        self.in_city_area(pos)
            && (pos.0 == x0 || pos.0 == x0 + size - 1 || pos.1 == y0 || pos.1 == y0 + size - 1)
    }

    pub fn is_wall_corner(&self, pos: Pos) -> bool {
        is_corner_of(self.city_ring_width(), pos)
    }

    pub fn gate(&self) -> Option<Pos> {
        let (dx, dy) = self.wall_rules.as_ref()?.gate;
        let (x0, y0, _) = self.city_bounds();
        Some((x0 + dx, y0 + dy))
    }

    pub fn is_gate(&self, pos: Pos) -> bool {
        self.gate() == Some(pos)
    }

    pub fn towers(&self) -> Vec<Pos> {
        (0..GRID_H)
            .flat_map(|y| (0..GRID_W).map(move |x| (x, y)))
            .filter(|&p| self.is_wall_corner(p) && self.has_wall(p))
            .collect()
    }

    /// Whether this square is a tower the unit may not be on.
    pub fn is_tower_shut_to(&self, pos: Pos, mover: Mover) -> bool {
        let over = mover.flying
            && self
                .wall_rules
                .as_ref()
                .is_some_and(|r| r.flyers_over_towers);
        !over && self.is_shut_tower(pos)
    }

    pub fn is_shut_tower(&self, pos: Pos) -> bool {
        !self.wall_rules.as_ref().is_some_and(|r| r.tower_enterable)
            && self.is_wall_corner(pos)
            && self.has_wall(pos)
    }

    pub fn is_ship_deck(&self, pos: Pos) -> bool {
        Self::in_bounds(pos)
            && self
                .ship_deck
                .get(Self::index(pos))
                .copied()
                .unwrap_or(false)
    }

    pub fn is_cliff(&self, pos: Pos) -> bool {
        Self::in_bounds(pos) && self.cliff.get(Self::index(pos)).copied().unwrap_or(false)
    }

    pub fn is_flooded(&self, pos: Pos) -> bool {
        Self::in_bounds(pos)
            && !self.is_ship_deck(pos)
            && self.laid(pos).is_none()
            && self.get(pos) == Some(Cell::Blocked)
            && self.sail[Self::index(pos)].is_some()
    }

    pub fn lay_city_ground(&mut self, grounds: &[f4x_def::rules::CityGround]) {
        use f4x_def::rules::{GroundShape, RingGap};
        let Some(gate) = self.gate() else {
            return;
        };
        let (x0, y0, size) = self.city_bounds();
        let (x1, y1) = (x0 + size - 1, y0 + size - 1);
        let mut rings: Vec<_> = grounds
            .iter()
            .filter_map(|g| match &g.shape {
                GroundShape::Ring { layer, gaps } => Some((*layer, g.kind, gaps)),
                GroundShape::Inside => None,
            })
            .collect();
        rings.sort_by_key(|r| r.0);
        for (k, (_, kind, gaps)) in rings.into_iter().enumerate() {
            let out = k as i32 + 1;
            let (a, b, c, d) = (x0 - out, x1 + out, y0 - out, y1 + out);
            let on_x = gate.0 == x0 || gate.0 == x1;
            let (near, far) = if on_x {
                let side = |x: i32, y: i32| (x, y);
                let near_x = if gate.0 == x0 { a } else { b };
                let far_x = if gate.0 == x0 { b } else { a };
                (side(near_x, gate.1), side(far_x, y0 + y1 - gate.1))
            } else {
                let near_y = if gate.1 == y0 { c } else { d };
                let far_y = if gate.1 == y0 { d } else { c };
                ((gate.0, near_y), (x0 + x1 - gate.0, far_y))
            };
            let open: Vec<Pos> = gaps
                .iter()
                .map(|g| match g {
                    RingGap::Gate => near,
                    RingGap::Opposite => far,
                })
                .collect();
            for y in c..=d {
                for x in a..=b {
                    if (x == a || x == b || y == c || y == d) && !open.contains(&(x, y)) {
                        self.turn_ground((x, y), kind);
                    }
                }
            }
        }
        if grounds
            .iter()
            .any(|g| matches!(g.shape, GroundShape::Inside))
        {
            let kinds: Vec<_> = grounds
                .iter()
                .filter(|g| matches!(g.shape, GroundShape::Inside))
                .map(|g| g.kind)
                .collect();
            let centre = STRUCTURE;
            let squares: Vec<Pos> = self.city_squares().filter(|&p| p != centre).collect();
            for kind in kinds {
                for &p in &squares {
                    self.turn_ground(p, kind);
                }
            }
        }
    }

    /// The cell turns to water: what sails may come up there.
    pub fn flood(&mut self, pos: Pos) {
        if self.get(pos) != Some(Cell::Blocked) {
            self.turn_ground(pos, f4x_def::rules::GroundKind::Water);
        }
    }

    /// The open ground of the square and around it turns to water; a city stays dry.
    pub(crate) fn flood_around(&mut self, center: Pos) {
        for dy in -1..=1 {
            for dx in -1..=1 {
                let at = (center.0 + dx, center.1 + dy);
                if !(self.is_city() && self.in_city_area(at))
                    && self.laid(at).is_none()
                    && !self.is_ship_deck(at)
                {
                    self.flood(at);
                }
            }
        }
    }

    /// Rocks rise on the square; only what flies or has no body gets past.
    pub(crate) fn raise_rocks(&mut self, pos: Pos) {
        if !self.is_ship_deck(pos) {
            self.turn_ground(pos, f4x_def::rules::GroundKind::Cliff);
        }
    }

    fn turn_ground(&mut self, pos: Pos, kind: f4x_def::rules::GroundKind) {
        use f4x_def::rules::GroundKind;
        if !self.is_playable(pos) {
            return;
        }
        let i = Self::index(pos);
        self.cells[i] = Cell::Blocked;
        self.costs[i] = None;
        match kind {
            GroundKind::Cliff => {
                self.sail[i] = None;
                self.cliff[i] = true;
                self.add_rocks(pos);
            }
            GroundKind::Water => {
                self.sail[i] = Some(self.movement.sail);
                self.cliff[i] = false;
            }
        }
    }

    fn add_rocks(&mut self, pos: Pos) {
        let cell = cg_of(pos);
        let Some(look) = self.look.as_mut() else {
            return;
        };
        let at = (cell.0 + cell.1) as u8;
        for k in 0..2u8 {
            look.rocks.push(layout::Prop {
                cell,
                sub: (1 + 3 * k, 1 + 2 * ((at + k) % 2)),
                variant: (at + k) % 5,
            });
        }
    }

    /// What the square is made of, on land of this kind.
    pub fn ground(&self, pos: Pos, terrain: Option<TerrainClass>) -> f4x_def::rules::BattleGround {
        use f4x_def::rules::BattleGround as G;
        if self.is_flying_fortress() && self.in_city_area(pos) {
            return G::Air;
        }
        if self.is_flooded(pos) || self.is_ship_deck(pos) {
            return G::Water;
        }
        if self.is_mud(pos) {
            return G::Swamp;
        }
        match self.laid(pos) {
            Some(Laid::Bog) => return G::Swamp,
            Some(Laid::Rocks | Laid::Berg | Laid::Peak) => return G::Rocks,
            Some(Laid::Ice) => return G::Ice,
            Some(Laid::Sand) => return G::Sand,
            Some(Laid::Fumes) => return G::Air,
            Some(Laid::Well) => return G::Grass,
            None => {}
        }
        let on_it = |props: &[layout::Prop]| props.iter().any(|p| p.cell == cg_of(pos));
        if let Some(look) = self.look() {
            if on_it(&look.trees) {
                return G::Woods;
            }
            if on_it(&look.rocks) {
                return G::Rocks;
            }
        }
        match self.look().map_or_else(|| set_of(terrain), |l| l.set) {
            Set::Water => G::Water,
            Set::Tundra => G::Ice,
            Set::Desert => G::Sand,
            // Where the wet squares are laid out one by one, the others are dry.
            _ if terrain == Some(TerrainClass::Swamp) && self.laid.is_empty() => G::Swamp,
            _ => G::Grass,
        }
    }

    /// Whether only units without a body can cross the square: a mountain, a cliff or an iceberg.
    pub fn is_steep(&self, pos: Pos) -> bool {
        self.is_cliff(pos) || self.laid(pos).is_some_and(Laid::is_steep)
    }

    /// Whether the straight way across the field may be shut.
    pub fn has_steep_ground(&self) -> bool {
        self.cliff.contains(&true) || self.laid.iter().flatten().any(|l| l.is_steep())
    }

    pub fn laid(&self, pos: Pos) -> Option<Laid> {
        if !Self::in_bounds(pos) {
            return None;
        }
        self.laid.get(Self::index(pos)).copied().flatten()
    }

    fn hard(&self, pos: Pos) -> Option<Hard> {
        self.hard.get(Self::index(pos)).copied().flatten()
    }

    fn hard_squares(look: &Look, movement: &MovementRules) -> Vec<Option<Hard>> {
        let set = [
            movement.woods,
            movement.rocks,
            movement.swamp,
            movement.river,
        ];
        if set.iter().all(Option::is_none) {
            return Vec::new();
        }
        let mut hard = vec![None; (GRID_W * GRID_H) as usize];
        let cells = (0..GRID_H).flat_map(|y| (0..GRID_W).map(move |x| (x, y)));
        for pos in cells.clone() {
            let (cgx, cgy) = cg_of(pos);
            if look.set != Set::Water && look.tiles[layout::cell(cgx, cgy)] >= layout::RIVER_TILE {
                hard[Self::index(pos)] = Some(Hard::River);
            }
        }
        for (props, kind) in [(&look.trees, Hard::Woods), (&look.rocks, Hard::Rocks)] {
            for prop in props {
                hard[Self::index(pos_of_cg(prop.cell))] = Some(kind);
            }
        }
        for pos in cells {
            let (cgx, cgy) = cg_of(pos);
            if look.roads[layout::cell(cgx, cgy)] != 0 {
                hard[Self::index(pos)] = None;
            }
        }
        hard
    }

    /// The moves a step into hard ground takes, where the rules price it by itself.
    fn hard_cost(&self, hard: Hard, mover: Mover) -> Option<HalfInt> {
        let (price, known) = match hard {
            Hard::Woods => (self.movement.woods, mover.forester),
            Hard::Rocks => (self.movement.rocks, mover.mountaineer),
            Hard::Swamp => (self.movement.swamp, mover.swims),
            Hard::River => (self.movement.river, mover.swims),
        };
        let known = known || mover.passes_rock || (mover.forester && mover.mountaineer);
        price.map(|p| if known { self.movement.open } else { p })
    }

    /// Whether the square is one the land's rules may change: no road, deck, steep ground or mud.
    pub fn may_be_laid(&self, pos: Pos) -> bool {
        let (cgx, cgy) = cg_of(pos);
        let road = self
            .look()
            .is_some_and(|l| l.roads[layout::cell(cgx, cgy)] != 0);
        self.is_playable(pos)
            && !road
            && !self.is_ship_deck(pos)
            && !self.is_steep(pos)
            && !self.is_mud(pos)
    }

    /// Turns the square into this, or back into open ground.
    pub fn lay(&mut self, pos: Pos, laid: Option<Laid>) {
        if !self.may_be_laid(pos) {
            return;
        }
        let cell = cg_of(pos);
        if let Some(look) = self.look.as_mut() {
            look.rocks.retain(|p| p.cell != cell);
        }
        if let Some(hard) = self.hard.get_mut(Self::index(pos)) {
            *hard = None;
        }
        if self.laid.is_empty() {
            self.laid = vec![None; (GRID_W * GRID_H) as usize];
        }
        self.laid[Self::index(pos)] = laid;
        match laid {
            Some(Laid::Rocks | Laid::Berg) => self.add_rocks(pos),
            None if self.costs[Self::index(pos)].is_some() => self.set(pos, Cell::Open),
            _ => {}
        }
    }

    /// The moves a step onto a laid square takes a unit that does not fly; none where it cannot go.
    fn laid_cost(&self, laid: Laid, mover: Mover) -> Option<HalfInt> {
        if mover.sails {
            return None;
        }
        match laid {
            Laid::Ice | Laid::Sand | Laid::Fumes => Some(self.movement.open),
            Laid::Rocks => self
                .hard_cost(Hard::Rocks, mover)
                .or(Some(self.movement.rough)),
            Laid::Bog => self
                .hard_cost(Hard::Swamp, mover)
                .or(Some(self.movement.rough)),
            Laid::Well | Laid::Berg | Laid::Peak => None,
        }
    }

    pub fn is_mud(&self, pos: Pos) -> bool {
        Self::in_bounds(pos) && self.mud[Self::index(pos)]
    }

    pub fn make_mud(&mut self, pos: Pos) -> bool {
        if self.get(pos) == Some(Cell::Open) && !self.is_mud(pos) {
            self.mud[Self::index(pos)] = true;
            return true;
        }
        false
    }

    /// `Update_Move_Map_City_Area_Restrictions`.
    pub fn with_flying_fortress(mut self) -> Self {
        self.fortress = true;
        self
    }

    pub fn is_flying_fortress(&self) -> bool {
        self.fortress
    }

    pub fn with_city(mut self, walled: bool, rules: f4x_def::rules::CityWallRules) -> Self {
        self.wall_rules = Some(rules);
        let (_, _, size) = self.city_bounds();
        let walls = self
            .city_squares()
            .map(|p| {
                if walled && self.is_wall_site(p) {
                    Wall::Standing
                } else {
                    Wall::None
                }
            })
            .collect::<Vec<_>>();
        debug_assert_eq!(walls.len(), (size * size) as usize);
        self.walls = Some(walls);
        self
    }

    fn city_index(&self, pos: Pos) -> usize {
        let (x0, y0, size) = self.city_bounds();
        ((pos.1 - y0) * size + (pos.0 - x0)) as usize
    }

    pub fn is_city(&self) -> bool {
        self.walls.is_some()
    }

    pub fn is_walled(&self) -> bool {
        self.walls
            .as_ref()
            .is_some_and(|w| w.iter().any(|&w| w != Wall::None))
    }

    pub fn wall(&self, pos: Pos) -> Wall {
        match &self.walls {
            Some(w) if self.in_city_area(pos) => w[self.city_index(pos)],
            _ => Wall::None,
        }
    }

    pub fn is_breached(&self) -> bool {
        self.walls
            .as_ref()
            .is_some_and(|w| w.contains(&Wall::Broken))
    }

    pub fn has_city_walls(&self) -> bool {
        self.walls
            .as_ref()
            .is_some_and(|w| w.iter().any(|&x| x != Wall::None))
    }

    pub fn has_wall(&self, pos: Pos) -> bool {
        self.wall(pos) == Wall::Standing
    }

    pub fn is_fully_walled(&self) -> bool {
        self.walls.as_ref().is_some_and(|w| {
            self.city_squares()
                .filter(|&p| self.is_wall_site(p))
                .all(|p| w[self.city_index(p)] == Wall::Standing)
        })
    }

    /// Puts up every section that does not stand, and gives their squares.
    pub fn raise_walls(&mut self) -> Vec<Pos> {
        let raised: Vec<Pos> = self
            .city_squares()
            .filter(|&p| self.is_wall_site(p) && !self.has_wall(p))
            .collect();
        let sites: Vec<usize> = raised.iter().map(|&p| self.city_index(p)).collect();
        let Some(walls) = self.walls.as_mut() else {
            return Vec::new();
        };
        for i in sites {
            walls[i] = Wall::Standing;
        }
        raised
    }

    /// Whether the unit may stand here, by the rules that let it walk here: from inside the city or from outside.
    pub fn may_stand(&self, pos: Pos, mover: Mover, inside: bool) -> bool {
        self.enter_cost_as(pos, mover).is_some() && !self.shut_by_walls(pos, mover, inside)
    }

    pub fn break_wall(&mut self, pos: Pos) {
        if self.has_wall(pos) {
            let i = self.city_index(pos);
            if let Some(w) = self.walls.as_mut() {
                w[i] = Wall::Broken;
            }
        }
    }

    pub fn standing_walls(&self) -> Vec<Pos> {
        let mut out = Vec::new();
        for p in self.city_squares() {
            if self.has_wall(p) {
                out.push(p);
            }
        }
        out
    }

    pub fn from_layout(layout: Layout) -> Self {
        let mut map = Self::open(layout.movement);
        for y in 0..GRID_H {
            for x in 0..GRID_W {
                let (cgx, cgy) = cg_of((x, y));
                let cost = layout.cost_at(cgx, cgy);
                let i = Self::index((x, y));
                map.costs[i] = cost;
                map.sail[i] = layout.sail_at(cgx, cgy);
                map.ship_deck[i] = layout.look.roads[layout::cell(cgx, cgy)] == layout::SHIP_DECK;
                map.cells[i] = match cost {
                    _ if layout.is_void(cgx, cgy) => Cell::Void,
                    None => Cell::Blocked,
                    Some(c) if c > layout.movement.open => Cell::Rough,
                    _ => Cell::Open,
                };
            }
        }
        map.hard = Self::hard_squares(&layout.look, &layout.movement);
        for (cell, laid) in layout.laid {
            let i = Self::index(pos_of_cg(cell));
            if map.laid.is_empty() {
                map.laid = vec![None; map.cells.len()];
            }
            map.laid[i] = Some(laid);
            if laid.is_steep() {
                (map.cells[i], map.costs[i], map.sail[i]) = (Cell::Blocked, None, None);
            }
        }
        map.look = Some(Box::new(layout.look));
        map
    }

    pub fn generate(
        terrain: Option<TerrainClass>,
        movement: MovementRules,
        rng: &mut impl RngExt,
    ) -> Self {
        let spec = Spec::open(set_of(terrain), movement);
        Self::from_layout(layout::generate(&spec, rng))
    }

    pub fn look(&self) -> Option<&Look> {
        self.look.as_deref()
    }

    pub fn is_playable(&self, pos: Pos) -> bool {
        self.get(pos).is_some_and(|c| c != Cell::Void)
    }

    /// As the original does (`RuleSettings::original_battlefield`).
    pub fn shut_beyond_original(&mut self) {
        for y in 0..GRID_H {
            for x in 0..GRID_W {
                let (cgx, cgy) = cg_of((x, y));
                if !layout::in_band(cgx, cgy) {
                    self.set((x, y), Cell::Void);
                }
            }
        }
    }

    pub fn in_bounds(pos: Pos) -> bool {
        (0..GRID_W).contains(&pos.0) && (0..GRID_H).contains(&pos.1)
    }

    fn index(pos: Pos) -> usize {
        (pos.1 * GRID_W + pos.0) as usize
    }

    pub fn get(&self, pos: Pos) -> Option<Cell> {
        Self::in_bounds(pos).then(|| self.cells[Self::index(pos)])
    }

    pub fn set(&mut self, pos: Pos, cell: Cell) {
        if Self::in_bounds(pos) {
            let i = Self::index(pos);
            self.cells[i] = cell;
            self.costs[i] = match cell {
                Cell::Open => Some(self.movement.open),
                Cell::Rough => Some(self.movement.rough),
                Cell::Blocked | Cell::Void => None,
            };
            self.sail[i] = None;
        }
    }

    pub fn enter_cost(&self, pos: Pos, flying: bool) -> Option<HalfInt> {
        match (self.get(pos)?, flying) {
            (Cell::Void, _) => None,
            _ if self.is_steep(pos) => None,
            (_, true) => Some(self.movement.flying),
            _ if self.laid(pos).is_some() => self
                .laid(pos)
                .and_then(|l| self.laid_cost(l, Mover::walker())),
            (Cell::Blocked, false) => None,
            _ => self.costs[Self::index(pos)],
        }
    }

    pub fn enter_cost_as(&self, pos: Pos, mover: Mover) -> Option<HalfInt> {
        let cell = self.get(pos)?;
        if cell == Cell::Void {
            return None;
        }
        if self.is_steep(pos) {
            return mover.passes_rock.then_some(self.movement.open);
        }
        if mover.flying {
            return Some(self.movement.flying);
        }
        if let Some(laid) = self.laid(pos) {
            return self.laid_cost(laid, mover);
        }
        let i = Self::index(pos);
        let (walk, sail) = (self.costs[i], self.sail[i]);
        let walk = walk.map(|c| {
            self.hard(pos)
                .and_then(|h| self.hard_cost(h, mover))
                .unwrap_or(c)
        });
        if mover.swims {
            [walk, sail].into_iter().flatten().min()
        } else if mover.sails {
            sail
        } else {
            walk
        }
    }

    /// `Update_Move_Map_City_Area_Restrictions`.
    fn shut_by_walls(&self, pos: Pos, mover: Mover, inside: bool) -> bool {
        if self.is_tower_shut_to(pos, mover) {
            return true;
        }
        if self.fortress {
            if mover.flying || mover.through_walls {
                return false;
            }
            return if inside {
                !self.in_city_area(pos) && self.in_city_surround(pos)
            } else {
                self.in_city_area(pos)
            };
        }
        if !self.is_walled() {
            return false;
        }
        if (mover.flying || mover.through_walls)
            && self.wall_rules.as_ref().is_some_and(|r| r.passers_cross)
        {
            return false;
        }
        if !inside {
            let rules = self.wall_rules.as_ref();
            let allowed = if self.is_gate(pos) {
                rules.is_some_and(|r| r.gate_enterable)
            } else {
                rules.is_some_and(|r| r.section_enterable)
            };
            return !allowed && self.has_wall(pos);
        }
        if self.in_city_area(pos) {
            return false;
        }
        if !self.in_city_surround(pos) {
            return false;
        }
        // The section right before the square: the nearest of the city, a corner for one that lies diagonally.
        let (x0, y0, size) = self.city_bounds();
        let site = (
            pos.0.clamp(x0, x0 + size - 1),
            pos.1.clamp(y0, y0 + size - 1),
        );
        !self.is_gate(site) && self.has_wall(site)
    }

    fn steps_off_a_wall(&self, at: Pos, next: Pos, mover: Mover) -> bool {
        let passes = (mover.flying || mover.through_walls)
            && self.wall_rules.as_ref().is_some_and(|r| r.passers_cross);
        self.is_walled()
            && !passes
            && self.in_city_area(at)
            && !self.in_city_area(next)
            && self.has_wall(at)
            && !self.is_gate(at)
    }

    pub fn reachable_as(
        &self,
        from: Pos,
        points: HalfInt,
        mover: Mover,
        occupied: &dyn Fn(Pos) -> bool,
    ) -> Squares<(HalfInt, Pos)> {
        let inside = self.in_city_area(from);
        let mut best: Squares<(HalfInt, Pos)> = Squares::new();
        let mut queue = BinaryHeap::new();
        best.insert(from, (HalfInt::ZERO, from));
        queue.push(Reverse((HalfInt::ZERO, from)));
        while let Some(Reverse((cost, at))) = queue.pop() {
            if best.get(&at).is_some_and(|&(c, _)| c < cost) {
                continue;
            }
            for dy in -1..=1 {
                for dx in -1..=1 {
                    if dx == 0 && dy == 0 {
                        continue;
                    }
                    let next = (at.0 + dx, at.1 + dy);
                    let Some(mut step) = self.enter_cost_as(next, mover) else {
                        continue;
                    };
                    if self.is_mud(next) && !mover.flying && !mover.ignores_mud {
                        step = self.movement.mud;
                    } else if dx != 0 && dy != 0 {
                        // The original charges the diagonal extra only when plotting, not when marking reach (1.50 note
                        // 445); one search does both here.
                        step += self.movement.diagonal_extra;
                    }
                    if occupied(next)
                        || self.shut_by_walls(next, mover, inside)
                        || self.steps_off_a_wall(at, next, mover)
                    {
                        continue;
                    }
                    let total = cost + step;
                    if cost >= points || best.get(&next).is_some_and(|&(c, _)| c <= total) {
                        continue;
                    }
                    best.insert(next, (total, at));
                    queue.push(Reverse((total, next)));
                }
            }
            if self.is_ship_deck(at) && !mover.flying && !mover.sails {
                for dy in -1..=1 {
                    for dx in -1..=1 {
                        if dx == 0 && dy == 0 {
                            continue;
                        }
                        let (gap, far) = ((at.0 + dx, at.1 + dy), (at.0 + 2 * dx, at.1 + 2 * dy));
                        if self.enter_cost_as(gap, mover).is_some()
                            || !self.is_ship_deck(far)
                            || occupied(far)
                        {
                            continue;
                        }
                        let total = cost + self.movement.jump;
                        if cost >= points || best.get(&far).is_some_and(|&(c, _)| c <= total) {
                            continue;
                        }
                        best.insert(far, (total, at));
                        queue.push(Reverse((total, far)));
                    }
                }
            }
        }
        best
    }
}

pub fn set_of(terrain: Option<TerrainClass>) -> Set {
    match terrain {
        Some(TerrainClass::Forest | TerrainClass::NatureNode) => Set::Forest,
        Some(TerrainClass::Hills) => Set::Hills,
        Some(TerrainClass::Mountains | TerrainClass::ChaosNode) => Set::Mountains,
        Some(TerrainClass::Desert) => Set::Desert,
        Some(TerrainClass::Tundra) => Set::Tundra,
        Some(TerrainClass::Swamp | TerrainClass::Grassland | TerrainClass::SorceryNode) => {
            Set::Plains
        }
        Some(TerrainClass::Ocean) | None => Set::Water,
    }
}

pub fn city_deployment(
    rules: &f4x_def::rules::DeploymentRules,
    wall: &f4x_def::rules::CityWallRules,
    attacker: bool,
    count: usize,
    fortress: bool,
) -> Vec<Pos> {
    let block = if attacker {
        &rules.city_attacker
    } else {
        &rules.city_defender
    };
    let mut out: Vec<Pos> = block
        .squares()
        .into_iter()
        .filter(|&p| attacker || wall.tower_enterable || !is_corner_of(wall.ring, p))
        .filter(|&p| attacker || !fortress || p != STRUCTURE)
        .collect();
    out.truncate(count);
    out
}

pub fn deployment(
    rules: &f4x_def::rules::DeploymentRules,
    attacker: bool,
    count: usize,
) -> Vec<Pos> {
    let block = if attacker {
        &rules.attacker
    } else {
        &rules.defender
    };
    let mut out: Vec<Pos> = block
        .squares()
        .into_iter()
        .filter(|&p| attacker || p != STRUCTURE)
        .collect();
    out.truncate(count);
    out
}

pub fn deployment_order(units: &[BattleUnit], rules: &DeploymentRules) -> Vec<usize> {
    // A thrower or breather counts as a shooter, as in the original.
    let shoots = |u: &BattleUnit| (u.own_ranged > 0 && u.ammo > 0) || u.own_thrown > 0;
    let mut melee: Vec<usize> = (0..units.len()).filter(|&i| !shoots(&units[i])).collect();
    let mut ranged: Vec<usize> = (0..units.len()).filter(|&i| shoots(&units[i])).collect();
    if ranged.len() > rules.shooters_move_above {
        let to_move = ranged.len().saturating_sub(rules.front_units);
        for _ in 0..to_move {
            if melee.len() >= rules.front_units {
                break;
            }
            let best = (0..ranged.len())
                .max_by_key(|&k| (units[ranged[k]].own_melee, std::cmp::Reverse(k)))
                .unwrap_or(0);
            melee.push(ranged.remove(best));
        }
    }
    melee.extend(ranged);
    melee
}

pub const STRUCTURE: Pos = pos_of_cg(layout::STRUCTURE);

pub fn distance(a: Pos, b: Pos) -> u32 {
    a.0.abs_diff(b.0).max(a.1.abs_diff(b.1))
}
