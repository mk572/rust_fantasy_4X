//! Raise Volcano and Change Terrain.

use crate::spell::global_enchantment::GlobalEffect;
use rand::Rng;

use crate::city::economy::Buildings;
use crate::feature::def::FeatureKind;
use crate::map::terrain::TerrainClass;
use crate::map::Position;
use crate::player::PlayerId;
use crate::spell::target_error::TargetError;
use crate::world::{Event, World};

pub const TERRAIN_EFFECT: &str = "terrain_effect";

crate::hook::effect_enum! {
    pub enum TerrainEffect in TERRAIN_EFFECT;
    ChangeTerrain = "change_terrain",
    RaiseVolcano = "raise_volcano",
    Corruption = "corruption",
    EnchantRoad = "enchant_road",
    WarpNode = "warp_node",
    Transmute = "transmute",
    EarthLore = "earth_lore",
    FloatingIsland = "floating_island",
}

impl TerrainEffect {
    pub fn of(def: &crate::rules::SpellDef) -> Option<TerrainEffect> {
        TerrainEffect::named(def.hook_args(TERRAIN_EFFECT)?.first()?)
    }
}

impl World {
    pub fn volcano_count(&self, player: PlayerId) -> i32 {
        self.economy()
            .volcanoes()
            .iter()
            .filter(|&&(_, owner)| owner == player)
            .count() as i32
    }

    pub fn check_raise_volcano(&self, at: Position) -> Result<(), TargetError> {
        let class = self
            .economy()
            .terrain_class_at(at)
            .ok_or(TargetError::OffMap)?;
        if self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .no_volcano_on_rivers
            && self
                .map
                .as_ref()
                .is_some_and(|m| m.plane(at.plane).has_river(at.x as i32, at.y as i32))
        {
            return Err(TargetError::WrongTarget);
        }
        match class {
            TerrainClass::Mountains => return Err(TargetError::VolcanoOnMountain),
            TerrainClass::Hills => return Err(TargetError::VolcanoOnHill),
            _ => {}
        }
        if self
            .map
            .as_ref()
            .is_some_and(|m| m.plane(at.plane).has_river(at.x as i32, at.y as i32))
        {
            return Err(TargetError::VolcanoOnRiver);
        }
        self.economy()
            .feature_entity_at(at)
            .is_none()
            .then_some(())
            .ok_or(TargetError::VolcanoOnSite)
    }

    /// A river square keeps its river (`divergences.md`).
    pub fn change_terrain_result(&self, at: Position) -> Result<TerrainClass, TargetError> {
        let class = self
            .economy()
            .terrain_class_at(at)
            .ok_or(TargetError::OffMap)?;
        if self.economy().volcano_at(at).is_some() {
            return Ok(TerrainClass::Mountains);
        }
        match class {
            TerrainClass::Desert
            | TerrainClass::Forest
            | TerrainClass::Hills
            | TerrainClass::Swamp => Ok(TerrainClass::Grassland),
            TerrainClass::Grassland => Ok(TerrainClass::Forest),
            TerrainClass::Mountains => Ok(TerrainClass::Hills),
            TerrainClass::Ocean | TerrainClass::Tundra => Err(TargetError::TerrainFixed),
            TerrainClass::SorceryNode | TerrainClass::NatureNode | TerrainClass::ChaosNode => {
                Err(TargetError::NodeFixed)
            }
        }
    }

    pub(crate) fn raise_volcano(
        &mut self,
        owner: PlayerId,
        at: Position,
        rng: &mut dyn Rng,
    ) -> Vec<Event> {
        if self.check_raise_volcano(at).is_err() {
            return Vec::new();
        }
        self.make_volcano(owner, at, rng, false)
    }

    /// The volcano a fortress stands on by an option of the game. It does the city no harm.
    pub(crate) fn fortress_volcano(&mut self, owner: PlayerId, at: Position, rng: &mut dyn Rng) {
        let mineral = |w: &World| {
            let map = w.map.as_ref()?;
            map.plane(at.plane).mineral(at.x as i32, at.y as i32)
        };
        let had = mineral(self);
        // The city is spared, unlike under an eruption.
        self.lay_volcano(owner, at, rng, true);
        if let Some((had, map)) = had.zip(self.map.as_mut()) {
            map.plane_mut(at.plane).set_mineral(at.x, at.y, Some(had));
        }
    }

    pub fn can_armageddon_volcano(&self, at: Position) -> bool {
        self.economy().terrain_class_at(at).is_some()
            && self.economy().feature_entity_at(at).is_none()
    }

    pub(crate) fn armageddon_volcano(
        &mut self,
        owner: PlayerId,
        at: Position,
        rng: &mut dyn Rng,
    ) -> Vec<Event> {
        if !self.can_armageddon_volcano(at) {
            return Vec::new();
        }
        self.make_volcano(owner, at, rng, true)
    }

