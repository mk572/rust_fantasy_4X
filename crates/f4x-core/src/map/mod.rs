//! Two-plane tile map, wrapping east and west.

pub mod corruption;
pub mod fog;
pub mod ground;
pub mod layer;
pub mod road;
pub mod start_road;
pub mod survey;
pub mod terrain;
pub mod vision;

use crate::feature::entity::FeatureIndex;
use crate::map::layer::{Layer, Size};

pub use f4x_def::map::Position;

pub use f4x_def::map::{FeatureId, Plane, TerrainId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grid {
    size: Size,
    tiles: Layer<TerrainId>,
    minerals: Layer<Option<FeatureId>>,
    roads: Layer<bool>,
    rivers: Layer<bool>,
    enchanted_roads: Layer<bool>,
    corrupted: Layer<bool>,
    lakes: Layer<bool>,
    road_nets: RoadNets,
}

#[derive(Default)]
struct RoadNets(std::sync::OnceLock<Layer<u32>>);

impl Clone for RoadNets {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for RoadNets {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for RoadNets {}

impl std::fmt::Debug for RoadNets {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RoadNets")
    }
}

impl Grid {
    pub fn new(width: u32, height: u32, fill: TerrainId) -> Self {
        assert!(width > 0 && height > 0, "grid must be non-empty");
        let size = Size::new(width, height);
        Self::over(Layer::new(size, fill), Layer::new(size, None))
    }

    fn over(tiles: Layer<TerrainId>, minerals: Layer<Option<FeatureId>>) -> Self {
        let size = tiles.size();
        Self {
            size,
            tiles,
            minerals,
            roads: Layer::new(size, false),
            rivers: Layer::new(size, false),
            enchanted_roads: Layer::new(size, false),
            lakes: Layer::new(size, false),
            corrupted: Layer::new(size, false),
            road_nets: RoadNets::default(),
        }
    }

    pub fn size(&self) -> Size {
        self.size
    }

    pub fn width(&self) -> u32 {
        self.size.width
    }

    pub fn height(&self) -> u32 {
        self.size.height
    }

    pub fn wrap_x(&self, x: i32) -> u32 {
        x.rem_euclid(self.size.width as i32) as u32
    }

    pub fn get(&self, x: i32, y: i32) -> Option<TerrainId> {
        self.tiles.wrapped(x, y).copied()
    }

    pub fn set(&mut self, x: u32, y: u32, terrain: TerrainId) {
        self.tiles[(x, y)] = terrain;
    }

    pub fn mineral(&self, x: i32, y: i32) -> Option<FeatureId> {
        self.minerals.wrapped(x, y).copied().flatten()
    }

    pub fn set_mineral(&mut self, x: u32, y: u32, mineral: Option<FeatureId>) {
        self.minerals[(x, y)] = mineral;
    }

    pub fn from_parts(
        width: u32,
        height: u32,
        tiles: Vec<TerrainId>,
        minerals: Vec<Option<FeatureId>>,
        roads: Vec<bool>,
    ) -> Option<Self> {
        if width == 0 || height == 0 {
            return None;
        }
        let size = Size::new(width, height);
        let mut grid = Self::over(
            Layer::from_rows(size, tiles)?,
            Layer::from_rows(size, minerals)?,
        );
        grid.roads = Layer::from_rows(size, roads)?;
        Some(grid)
    }

    pub fn with_rivers(mut self, rivers: Vec<bool>) -> Self {
        if let Some(rivers) = Layer::from_rows(self.size, rivers) {
            self.rivers = rivers;
        }
        self
    }

    pub fn tiles(&self) -> &Layer<TerrainId> {
        &self.tiles
    }

    pub fn minerals(&self) -> &Layer<Option<FeatureId>> {
        &self.minerals
    }

    pub fn roads(&self) -> &Layer<bool> {
        &self.roads
    }

    pub fn has_road(&self, x: i32, y: i32) -> bool {
        self.roads.wrapped(x, y).copied().unwrap_or(false)
    }

    pub fn set_road(&mut self, x: u32, y: u32, road: bool) {
        self.roads[(x, y)] = road;
        self.road_nets = RoadNets::default();
    }

    pub fn road_net(&self, x: i32, y: i32) -> Option<u32> {
        let nets = self.road_nets.0.get_or_init(|| self.find_road_nets());
        nets.wrapped(x, y).copied().filter(|&n| n != 0)
    }

    fn find_road_nets(&self) -> Layer<u32> {
        let mut nets = Layer::new(self.size, 0u32);
        let mut next = 0;
        let mut queue = Vec::new();
        for start in self.size.all() {
            if nets[start] != 0 || !self.roads[start] {
                continue;
            }
            next += 1;
            nets[start] = next;
            queue.push(start);
            while let Some((x, y)) = queue.pop() {
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let beside = self.size.wrap(x as i32 + dx, y as i32 + dy);
                        let Some(beside) = beside.filter(|_| (dx, dy) != (0, 0)) else {
                            continue;
                        };
                        if nets[beside] == 0 && self.roads[beside] {
                            nets[beside] = next;
                            queue.push(beside);
                        }
                    }
                }
            }
        }
        nets
    }

    pub fn with_corruption(mut self, corrupted: Vec<bool>) -> Self {
        if let Some(corrupted) = Layer::from_rows(self.size, corrupted) {
            self.corrupted = corrupted;
        }
        self
    }

    pub fn corrupted(&self) -> &Layer<bool> {
        &self.corrupted
    }

    pub fn is_corrupted(&self, x: i32, y: i32) -> bool {
        self.corrupted.wrapped(x, y).copied().unwrap_or(false)
    }

    pub fn set_corrupted(&mut self, x: u32, y: u32, on: bool) {
        self.corrupted[(x, y)] = on;
    }

    pub fn with_lakes(mut self, lakes: Vec<bool>) -> Self {
        if let Some(lakes) = Layer::from_rows(self.size, lakes) {
            self.lakes = lakes;
        }
        self
    }

    pub fn lakes(&self) -> &Layer<bool> {
        &self.lakes
    }

    pub fn is_lake(&self, x: i32, y: i32) -> bool {
        self.lakes.wrapped(x, y).copied().unwrap_or(false)
    }

    pub fn set_lake(&mut self, x: u32, y: u32, lake: bool) {
        self.lakes[(x, y)] = lake;
    }

    pub fn with_enchanted_roads(mut self, enchanted: Vec<bool>) -> Self {
        if let Some(enchanted) = Layer::from_rows(self.size, enchanted) {
            self.enchanted_roads = enchanted;
        }
        self
    }

    pub fn enchanted_roads(&self) -> &Layer<bool> {
        &self.enchanted_roads
    }

    pub fn has_enchanted_road(&self, x: i32, y: i32) -> bool {
        let enchanted = self.enchanted_roads.wrapped(x, y).copied();
        enchanted.unwrap_or(false) && self.has_road(x, y)
    }

    pub fn set_enchanted_road(&mut self, x: u32, y: u32, on: bool) {
        self.enchanted_roads[(x, y)] = on;
    }

    pub fn rivers(&self) -> &Layer<bool> {
        &self.rivers
    }

    pub fn has_river(&self, x: i32, y: i32) -> bool {
        self.rivers.wrapped(x, y).copied().unwrap_or(false)
    }

    pub fn set_river(&mut self, x: u32, y: u32, river: bool) {
        self.rivers[(x, y)] = river;
    }

    pub fn distance_sq(&self, a: (u32, u32), b: (u32, u32)) -> u32 {
        let dx = a.0.abs_diff(b.0);
        let dx = dx.min(self.size.width - dx);
        let dy = a.1.abs_diff(b.1);
        dx * dx + dy * dy
    }

    pub fn chebyshev(&self, a: (u32, u32), b: (u32, u32)) -> u32 {
        let dx = a.0.abs_diff(b.0);
        dx.min(self.size.width - dx).max(a.1.abs_diff(b.1))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Map {
    planes: [Grid; 2],
    features: FeatureIndex,
}

impl Map {
    pub fn new(arcanus: Grid, myrror: Grid) -> Self {
        assert!(
            arcanus.size() == myrror.size(),
            "both planes must have the same size"
        );
        Self {
            planes: [arcanus, myrror],
            features: FeatureIndex::default(),
        }
    }

    pub fn feature_entity(&self, at: Position) -> Option<hecs::Entity> {
        self.features.get(at)
    }

    pub(crate) fn index_feature(&mut self, entity: hecs::Entity, at: Position, both_planes: bool) {
        self.features.insert(at, entity);
        if both_planes {
            self.features.insert(at.on_other_plane(), entity);
        }
    }

    pub(crate) fn unindex_feature(&mut self, at: Position, both_planes: bool) {
        self.features.remove(at);
        if both_planes {
            self.features.remove(at.on_other_plane());
        }
    }

    pub fn plane(&self, plane: Plane) -> &Grid {
        &self.planes[plane.index()]
    }

    pub fn plane_mut(&mut self, plane: Plane) -> &mut Grid {
        &mut self.planes[plane.index()]
    }

    pub fn width(&self) -> u32 {
        self.planes[0].width()
    }

    pub fn height(&self) -> u32 {
        self.planes[0].height()
    }
}
