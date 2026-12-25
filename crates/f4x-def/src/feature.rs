//! Terrain feature definitions.

use crate::half_int::HalfInt;
use serde::{Deserialize, Serialize};

use crate::map::{FeatureId, Plane, TerrainClass};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FeatureKind {
    Mineral,
    Encounter,
    Tower,
    Node,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpawnRule {
    pub terrain: Vec<TerrainClass>,
    pub planes: Vec<Plane>,
    pub weight: u32,
    #[serde(default)]
    pub levels: Vec<u8>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[serde(deny_unknown_fields)]
pub struct CityBonus {
    pub gold: HalfInt,
    pub mana: HalfInt,
    pub food: HalfInt,
    pub unit_cost_percent: i32,
    pub outpost_growth: i32,
    pub recruit_ability: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureDef {
    pub id: String,
    pub num: u16,
    pub kind: FeatureKind,
    #[serde(default)]
    pub realm: Option<crate::rules::Realm>,
    #[serde(default)]
    pub holy: bool,
    #[serde(default)]
    pub reward: Option<crate::rules::Realm>,
    #[serde(default)]
    pub transmute: Option<u16>,
    #[serde(default)]
    pub start_value: u32,
    /// The quality of the weapons made of it, for a city with a building of the tag `Weapons`.
    #[serde(default)]
    pub weapons: u8,
    #[serde(default)]
    pub city: CityBonus,
    #[serde(default)]
    pub spawn: Vec<SpawnRule>,
}

impl FeatureDef {
    pub fn stands_on(&self, class: TerrainClass, plane: Plane) -> bool {
        if class == TerrainClass::Ocean {
            return false;
        }
        match self.kind {
            FeatureKind::Tower => true,
            FeatureKind::Node
                if self.realm.and_then(TerrainClass::of_node_realm) == Some(class) =>
            {
                true
            }
            FeatureKind::Node | FeatureKind::Mineral | FeatureKind::Encounter => self
                .spawn
                .iter()
                .any(|r| r.weight > 0 && r.terrain.contains(&class) && r.planes.contains(&plane)),
        }
    }
}

pub type Features = crate::rules::registry::Registry<FeatureDef>;

impl crate::rules::registry::Def for FeatureDef {
    fn id(&self) -> &str {
        &self.id
    }

    fn num(&self) -> u16 {
        self.num
    }
}

impl Features {
    pub fn first_of_kind(&self, kind: FeatureKind) -> Option<FeatureId> {
        self.defs()
            .iter()
            .find(|d| d.kind == kind)
            .map(|d| FeatureId::new(d.num))
    }

    pub fn weighted(
        &self,
        kind: FeatureKind,
        terrain: TerrainClass,
        plane: Plane,
        level: u8,
    ) -> Vec<(FeatureId, u32)> {
        self.defs()
            .iter()
            .filter(|d| d.kind == kind)
            .filter_map(|d| {
                let w: u32 = d
                    .spawn
                    .iter()
                    .filter(|r| {
                        r.terrain.contains(&terrain)
                            && r.planes.contains(&plane)
                            && (r.levels.is_empty() || r.levels.contains(&level))
                    })
                    .map(|r| r.weight)
                    .sum();
                (w > 0).then_some((FeatureId::new(d.num), w))
            })
            .collect()
    }
}
