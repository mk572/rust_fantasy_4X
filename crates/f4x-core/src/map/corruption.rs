//! Corrupted land.

use crate::map::terrain::TerrainClass;
use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::unit_flag::UnitFlag;
use crate::spell::target_error::TargetError;
use crate::world::rng::GameRng;
use crate::world::{Event, World};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PurifyWork {
    pub at: Position,
    pub left: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PurifyError {
    NoUnits,
    CannotPurify,
    NotCorrupted,
}

impl PurifyError {
    pub fn key(self) -> &'static str {
        match self {
            Self::NoUnits => "refuse_map.purify_error_no_units",
            Self::CannotPurify => "refuse_map.purify_error_cannot_purify",
            Self::NotCorrupted => "refuse_map.purify_error_not_corrupted",
        }
    }
}

impl World {
    pub fn is_corrupted(&self, at: Position) -> bool {
        self.map
            .as_ref()
            .is_some_and(|m| m.plane(at.plane).is_corrupted(at.x as i32, at.y as i32))
    }

    pub fn check_corrupt(&self, at: Position) -> Result<(), TargetError> {
        match self.economy().terrain_class_at(at) {
            None => Err(TargetError::OffMap),
            Some(TerrainClass::Ocean) => Err(TargetError::CorruptWater),
            Some(class) if class.is_node() => Err(TargetError::CorruptNode),
            Some(_) if self.is_corrupted(at) => Err(TargetError::AlreadyCorrupted),
            Some(_) => Ok(()),
        }
    }

    pub(crate) fn corrupt(&mut self, at: Position) -> Vec<Event> {
        if self.check_corrupt(at).is_err() {
            return Vec::new();
        }
        if let Some(m) = self.map.as_mut() {
            m.plane_mut(at.plane).set_corrupted(at.x, at.y, true);
        }
        vec![Event::LandCorrupted { pos: at }]
    }

    pub(crate) fn purify_square(&mut self, at: Position) -> Vec<Event> {
        if let Some(m) = self.map.as_mut() {
            m.plane_mut(at.plane).set_corrupted(at.x, at.y, false);
        }
        vec![Event::LandPurified { pos: at }]
    }

    pub fn purify(&mut self, units: &[hecs::Entity]) -> Result<Vec<Event>, PurifyError> {
        let first = *units.first().ok_or(PurifyError::NoUnits)?;
        let at = self
            .units()
            .unit_position(first)
            .ok_or(PurifyError::NoUnits)?;
        let workers: Vec<hecs::Entity> = units
            .iter()
            .copied()
            .filter(|&u| self.units().unit_has_flag(u, UnitFlag::Purifies))
            .collect();
        if workers.is_empty() {
            return Err(PurifyError::CannotPurify);
        }
        if !self.is_corrupted(at) {
            return Err(PurifyError::NotCorrupted);
        }
        for u in workers {
            crate::unit::ledger::end_order(&self.ecs, u);
            self.put(
                u,
                PurifyWork {
                    at,
                    left: self.content.rules.config.work.purify_turns,
                },
            );
        }
        Ok(Vec::new())
    }

    pub(crate) fn process_purify(&mut self, player: crate::player::PlayerId) -> Vec<Event> {
        let mut workers: Vec<hecs::Entity> = self
            .ecs
            .query::<(hecs::Entity, &PurifyWork)>()
            .iter()
            .map(|(e, _)| e)
            .filter(|&e| self.units().unit_owner(e) == Some(player))
            .collect();
        self.units().sort_by_serial(&mut workers);
        let mut events = Vec::new();
        for u in workers {
            let Some(work) = self.ecs.get::<&PurifyWork>(u).ok().map(|w| *w) else {
                continue;
            };
            if self.units().unit_position(u) != Some(work.at) || !self.is_corrupted(work.at) {
                self.strip::<PurifyWork>(u);
                continue;
            }
            if work.left <= 1 {
                events.extend(self.purify_square(work.at));
                self.strip::<PurifyWork>(u);
            } else {
                self.put(
                    u,
                    PurifyWork {
                        at: work.at,
                        left: work.left - 1,
                    },
                );
            }
        }
        events
    }

