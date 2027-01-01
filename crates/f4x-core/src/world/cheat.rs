//! Override mutators; console uses are logged in the save.

use crate::map::{Plane, Position, TerrainId};
use crate::player::PlayerId;
use crate::world::rng::GameRng;

use crate::city::economy::Buildings;
use crate::rules::{BuildingId, Realm, SpellId};
use crate::wizard::magic::Retort;
use crate::world::{Event, World};
use std::collections::{BTreeMap, BTreeSet};

use crate::player::MONSTERS;

impl World {
    pub fn record_override(&mut self, line: &str) {
        self.override_log.push(line.to_string());
    }

    pub fn set_cheating(&mut self, id: PlayerId, on: bool) {
        let Some(e) = self.player_entity(id) else {
            return;
        };
        if on {
            self.put(e, crate::player::Cheating);
        } else {
            self.strip::<crate::player::Cheating>(e);
        }
    }

    pub fn cheated(&self) -> bool {
        !self.override_log.is_empty()
    }

    pub fn override_log(&self) -> &[String] {
        &self.override_log
    }

    pub fn cheat_remove_unit(&mut self, unit: hecs::Entity) -> bool {
        let there = self.ecs.contains(unit);
        self.remove_unit(unit, crate::hero::Fate::Released);
        there
    }

    pub fn cheat_slay_unit(&mut self, unit: hecs::Entity) -> bool {
        let there = self.ecs.contains(unit);
        self.remove_unit(unit, crate::hero::Fate::Slain);
        there
    }

    pub fn cheat_enchant_unit(
        &mut self,
        unit: hecs::Entity,
        spell: SpellId,
        caster: PlayerId,
    ) -> bool {
        if !self.ecs.contains(unit) {
            return false;
        }
        self.attach_enchantment(crate::rules::exec::Target::Unit(unit), spell, caster);
        true
    }

    pub fn cheat_set_citizens(&mut self, city: hecs::Entity, citizens: u32) -> bool {
        self.change_population(city, |p| p.figures = citizens)
    }

    pub fn cheat_restore_unit(&mut self, unit: hecs::Entity) {
        let moves = self.units().unit_max_moves(unit);
        self.put(unit, crate::unit::Hurt(0));
        self.put(unit, crate::unit::MovesLeft(moves));
    }

    pub fn cheat_move_unit(&mut self, unit: hecs::Entity, to: Position) {
        self.put(unit, to);
    }

    pub fn reveal_map(&mut self, player: PlayerId) {
        let Some(map) = self.map.as_ref() else {
            return;
        };
        let (w, h) = (map.width(), map.height());
        for plane in crate::map::Plane::all() {
            self.fog.explore(
                player,
                Position {
                    plane,
                    x: w / 2,
                    y: h / 2,
                },
                crate::map::fog::sight_for(w.max(h)),
                self.settings.basic.diagonal_extra_cost,
            );
        }
    }

    pub fn cheat_set_terrain(&mut self, pos: Position, terrain: TerrainId) -> bool {
        let Some(map) = self.map.as_mut() else {
            return false;
        };
        let grid = map.plane_mut(pos.plane);
        if pos.x >= grid.width() || pos.y >= grid.height() {
            return false;
        }
        grid.set(pos.x, pos.y, terrain);
        true
    }

    pub fn cheat_set_river(&mut self, pos: Position, river: bool) -> bool {
        let Some(map) = self.map.as_mut() else {
            return false;
        };
        let grid = map.plane_mut(pos.plane);
        if pos.x >= grid.width() || pos.y >= grid.height() {
            return false;
        }
        grid.set_river(pos.x, pos.y, river);
        true
    }

    pub fn cheat_feature_fits(
        &self,
        pos: Position,
        feature: crate::map::FeatureId,
    ) -> Result<(), String> {
        let def = self
            .content
            .features
            .try_get(feature)
            .ok_or("no such feature")?;
        let map = self.map.as_ref().ok_or("there is no map")?;
        let planes: Vec<Plane> = if def.kind == crate::feature::def::FeatureKind::Tower {
            Plane::all().collect()
        } else {
            vec![pos.plane]
        };
        for plane in planes {
            let terrain = map
                .plane(plane)
                .get(pos.x as i32, pos.y as i32)
                .and_then(|t| self.content.terrains.get(t))
                .ok_or("that square is off the map")?;
            if !def.stands_on(terrain.class, plane) {
                return Err(format!(
                    "{} cannot stand on {} ({plane:?})",
                    def.id, terrain.id
                ));
            }
        }
        Ok(())
    }

