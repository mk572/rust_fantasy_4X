//! The game's side of heroes; every unit leaving the game goes through here.

use crate::hero::kind::{self, Class, Standing};
use crate::hero::Hero;
use crate::hero::HeroError;
use crate::hero::{Fate, HeroState};
use crate::map::Position;
use crate::player::{Owner, PlayerId};
use crate::unit::{Experience, Hurt, MovesLeft, Unit, UnitView};
use crate::world::rng::GameRng;
use crate::world::serial::Serial;

use crate::rules::Realm;
use crate::world::{Event, World};

impl UnitView<'_> {
    pub fn all_heroes(&self) -> Vec<hecs::Entity> {
        let mut out: Vec<hecs::Entity> = self
            .ecs
            .query::<(hecs::Entity, &Hero)>()
            .iter()
            .map(|(e, _)| e)
            .collect();
        out.sort_by_key(|&e| {
            self.ecs
                .get::<&Hero>(e)
                .map_or((usize::MAX, None), |h| (h.kind, h.of.map(|p| p.0)))
        });
        out
    }

    pub fn heroes(&self, player: PlayerId) -> Vec<hecs::Entity> {
        let Some(player) = crate::player::find_entity(self.ecs, player) else {
            return Vec::new();
        };
        self.all_heroes()
            .into_iter()
            .filter(|&e| self.ecs.get::<&Owner>(e).is_ok_and(|o| o.0 == player))
            .collect()
    }

    /// The hero of the type in the game's one pool: not a wizard's own.
    pub fn hero_entity(&self, kind: usize) -> Option<hecs::Entity> {
        self.all_heroes().into_iter().find(|&e| {
            self.ecs
                .get::<&Hero>(e)
                .is_ok_and(|h| h.kind == kind && h.of.is_none())
        })
    }

    /// The player's own hero of the type, if it has ever come.
    pub fn own_hero(&self, player: PlayerId, kind: usize) -> Option<hecs::Entity> {
        self.all_heroes().into_iter().find(|&e| {
            self.ecs
                .get::<&Hero>(e)
                .is_ok_and(|h| h.kind == kind && h.of == Some(player))
        })
    }

    /// The hero of the type a player deals with: their own, or the one there is in the game.
    pub fn hero_for(&self, player: PlayerId, kind: usize) -> Option<hecs::Entity> {
        self.own_hero(player, kind)
            .or_else(|| self.hero_entity(kind))
    }

    /// The records as a summoning finds them for a player: a hero that may stray is free to
    /// come until the player has it.
    pub(crate) fn summon_states(&self, player: PlayerId) -> Vec<HeroState> {
        let mut states = self.hero_states();
        for (kind, state) in states.iter_mut().enumerate() {
            let strays = self
                .content
                .rules
                .hero_templates
                .get(kind)
                .and_then(|t| t.maker.as_ref())
                .is_some_and(|m| m.strayed.is_some());
            if strays {
                *state = self
                    .own_hero(player, kind)
                    .and_then(|h| self.hero_state(h))
                    .unwrap_or(HeroState::Free);
            }
        }
        states
    }

    pub fn hero_state(&self, hero: hecs::Entity) -> Option<HeroState> {
        self.ecs.get::<&HeroState>(hero).ok().map(|s| *s)
    }

    pub fn hero_states(&self) -> Vec<HeroState> {
        let mut states = vec![HeroState::Gone; self.content.rules.hero_templates.len()];
        for e in self.all_heroes() {
            if let (Ok(h), Some(state)) = (self.ecs.get::<&Hero>(e), self.hero_state(e)) {
                if let Some(slot) = states.get_mut(h.kind).filter(|_| h.of.is_none()) {
                    *slot = state;
                }
            }
        }
        states
    }

    pub fn hero_xp(&self, hero: hecs::Entity) -> u32 {
        self.ecs.get::<&Experience>(hero).map_or(0, |x| x.0)
    }

    pub fn hero_type_name(&self, kind: usize) -> Option<String> {
        self.hero_name(self.hero_entity(kind)?)
    }

    pub fn hero_units(&self, player: PlayerId) -> Vec<hecs::Entity> {
        self.heroes(player)
            .into_iter()
            .filter(|&h| self.ecs.get::<&Unit>(h).is_ok())
            .collect()
    }

    pub fn hero_mana(&self, unit: hecs::Entity) -> i32 {
        let Ok(hero) = self.ecs.get::<&Hero>(unit) else {
            return 0;
        };
        if hero.casting_skill == 0 {
            return hero.shape.mana;
        }
        let mana_base = self
            .content
            .rules
            .hero_templates
            .get(hero.kind)
            .map_or(0, |t| t.mana_base);
        let base = self.content.rules.config.wizard.hero_mana(
            i32::from(hero.casting_skill),
            self.unit_level(unit) as i32,
            mana_base,
        );
        let items: i32 = self
            .items()
            .carried(unit)
            .iter()
            .map(|(_, i)| i.bonus.spell_skill)
            .sum();
        let given = f4x_def::rules::stats::compute(
            f4x_def::rules::Stat::CasterMana,
            0,
            &self.modifiers_shared(unit),
        );
        base + items + hero.shape.mana + given
    }

    pub fn hero_name(&self, unit: hecs::Entity) -> Option<String> {
        self.ecs.get::<&Hero>(unit).ok().map(|h| h.name.clone())
    }

    pub fn hero_gender(&self, unit: hecs::Entity) -> f4x_def::text::Gender {
        self.hero_kind(unit)
            .and_then(|k| self.content.rules.hero_templates.get(k))
            .map_or_else(Default::default, |t| t.gender)
    }

    pub fn hero_kind(&self, hero: hecs::Entity) -> Option<usize> {
        self.ecs.get::<&Hero>(hero).ok().map(|h| h.kind)
    }

    pub fn hero_standing(&self, player: PlayerId) -> Standing {
        let magic = self.wizard(player);
        let retorts = || {
            let held = magic.as_ref().into_iter().flat_map(|m| m.retorts());
            held.filter_map(|r| self.content.rules.retorts.try_get(r))
        };
        let unknown_reject = if retorts().any(|d| d.takes_unknown_heroes) {
            0
        } else {
            let own: u32 = retorts().map(|d| d.unknown_hero_reject_percent).sum();
            self.content.rules.config.offer.unknown_hero_reject_percent + own
        };
        Standing {
            fame: self.fame(player),
            unknown_reject,
            books: Realm::ALL.map(|realm| magic.as_ref().map_or(0, |m| m.books_in(realm))),
        }
    }

    pub fn hero_hire_price(&self, player: PlayerId, kind: usize) -> Option<i32> {
        let rules = &self.content.rules;
        let hero = self.hero_for(player, kind)?;
        let unit = kind::unit_of(rules, kind)?;
        let cost = rules.units.get(unit).hero.as_ref()?.hire_cost as i32;
        let level = kind::level_of(rules, unit, self.hire_xp(player, kind, hero));
        let percent = self.wizard(player).map_or(100, |m| {
            m.stat(rules, crate::rules::Stat::HireCostPercent, 100)
        });
        let level = if self.hires_level_free(player) {
            0
        } else {
            level
        };
        Some(kind::hire_cost(rules, cost, level, percent))
    }

    pub(crate) fn hires_level_free(&self, player: PlayerId) -> bool {
        self.wizard(player).is_some_and(|w| {
            w.retorts()
                .iter()
                .filter_map(|&r| self.content.rules.retorts.try_get(r))
                .any(|d| d.hire_level_free)
        })
    }

    fn hire_xp(&self, player: PlayerId, kind: usize, hero: hecs::Entity) -> u32 {
        let kept = self.hero_xp(hero);
        let base = self.wizard(player).map_or(0, |w| {
            w.retorts()
                .iter()
                .filter_map(|&r| self.content.rules.retorts.try_get(r))
                .map(|d| d.hero_base_levels)
                .max()
                .unwrap_or(0)
        }) as usize;
        let gained = self.wizard(player).map_or(0, |w| w.hero_gain(kind));
        let rules = &self.content.rules;
        let Some(path) = kind::unit_of(rules, kind)
            .and_then(|u| rules.units.get(u).level_path)
            .map(|p| rules.level_paths.get(p))
        else {
            return kept;
        };
        if gained == 0 && base == 0 {
            return kept;
        }
        let stands = path.levels.iter().rposition(|l| l.xp <= kept).unwrap_or(0);
        let level = stands.max(base) + gained as usize;
        let reached = path.levels.get(level).or_else(|| path.levels.last());
        kept.max(reached.map_or(0, |l| l.xp))
    }

    pub fn raised_xp(&self, kind: usize, xp: u32, levels: usize) -> u32 {
        let rules = &self.content.rules;
        let Some(path) = kind::unit_of(rules, kind)
            .and_then(|u| rules.units.get(u).level_path)
            .map(|p| rules.level_paths.get(p))
        else {
            return xp;
        };
        let level = path.levels.iter().rposition(|l| l.xp <= xp).unwrap_or(0) + levels;
        let reached = path.levels.get(level).or_else(|| path.levels.last());
        xp.max(reached.map_or(0, |l| l.xp))
    }

    pub fn hero_kept_level(&self, kind: usize) -> usize {
        let rules = &self.content.rules;
        match (self.hero_entity(kind), kind::unit_of(rules, kind)) {
            (Some(hero), Some(unit)) => kind::level_of(rules, unit, self.hero_xp(hero)),
            _ => 0,
        }
    }
}

