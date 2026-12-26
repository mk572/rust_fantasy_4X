//! Overland spells with no home of their own.

use crate::map::{Plane, Position};

use crate::spell::target_error::TargetError;
use crate::unit::Hurt;
use crate::world::{Event, World};

pub use f4x_def::rules::hook_name::{RECALL, RECALL_ANYONE, RECALL_HERO, RECALL_REFRESHED};
pub const SPELL_OF_MASTERY: &str = "spell_of_mastery";
pub const SPELL_OF_RETURN: &str = "spell_of_return";
pub const PLANE_SHIFT: &str = "plane_shift";
pub const MOVE_BUILDING: &str = "move_building";
pub const MOVE_FORTRESS: &str = "fortress";
pub const MOVE_CIRCLE: &str = "summoning_circle";

impl World {
    pub fn transmute_result(&self, at: Position) -> Result<crate::map::FeatureId, TargetError> {
        let map = self.map.as_ref().ok_or(TargetError::OffMap)?;
        (|| {
            let here = map.plane(at.plane).mineral(at.x as i32, at.y as i32)?;
            let to = self.content.features.try_get(here)?.transmute?;
            self.content.features.id_numbered(to)
        })()
        .ok_or(TargetError::NothingToTransmute)
    }

    pub(crate) fn city_ore_weapons(
        &self,
        city: hecs::Entity,
        owner: crate::player::PlayerId,
    ) -> u8 {
        self.economy()
            .city_ore_weapons(city, owner, self.settings.rules.adamant_alchemy)
    }

    pub fn check_floating_island(
        &self,
        owner: crate::player::PlayerId,
        at: Position,
    ) -> Result<(), TargetError> {
        match self.economy().terrain_class_at(at) {
            None => return Err(TargetError::OffMap),
            Some(crate::map::terrain::TerrainClass::Ocean) => {}
            Some(_) => return Err(TargetError::NotWater),
        }
        if self.economy().hostile_at(at, owner).is_some() {
            return Err(TargetError::EnemyOnSquare);
        }
        Ok(())
    }

    pub(crate) fn floating_island(&mut self, owner: crate::player::PlayerId, at: Position) {
        if self.check_floating_island(owner, at).is_err() {
            return;
        }
        let island = self.content.rules.config.spell_effects.floating_island;
        if let Some(id) = self.content.rules.units.try_get(island).map(|_| island) {
            let unit = self.spawn_unit(owner, at, id);
            self.give_summoned_gifts(unit, owner);
        }
    }

    pub(crate) fn transmute(&mut self, at: Position) -> Vec<Event> {
        let Ok(to) = self.transmute_result(at) else {
            return Vec::new();
        };
        if let Some(map) = self.map.as_mut() {
            map.plane_mut(at.plane).set_mineral(at.x, at.y, Some(to));
        }
        vec![Event::TerrainChanged { pos: at }]
    }

    pub(crate) fn earth_lore(&mut self, caster: crate::player::PlayerId, at: Position) {
        let effects = &self.content.rules.config.spell_effects;
        let (width, height) = (effects.earth_lore_width, effects.earth_lore_height);
        self.fog.explore_block(caster, at, width, height);
        if effects.changes.earth_lore_shows_guards {
            self.show_guards_in_block(caster, at, width, height);
        }
    }

    fn show_guards_in_block(
        &mut self,
        caster: crate::player::PlayerId,
        at: Position,
        width: u32,
        height: u32,
    ) {
        let Some(map) = self.map.as_ref() else {
            return;
        };
        let grid = map.plane(at.plane);
        let (w, h) = (grid.width() as i32, grid.height() as i32);
        let squares: std::collections::HashSet<(i32, i32)> =
            crate::map::fog::block_offsets(width, height)
                .map(|(dx, dy)| ((at.x as i32 + dx).rem_euclid(w), at.y as i32 + dy))
                .filter(|&(_, y)| (0..h).contains(&y))
                .collect();
        let sites: Vec<hecs::Entity> = self
            .ecs
            .query::<(hecs::Entity, (&crate::feature::lair::Lair, &Position))>()
            .iter()
            .filter(|(_, (lair, p))| {
                lair.intact && p.plane == at.plane && squares.contains(&(p.x as i32, p.y as i32))
            })
            .map(|(e, _)| e)
            .collect();
        for site in sites {
            if let Ok(mut lair) = self.ecs.get::<&mut crate::feature::lair::Lair>(site) {
                if !lair.fought_by.contains(&caster) {
                    lair.fought_by.push(caster);
                }
            }
        }
    }