    /// The second draw of a mineral, for a volcano raised near a city of its caster.
    fn volcano_near_city(
        &self,
        owner: PlayerId,
        at: Position,
        rng: &mut dyn Rng,
    ) -> Option<f4x_def::map::FeatureId> {
        let changes = &self.content.rules.config.spell_effects.changes;
        let draw = changes.volcano_near_city.as_ref()?;
        let map = self.map.as_ref()?;
        let near = self.economy().cities_of(owner).into_iter().any(|(_, c)| {
            c.plane == at.plane
                && map.plane(at.plane).chebyshev((at.x, at.y), (c.x, c.y)) <= draw.squares
        });
        if !near {
            return None;
        }
        let mut roll = rng.next_u32() % draw.out_of.max(1);
        draw.ores.iter().find_map(|&(ore, share)| {
            if roll < share {
                return Some(ore);
            }
            roll -= share;
            None
        })
    }

    fn make_volcano(
        &mut self,
        owner: PlayerId,
        at: Position,
        rng: &mut dyn Rng,
        armageddon: bool,
    ) -> Vec<Event> {
        let mut events = self.lay_volcano(owner, at, rng, armageddon);
        if !events.is_empty() {
            self.shake_volcano_city(owner, at, rng, armageddon, &mut events);
        }
        events
    }

    fn lay_volcano(
        &mut self,
        owner: PlayerId,
        at: Position,
        rng: &mut dyn Rng,
        armageddon: bool,
    ) -> Vec<Event> {
        // Every refusal is checked before the map is touched.
        if self.player_entity(owner).is_none() {
            return Vec::new();
        }
        let Some(mountains) = self
            .content
            .terrains
            .first_of_class(TerrainClass::Mountains, at.plane)
        else {
            return Vec::new();
        };
        let mut events = Vec::new();
        let mineral =
            if rng.next_u32() % 100 < self.content.rules.config.spell_effects.mineral_percent {
                let weights = self.content.features.weighted(
                    FeatureKind::Mineral,
                    TerrainClass::Mountains,
                    at.plane,
                    self.mineral_level(),
                );
                let total: u32 = weights.iter().map(|&(_, w)| w).sum();
                if total == 0 {
                    None
                } else {
                    let mut roll = rng.next_u32() % total;
                    weights.iter().find_map(|&(id, w)| {
                        if roll < w {
                            Some(id)
                        } else {
                            roll -= w;
                            None
                        }
                    })
                }
            } else {
                None
            };
        let mineral = match armageddon {
            false => mineral.or_else(|| self.volcano_near_city(owner, at, rng)),
            true => mineral,
        };
        let ships: Vec<hecs::Entity> = self
            .units()
            .units_at(at)
            .into_iter()
            .filter(|&u| {
                self.units()
                    .unit_def(u)
                    .is_some_and(|d| d.movement == crate::rules::MovementType::Sailing)
            })
            .collect();
        if let Some(map) = self.map.as_mut() {
            let grid = map.plane_mut(at.plane);
            grid.set(at.x, at.y, mountains);
            grid.set_mineral(at.x, at.y, mineral);
        }
        let raised = self.spawn_volcano(owner, at);
        debug_assert!(
            raised.is_some(),
            "the owner was looked at before the map changed"
        );
        for ship in ships {
            self.remove_unit(ship, crate::hero::Fate::Slain);
        }
        for unit in self.units().units_at(at) {
            self.strip::<crate::unit::transport::Aboard>(unit);
        }
        events.push(Event::VolcanoRaised {
            player: owner,
            pos: at,
        });
        events
    }

    fn shake_volcano_city(
        &mut self,
        owner: PlayerId,
        at: Position,
        rng: &mut dyn Rng,
        armageddon: bool,
        events: &mut Vec<Event>,
    ) {
        let Some(city) = self.economy().city_at(at) else {
            return;
        };
        if armageddon {
            events.extend(self.devastate_city(city, owner, rng));
            return;
        }
        self.mark_struck_outpost(city);
        let mut lost = 0;
        if let Ok(mut b) = self.ecs.get::<&mut Buildings>(city) {
            let before = b.0.len();
            let effects = &self.content.rules.config.spell_effects;
            let collapse = match effects.changes.volcano_collapse_percent {
                0 => effects.collapse_percent,
                percent => percent,
            };
            b.0.retain(|_| rng.next_u32() % 100 >= collapse);
            lost = before - b.0.len();
        }
        if lost > 0 {
            events.push(Event::BuildingsCollapsed {
                city,
                count: lost as u32,
            });
        }
    }