    pub(crate) fn fade_corruption(&mut self, rng: &mut dyn rand::Rng) {
        let Some(map) = self.map.as_mut() else {
            return;
        };
        for plane in crate::map::Plane::all() {
            let grid = map.plane_mut(plane);
            for y in 0..grid.height() {
                for x in 0..grid.width() {
                    if grid.is_corrupted(x as i32, y as i32)
                        && rng.next_u32() % 100
                            < self
                                .content
                                .rules
                                .config
                                .spell_effects
                                .corruption_fade_percent
                    {
                        grid.set_corrupted(x, y, false);
                    }
                }
            }
        }
    }

    pub(crate) fn process_gaias_blessing(
        &mut self,
        player: crate::player::PlayerId,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let mut events = Vec::new();
        let mut cities: Vec<_> = self
            .economy()
            .cities()
            .into_iter()
            .map(|(e, ..)| e)
            .filter(|&e| self.economy().city_owner(e) == Some(player))
            .collect();
        self.units().sort_by_serial(&mut cities);
        for city in cities {
            let has = |effect| self.economy().city_has_effect(city, effect);
            let (blessed, consecrated) = (
                has(crate::spell::city::CityEffect::GaiasBlessing),
                has(crate::spell::city::CityEffect::Consecration),
            );
            if !blessed && !consecrated {
                continue;
            }
            let Ok(at) = self.ecs.get::<&Position>(city).map(|p| *p) else {
                continue;
            };
            let area: Vec<Position> = self
                .economy()
                .city_area(at)
                .into_iter()
                .map(|(p, _)| p)
                .collect();
            let effects = &self.content.rules.config.spell_effects;
            let (purify_die, desert_die, volcano_die, cold) = (
                effects.gaia_purify_die,
                effects.gaia_desert_die,
                effects.gaia_volcano_die,
                effects.gaia_volcano_becomes,
            );
            let swamp = effects.gaia_swamp;
            for p in area {
                if self.is_corrupted(p) && (consecrated || rng.roll(purify_die) == 1) {
                    events.extend(self.purify_square(p));
                }
                if !blessed {
                    continue;
                }
                let has_volcano = self.economy().volcano_at(p).is_some();
                match self.economy().terrain_class_at(p) {
                    Some(TerrainClass::Desert) if rng.roll(desert_die) == 1 => {
                        events.extend(self.set_class(p, TerrainClass::Grassland));
                    }
                    Some(TerrainClass::Swamp) => {
                        if let Some((_, class)) = swamp.filter(|&(die, _)| rng.roll(die) == 1) {
                            events.extend(self.set_class(p, class));
                        }
                    }
                    Some(TerrainClass::Mountains) if has_volcano && rng.roll(volcano_die) == 1 => {
                        self.remove_volcano(p);
                        events.extend(self.set_class(p, cold));
                    }
                    _ => {}
                }
            }
        }
        events
    }

    pub(crate) fn set_class(&mut self, at: Position, class: TerrainClass) -> Vec<Event> {
        let Some(id) = self.content.terrains.first_of_class(class, at.plane) else {
            return Vec::new();
        };
        if let Some(m) = self.map.as_mut() {
            m.plane_mut(at.plane).set(at.x, at.y, id);
        }
        vec![Event::TerrainChanged { pos: at }]
    }

    pub fn check_warp_node(&self, at: Position, caster: PlayerId) -> Result<(), TargetError> {
        let node = self.economy().node_at(at).ok_or(TargetError::NoNode)?;
        match node.owner {
            None => Err(TargetError::NodeUnowned),
            Some(o) if o == caster => Err(TargetError::NodeOwn),
            Some(_) if node.warped => Err(TargetError::NodeWarped),
            Some(_) => Ok(()),
        }
    }

    pub fn warp_node(&mut self, at: Position, caster: Option<PlayerId>) -> Vec<Event> {
        let Some(node) = self.economy().node_at(at) else {
            return Vec::new();
        };
        if let Ok(mut n) = self.ecs.get::<&mut crate::feature::node::Node>(node.entity) {
            n.warped = true;
            n.warper = caster;
        }
        vec![Event::NodeWarped { pos: at }]
    }
}
