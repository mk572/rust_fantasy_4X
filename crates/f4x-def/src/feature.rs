//! Terrain feature definitions: what a feature is, where it may spawn and what it gives a city
//! that works its tile. Loading and validation from files is `load`.
//!
//! Tests: where a feature may stand, through the console (`f4x-console`, `src/tests/cheat.rs`);
//! `load` loads and validates the definitions.

use crate::half_int::HalfInt;
use serde::{Deserialize, Serialize};

use crate::map::{FeatureId, Plane, TerrainClass};

/// What a feature is; drives placement, and which features block city founding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum FeatureKind {
    /// Resource deposit or special on rough/forest terrain; a city may sit on it.
    Mineral,
    /// Lair, temple, ruins and similar guarded sites.
    Encounter,
    /// Plane-spanning tower; same coordinates on every plane.
    Tower,
    /// Magic node.
    Node,
}

/// "On these terrain classes, on these planes, spawn with this relative weight."
/// Weights are relative among all rules matching one (terrain class, plane).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpawnRule {
    pub terrain: Vec<TerrainClass>,
    pub planes: Vec<Plane>,
    pub weight: u32,
    /// The levels of the mineral setting the rule holds for (`rules.mineral_amount_percent`);
    /// none listed: every level.
    #[serde(default)]
    pub levels: Vec<u8>,
}

/// What a feature adds to a city that works its tile. Gold, mana and cost reduction are
/// doubled for races that mine well and increased by half with a miners' guild; every
/// value is halved when two cities share the tile.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[serde(deny_unknown_fields)]
pub struct CityBonus {
    pub gold: HalfInt,
    pub mana: HalfInt,
    /// Food (wild game); not affected by mining.
    pub food: HalfInt,
    /// Percent off the cost of military units built in the city (stacks up to a limit).
    pub unit_cost_percent: i32,
    /// Added to the chance an outpost grows each turn.
    pub outpost_growth: i32,
    /// The ability (its number) a unit trained in the city gets, where the city can use the ore
    /// for its recruits (a guild that arms them, the square not corrupted).
    pub recruit_ability: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureDef {
    pub id: String,
    /// The feature's number, the id the game passes around (ours: counted from 1 in the
    /// alphabetical order of the ids).
    pub num: u16,
    pub kind: FeatureKind,
    /// The realm of a magic node.
    #[serde(default)]
    pub realm: Option<crate::rules::Realm>,
    /// A temple or ruin: the guards of the site draw on life and death.
    #[serde(default)]
    pub holy: bool,
    /// The realm of the book a cleared site gives (a random one where there is none).
    #[serde(default)]
    pub reward: Option<crate::rules::Realm>,
    /// The mineral Transmute makes of this one (its number).
    #[serde(default)]
    pub transmute: Option<u16>,
    /// What the mineral counts for in the area of a start (`WizardRules::start_ore_max`).
    #[serde(default)]
    pub start_value: u32,
    #[serde(default)]
    pub city: CityBonus,
    /// Empty for towers, which are placed by dedicated rules.
    #[serde(default)]
    pub spawn: Vec<SpawnRule>,
}

impl FeatureDef {
    /// Whether the feature may stand on terrain of `class` on `plane`: never on the sea; a tower on
    /// any land; the others where their spawn rules say, and a node also on the terrain a node of
    /// its realm has under it.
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

/// The loaded feature table: a registry like the rules' tables, so a mod can switch a feature off
/// (`disable`); a [`FeatureId`] is a definition's number.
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

    /// Features of `kind` that can spawn on `terrain` on `plane` at mineral level `level`, with
    /// summed weights.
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
