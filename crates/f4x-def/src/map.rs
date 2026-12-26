//! The map's vocabulary and the terrain table.

use crate::half_int::HalfInt;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, strum::EnumIter)]
pub enum Plane {
    Arcanus,
    Myrror,
}

impl Plane {
    pub fn all() -> impl Iterator<Item = Plane> {
        <Plane as strum::IntoEnumIterator>::iter()
    }

    pub fn index(self) -> usize {
        self as usize
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TerrainId(pub u16);

pub type FeatureId = crate::rules::Id<crate::feature::FeatureDef>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum TerrainClass {
    Ocean,
    #[default]
    Grassland,
    Forest,
    Hills,
    Mountains,
    Swamp,
    Desert,
    Tundra,
    SorceryNode,
    NatureNode,
    ChaosNode,
}

impl TerrainClass {
    pub fn of_node_realm(realm: crate::rules::Realm) -> Option<Self> {
        match realm {
            crate::rules::Realm::Sorcery => Some(Self::SorceryNode),
            crate::rules::Realm::Nature => Some(Self::NatureNode),
            crate::rules::Realm::Chaos => Some(Self::ChaosNode),
            _ => None,
        }
    }

    pub fn is_forest(self) -> bool {
        matches!(self, Self::Forest | Self::NatureNode)
    }

    pub fn is_mountain(self) -> bool {
        matches!(self, Self::Mountains | Self::ChaosNode)
    }

    pub fn is_node(self) -> bool {
        matches!(self, Self::SorceryNode | Self::NatureNode | Self::ChaosNode)
    }
}

pub const REQUIRED_CLASSES: &[TerrainClass] = &[
    TerrainClass::Ocean,
    TerrainClass::Grassland,
    TerrainClass::Forest,
    TerrainClass::Hills,
    TerrainClass::Mountains,
    TerrainClass::Swamp,
    TerrainClass::Desert,
    TerrainClass::Tundra,
    TerrainClass::SorceryNode,
    TerrainClass::NatureNode,
    TerrainClass::ChaosNode,
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TerrainDef {
    pub id: String,
    pub num: u16,
    pub class: TerrainClass,
    pub walkable: bool,
    pub can_found_city: bool,
    pub move_cost: u8,
    pub food: HalfInt,
    #[serde(default)]
    pub production_percent: i32,
    #[serde(default)]
    pub trade_percent: i32,
    pub planes: Vec<Plane>,
}

pub type Terrains = crate::table::Table<TerrainDef, TerrainId>;

impl crate::table::Numbered for TerrainDef {
    fn number(&self) -> u16 {
        self.num
    }
}

impl crate::table::TableId for TerrainId {
    fn from_number(num: u16) -> Self {
        Self(num)
    }
    fn number(self) -> u16 {
        self.0
    }
}

impl Terrains {
    pub fn first_of_class(&self, class: TerrainClass, plane: Plane) -> Option<TerrainId> {
        self.first_where(|d| d.class == class && d.planes.contains(&plane))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Position {
    pub plane: Plane,
    pub x: u32,
    pub y: u32,
}

impl Position {
    pub fn on_other_plane(self) -> Self {
        Self {
            plane: match self.plane {
                Plane::Arcanus => Plane::Myrror,
                Plane::Myrror => Plane::Arcanus,
            },
            ..self
        }
    }
}
