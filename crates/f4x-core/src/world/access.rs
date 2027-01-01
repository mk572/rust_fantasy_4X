//! The one API other crates use; the world's state is private.

use crate::city::economy::{Buildings, CityRace, Farmers, Population};
use crate::map::{Map, Position};
use crate::player::PlayerId;
use crate::spell::global_enchantment::GlobalEffect;
use f4x_def::content::Content;
use f4x_def::half_int::HalfInt;

use crate::rules::{BuildingId, RaceId, SpellId};
use crate::unit::task::Role;
use crate::unit::{Experience, Hurt, Order};
use crate::world::rng::GameRng;
use crate::world::World;

impl World {
    /// Shared: a `clone` of it is another handle and not a copy (`Content::copy_to_change` is one).
    pub fn content(&self) -> &std::sync::Arc<Content> {
        &self.content
    }

    pub fn shared_content(&self) -> std::sync::Arc<Content> {
        self.content.clone()
    }

    pub fn map(&self) -> Option<&Map> {
        self.map.as_ref()
    }

    pub fn is_explored(&self, player: PlayerId, at: Position) -> bool {
        self.fog.is_explored(player, at.plane, at.x, at.y)
    }

    pub fn explored_corners(&self, player: PlayerId, at: Position) -> u8 {
        self.fog.corners(player, at.plane, at.x, at.y)
    }

    pub fn explored_squares(&self, player: PlayerId) -> usize {
        crate::map::Plane::all()
            .map(|pl| self.fog.explored_count(player, pl))
            .sum()
    }

    pub fn map_news(&self, from: PlayerId, to: PlayerId) -> usize {
        self.fog.news(from, to)
    }

    pub fn events(&self) -> &crate::world_event::Events {
        &self.events
    }

    pub fn city_name(&self, city: hecs::Entity) -> Option<String> {
        self.ecs
            .get::<&crate::city::City>(city)
            .map(|c| c.name.clone())
            .ok()
    }

    pub fn city_race(&self, city: hecs::Entity) -> Option<RaceId> {
        self.ecs.get::<&CityRace>(city).map(|r| r.0).ok()
    }

    pub fn city_population(&self, city: hecs::Entity) -> Population {
        self.ecs
            .get::<&Population>(city)
            .map(|p| *p)
            .unwrap_or_default()
    }

    pub fn city_conquered(&self, city: hecs::Entity) -> bool {
        self.ecs
            .get::<&crate::city::conquest::Conquered>(city)
            .is_ok()
    }

    pub fn city_farmers(&self, city: hecs::Entity) -> u32 {
        self.ecs.get::<&Farmers>(city).map_or(0, |f| f.0)
    }

    pub fn city_position(&self, city: hecs::Entity) -> Option<Position> {
        self.ecs.get::<&Position>(city).map(|p| *p).ok()
    }

    pub fn city_buildings(&self, city: hecs::Entity) -> Vec<BuildingId> {
        self.ecs
            .get::<&Buildings>(city)
            .map(|b| b.0.clone())
            .unwrap_or_default()
    }

    pub fn unit_has_order(&self, unit: hecs::Entity) -> bool {
        crate::unit::ledger::has_order(&self.ecs, unit)
    }

    pub fn unit_order(&self, unit: hecs::Entity) -> Option<Order> {
        crate::unit::ledger::order_of(&self.ecs, unit)
    }

    pub fn unit_destination(&self, unit: hecs::Entity) -> Option<crate::map::Position> {
        match self.unit_order(unit)? {
            Order::GoTo(path) => path.last().copied(),
            Order::Road(work) => Some(work.rest.last().copied().unwrap_or(work.at)),
        }
    }

    pub fn unit_building_road(&self, unit: hecs::Entity) -> bool {
        matches!(self.unit_order(unit), Some(Order::Road(_)))
    }