    pub(crate) fn natures_cures(&mut self, unit: hecs::Entity) {
        let Some(at) = self.units().unit_position(unit) else {
            return;
        };
        let healable: Vec<_> = self
            .units()
            .units_at(at)
            .into_iter()
            .filter(|&u| !self.units().unit_is_death(u))
            .collect();
        for u in healable {
            self.put(u, Hurt(0));
        }
    }

    pub fn recall_destination(
        &self,
        player: crate::player::PlayerId,
        at: Option<Position>,
    ) -> Result<Position, TargetError> {
        let circles = self.summon_circles(player);
        match (at, circles.as_slice()) {
            (_, []) => Err(TargetError::NoCircle),
            (Some(at), circles) if circles.contains(&at) => Ok(at),
            (Some(_), _) => Err(TargetError::WrongCircle),
            (None, [only]) => Ok(*only),
            (None, _) => Err(TargetError::NeedsCircle),
        }
    }

    pub(crate) fn word_of_recall(
        &mut self,
        caster: crate::player::PlayerId,
        unit: hecs::Entity,
        at: Option<Position>,
    ) -> Result<(), TargetError> {
        let to = self.recall_destination(caster, at)?;
        self.put(unit, to);
        self.explore(caster, to, crate::map::fog::sight_for(1));
        Ok(())
    }

    /// The unit has all its moves of a turn again.
    pub(crate) fn refresh_moves(&mut self, unit: hecs::Entity) {
        let moves = self.units().unit_max_moves(unit);
        self.put(unit, crate::unit::MovesLeft(moves));
    }

    pub fn plane_shift_destination(&self, unit: hecs::Entity) -> Result<Position, TargetError> {
        if self.units().planar_seal_active() {
            return Err(TargetError::PlanarSeal);
        }
        let from = self
            .units()
            .unit_position(unit)
            .ok_or(TargetError::WrongTarget)?;
        let owner = self
            .units()
            .unit_owner(unit)
            .ok_or(TargetError::WrongTarget)?;
        let to = Position {
            plane: match from.plane {
                Plane::Arcanus => Plane::Myrror,
                Plane::Myrror => Plane::Arcanus,
            },
            ..from
        };
        let stack = self.units().units_at(from);
        if self.economy().hostile_at(to, owner).is_some() {
            return Err(TargetError::EnemyOnOtherPlane);
        }
        if self.units().units_at(to).len() + stack.len() > self.tile_limit(to) {
            return Err(TargetError::OtherPlaneFull);
        }
        let traits = self.economy().stack_traits(&stack);
        stack
            .iter()
            .all(|&u| self.economy().step_cost(u, to, to, traits).is_ok())
            .then_some(to)
            .ok_or(TargetError::CannotStandThere)
    }

    pub(crate) fn plane_shift(
        &mut self,
        caster: crate::player::PlayerId,
        unit: hecs::Entity,
    ) -> Option<crate::world::Event> {
        let from = self.units().unit_position(unit)?;
        let to = self.plane_shift_destination(unit).ok()?;
        let units = self.units().units_at(from);
        for &u in &units {
            self.put(u, to);
        }
        self.explore(caster, to, crate::map::fog::sight_for(1));
        Some(crate::world::Event::PlaneShifted {
            player: caster,
            from,
            to,
            units,
        })
    }
}