impl World {
    pub(crate) fn grow_waiting_heroes(&mut self, player: PlayerId, rng: &mut GameRng) {
        let turn = self.turn_progress();
        let Some(growth) = self.wizard(player).and_then(|w| {
            w.retorts()
                .iter()
                .filter_map(|&r| self.content.rules.retorts.try_get(r))
                .find_map(|d| d.hero_growth)
        }) else {
            return;
        };
        let top = turn.clamp(growth.roll_min.max(1), growth.roll_max.max(1));
        let kind = rng.roll(top) as usize;
        if kind >= self.content.rules.hero_templates.len() {
            return;
        }
        let cap = growth.cap_base + turn / growth.cap_turns.max(1);
        if let Some(entity) = self
            .player_index
            .get(&player)
            .and_then(|&e| crate::wizard::entity::of_player(&self.ecs, e))
        {
            crate::wizard::sheet::WizardMut::new(&mut self.ecs, entity).grow_hero(kind, cap);
        }
    }

    pub fn hero_casting_skill(&self, player: PlayerId) -> i32 {
        let Some(fortress) = self.wizard(player).and_then(|w| w.fortress()) else {
            return 0;
        };
        let share = self.content.rules.config.wizard.hero_fortress_share.max(1);
        self.units()
            .hero_units(player)
            .into_iter()
            .filter(|&h| self.units().unit_position(h) == Some(fortress))
            .map(|h| self.units().hero_mana(h) / share)
            .sum()
    }

