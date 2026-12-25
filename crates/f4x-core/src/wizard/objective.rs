//! Personality and objective (`Init_Magic_Personalities_Objectives`, `INITGAME.c`).

use crate::player::PlayerId;
use crate::rules::UnitId;
use crate::wizard::entity::Wizard;
use crate::world::World;

pub use f4x_def::rules::temperament::{Objective, Personality};

impl Wizard<'_> {
    pub fn personality(&self) -> Personality {
        self.component::<Personality>()
            .map_or_else(Default::default, |p| *p)
    }

    pub fn objective(&self) -> Option<Objective> {
        self.component::<Objective>().map(|o| *o)
    }
}

impl World {
    pub fn wizard_heroes(&self, wizard: PlayerId) -> Vec<UnitId> {
        let units = self.units();
        units
            .player_units(wizard)
            .into_iter()
            .filter_map(|u| units.unit_def(u))
            .filter(|d| d.kind == crate::rules::UnitKind::Hero)
            .map(|d| UnitId::new(d.num))
            .collect()
    }
}
