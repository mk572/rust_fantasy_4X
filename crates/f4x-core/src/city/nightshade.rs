//! Nightshade shields a city from enemy spells.

use crate::city::economy::Population;
use crate::player::PlayerId;
use crate::rules::{SpellId, SpellTarget};
use crate::world::rng::GameRng;
use crate::world::World;

impl World {
    pub fn nightshade_count(&self, city: hecs::Entity) -> u32 {
        let (Some(at), Some(map)) = (
            self.ecs.get::<&crate::map::Position>(city).ok().map(|p| *p),
            self.map.as_ref(),
        ) else {
            return 0;
        };
        if self.ecs.get::<&Population>(city).map_or(0, |p| p.figures) == 0 {
            return 0;
        }
        let allowed = (self.content.rules.buildings.iter())
            .filter(|(_, d)| d.tags.contains(&crate::rules::BuildingTag::Nightshade))
            .any(|(b, _)| self.economy().has_building(city, b));
        let Some(plant) = self.content.features.id_numbered(16)
        /* nightshade */
        else {
            return 0;
        };
        if !allowed {
            return 0;
        }
        let grid = map.plane(at.plane);
        self.economy()
            .city_area(at)
            .iter()
            .filter(|(p, _)| grid.mineral(p.x as i32, p.y as i32) == Some(plant))
            .count() as u32
    }

    pub(crate) fn nightshade_fizzles(
        &mut self,
        player: PlayerId,
        spell: SpellId,
        city: hecs::Entity,
        rng: &mut GameRng,
    ) -> bool {
        let def = self.content.rules.spells.get(spell);
        if def.target != SpellTarget::EnemyCity || self.economy().city_owner(city) == Some(player) {
            return false;
        }
        let strength = self.nightshade_count(city)
            * self.content.rules.config.spell_effects.nightshade_strength;
        if strength == 0 {
            return false;
        }
        let difficulty = self.dispel_difficulty(spell, Some(player));
        rng.roll(100) as u64 <= u64::from(strength) * 100 / u64::from(strength + difficulty)
    }
}
