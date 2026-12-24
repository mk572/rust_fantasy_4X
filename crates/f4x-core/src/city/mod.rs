//! Cities and founding rules.

pub mod autobuild;
mod blessings;
pub mod conquest;
pub mod economy;
pub mod gate;
pub(crate) mod growth;
pub mod index;
pub mod neutral;
pub mod nightshade;
pub mod production;

use crate::feature::def::FeatureKind;
use crate::map::terrain::TerrainClass;
use crate::map::{Plane, Position};
use crate::player::PlayerId;

pub const NAME_LEN: usize = 12;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct City {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CityInfo {
    pub name: String,
    pub owner: PlayerId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FoundCityError {
    NoMap,
    OutOfBounds,
    BadTerrain,
    Polar,
    BlockedByFeature,
    CityAlreadyHere,
    TooCloseToCity,
    TimeStopped,
}

impl FoundCityError {
    pub fn key(self) -> &'static str {
        match self {
            Self::NoMap => "refuse_map.found_city_error_no_map",
            Self::OutOfBounds => "refuse_map.found_city_error_out_of_bounds",
            Self::BadTerrain => "refuse_map.found_city_error_bad_terrain",
            Self::Polar => "refuse_map.found_city_error_polar",
            Self::BlockedByFeature => "refuse_map.found_city_error_blocked_by_feature",
            Self::CityAlreadyHere => "refuse_map.found_city_error_city_already_here",
            Self::TooCloseToCity => "refuse_map.found_city_error_too_close_to_city",
            Self::TimeStopped => "refuse_map.found_city_error_time_stopped",
        }
    }
}

pub fn check_site(
    economy: &economy::Economy,
    pos: Position,
    existing: impl FnOnce() -> Vec<Position>,
) -> Result<(), FoundCityError> {
    check_site_ground(economy, pos)?;
    check_site_spacing(economy, pos, existing())
}

fn check_site_ground(economy: &economy::Economy, pos: Position) -> Result<(), FoundCityError> {
    let content = economy.content;
    let map = economy.map.ok_or(FoundCityError::NoMap)?;
    let grid = map.plane(pos.plane);
    if pos.x >= grid.width() || pos.y >= grid.height() {
        return Err(FoundCityError::OutOfBounds);
    }
    let polar = content.rules.config.city.polar_rows;
    let row = pos.y;
    if row < polar || row + polar >= grid.height() {
        return Err(FoundCityError::Polar);
    }
    let terrain = grid
        .get(pos.x as i32, pos.y as i32)
        .and_then(|t| content.terrains.get(t))
        .ok_or(FoundCityError::BadTerrain)?;
    if terrain.class == TerrainClass::Ocean || !terrain.can_found_city {
        return Err(FoundCityError::BadTerrain);
    }
    // `Map_Square_Survey`; a cleared lair no longer blocks (B17).
    let kind_at = |plane: Plane| economy.feature_kind_at(Position { plane, ..pos });
    let tower_here = [Plane::Arcanus, Plane::Myrror]
        .into_iter()
        .any(|pl| kind_at(pl) == Some(FeatureKind::Tower));
    let blocked = tower_here
        || kind_at(pos.plane) == Some(FeatureKind::Node)
        || economy.lair_at(pos).is_some();
    if blocked {
        return Err(FoundCityError::BlockedByFeature);
    }
    Ok(())
}

fn check_site_spacing(
    economy: &economy::Economy,
    pos: Position,
    existing: Vec<Position>,
) -> Result<(), FoundCityError> {
    let grid = economy.map.ok_or(FoundCityError::NoMap)?.plane(pos.plane);
    for other in existing.into_iter().filter(|o| o.plane == pos.plane) {
        match grid.chebyshev((other.x, other.y), (pos.x, pos.y)) {
            0 => return Err(FoundCityError::CityAlreadyHere),
            d if d < economy.min_city_distance => return Err(FoundCityError::TooCloseToCity),
            _ => {}
        }
    }
    Ok(())
}
