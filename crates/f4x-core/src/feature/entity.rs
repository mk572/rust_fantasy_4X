//! The terrain features that are entities: towers, nodes, sites, volcanoes.

use hecs::Entity;

use crate::city::economy::Economy;
use crate::feature::def::{FeatureDef, FeatureKind};
use crate::feature::lair::Lair;
use crate::feature::node::Node;
use crate::map::{FeatureId, Position};
use crate::player::{self, Owner, PlayerId};
use crate::rules::{Realm, UnitId};
use crate::world::serial::Serial;
use crate::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerrainFeature(pub FeatureId);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Volcano;

#[derive(Debug, Clone, Default)]
pub struct FeatureIndex(crate::fast::FastMap<Position, Entity>);

impl PartialEq for FeatureIndex {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for FeatureIndex {}

impl FeatureIndex {
    pub fn get(&self, at: Position) -> Option<Entity> {
        self.0.get(&at).copied()
    }

    pub(crate) fn insert(&mut self, at: Position, entity: Entity) {
        self.0.insert(at, entity);
    }

    pub(crate) fn remove(&mut self, at: Position) {
        self.0.remove(&at);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub at: Position,
    pub feature: FeatureId,
    pub node: Option<Node>,
    pub lair: Option<Lair>,
    pub guards: Vec<(UnitId, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NodeInfo {
    pub entity: Entity,
    pub pos: Position,
    pub realm: Realm,
    pub power: u8,
    pub aura: Vec<(u32, u32)>,
    pub owner: Option<PlayerId>,
    pub guardian: bool,
    pub warped: bool,
    pub warper: Option<PlayerId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LairInfo {
    pub entity: Entity,
    pub pos: Position,
    pub site: FeatureId,
    pub reward: Option<Realm>,
    pub intact: bool,
    pub guards: Vec<(UnitId, u32)>,
    pub gold: u32,
    pub mana: u32,
    pub items: Vec<u32>,
    pub prisoner: bool,
    pub special: u8,
    pub spell: u8,
    pub vial: bool,
    pub fought_by: Vec<PlayerId>,
    pub apparent: Option<u32>,
}

impl LairInfo {
    pub fn guard_count(&self) -> u32 {
        self.guards.iter().map(|g| g.1).sum()
    }
}

fn owner_of(ecs: &hecs::World, entity: Entity) -> Option<PlayerId> {
    let owner = ecs.get::<&Owner>(entity).ok()?;
    player::id_of(ecs, owner.0)
}

impl<'a> Economy<'a> {
    pub fn feature_entity_at(&self, at: Position) -> Option<Entity> {
        self.map?.feature_entity(at)
    }

    pub fn feature_id_at(&self, at: Position) -> Option<FeatureId> {
        if let Some(e) = self.feature_entity_at(at) {
            if let Ok(f) = self.ecs.get::<&TerrainFeature>(e) {
                return Some(f.0);
            }
        }
        self.map?.plane(at.plane).mineral(at.x as i32, at.y as i32)
    }

    pub fn feature_at(&self, at: Position) -> Option<&'a FeatureDef> {
        self.content.features.try_get(self.feature_id_at(at)?)
    }

    pub fn feature_kind_at(&self, at: Position) -> Option<FeatureKind> {
        self.feature_at(at).map(|f| f.kind)
    }

    fn node_info(&self, entity: Entity) -> Option<NodeInfo> {
        let node = self.ecs.get::<&Node>(entity).ok()?;
        let pos = *self.ecs.get::<&Position>(entity).ok()?;
        Some(NodeInfo {
            entity,
            pos,
            realm: node.realm,
            power: node.power,
            aura: node.aura.clone(),
            owner: owner_of(self.ecs, entity),
            guardian: node.guardian,
            warped: node.warped,
            warper: node.warper,
        })
    }

    pub fn lair_of(&self, entity: Entity) -> Option<LairInfo> {
        let lair = self.ecs.get::<&Lair>(entity).ok()?;
        let pos = *self.ecs.get::<&Position>(entity).ok()?;
        let site = self.ecs.get::<&TerrainFeature>(entity).ok()?.0;
        let reward = self.content.features.try_get(site).and_then(|d| d.reward);
        Some(LairInfo {
            entity,
            pos,
            site,
            reward,
            intact: lair.intact,
            guards: self.guards_of(*self.ecs.get::<&Position>(entity).ok()?),
            gold: lair.gold,
            mana: lair.mana,
            items: lair.items.clone(),
            prisoner: lair.prisoner,
            special: lair.special,
            spell: lair.spell,
            vial: lair.vial,
            fought_by: lair.fought_by.clone(),
            apparent: lair.apparent,
        })
    }

    fn guards_of(&self, at: Position) -> Vec<(UnitId, u32)> {
        let mut units = self.units().units_at(at);
        self.units().sort_by_serial(&mut units);
        let mut out: Vec<(UnitId, u32)> = Vec::new();
        for u in units {
            if self.units().unit_owner(u) != Some(crate::player::MONSTERS) {
                continue;
            }
            let Some(kind) = self.units().unit_kind_id(u) else {
                continue;
            };
            match out.iter_mut().find(|(k, _)| *k == kind) {
                Some((_, n)) => *n += 1,
                None => out.push((kind, 1)),
            }
        }
        out
    }

    pub(crate) fn build_guarded_lair_squares(&self) -> crate::fast::FastSet<Position> {
        let mut out = crate::fast::FastSet::default();
        for (e, (lair, at)) in self
            .ecs
            .query::<(hecs::Entity, (&Lair, &Position))>()
            .iter()
        {
            if !lair.intact || self.guards_of(*at).is_empty() {
                continue;
            }
            out.insert(*at);
            let other = at.on_other_plane();
            if self.feature_entity_at(other) == Some(e) {
                out.insert(other);
            }
        }
        out
    }

    fn entities_with<C: hecs::Component>(&self) -> Vec<Entity> {
        let mut found: Vec<(Serial, Entity)> = self
            .ecs
            .query::<(hecs::Entity, (&C, &Serial))>()
            .iter()
            .map(|(e, (_, s))| (*s, e))
            .collect();
        found.sort_by_key(|&(s, e)| (s, e.id()));
        found.into_iter().map(|(_, e)| e).collect()
    }

    pub fn nodes(&self) -> Vec<NodeInfo> {
        self.entities_with::<Node>()
            .into_iter()
            .filter_map(|e| self.node_info(e))
            .collect()
    }

    pub fn node_at(&self, at: Position) -> Option<NodeInfo> {
        let e = self.feature_entity_at(at)?;
        self.node_info(e)
    }

    pub fn node_covering(&self, at: Position) -> Option<NodeInfo> {
        let mut covering: Vec<(Serial, Entity)> = self
            .ecs
            .query::<(hecs::Entity, (&Node, &Position, &Serial))>()
            .iter()
            .filter(|(_, (n, p, _))| p.plane == at.plane && n.aura.contains(&(at.x, at.y)))
            .map(|(e, (_, _, s))| (*s, e))
            .collect();
        covering.sort_by_key(|&(s, e)| (s, e.id()));
        self.node_info(covering.first()?.1)
    }

    pub fn lairs(&self) -> Vec<LairInfo> {
        self.entities_with::<Lair>()
            .into_iter()
            .filter_map(|e| self.lair_of(e))
            .collect()
    }

    /// Where every lair is, and whether it is intact: what `lairs` says, without its guards and hoard.
    pub(crate) fn lair_squares(&self) -> Vec<(Position, bool)> {
        self.entities_with::<Lair>()
            .into_iter()
            .filter_map(|e| {
                self.ecs.get::<&TerrainFeature>(e).ok()?;
                let at = *self.ecs.get::<&Position>(e).ok()?;
                Some((at, self.ecs.get::<&Lair>(e).ok()?.intact))
            })
            .collect()
    }

    pub fn lair_at(&self, at: Position) -> Option<LairInfo> {
        let e = self.feature_entity_at(at)?;
        self.lair_of(e).filter(|l| l.intact)
    }

    pub fn lair_guards_known_to(
        &self,
        at: Position,
        player: PlayerId,
    ) -> Option<Vec<(UnitId, u32)>> {
        let lair = self.lair_at(at)?;
        (lair.fought_by.contains(&player)
            || self.spell_shows_units(at, player)
            || self.stealth_scouts(at, player))
        .then_some(lair.guards)
    }

    fn stealth_scouts(&self, at: Position, player: PlayerId) -> bool {
        let Some(map) = self.map else {
            return false;
        };
        let units = self.units();
        let width = map.plane(at.plane).width() as i32;
        units.player_units(player).into_iter().any(|unit| {
            if !units.unit_is_stealthy(unit) {
                return false;
            }
            let Some(pos) = units.unit_position(unit) else {
                return false;
            };
            if pos.plane != at.plane {
                return false;
            }
            let mut dx = (at.x as i32 - pos.x as i32).rem_euclid(width);
            if dx > width / 2 {
                dx -= width;
            }
            let dy = at.y as i32 - pos.y as i32;
            crate::map::fog::in_sight(dx, dy, units.unit_sight(unit), self.diagonal_extra)
        })
    }

    pub(crate) fn spell_shows_units(&self, at: Position, player: PlayerId) -> bool {
        use crate::spell::global_enchantment::GlobalEffect;
        let units = self.units();
        if units.has_global_effect(player, GlobalEffect::NatureAwareness)
            || units.has_global_effect(player, GlobalEffect::SeismicMastery)
            || units.has_global_effect(player, GlobalEffect::Clairvoyance)
        {
            return true;
        }
        let Some(map) = self.map else {
            return false;
        };
        let grid = map.plane(at.plane);
        let owner = player::find_entity(self.ecs, player);
        let nearby: Vec<(Entity, Position)> = self
            .city_rows()
            .iter()
            .filter(|row| row.at.plane == at.plane && Some(row.owner) == owner)
            .map(|row| (row.city, row.at))
            .collect();
        nearby.into_iter().any(|(city, pos)| {
            if !self.city_has_effect(city, crate::spell::city::CityEffect::NaturesEye) {
                return false;
            }
            let w = grid.width() as i32;
            let mut dx = (at.x as i32 - pos.x as i32).rem_euclid(w);
            if dx > w / 2 {
                dx -= w;
            }
            let dy = at.y as i32 - pos.y as i32;
            crate::map::fog::in_sight(dx, dy, self.city_sight(city), self.diagonal_extra)
        })
    }

    pub fn site_squares(&self) -> Vec<Position> {
        let mut found = Vec::new();
        for (e, (f, pos)) in self
            .ecs
            .query::<(hecs::Entity, (&TerrainFeature, &Position))>()
            .iter()
        {
            let _ = e;
            found.push(*pos);
            if self.content.features.try_get(f.0).map(|d| d.kind) == Some(FeatureKind::Tower) {
                found.push(pos.on_other_plane());
            }
        }
        found
    }

    pub fn tower_owner(&self, at: Position) -> Option<PlayerId> {
        let e = self.feature_entity_at(at)?;
        let is_tower = self
            .ecs
            .get::<&TerrainFeature>(e)
            .ok()
            .and_then(|f| self.content.features.try_get(f.0))
            .is_some_and(|d| d.kind == FeatureKind::Tower);
        is_tower.then(|| owner_of(self.ecs, e)).flatten()
    }

    pub fn volcano_at(&self, at: Position) -> Option<PlayerId> {
        let e = self.feature_entity_at(at)?;
        if !self.ecs.satisfies::<&Volcano>(e) {
            return None;
        }
        owner_of(self.ecs, e)
    }

    pub fn volcanoes(&self) -> Vec<(Position, PlayerId)> {
        self.entities_with::<Volcano>()
            .into_iter()
            .filter_map(|e| {
                let pos = *self.ecs.get::<&Position>(e).ok()?;
                Some((pos, owner_of(self.ecs, e)?))
            })
            .collect()
    }
}

impl World {
    pub fn spawn_feature(&mut self, placement: Placement) -> Entity {
        let serial = self.take_serial();
        self.spawn_feature_with(serial, placement)
    }

    pub(crate) fn spawn_feature_with(&mut self, serial: Serial, placement: Placement) -> Entity {
        let kind = self
            .content
            .features
            .try_get(placement.feature)
            .map(|d| d.kind);
        let e = self
            .ecs
            .spawn((TerrainFeature(placement.feature), placement.at, serial));
        if let Some(node) = placement.node {
            self.put(e, node);
        }
        if let Some(mut lair) = placement.lair {
            if lair.apparent.is_none() {
                lair.look(&self.content, placement.at, &placement.guards);
            }
            self.put(e, lair);
            for &(kind, count) in &placement.guards {
                for _ in 0..count {
                    self.spawn_guard(placement.at, kind);
                }
            }
        }
        self.index_feature(e, placement.at, kind == Some(FeatureKind::Tower));
        e
    }

    pub(crate) fn spawn_volcano(&mut self, owner: PlayerId, at: Position) -> Option<Entity> {
        let serial = self.take_serial();
        self.spawn_volcano_with(serial, owner, at)
    }

    pub(crate) fn spawn_volcano_with(
        &mut self,
        serial: Serial,
        owner: PlayerId,
        at: Position,
    ) -> Option<Entity> {
        let player = self.player_entity(owner)?;
        let e = self.ecs.spawn((Volcano, at, serial, Owner(player)));
        self.index_feature(e, at, false);
        Some(e)
    }

    pub(crate) fn set_feature_owner(&mut self, feature: Entity, owner: PlayerId) {
        if let Some(player) = self.player_entity(owner) {
            self.put(feature, Owner(player));
        }
    }

    pub(crate) fn despawn_feature(&mut self, entity: Entity) {
        let Ok(at) = self.ecs.get::<&Position>(entity).map(|p| *p) else {
            return;
        };
        if self.ecs.satisfies::<&Lair>(entity) {
            let hiding: Vec<Entity> = self
                .units()
                .units_at(at)
                .into_iter()
                .filter(|&u| self.units().unit_is_hiding(u))
                .collect();
            for u in hiding {
                self.despawn_with_spells(u);
            }
        }
        let both = self
            .ecs
            .get::<&TerrainFeature>(entity)
            .ok()
            .and_then(|f| self.content.features.try_get(f.0).map(|d| d.kind))
            == Some(FeatureKind::Tower);
        if let Some(map) = self.map.as_mut() {
            map.unindex_feature(at, both);
        }
        crate::world::despawn_in(&mut self.ecs, entity);
    }

    fn index_feature(&mut self, entity: Entity, at: Position, both_planes: bool) {
        if let Some(map) = self.map.as_mut() {
            map.index_feature(entity, at, both_planes);
        }
    }

    pub fn spawn_features(&mut self, placements: Vec<Placement>) {
        for p in placements {
            self.spawn_feature(p);
        }
    }

    pub(crate) fn despawn_all_features(&mut self) {
        let found: Vec<Entity> = self
            .ecs
            .query::<(hecs::Entity, ())>()
            .with::<&Position>()
            .iter()
            .map(|(e, ())| e)
            .filter(|&e| {
                self.ecs.satisfies::<&TerrainFeature>(e) || self.ecs.satisfies::<&Volcano>(e)
            })
            .collect();
        for e in found {
            crate::world::despawn_in(&mut self.ecs, e);
        }
    }
}

#[cfg(test)]
mod seam_tests {
    use crate::map::Position;
    use crate::rules::SpellId;
    use crate::world::testutil::{fresh, FRESH_WORLDS};

    #[test]
    fn natures_eye_shows_the_squares_by_its_city_over_the_seam_and_none_far_away() {
        for (wizards, seed) in FRESH_WORLDS {
            let mut w = fresh(wizards, seed).expect("a fresh game");
            let p = w.wizards()[0];
            let (width, height) = {
                let map = w.map().expect("a map");
                (map.width(), map.height())
            };
            let plane = w.economy().cities_of(p)[0].1.plane;
            let at = |x: u32, y: u32| Position { x, y, plane };
            let city = w.scenario_found_city(p, at(0, height / 2), "Seam", None, 1);
            w.scenario_enchant_city(city, SpellId::new(11 /* natures_eye */), p);
            let economy = w.economy();
            assert!(
                economy.spell_shows_units(at(1, height / 2), p),
                "{wizards}/{seed}: east of it"
            );
            assert!(
                economy.spell_shows_units(at(width - 1, height / 2), p),
                "{wizards}/{seed}: over the seam"
            );
            assert!(
                !economy.spell_shows_units(at(width / 2, height / 2), p),
                "{wizards}/{seed}: far away"
            );
        }
    }
}