    pub fn cheat_set_feature(
        &mut self,
        pos: Position,
        feature: Option<crate::map::FeatureId>,
    ) -> bool {
        let Some(map) = self.map.as_mut() else {
            return false;
        };
        let grid = map.plane_mut(pos.plane);
        if pos.x >= grid.width() || pos.y >= grid.height() {
            return false;
        }
        let kind = feature.and_then(|id| self.content.features.try_get(id).map(|d| d.kind));
        self.clear_for(pos, kind);
        let Some(id) = feature else {
            return true;
        };
        if kind == Some(crate::feature::def::FeatureKind::Mineral) {
            if let Some(map) = self.map.as_mut() {
                map.plane_mut(pos.plane).set_mineral(pos.x, pos.y, Some(id));
            }
        } else {
            self.spawn_feature(crate::feature::entity::Placement {
                at: pos,
                feature: id,
                node: None,
                lair: None,
                guards: Vec::new(),
            });
        }
        true
    }

    fn clear_for(&mut self, pos: Position, kind: Option<crate::feature::def::FeatureKind>) {
        let tower = kind == Some(crate::feature::def::FeatureKind::Tower);
        for at in [Some(pos), tower.then(|| pos.on_other_plane())]
            .into_iter()
            .flatten()
        {
            let Some(map) = self.map.as_mut() else {
                return;
            };
            map.plane_mut(at.plane).set_mineral(at.x, at.y, None);
            if let Some(old) = map.feature_entity(at) {
                self.despawn_feature(old);
            }
        }
    }

    pub(crate) fn add_building(&mut self, city: hecs::Entity, building: BuildingId) -> bool {
        let mut list = self
            .ecs
            .get::<&Buildings>(city)
            .map(|b| b.0.clone())
            .unwrap_or_default();
        if !list.contains(&building) {
            list.push(building);
        }
        self.ecs.insert_one(city, Buildings(list)).is_ok()
    }

    pub fn cheat_add_building(&mut self, city: hecs::Entity, building: BuildingId) -> bool {
        if self.economy().city_owner(city).is_none() {
            return false;
        }
        self.add_building(city, building)
    }

    pub fn cheat_learn_spell(&mut self, player: PlayerId, spell: SpellId) -> bool {
        let Some(mut w) = self.wizard_mut(player) else {
            return false;
        };
        let mut spells = w.get_mut::<crate::wizard::sheet::KnownSpells>();
        spells.researchable.remove(&spell);
        spells.known.insert(spell);
        true
    }

    pub fn cheat_forget_spell(&mut self, player: PlayerId, spell: SpellId) -> bool {
        let allowed = {
            let def = self.content.rules.spells.get(spell);
            self.wizard(player).is_some_and(|w| w.books_allow(def))
        };
        let Some(mut w) = self.wizard_mut(player) else {
            return false;
        };
        let mut spells = w.get_mut::<crate::wizard::sheet::KnownSpells>();
        spells.starting.remove(&spell);
        let knew = spells.known.remove(&spell);
        if knew && allowed {
            spells.researchable.insert(spell);
        }
        knew
    }

    fn cheat_change_sheet(
        &mut self,
        player: PlayerId,
        change: impl FnOnce(&mut BTreeMap<Realm, u8>, &mut BTreeSet<Retort>) -> bool,
    ) -> bool {
        let rules = &self.content.rules;
        let Some(entity) = self
            .player_index
            .get(&player)
            .and_then(|&e| crate::wizard::entity::of_player(&self.ecs, e))
        else {
            return false;
        };
        let mut w = crate::wizard::sheet::WizardMut::new(&mut self.ecs, entity);
        let (mut books, mut retorts) = (w.view().books(), w.view().retorts());
        if !change(&mut books, &mut retorts) {
            return false;
        }
        w.set_sheet(rules, books, retorts);
        true
    }

    pub fn cheat_set_books(&mut self, player: PlayerId, realm: Realm, books: u8) -> bool {
        let books = books.min(self.settings.wizards.max_books_per_realm);
        self.cheat_change_sheet(player, |all, _| {
            all.insert(realm, books);
            true
        })
    }

    pub fn cheat_set_retort(&mut self, player: PlayerId, retort: Retort, on: bool) -> bool {
        self.cheat_change_sheet(player, |_, retorts| {
            if on {
                retorts.insert(retort)
            } else {
                retorts.remove(&retort)
            }
        })
    }

    pub fn cheat_defeat_player(
        &mut self,
        loser: PlayerId,
        winner: PlayerId,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        self.defeat(loser, winner, crate::wizard::fortress::Fall::Resigned, rng)
    }

    pub fn cheat_reveal(&mut self, player: PlayerId) {
        let Some(map) = self.map.as_ref() else {
            return;
        };
        let (w, h) = (map.width(), map.height());
        for plane in crate::map::Plane::all() {
            let centre = Position {
                plane,
                x: w / 2,
                y: h / 2,
            };
            self.fog.explore_block(player, centre, w, h);
        }
    }

    pub fn cheat_eliminate(
        &mut self,
        player: PlayerId,
        by: PlayerId,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        if !self.has_player(player) || self.player(player).is_none_or(|p| p.is_defeated()) {
            return Vec::new();
        }
        for (city, c, _) in self.economy().cities() {
            if c.owner == player {
                self.set_owner(city, MONSTERS);
            }
        }
        self.defeat(player, by, crate::wizard::fortress::Fall::Resigned, rng)
    }