    pub fn player_tasks(&self, player: PlayerId) -> crate::unit::ledger::TasksRef<'_> {
        use crate::unit::ledger::{ArmyLedger, TasksRef};
        self.player_entity(player)
            .and_then(|owner| self.ecs.get::<&ArmyLedger>(owner).ok())
            .map_or_else(|| TasksRef::Nobody(Default::default()), TasksRef::Held)
    }

    pub fn unit_waits_on_task(&self, unit: hecs::Entity) -> bool {
        let Some(owner) = self.units().unit_owner(unit) else {
            return false;
        };
        let serial = self.units().serial_of(unit);
        let tasks = self.player_tasks(owner);
        tasks.roles.boarding_of(serial).is_some()
            || tasks.roles.is(serial, Role::Escort)
            || tasks.roles.is(serial, Role::Bridge)
            || tasks.roles.role_of(serial).is_some_and(Role::is_transport)
    }

    pub fn unit_is_idle(&self, unit: hecs::Entity) -> bool {
        self.units().unit_moves_left(unit) > 0
            && self.units().unit_standby(unit).is_none()
            && !self.unit_has_order(unit)
            && !self.unit_waits_on_task(unit)
    }

    #[doc(hidden)]
    pub fn component<T: hecs::Component>(&self, entity: hecs::Entity) -> Option<hecs::Ref<'_, T>> {
        self.ecs.get::<&T>(entity).ok()
    }

    #[doc(hidden)]
    pub fn entity_exists(&self, entity: hecs::Entity) -> bool {
        self.ecs.contains(entity)
    }

    #[doc(hidden)]
    pub fn entity_count(&self) -> usize {
        self.ecs.len() as usize
    }

    pub fn set_content(&mut self, content: impl Into<std::sync::Arc<Content>>) {
        let content = content.into();
        self.content = content.loaded.clone().unwrap_or(content);
        if let Some(settings) = self.content.settings.default_game() {
            self.settings = settings;
        }
    }

    pub fn set_names(&mut self, names: f4x_def::names::NameBundle) {
        self.names = names;
    }

    pub fn names(&self) -> &f4x_def::names::NameBundle {
        &self.names
    }

    pub fn city_name_for(&self, race: crate::rules::RaceId, index: usize) -> String {
        let def = self.content.rules.races.get(race);
        self.names.city(def.num, &def.id, index)
    }

    pub fn set_map(&mut self, map: Map) {
        self.map = Some(map);
        self.despawn_all_features();
    }

    pub fn begin_world(
        settings: crate::world::setting::GameSettings,
        content: &std::sync::Arc<Content>,
        names: f4x_def::names::NameBundle,
        map: Map,
        placements: Vec<crate::feature::entity::Placement>,
    ) -> World {
        let mut world = World::new();
        world.set_content(content.clone());
        world.settings = settings;
        world.apply_content_settings();
        world.names = names;
        world.set_map(map);
        world.spawn_features(placements);
        world.add_race_players();
        world
    }

    pub fn restrict_view(&mut self, player: PlayerId, centre: Position, radius: HalfInt) {
        self.fog.forget(player);
        self.fog.explore(
            player,
            centre,
            radius,
            self.settings.basic.diagonal_extra_cost,
        );
    }

    pub fn scenario_set_experience(&mut self, unit: hecs::Entity, xp: u32) {
        self.put(unit, Experience(xp));
    }

    pub fn scenario_set_hero_abilities(
        &mut self,
        unit: hecs::Entity,
        ids: &[crate::rules::Ability],
    ) {
        if let Ok(mut hero) = self.ecs.get::<&mut crate::hero::Hero>(unit) {
            hero.abilities = f4x_def::hero::HeroAbilities::from_ids(ids);
        }
    }

    pub fn scenario_make_hero(&mut self, hero: crate::hero::Hero) -> hecs::Entity {
        self.make_hero(hero, crate::hero::HeroState::Free, 0)
    }

    /// The player's own hero of the type arrives, as a summoning of one brings it.
    pub fn scenario_spawn_own_hero(
        &mut self,
        player: PlayerId,
        at: Position,
        kind: usize,
    ) -> Option<hecs::Entity> {
        let mut rng = GameRng::new(u64::from(player.0));
        self.spawn_own_hero(player, at, kind, &mut rng).ok()
    }

    pub fn scenario_level_bonus(&mut self, player: PlayerId, bonus: usize) {
        if bonus >= 1 {
            if let Some(mut w) = self.wizard_mut(player) {
                w.get_mut::<crate::wizard::sheet::Retorts>()
                    .0
                    .insert(crate::wizard::magic::Retort::new(1 /* warlord */));
            }
        }
        if bonus >= 2 {
            if let Some(crusade) = GlobalEffect::Crusade.spell_in(&self.content.rules) {
                self.add_global(player, crusade);
            }
        }
    }

    pub fn scenario_change_settings(
        &mut self,
        change: impl FnOnce(&mut crate::world::setting::GameSettings),
    ) {
        change(&mut self.settings);
        self.apply_content_settings();
    }

    pub fn scenario_set_hurt(&mut self, unit: hecs::Entity, hurt: u32) {
        self.put(unit, Hurt(hurt));
    }

    pub fn scenario_set_weapon_quality(&mut self, unit: hecs::Entity, quality: u8) {
        self.put(unit, crate::unit::WeaponQuality(quality));
    }

    pub fn scenario_clear_production(&mut self, city: hecs::Entity) {
        let mut p = self.economy().city_production(city);
        p.item = None;
        self.put(city, p);
        self.strip::<crate::city::production::BuildQueue>(city);
    }

    pub fn scenario_set_citizens(&mut self, city: hecs::Entity, figures: u32) {
        self.change_population(city, |p| p.figures = figures);
    }

    pub fn scenario_grow_outpost(
        &mut self,
        city: hecs::Entity,
        rng: &mut crate::world::rng::GameRng,
    ) {
        self.grow_outpost(city, rng);
    }

    pub fn scenario_make_outpost(&mut self, city: hecs::Entity, tens: u32) {
        self.change_population(city, |p| {
            p.figures = 0;
            p.tens = tens;
        });
    }

    pub fn scenario_enchant_unit(&mut self, unit: hecs::Entity, spell: SpellId, caster: PlayerId) {
        self.add_unit_enchantment(unit, spell, caster);
    }

    pub fn scenario_disillusion(
        &mut self,
        city: hecs::Entity,
        by: PlayerId,
        strength: u32,
        rng: &mut crate::world::rng::GameRng,
    ) -> u32 {
        self.disillusion(city, by, strength, rng)
    }

    pub fn scenario_enchant_city(&mut self, city: hecs::Entity, spell: SpellId, caster: PlayerId) {
        self.add_city_enchantment(city, spell, caster);
    }

    /// The spell takes effect on the city, without its price.
    pub fn scenario_cast_on_city(
        &mut self,
        player: PlayerId,
        spell: SpellId,
        city: hecs::Entity,
        rng: &mut crate::world::rng::GameRng,
    ) -> Vec<crate::world::Event> {
        let target = crate::rules::exec::Target::City(city);
        self.resolve_cast(player, spell, Some(target), rng)
    }

    /// A wizard begins the game with a global enchantment known and cast.
    pub fn start_with_global(&mut self, player: PlayerId, spell: SpellId) {
        let content = std::sync::Arc::clone(&self.content);
        if let Some(mut wizard) = self.wizard_mut(player) {
            wizard.learn(&content, spell);
        }
        if !self.has_global(player, spell) {
            self.add_global(player, spell);
        }
    }

    pub fn scenario_add_global(&mut self, player: PlayerId, spell: SpellId) {
        self.add_global(player, spell);
    }

    pub fn scenario_learn(&mut self, player: PlayerId, spell: SpellId) {
        let content = self.shared_content();
        if let Some(mut w) = self.wizard_mut(player) {
            w.learn(&content, spell);
        }
    }

    pub fn scenario_set_research(&mut self, player: PlayerId, spell: SpellId) {
        let content = self.shared_content();
        if let Some(mut w) = self.wizard_mut(player) {
            let remaining = w.view().research_cost(&content, spell);
            *w.get_mut::<crate::wizard::sheet::Research>() = crate::wizard::sheet::Research {
                spell: Some(spell),
                remaining,
            };
        }
    }

    pub fn scenario_age_wars(&mut self, rounds: i64) {
        self.diplomacy.age_wars(rounds);
    }

    pub fn scenario_casting(&mut self, player: PlayerId, spell: SpellId, owed: i32) {
        if let Some(mut w) = self.wizard_mut(player) {
            w.clear_casting();
        }
        self.begin_casting(player, spell, owed);
    }

    pub fn scenario_casting_with(
        &mut self,
        player: PlayerId,
        spell: SpellId,
        owed: i32,
        extra: i32,
    ) {
        if let Some(mut w) = self.wizard_mut(player) {
            w.clear_casting();
        }
        self.begin_casting_with(player, spell, owed, extra);
    }

    pub fn scenario_set_casting_skill(&mut self, player: PlayerId, skill: i32) {
        if let Some(mut w) = self.wizard_mut(player) {
            w.get_mut::<crate::wizard::sheet::Skill>().points =
                crate::wizard::magic::skill_points_for(skill, 0);
        }
    }

    pub fn scenario_set_safe_flee(&mut self, safe: bool) {
        self.settings.rules.safe_flee = crate::world::setting::Split::both(safe);
    }

    pub fn scenario_start_event(&mut self, event: crate::world_event::EventKind) {
        self.events.start(event, None, None);
    }

    pub fn round(&self) -> u32 {
        self.round.get()
    }

    pub fn set_round(&self, round: u32) {
        self.round.set(round);
    }

    pub fn scenario_reckon_tally(&mut self, round: u32) {
        self.reckon_tally(round);
    }

    pub fn scenario_found_city(
        &mut self,
        owner: PlayerId,
        pos: Position,
        name: &str,
        race: Option<crate::rules::RaceId>,
        figures: u32,
    ) -> hecs::Entity {
        self.found_city(crate::city::growth::Founding::bare(
            owner,
            pos,
            name.into(),
            race,
            figures,
        ))
    }

    pub fn scenario_set_capital_race(
        &mut self,
        owner: PlayerId,
        race: Option<crate::rules::RaceId>,
    ) {
        self.wizard_set(owner, crate::wizard::entity::CapitalRace(race));
    }

    pub fn scenario_set_moves_left(&mut self, unit: hecs::Entity, moves: HalfInt) {
        self.put(unit, crate::unit::MovesLeft(moves));
    }

    pub fn scenario_set_road(&mut self, at: crate::map::Position, road: bool) {
        if let Some(map) = self.map.as_mut() {
            map.plane_mut(at.plane).set_road(at.x, at.y, road);
        }
    }

    pub fn scenario_board(&mut self, unit: hecs::Entity, ship: hecs::Entity) {
        let serial = self.units().serial_of(ship);
        self.put(unit, crate::unit::transport::Aboard(serial));
    }

    pub fn scenario_set_terrain(
        &mut self,
        at: crate::map::Position,
        terrain: crate::map::TerrainId,
    ) {
        if let Some(map) = self.map.as_mut() {
            map.plane_mut(at.plane).set(at.x, at.y, terrain);
        }
    }

    pub fn scenario_corrupt(&mut self, at: crate::map::Position) {
        self.corrupt(at);
    }

    pub fn scenario_enchant_roads(&mut self, at: crate::map::Position) {
        self.enchant_roads(at);
    }

    pub fn scenario_remove_unit(&mut self, unit: hecs::Entity) {
        self.remove_unit(unit, crate::hero::Fate::Released);
    }

    pub fn scenario_set_building(&mut self, city: hecs::Entity, building: BuildingId, built: bool) {
        if let Ok(mut b) = self.ecs.get::<&mut Buildings>(city) {
            b.0.retain(|&x| x != building);
            if built {
                b.0.push(building);
            }
        }
    }
}