    fn devastate_city(
        &mut self,
        city: hecs::Entity,
        caster: PlayerId,
        rng: &mut dyn Rng,
    ) -> Vec<Event> {
        let Some(spell) = GlobalEffect::Armageddon.spell_in(&self.content.rules) else {
            return Vec::new();
        };
        let Ok(at) = self.ecs.get::<&Position>(city).map(|p| *p) else {
            return Vec::new();
        };
        let victim = self.economy().city_owner(city);
        let mut buildings_lost = 0;
        if let Ok(mut b) = self.ecs.get::<&mut Buildings>(city) {
            let before = b.0.len();
            b.0.retain(|_| {
                rng.next_u32() % 100
                    >= self
                        .content
                        .rules
                        .config
                        .spell_effects
                        .armageddon_city_percent
            });
            buildings_lost = (before - b.0.len()) as u32;
        }
        let mut units_lost = 0;
        for unit in self.units().units_at(at) {
            if rng.next_u32() % 100
                < self
                    .content
                    .rules
                    .config
                    .spell_effects
                    .armageddon_city_percent
            {
                self.remove_unit(unit, crate::hero::Fate::Slain);
                units_lost += 1;
            }
        }
        let citizens = self
            .ecs
            .get::<&crate::city::economy::Population>(city)
            .map_or(0, |p| p.figures);
        let dead = (0..citizens.saturating_sub(1))
            .filter(|_| {
                rng.next_u32() % 100
                    < self
                        .content
                        .rules
                        .config
                        .spell_effects
                        .armageddon_city_percent
            })
            .count() as u32;
        self.change_population(city, |p| p.figures -= dead);
        let _ = caster;
        vec![Event::WorldSpellStruck {
            spell,
            victim,
            units_lost,
            buildings_lost,
            population_lost: dead,
        }]
    }

    pub(crate) fn cool_volcanoes(&mut self, rng: &mut dyn Rng) {
        for (at, _) in self.economy().volcanoes() {
            if rng.next_u32() % 1000 < self.content.rules.config.spell_effects.cool_per_mille {
                self.remove_volcano(at);
            }
        }
    }

    pub(crate) fn remove_volcano(&mut self, at: Position) {
        if self.economy().volcano_at(at).is_some() {
            if let Some(e) = self.economy().feature_entity_at(at) {
                self.despawn_feature(e);
            }
        }
    }

    /// Turns the land of a city, as the spell says all of it or what is next to the city, but not where others stand
    /// if it becomes sea.
    pub(crate) fn turn_city_land(
        &mut self,
        turn: &crate::rules::LandTurn,
        city: hecs::Entity,
        rng: &mut crate::world::rng::GameRng,
    ) -> Vec<Event> {
        let Some(center) = self.city_position(city) else {
            return Vec::new();
        };
        let floods = turn.becomes == f4x_def::map::TerrainClass::Ocean;
        let squares: Vec<Position> = {
            let economy = self.economy();
            let Some(map) = self.map.as_ref() else {
                return Vec::new();
            };
            let grid = map.plane(center.plane);
            economy
                .city_area(center)
                .into_iter()
                .map(|(at, _)| at)
                .filter(|&at| at != center)
                .filter(|at| {
                    !turn.next_to_city || grid.chebyshev((center.x, center.y), (at.x, at.y)) <= 1
                })
                .filter(|at| !turn.bare || grid.mineral(at.x as i32, at.y as i32).is_none())
                .filter(|&at| {
                    !floods
                        || (economy.city_at(at).is_none() && self.units().units_at(at).is_empty())
                })
                .collect()
        };
        squares
            .into_iter()
            .filter_map(|at| self.turn_land(turn, at, rng))
            .collect()
    }

    pub(crate) fn turn_land(
        &mut self,
        turn: &crate::rules::LandTurn,
        at: Position,
        rng: &mut crate::world::rng::GameRng,
    ) -> Option<Event> {
        use rand::RngExt as _;
        let class = self.economy().terrain_class_at(at)?;
        let id = self
            .content
            .terrains
            .first_of_class(turn.becomes, at.plane)?;
        let grid = self.map.as_mut()?.plane_mut(at.plane);
        let (x, y) = (at.x as i32, at.y as i32);
        if !turn.on.contains(&class) || grid.has_river(x, y) {
            return None;
        }
        grid.set(at.x, at.y, id);
        if let Some((deposit, percent)) = turn.deposit {
            if grid.mineral(x, y).is_none() && rng.random_range(1..=100) <= percent {
                grid.set_mineral(at.x, at.y, Some(deposit));
            }
        }
        Some(Event::TerrainChanged { pos: at })
    }

    pub(crate) fn change_terrain_spell(&mut self, at: Position) -> Vec<Event> {
        let Ok(new) = self.change_terrain_result(at) else {
            return Vec::new();
        };
        if self.economy().volcano_at(at).is_some() {
            self.remove_volcano(at);
            return vec![Event::TerrainChanged { pos: at }];
        }
        let Some(id) = self.content.terrains.first_of_class(new, at.plane) else {
            return Vec::new();
        };
        if let Some(map) = self.map.as_mut() {
            map.plane_mut(at.plane).set(at.x, at.y, id);
        }
        vec![Event::TerrainChanged { pos: at }]
    }
}
