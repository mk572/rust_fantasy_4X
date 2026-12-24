//! The forecast of a fight, from the game's side.

use crate::world::World;

pub use f4x_def::rules::forecast::Forecast;

impl World {
    pub fn side_worth(&self, units: &[hecs::Entity]) -> f32 {
        let rules = &self.content().rules;
        let mut worths: Vec<f32> = units
            .iter()
            .filter_map(|&u| {
                let def = self.units().unit_def(u)?;
                rules.combat_rating(def, self.units().unit_level(u))
            })
            .collect();
        worths.sort_by(|a, b| b.total_cmp(a));
        worths.iter().take(self.max_battle_side()).sum()
    }

    pub fn combat_forecast(
        &self,
        own: &[hecs::Entity],
        enemy: &[hecs::Entity],
    ) -> Option<Forecast> {
        Forecast::of_worths(
            self.side_worth(own),
            self.side_worth(enemy),
            self.content().rules.config.forecast.bands_pct,
        )
    }
}