    pub fn add_hero(&mut self, kind: usize, rng: &mut GameRng) -> Option<hecs::Entity> {
        let template = self.content.rules.hero_templates.get(kind)?;
        if template.class == crate::rules::HeroClass::Each {
            return None;
        }
        let hero = kind::roll_one(rng, &self.content.rules, &self.names, kind, template);
        Some(self.make_hero(hero, HeroState::Free, 0))
    }

    pub(crate) fn make_hero(&mut self, hero: Hero, state: HeroState, xp: u32) -> hecs::Entity {
        let serial = self.take_serial();
        self.make_hero_with(serial, hero, state, xp)
    }

    pub(crate) fn make_hero_with(
        &mut self,
        serial: Serial,
        hero: Hero,
        state: HeroState,
        xp: u32,
    ) -> hecs::Entity {
        self.ecs.spawn((serial, hero, state, Experience(xp)))
    }

    /// The level a waiting hero stands at goes up by one, no higher than `top` (1 is the first).
    pub(crate) fn grow_unpaid_hero(&mut self, player: PlayerId, kind: usize, top: u32) {
        let base = self.wizard(player).map_or(0, |w| {
            w.retorts()
                .iter()
                .filter_map(|&r| self.content.rules.retorts.try_get(r))
                .map(|d| d.hero_base_levels)
                .max()
                .unwrap_or(0)
        });
        let cap = top.saturating_sub(1 + base);
        if let Some(entity) = self
            .player_index
            .get(&player)
            .and_then(|&e| crate::wizard::entity::of_player(&self.ecs, e))
        {
            crate::wizard::sheet::WizardMut::new(&mut self.ecs, entity).grow_hero(kind, cap);
        }
    }

