//! The Surveyor's numbers (`Map_Square_Survey`).

use crate::city::FoundCityError;
use crate::map::terrain::TerrainClass;
use crate::map::Position;
use crate::player::PlayerId;
use crate::world::World;
use f4x_def::half_int::HalfInt;
use f4x_def::quarter_int::QuarterInt;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SiteSurvey {
    pub blocked: Option<FoundCityError>,
    pub max_size: u32,
    pub production_percent: i32,
    pub gold_percent: i32,
    pub unexplored: bool,
}

impl World {
    pub fn site_survey(&self, player: PlayerId, at: Position) -> SiteSurvey {
        let blocked = self.can_found_city(at).err();
        let mut survey = SiteSurvey {
            blocked,
            max_size: 0,
            production_percent: 0,
            gold_percent: 0,
            unexplored: false,
        };
        let Some(map) = self.map.as_ref() else {
            return survey;
        };
        let grid = map.plane(at.plane);
        let (mut food, mut wild_food) = (QuarterInt::ZERO, HalfInt::ZERO);
        for (p, shared) in self.economy().city_area(at) {
            if !self.is_explored(player, p) {
                survey.unexplored = true;
                continue;
            }
            let sq = self.economy().square_yield(
                grid,
                p.x as i32,
                p.y as i32,
                shared,
                crate::city::economy::SquareCtx::SITE,
            );
            food += sq.terrain_food;
            wild_food += sq.wild_food;
            survey.production_percent += sq.production;
        }
        survey.max_size =
            ((food + wild_food).floor().max(0) as u32).min(self.economy().max_city_size());
        let coast = (-1i32..=1).any(|dy| {
            (-1i32..=1).any(|dx| {
                (dx != 0 || dy != 0)
                    && grid
                        .get(at.x as i32 + dx, at.y as i32 + dy)
                        .and_then(|t| self.content.terrains.get(t))
                        .is_some_and(|d| d.class == TerrainClass::Ocean)
            })
        });
        survey.gold_percent = crate::city::economy::site_trade(
            &self.content.rules.config.city,
            grid.has_river(at.x as i32, at.y as i32),
            coast,
        );
        survey
    }
}