    pub fn cheat_add_lair(
        &mut self,
        pos: Position,
        feature: crate::map::FeatureId,
        strong: bool,
        rng: &mut GameRng,
    ) -> Result<(), String> {
        use crate::feature::def::FeatureKind;
        use crate::feature::lair::create;
        use rand::{Rng, SeedableRng};
        let def = self
            .content
            .features
            .try_get(feature)
            .ok_or("no such feature")?;
        let kind = def.kind;
        if !matches!(kind, FeatureKind::Encounter | FeatureKind::Tower) {
            return Err("only an encounter site or a tower has a lair".into());
        }
        let on_map = self.map.as_ref().is_some_and(|m| {
            let grid = m.plane(pos.plane);
            pos.x < grid.width() && pos.y < grid.height()
        });
        if !on_map {
            return Err("that square is off the map".into());
        }
        let style = self.lair_style();
        let mut rng = rand_pcg::Pcg64Mcg::seed_from_u64(rng.next_u64());
        let budget = if kind == FeatureKind::Tower {
            create::tower_budget(&mut rng, &self.content, style)
        } else {
            create::site_budget(&mut rng, &self.content, pos.plane, strong, style)
        };
        self.raise_lair(pos, feature, budget, &mut rng);
        Ok(())
    }

    /// A lair of the budget stands on the square, in place of what was there.
    pub fn raise_lair(
        &mut self,
        pos: Position,
        feature: crate::map::FeatureId,
        budget: i32,
        rng: &mut rand_pcg::Pcg64Mcg,
    ) {
        self.raise_lair_of(pos, feature, None, budget, rng);
    }

    /// Its guards are of the realm, or of one that suits the site.
    pub(crate) fn raise_lair_of(
        &mut self,
        pos: Position,
        feature: crate::map::FeatureId,
        realm: Option<Realm>,
        budget: i32,
        rng: &mut rand_pcg::Pcg64Mcg,
    ) {
        use crate::feature::def::FeatureKind;
        use crate::feature::lair::create;
        let Some(def) = self.content.features.try_get(feature) else {
            return;
        };
        let (kind, site) = (def.kind, create::site_type(def));
        let style = self.lair_style();
        let guards = if style.stronger {
            self.content
                .settings
                .level(self.settings.basic.difficulty)
                .map_or(100, |l| l.stronger_guard_percent)
        } else {
            i32::from(self.settings.world.lair_guard_percent)
        };
        let treasure = i32::from(self.settings.world.lair_treasure_percent);
        let plane = if kind == FeatureKind::Tower {
            Plane::Arcanus
        } else {
            pos.plane
        };
        let (lair, guards) = create::create(
            rng,
            &self.content,
            plane,
            site,
            realm,
            budget,
            guards,
            treasure,
            style,
        );
        self.clear_for(pos, Some(kind));
        self.spawn_feature(crate::feature::entity::Placement {
            at: pos,
            feature,
            node: None,
            lair: Some(lair),
            guards,
        });
    }

    pub fn cheat_remove_lair(&mut self, pos: Position) -> bool {
        let Some(site) = self.map.as_ref().and_then(|m| m.feature_entity(pos)) else {
            return false;
        };
        if !self.ecs.satisfies::<&crate::feature::lair::Lair>(site) {
            return false;
        }
        self.despawn_feature(site);
        true
    }

    pub fn cheat_hire_hero(
        &mut self,
        player: PlayerId,
        kind: usize,
        at: Option<Position>,
    ) -> Result<hecs::Entity, String> {
        if let Some(at) = at {
            let on_map = self.map.as_ref().is_some_and(|m| {
                i64::from(at.x) < i64::from(m.width()) && i64::from(at.y) < i64::from(m.height())
            });
            if !on_map {
                return Err(format!("{at:?} is not on the map"));
            }
        }
        let at = at
            .or_else(|| self.wizard(player).and_then(|w| w.fortress()))
            .or_else(|| {
                self.economy()
                    .cities_of(player)
                    .first()
                    .map(|&(_, pos)| pos)
            })
            .ok_or("that wizard has no fortress or city to arrive in")?;
        self.spawn_hero(player, at, kind)
            .map_err(|e| format!("{e:?}"))
    }

    pub fn cheat_reroll_hero(&mut self, kind: usize, rng: &mut GameRng) -> Result<(), String> {
        let hero = self.units().hero_entity(kind).ok_or("no such hero")?;
        let name = self
            .ecs
            .get::<&crate::hero::Hero>(hero)
            .map_err(|_| "no such hero")?
            .name
            .clone();
        let template = self
            .content
            .rules
            .hero_templates
            .get(kind)
            .ok_or("no such hero")?;
        let mut rolled =
            crate::hero::kind::roll_one(rng, &self.content.rules, &self.names, kind, template);
        rolled.name = name;
        self.put(hero, rolled);
        Ok(())
    }
}