    pub fn pick_hero(
        &mut self,
        player: PlayerId,
        zero_cost: bool,
        class: Class,
        rng: &mut GameRng,
    ) -> Option<usize> {
        let standing = self.units().hero_standing(player);
        let states = self.units().hero_states();
        kind::pick(
            rng,
            &self.content.rules,
            &states,
            &standing,
            zero_cost,
            class,
        )
    }

    pub fn spawn_hero(
        &mut self,
        player: PlayerId,
        pos: Position,
        kind: usize,
    ) -> Result<hecs::Entity, HeroError> {
        if let Some(own) = self.units().own_hero(player, kind) {
            self.spawn_hero_entity(player, pos, kind, own)?;
            self.shape_hero(own);
            return Ok(own);
        }
        let entity = self.units().hero_entity(kind).ok_or(HeroError::Unknown)?;
        self.spawn_hero_entity(player, pos, kind, entity)
    }

    /// Brings the player's own hero of the type, new or again.
    pub(crate) fn spawn_own_hero(
        &mut self,
        player: PlayerId,
        pos: Position,
        kind: usize,
        rng: &mut GameRng,
    ) -> Result<hecs::Entity, HeroError> {
        let entity = self.meet_own_hero(player, kind, rng)?;
        self.spawn_hero_entity(player, pos, kind, entity)?;
        self.shape_hero(entity);
        Ok(entity)
    }

    /// The player's own hero of the type, rolled now if they have none yet.
    pub(crate) fn meet_own_hero(
        &mut self,
        player: PlayerId,
        kind: usize,
        rng: &mut GameRng,
    ) -> Result<hecs::Entity, HeroError> {
        Ok(match self.units().own_hero(player, kind) {
            Some(e) => e,
            None => {
                let template = self
                    .content
                    .rules
                    .hero_templates
                    .get(kind)
                    .ok_or(HeroError::Unknown)?;
                let mut hero =
                    kind::roll_one(rng, &self.content.rules, &self.names, kind, template);
                hero.of = Some(player);
                self.make_hero(hero, HeroState::Free, 0)
            }
        })
    }

    fn spawn_hero_entity(
        &mut self,
        player: PlayerId,
        pos: Position,
        kind: usize,
        entity: hecs::Entity,
    ) -> Result<hecs::Entity, HeroError> {
        if !matches!(
            self.units().hero_state(entity),
            Some(HeroState::Free | HeroState::Dead)
        ) {
            return Err(HeroError::NotAvailable);
        }
        let xp = self.units().hire_xp(player, kind, entity);
        self.serve_hero(entity, player, pos)?;
        self.put(entity, Experience(xp));
        for (_, offers) in self
            .ecs
            .query::<(hecs::Entity, &mut crate::player::Offers)>()
            .iter()
        {
            offers.0.retain(
                |o| !matches!(o, crate::player::offer::Offer::Hero { kind: k, .. } if *k == kind),
            );
        }
        Ok(entity)
    }

    pub fn scenario_spawn_hero_copy(
        &mut self,
        player: PlayerId,
        pos: Position,
        hero: Hero,
    ) -> Result<hecs::Entity, HeroError> {
        let entity = self.make_hero(hero, HeroState::Free, 0);
        self.serve_hero(entity, player, pos)?;
        Ok(entity)
    }

    fn serve_hero(
        &mut self,
        entity: hecs::Entity,
        player: PlayerId,
        pos: Position,
    ) -> Result<(), HeroError> {
        let kind = self
            .ecs
            .get::<&Hero>(entity)
            .map_err(|_| HeroError::Unknown)?
            .kind;
        let unit = kind::unit_of(&self.content.rules, kind).ok_or(HeroError::Unknown)?;
        let owner = self.player_entity(player).ok_or(HeroError::Unknown)?;
        self.put_bundle(
            entity,
            (
                Owner(owner),
                Unit(unit),
                pos,
                Hurt(0),
                crate::item::entity::ItemSlots::default(),
            ),
        );
        let moves = self.units().unit_max_moves(entity);
        self.put(entity, MovesLeft(moves));
        self.put(entity, HeroState::Serving);
        crate::unit::ledger::enlist(&self.ecs, entity);
        let sight = self.units().unit_sight(entity);
        self.explore(player, pos, sight);
        Ok(())
    }

    fn release_body(&mut self, hero: hecs::Entity, state: HeroState) {
        crate::unit::ledger::strike(&self.ecs, hero);
        if let Some(at) = self.units().unit_position(hero) {
            self.occupancy.removed(hero, at);
        }
        crate::unit::strip_body(&mut self.ecs, hero);
        self.put(hero, state);
        debug_assert_eq!(
            self.ecs
                .entity(hero)
                .map(|e| e.component_types().count())
                .ok(),
            Some(4),
            "a released hero keeps a part of its body"
        );
    }

    pub(crate) fn remove_unit(&mut self, unit: hecs::Entity, fate: Fate) {
        self.remove_unit_to(unit, fate, None);
    }

    pub(crate) fn remove_unit_to(
        &mut self,
        unit: hecs::Entity,
        fate: Fate,
        heir: Option<PlayerId>,
    ) {
        let owner = self.units().unit_owner(unit);
        if self.ecs.get::<&Hero>(unit).is_err() {
            crate::unit::ledger::record(&self.ecs, unit, fate.into());
            self.despawn_with_spells(unit);
            return;
        }
        // 1.50 note 148.
        if self
            .ecs
            .get::<&HeroState>(unit)
            .is_ok_and(|state| *state != HeroState::Serving)
        {
            return;
        }
        if let (Fate::Slain, Some(owner)) = (fate, owner) {
            let takes = heir.unwrap_or(owner);
            if takes != crate::player::MONSTERS {
                self.pass_items(unit, takes);
            }
        }
        self.despawn_items_of(unit);
        self.despawn_spells_on(unit);
        crate::unit::ledger::record(&self.ecs, unit, fate.into());
        self.release_body(unit, fate.state());
    }

    pub(crate) fn pass_items(&mut self, unit: hecs::Entity, to: PlayerId) {
        let mut items = self.items().carried_entities(unit);
        items.sort_by_key(|(e, _)| (self.ecs.get::<&Serial>(*e).map(|s| *s).ok(), e.id()));
        let winner = self.player_entity(to);
        for (item, data) in items {
            let placed = self.place_item(to, item);
            let kept = placed != crate::item::armory::Placed::Lost;
            self.item_awards
                .extend(winner.map(|winner| (winner, data.name.clone(), kept)));
        }
    }

    pub(crate) fn drain_item_awards(&mut self) -> Vec<Event> {
        let mut events: Vec<Event> = Vec::new();
        for (player, name, kept) in std::mem::take(&mut self.item_awards) {
            let Some(player) = crate::player::id_of(&self.ecs, player) else {
                continue;
            };
            let found = events.iter_mut().find_map(|e| match e {
                Event::ItemsAwarded {
                    player: p,
                    items,
                    lost,
                } if *p == player => Some((items, lost)),
                _ => None,
            });
            match found {
                Some((items, lost)) => {
                    items.push(name);
                    *lost += u32::from(!kept);
                }
                None => events.push(Event::ItemsAwarded {
                    player,
                    items: vec![name],
                    lost: u32::from(!kept),
                }),
            }
        }
        events
    }
}
