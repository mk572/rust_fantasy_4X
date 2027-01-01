//! The game itself: [`World`] turns a [`Command`] into [`Event`]s.

pub(crate) mod access;
pub mod actor;
pub mod cheat;
pub mod command;
pub mod endgame;
pub mod event;
pub mod extras;
pub mod option_effect;
pub mod option_start;
pub mod rng;
pub mod save;
pub mod serial;
pub mod setting;
pub mod stable_ref;
pub mod tally;
#[cfg(any(test, feature = "testutil"))]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
pub mod testutil;
pub mod view;

use crate::world::rng::GameRng;
use crate::{battle, city, diplomacy, map, player, threat, unit, wizard, world, world_event};
use f4x_def::content;
use f4x_def::half_int::HalfInt;

pub use command::Command;
pub use event::{DispelSite, Event, LossCause, Rejection, Shortage};

pub const FIRST_ROUND: u32 = 1;

fn reject(r: Result<(), wizard::magic::MagicError>) -> Vec<Event> {
    match r {
        Ok(()) => Vec::new(),
        Err(e) => vec![Event::Rejected(Rejection::Magic(e))],
    }
}

fn events_or_reject(r: Result<Vec<Event>, wizard::magic::MagicError>) -> Vec<Event> {
    r.unwrap_or_else(|e| vec![Event::Rejected(Rejection::Magic(e))])
}

#[derive(Debug, Clone, Copy, Default)]
pub(crate) enum NetGoldMemo {
    #[default]
    Off,
    Empty,
    Known(player::PlayerId, f4x_def::half_int::HalfInt),
}

pub const MAP_LOCATIONS: u8 = 8;

pub struct World {
    pub(crate) ecs: hecs::World,
    pub(crate) map: Option<map::Map>,
    pub(crate) content: std::sync::Arc<content::Content>,
    pub(crate) names: f4x_def::names::NameBundle,
    pub(crate) monsters: hecs::Entity,
    pub(crate) player_index: std::collections::HashMap<player::PlayerId, hecs::Entity>,
    pub(crate) fog: map::fog::Fog,
    pub(crate) vision: std::cell::RefCell<map::vision::VisionCache>,
    pub(crate) net_gold_memo: std::cell::Cell<NetGoldMemo>,
    /// Which round it is; the game moves it on (`advance_round`).
    round: u32,
    pub(crate) tile_watch: Vec<map::Position>,
    pub(crate) occupancy: unit::occupancy::Occupancy,
    pub(crate) city_index: city::index::CityIndex,
    pub(crate) budget_parts: std::cell::RefCell<Option<player::finance::BudgetParts>>,
    pub(crate) tally: world::tally::RoundTally,
    pub(crate) extras: world::extras::Extras,
    pub(crate) next_serial: u64,
    pub(crate) settings: world::setting::GameSettings,
    pub(crate) battle_between: Option<(player::PlayerId, player::PlayerId)>,
    pub(crate) mastery: Option<player::PlayerId>,
    pub diplomacy: diplomacy::Diplomacy,
    pub(crate) events: world_event::Events,
    pub(crate) threat: threat::Threat,
    locations: Vec<(player::PlayerId, u8, map::Position)>,
    pub(crate) item_awards: Vec<(hecs::Entity, String, bool)>,
    pub(crate) override_log: Vec<String>,
    pub(crate) prefab_taken: Vec<crate::rules::ItemId>,
    pub(crate) confirmed: bool,
}

#[track_caller]
pub(crate) fn put_in<C: hecs::Component>(
    ecs: &mut hecs::World,
    entity: hecs::Entity,
    component: C,
) {
    let put = ecs.insert_one(entity, component);
    debug_assert!(
        put.is_ok(),
        "no such entity to give a component to: {put:?}"
    );
}

#[track_caller]
pub(crate) fn strip_in<C: hecs::Component>(ecs: &mut hecs::World, entity: hecs::Entity) {
    let taken = ecs.remove_one::<C>(entity);
    debug_assert!(
        !matches!(taken, Err(hecs::ComponentError::NoSuchEntity)),
        "no such entity to take a component off"
    );
}

/// Takes the entity out of the world. One that is gone already is what was asked for, and no failure.
pub(crate) fn despawn_in(ecs: &mut hecs::World, entity: hecs::Entity) {
    match ecs.despawn(entity) {
        Ok(()) | Err(hecs::NoSuchEntity) => {}
    }
}

#[track_caller]
pub(crate) fn put_bundle_in(
    ecs: &mut hecs::World,
    entity: hecs::Entity,
    bundle: impl hecs::DynamicBundle,
) {
    let put = ecs.insert(entity, bundle);
    debug_assert!(put.is_ok(), "no such entity to give components to: {put:?}");
}

impl Default for World {
    fn default() -> Self {
        Self::new()
    }
}

impl World {
    #[track_caller]
    pub(crate) fn put<C: hecs::Component>(&mut self, entity: hecs::Entity, component: C) {
        if let Some(&at) = (&component as &dyn std::any::Any).downcast_ref::<map::Position>() {
            self.watch_tile(at);
            let from = self.units().unit_position(entity);
            self.occupancy.moved(entity, from, at, &self.ecs);
        }
        if let Some(&player::Owner(owner)) = (&component as &dyn std::any::Any).downcast_ref() {
            self.city_index.owned_by(entity, owner);
        }
        let becomes_unit = std::any::TypeId::of::<C>() == std::any::TypeId::of::<unit::Unit>();
        put_in(&mut self.ecs, entity, component);
        if becomes_unit {
            if let Some(at) = self.units().unit_position(entity) {
                self.occupancy.moved(entity, None, at, &self.ecs);
            }
        }
    }

    #[track_caller]
    pub(crate) fn strip<C: hecs::Component>(&mut self, entity: hecs::Entity) {
        let id = std::any::TypeId::of::<C>();
        if id == std::any::TypeId::of::<map::Position>()
            || id == std::any::TypeId::of::<unit::Unit>()
        {
            if let Some(at) = self.units().unit_position(entity) {
                self.occupancy.removed(entity, at);
            }
        }
        strip_in::<C>(&mut self.ecs, entity);
    }

    #[track_caller]
    pub(crate) fn put_bundle(&mut self, entity: hecs::Entity, bundle: impl hecs::DynamicBundle) {
        let from = self.units().unit_position(entity);
        put_bundle_in(&mut self.ecs, entity, bundle);
        if let Some(to) = self.units().unit_position(entity) {
            if from != Some(to) {
                self.watch_tile(to);
                self.occupancy.moved(entity, from, to, &self.ecs);
            }
        }
    }

    pub fn new() -> Self {
        let mut ecs = hecs::World::new();
        let monsters = ecs.spawn((
            player::MONSTERS,
            player::PlayerKind::Monsters,
            unit::ledger::ArmyLedger::default(),
        ));
        Self {
            ecs,
            monsters,
            map: None,
            content: std::sync::Arc::default(),
            names: Default::default(),
            player_index: std::collections::HashMap::new(),
            fog: map::fog::Fog::default(),
            vision: Default::default(),
            net_gold_memo: Default::default(),
            round: FIRST_ROUND,
            tile_watch: Vec::new(),
            occupancy: Default::default(),
            city_index: Default::default(),
            budget_parts: Default::default(),
            tally: Default::default(),
            extras: Default::default(),
            next_serial: 1,
            settings: world::setting::GameSettings::default(),
            battle_between: None,
            mastery: None,
            diplomacy: diplomacy::Diplomacy::default(),
            events: world_event::Events::default(),
            threat: threat::Threat::default(),
            locations: Vec::new(),
            item_awards: Vec::new(),
            override_log: Vec::new(),
            prefab_taken: Vec::new(),
            confirmed: false,
        }
    }

    pub fn locations(&self, player: player::PlayerId) -> Vec<(u8, map::Position)> {
        let mut found: Vec<_> = self
            .locations
            .iter()
            .filter(|(who, _, at)| *who == player && self.on_map(*at))
            .map(|&(_, slot, at)| (slot, at))
            .collect();
        found.sort_by_key(|&(slot, _)| slot);
        found
    }

    pub fn keep_locations_of(&mut self, other: &World) {
        self.locations.clone_from(&other.locations);
    }

    pub fn save_location(&mut self, player: player::PlayerId, slot: u8, at: map::Position) -> bool {
        if slot >= MAP_LOCATIONS || !self.on_map(at) {
            return false;
        }
        self.locations
            .retain(|&(who, s, _)| !(who == player && s == slot));
        self.locations.push((player, slot, at));
        true
    }

    fn on_map(&self, at: map::Position) -> bool {
        self.map.as_ref().is_some_and(|m| {
            let plane = m.plane(at.plane);
            at.x < plane.width() && at.y < plane.height()
        })
    }

    pub fn settings(&self) -> &world::setting::GameSettings {
        &self.settings
    }

    pub fn can_found_city(&self, pos: map::Position) -> Result<(), city::FoundCityError> {
        let economy = self.economy();
        city::check_site(&economy, pos, || {
            economy.city_rows().iter().map(|row| row.at).collect()
        })
    }

    pub fn explore(&mut self, player: player::PlayerId, at: map::Position, sight: HalfInt) {
        if let (Some(map), true) = (self.map.as_ref(), self.fog.is_empty()) {
            self.fog = map::fog::Fog::new(map.width(), map.height());
        }
        self.fog
            .explore(player, at, sight, self.settings.basic.diagonal_extra_cost);
        self.contact_near(player, at, map::fog::squares_seen(sight));
    }

    pub fn player_kind(&self, id: player::PlayerId) -> Option<player::PlayerKind> {
        let e = self.player_entity(id)?;
        self.ecs.get::<&player::PlayerKind>(e).ok().map(|k| *k)
    }

    pub fn is_neutral_player(&self, id: player::PlayerId) -> bool {
        self.player_kind(id)
            .is_some_and(player::PlayerKind::is_neutral)
    }

    pub fn add_player(&mut self, id: player::PlayerId, name: impl Into<String>) -> hecs::Entity {
        debug_assert!(
            self.player_entity(id).is_none(),
            "player {id:?} is made twice"
        );
        let wizard = &self.content.rules.config.wizard;
        let e = self
            .ecs
            .spawn(player::bundle(id, wizard.start_tax_rate, wizard.start_gold));
        put_in(
            &mut self.ecs,
            e,
            player::PlayerKind::Wizard { human: false },
        );
        let w = self.ecs.spawn(wizard::entity::bundle(
            id,
            name.into(),
            e,
            self.content.rules.wizards.defs(),
        ));
        put_in(&mut self.ecs, e, player::WizardLink(w));
        self.player_index.insert(id, e);
        e
    }

    pub fn add_race_player(&mut self, race: crate::rules::RaceId) -> hecs::Entity {
        let id = player::race_player::race_player_id(race);
        debug_assert!(
            self.player_entity(id).is_none(),
            "player {id:?} is made twice"
        );
        let wizard = &self.content.rules.config.wizard;
        let e = self
            .ecs
            .spawn(player::bundle(id, wizard.start_tax_rate, wizard.start_gold));
        put_in(&mut self.ecs, e, player::PlayerKind::Race(race));
        self.player_index.insert(id, e);
        e
    }

    pub fn player(&self, id: player::PlayerId) -> Option<player::entity::Player<'_>> {
        Some(player::entity::Player::new(
            &self.ecs,
            self.player_entity(id)?,
            id,
        ))
    }

    pub fn wizard(&self, id: player::PlayerId) -> Option<wizard::entity::Wizard<'_>> {
        let w = wizard::entity::of_player(&self.ecs, self.player_entity(id)?)?;
        Some(wizard::entity::Wizard::new(&self.ecs, w))
    }

    pub fn wizard_mut(&mut self, id: player::PlayerId) -> Option<wizard::sheet::WizardMut<'_>> {
        let w = wizard::entity::of_player(&self.ecs, self.player_entity(id)?)?;
        Some(wizard::sheet::WizardMut::new(&mut self.ecs, w))
    }

    pub(crate) fn wizard_mut_with_rules(
        &mut self,
        id: player::PlayerId,
    ) -> Option<(wizard::sheet::WizardMut<'_>, &crate::rules::Rules)> {
        let w = wizard::entity::of_player(&self.ecs, self.player_entity(id)?)?;
        Some((
            wizard::sheet::WizardMut::new(&mut self.ecs, w),
            &self.content.rules,
        ))
    }

    pub fn add_fame(&mut self, id: player::PlayerId, change: i32) {
        if let Some(mut w) = self.wizard_mut(id) {
            let mut fame = w.get_mut::<wizard::sheet::Fame>();
            fame.0 = (fame.0 + change).max(0);
        }
    }

    pub fn set_fame(&mut self, id: player::PlayerId, fame: i32) {
        if let Some(mut w) = self.wizard_mut(id) {
            *w.get_mut::<wizard::sheet::Fame>() = wizard::sheet::Fame(fame);
        }
    }

    pub(crate) fn wizard_set<C: hecs::Component>(&mut self, id: player::PlayerId, value: C) {
        if let Some(w) = self
            .player_entity(id)
            .and_then(|p| wizard::entity::of_player(&self.ecs, p))
        {
            put_in(&mut self.ecs, w, value);
        }
    }

    pub(crate) fn set_owner(&mut self, thing: hecs::Entity, player: player::PlayerId) {
        if self.ecs.satisfies::<&unit::Unit>(thing) {
            self.change_sides(thing, player, unit::ledger::Departure::ChangedSides);
        } else if let Some(owner) = self.player_entity(player) {
            let before = self.ecs.get::<&player::Owner>(thing).map(|o| o.0).ok();
            if before != Some(owner) {
                self.strip::<city::production::BuildQueue>(thing);
            }
            self.put(thing, player::Owner(owner));
        }
    }

    pub(crate) fn change_sides(
        &mut self,
        unit: hecs::Entity,
        player: player::PlayerId,
        how: unit::ledger::Departure,
    ) {
        let Some(owner) = self.player_entity(player) else {
            return;
        };
        if self.units().unit_owner_entity(unit) == Some(owner) {
            return;
        }
        unit::ledger::record(&self.ecs, unit, how);
        unit::ledger::transfer(&mut self.ecs, unit, owner);
    }

    pub fn has_player(&self, id: player::PlayerId) -> bool {
        self.player_index.contains_key(&id)
    }

    pub fn player_entity(&self, id: player::PlayerId) -> Option<hecs::Entity> {
        if id == player::MONSTERS {
            return Some(self.monsters);
        }
        self.player_index.get(&id).copied()
    }

    pub fn player_component<C: hecs::Component>(
        &self,
        id: player::PlayerId,
    ) -> Option<hecs::Ref<'_, C>> {
        self.ecs.get::<&C>(self.player_entity(id)?).ok()
    }

    pub fn player_component_mut<C: hecs::Component>(
        &mut self,
        id: player::PlayerId,
    ) -> Option<&mut C> {
        let e = self.player_entity(id)?;
        self.ecs.query_one_mut::<&mut C>(e).ok()
    }

    pub fn treasury_mut(&mut self, id: player::PlayerId) -> Option<&mut player::Treasury> {
        self.player_component_mut(id)
    }

    /// The first of the humans.
    pub fn human(&self) -> Option<player::PlayerId> {
        self.humans().first().copied()
    }

    /// The people of the game, in the order of their numbers.
    pub fn humans(&self) -> Vec<player::PlayerId> {
        let mut humans: Vec<player::PlayerId> = self
            .ecs
            .query::<(&player::PlayerId, &player::PlayerKind)>()
            .iter()
            .filter(|(_, kind)| kind.is_human())
            .map(|(&id, _)| id)
            .collect();
        humans.sort();
        humans
    }

    pub fn is_human(&self, id: player::PlayerId) -> bool {
        self.player_component::<player::PlayerKind>(id)
            .is_some_and(|kind| kind.is_human())
    }

    pub fn set_human(&mut self, human: Option<player::PlayerId>) {
        self.set_humans(human.as_slice());
    }

    pub fn set_humans(&mut self, humans: &[player::PlayerId]) {
        for (_, (&id, kind)) in self
            .ecs
            .query_mut::<(hecs::Entity, (&player::PlayerId, &mut player::PlayerKind))>()
        {
            if let player::PlayerKind::Wizard { human: h } = kind {
                *h = humans.contains(&id);
            }
        }
    }

    pub fn ensure_human(&mut self, id: player::PlayerId) {
        if self.human().is_none() {
            self.set_human(Some(id));
        }
    }

    pub(crate) fn set_grand_vizier(&mut self, id: player::PlayerId, on: bool) {
        let Some(e) = self.player_entity(id) else {
            return;
        };
        if on {
            self.put(e, player::GrandVizier);
        } else {
            self.strip::<player::GrandVizier>(e);
        }
    }

    pub fn player_ids(&self) -> Vec<player::PlayerId> {
        let mut ids: Vec<_> = self.player_index.keys().copied().collect();
        ids.sort();
        ids
    }

    /// Which round it is. Nothing else says so: what can reach the world asks here.
    pub fn round(&self) -> u32 {
        self.round
    }

    /// The next round begins. Only the game does this, before [`World::start_round`].
    pub fn advance_round(&mut self) {
        self.round += 1;
    }

    pub(crate) fn put_round(&mut self, round: u32) {
        self.round = round;
    }

    pub fn apply(&mut self, command: Command, rng: &mut GameRng) -> Vec<Event> {
        self.execute(&mut None, command, rng)
    }

    pub fn apply_in(
        &mut self,
        battle: &mut Option<battle::world::ActiveBattle>,
        command: Command,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        self.execute(battle, command, rng)
    }

    pub fn explored_total(&self) -> usize {
        self.player_ids()
            .into_iter()
            .map(|id| {
                map::Plane::all()
                    .map(|plane| self.fog.explored_count(id, plane))
                    .sum::<usize>()
            })
            .sum()
    }

    fn execute(
        &mut self,
        battle: &mut Option<battle::world::ActiveBattle>,
        cmd: Command,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        if self
            .command_actor(&cmd)
            .is_some_and(|p| self.player_entity(p).is_none())
        {
            return vec![Event::Rejected(Rejection::NoSuchPlayer)];
        }
        let squares: Vec<map::Position> = match &cmd {
            Command::CreateUnit { pos, .. }
            | Command::FoundCity { pos, .. }
            | Command::PlaceFortress { pos, .. } => vec![*pos],
            Command::MoveStack { to, .. }
            | Command::GoTo { to, .. }
            | Command::EnterSite { to, .. }
            | Command::EarthGate { to, .. } => vec![*to],
            Command::BuildRoad { path, .. } => path.clone(),
            _ => Vec::new(),
        };
        if squares.iter().any(|&at| !self.on_map(at)) {
            return vec![Event::Rejected(Rejection::Move(
                unit::movement::MoveError::OffMap,
            ))];
        }
        if matches!(cmd, Command::Task { .. }) {
            return self.execute_command(cmd, rng);
        }
        let vision = map::vision::VisionEffect::of(&cmd);
        self.vision_before(vision);
        let paused = unit::kept::pause();
        let mut events = if cmd.is_fight() {
            self.execute_fight(battle, cmd, rng)
        } else {
            self.execute_command(cmd, rng)
        };
        self.settle(vision, &mut events, paused);
        events
    }

    fn execute_fight(
        &mut self,
        battle: &mut Option<battle::world::ActiveBattle>,
        cmd: Command,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        match cmd {
            Command::BeginBattle {
                attackers,
                defenders,
            } => self
                .start_battle(battle, &attackers, &defenders, rng)
                .unwrap_or_else(|e| vec![Event::Rejected(Rejection::BattleStart(e))]),
            Command::AutoResolve {
                attackers,
                defenders,
                mana_budget,
            } => self.begin_auto_battle(battle, &attackers, &defenders, mana_budget, rng),
            Command::Defend {
                attackers,
                fighters,
                auto: true,
                mana,
            } => {
                let defender = fighters.first().and_then(|&u| self.units().unit_owner(u));
                let budget = defender.zip(mana);
                self.begin_auto_battle(battle, &attackers, &fighters, budget, rng)
            }
            Command::Defend {
                attackers,
                fighters,
                auto: false,
                ..
            } => self
                .start_battle(battle, &attackers, &fighters, rng)
                .unwrap_or_else(|e| vec![Event::Rejected(Rejection::BattleStart(e))]),
            Command::EnterSite { units, to } => self
                .enter_site(battle, &units, to, rng)
                .unwrap_or_else(|e| vec![Event::Rejected(Rejection::Site(e))]),
            Command::Anyway(inner) => {
                self.confirmed = true;
                let events = self.execute_fight(battle, *inner, rng);
                self.confirmed = false;
                events
            }
            Command::Battle(_) => vec![Event::Rejected(Rejection::Battle(
                battle::BattleError::Over,
            ))],
            _ => Vec::new(),
        }
    }

    pub fn advance(&mut self, steps: impl FnOnce(&mut Self) -> Vec<Event>) -> Vec<Event> {
        let paused = unit::kept::pause();
        let mut events = steps(self);
        self.settle(map::vision::VisionEffect::Recount, &mut events, paused);
        events
    }

    pub(crate) fn settle_all(&mut self, events: &mut Vec<Event>) {
        let paused = unit::kept::pause();
        self.settle(map::vision::VisionEffect::Recount, events, paused);
    }

    /// What was kept of the units serves again once the changes are done: looking who is in sight asks for
    /// the sight of every unit with an order, after each command.
    fn settle(
        &mut self,
        vision: map::vision::VisionEffect,
        events: &mut Vec<Event>,
        paused: unit::kept::Paused,
    ) {
        let recount = map::vision::VisionEffect::Recount;
        if vision.with_events(events) == recount {
            unit::kept::clear();
        }
        drop(paused);
        let dead = self.units_without_hit_points();
        let paused = unit::kept::pause();
        // Each of these tells by an event what it changed of a unit.
        let mut settled = self.remove_the_dead(dead);
        settled.extend(self.enforce_tile_sanity());
        self.end_dormant_relations();
        settled.extend(self.drain_diplomacy_events());
        settled.extend(self.drain_item_awards());
        if !settled.is_empty() && vision.with_events(&settled) == recount {
            unit::kept::clear();
        }
        drop(paused);
        events.append(&mut settled);
        let vision = vision.with_events(events);
        if vision.may_show_somebody(events) {
            self.end_patrols_on_sight();
            self.end_orders_on_sight(events);
        }
        self.vision_after(vision, events);
        #[cfg(any(test, feature = "testutil"))]
        debug_assert_eq!(
            crate::check::army_problems(self),
            Vec::<String>::new(),
            "a unit changed hands past the ledger"
        );
    }

    pub(crate) fn execute_command(&mut self, cmd: Command, rng: &mut GameRng) -> Vec<Event> {
        let round = self.round();
        match cmd {
            Command::CreateUnit { owner, pos, unit } => {
                let unit = self.spawn_unit(owner, pos, unit);
                vec![Event::UnitCreated { unit, pos }]
            }
            Command::MoveStack { units, to } => {
                let standing: Vec<_> = units
                    .iter()
                    .filter_map(|&u| Some((u, self.units().unit_standby(u)?)))
                    .collect();
                let ordered: Vec<_> = units
                    .iter()
                    .filter_map(|&u| {
                        let order = unit::ledger::order_of(&self.ecs, u)?;
                        Some((u, order, unit::ledger::seen_of(&self.ecs, u)))
                    })
                    .collect();
                for &u in &units {
                    if self.ecs.contains(u) {
                        self.strip::<unit::Standby>(u);
                    }
                }
                self.end_orders_of_moved(&units);
                self.start_from_tower_on(&units, to);
                let events = self.do_move(&units, to, rng);
                if events.iter().any(|e| matches!(e, Event::Rejected(_))) {
                    for (u, standby) in standing {
                        self.put(u, standby);
                    }
                    for (u, order, seen) in ordered {
                        unit::ledger::give_order(&self.ecs, u, order, &seen);
                    }
                }
                events
            }
            Command::SetStandby { units, standby } => {
                let seen = if standby == Some(unit::Standby::Patrol) {
                    self.in_sight_of(&units, |_, _| true)
                } else {
                    Vec::new()
                };
                for u in units {
                    if !self.ecs.contains(u) {
                        continue;
                    }
                    match standby {
                        Some(s) => {
                            // ReMoM `MainScr.c`, `Stack_Action`.
                            if s == unit::Standby::Done
                                && self.units().unit_standby(u) == Some(unit::Standby::Patrol)
                            {
                                continue;
                            }
                            if s == unit::Standby::Patrol {
                                unit::ledger::end_order(&self.ecs, u);
                                self.put(u, unit::PatrolSeen(seen.clone()));
                            }
                            self.put(u, s);
                        }
                        None => {
                            self.strip::<unit::Standby>(u);
                        }
                    }
                }
                Vec::new()
            }
            Command::GoTo { units, to } => self.go_to(&units, to, rng),
            Command::WalkTasks {
                player: _,
                units,
                door,
            } => self.walk_tasks(&units, door, rng),
            Command::CheckTasks {
                player,
                check,
                door,
            } => self.check_tasks(player, &check, door, rng),
            Command::ClearOrders { units } => {
                for u in units {
                    unit::ledger::end_order(&self.ecs, u);
                }
                Vec::new()
            }
            Command::BeginBattle { .. }
            | Command::AutoResolve { .. }
            | Command::Defend { .. }
            | Command::EnterSite { .. }
            | Command::Battle(_) => Vec::new(),
            Command::Anyway(inner) => {
                self.confirmed = true;
                let events = self.execute_command(*inner, rng);
                self.confirmed = false;
                events
            }
            Command::Purify { units } => self
                .purify(&units)
                .unwrap_or_else(|e| vec![Event::Rejected(Rejection::Purify(e))]),
            Command::BuildRoad { units, path } => self
                .build_road(&units, path)
                .unwrap_or_else(|e| vec![Event::Rejected(Rejection::Road(e))]),
            Command::Meld { units } => self
                .meld(&units, rng)
                .unwrap_or_else(|e| vec![Event::Rejected(Rejection::Meld(e))]),
            Command::ShiftPlane { units } => {
                let from = units.first().and_then(|&u| self.units().unit_position(u));
                match (self.shift_plane(&units), from) {
                    (Ok(to), Some(from)) => {
                        self.end_orders_of_moved(&units);
                        vec![Event::UnitsMoved { units, from, to }]
                    }
                    (Err(e), _) => vec![Event::Rejected(Rejection::Move(e))],
                    (Ok(_), None) => Vec::new(),
                }
            }
            Command::EarthGate { units, to } => self
                .use_earth_gate(&units, to)
                .unwrap_or_else(|e| vec![Event::Rejected(Rejection::Move(e))]),
            Command::FoundCity {
                owner,
                pos,
                name,
                race,
                population,
            } => match self.can_found_city(pos) {
                Ok(()) => {
                    let city = self.found_city(city::growth::Founding::bare(
                        owner, pos, name, race, population,
                    ));
                    vec![Event::CityFounded { city, pos }]
                }
                Err(e) => vec![Event::Rejected(Rejection::FoundCity(e))],
            },
            Command::PlaceFortress {
                player,
                pos,
                name,
                race,
                population,
            } => self
                .place_fortress(player, pos, name, race, population)
                .unwrap_or_else(|e| vec![Event::Rejected(Rejection::Fortress(e))]),
            Command::Resign { player } => self
                .resign(player, rng)
                .unwrap_or_else(|e| vec![Event::Rejected(Rejection::Fortress(e))]),
            Command::DismissUnit { unit } => self.dismiss_unit(unit),
            Command::SaveLocation { player, slot, at } => {
                if self.save_location(player, slot, at) {
                    Vec::new()
                } else {
                    vec![Event::Rejected(Rejection::NoSuchLocation)]
                }
            }
            Command::SetBridge { unit, on } => match self.set_bridge(unit, on) {
                Ok(()) => Vec::new(),
                Err(e) => vec![Event::Rejected(Rejection::Move(e))],
            },
            Command::MoveItem {
                player,
                from,
                to,
                pay,
            } => match self.move_item(player, from, to, pay) {
                Ok(()) => Vec::new(),
                Err(e) => vec![Event::Rejected(Rejection::Item(e))],
            },
            Command::CraftItem {
                player,
                craft,
                design,
            } => match self.craft_item(player, craft, &design, rng) {
                Ok(events) => events,
                Err(e) => vec![Event::Rejected(Rejection::Craft(e))],
            },
            Command::ScrapItem { player, from } => match self.scrap_item(player, from) {
                Ok((item, mana)) => vec![Event::ItemScrapped { player, item, mana }],
                Err(e) => vec![Event::Rejected(Rejection::Item(e))],
            },
            Command::AcceptOffer {
                player,
                index,
                name,
                at,
            } => self
                .accept_offer(player, index, name, at)
                .unwrap_or_else(|e| vec![Event::Rejected(Rejection::Offer(e))]),
            Command::RejectOffer { player, index } => match self.reject_offer(player, index) {
                Ok(events) => events,
                Err(e) => vec![Event::Rejected(Rejection::Offer(e))],
            },
            Command::SellItem { player, from } => self
                .sell_item(player, from)
                .unwrap_or_else(|e| vec![Event::Rejected(Rejection::Item(e))]),
            Command::SettleOutpost { unit, name } => self.settle_outpost(unit, name),
            Command::SetProduction { city, item } => match self.set_production(city, item) {
                Ok(()) => Vec::new(),
                Err(e) => vec![Event::Rejected(Rejection::Production(e))],
            },
            Command::SetBuildQueue { city, items } => match self.set_build_queue(city, items) {
                Ok(()) => Vec::new(),
                Err(e) => vec![Event::Rejected(Rejection::Production(e))],
            },
            Command::SetAutoBuild { city, plan } => match self.set_autobuild(city, plan, rng) {
                Ok(()) => Vec::new(),
                Err(e) => vec![Event::Rejected(Rejection::Production(e))],
            },
            Command::BuyProduction { city } => match self.buy_production(city) {
                Ok(cost) => match self.economy().city_owner(city) {
                    Some(player) => vec![Event::ProductionBought {
                        player,
                        city,
                        cost: cost.floor().max(0) as u32,
                    }],
                    None => Vec::new(),
                },
                Err(e) => vec![Event::Rejected(Rejection::Production(e))],
            },
            Command::RazeCity { player, city } => self.raze_city(player, city, rng),
            Command::RenameCity { city, name } => {
                let name: String = name.trim().chars().take(city::NAME_LEN).collect();
                if !name.is_empty() {
                    if let Ok(mut c) = self.ecs.get::<&mut city::City>(city) {
                        c.name = name;
                    }
                }
                Vec::new()
            }
            Command::SellBuilding { city, building } => match self.sell_and_move_on(city, building)
            {
                Ok((_, dropped)) => dropped
                    .into_iter()
                    .map(|item| Event::QueueDropped { city, item })
                    .collect(),
                Err(e) => vec![Event::Rejected(Rejection::Production(e))],
            },
            Command::SetFarmers { city, farmers } => {
                let figures = self
                    .ecs
                    .get::<&city::economy::Population>(city)
                    .map_or(0, |p| p.figures);
                let min = self.economy().city_min_farmers(city);
                if self.ecs.contains(city) {
                    self.put(city, city::economy::Farmers(farmers.clamp(min, figures)));
                }
                Vec::new()
            }
            Command::Task { player, change } => match self.player_entity(player) {
                Some(owner) => {
                    unit::ledger::change_tasks(&self.ecs, owner, change, round);
                    Vec::new()
                }
                None => vec![Event::Rejected(Rejection::NoSuchPlayer)],
            },
            Command::BalanceFarmers { player } => {
                self.balance_farmers(player);
                Vec::new()
            }
            Command::SetTaxRate { player, rate } => {
                let max = self
                    .content
                    .rules
                    .config
                    .tax_unrest_percent
                    .len()
                    .saturating_sub(1) as u8;
                if let Some(t) = self.player_component_mut::<player::Tax>(player) {
                    t.0 = rate.min(max);
                }
                Vec::new()
            }
            Command::SetGrandVizier { player, on } => {
                self.set_grand_vizier(player, on);
                if on {
                    self.vizier_fills_idle_cities(player, rng);
                }
                Vec::new()
            }
            Command::SetPowerSplit {
                player,
                mana,
                research,
                skill,
            } => reject(match self.wizard_mut(player) {
                Some(mut w) => w.set_split(mana, research, skill),
                None => Err(wizard::magic::MagicError::UnknownPlayer),
            }),
            Command::ReleaseUpkeep { player, items } => {
                events_or_reject(self.release_upkeep(player, &items))
            }
            Command::ReleaseTroops {
                player,
                units,
                scrap,
            } => self
                .release_troops(player, &units, &scrap)
                .unwrap_or_else(|r| vec![Event::Rejected(r)]),
            Command::SetResearch { player, spell } => reject(self.set_research(player, spell)),
            Command::CancelCast { player } => {
                let returning = self.casting_return(player);
                reject(match self.wizard_mut(player) {
                    Some(mut w) => wizard::magic_command::cancel_cast(&mut w, returning),
                    None => Err(wizard::magic::MagicError::UnknownPlayer),
                })
            }
            Command::TurnOffSpell { player, spell } => events_or_reject(
                self.turn_off(player, spell)
                    .map(|_| vec![Event::EnchantmentLapsed { player, spell }]),
            ),
            Command::TurnOffCitySpell {
                player,
                city,
                spell,
            } => events_or_reject(self.turn_off_city_spell(player, city, spell)),
            Command::TurnOffUnitSpell {
                player,
                unit,
                spell,
            } => events_or_reject(self.turn_off_unit_spell(player, unit, spell, rng)),
            Command::Alchemy {
                player,
                amount,
                gold_to_mana,
            } => {
                let percent = self.alchemy_percent(player);
                reject(match self.treasury_mut(player) {
                    Some(t) => wizard::magic_command::alchemy(percent, t, amount, gold_to_mana),
                    None => Err(wizard::magic::MagicError::UnknownPlayer),
                })
            }
            Command::CastSpell {
                player,
                spell,
                target,
                extra,
            } => events_or_reject(self.start_cast_with(player, spell, target, extra, rng)),
            Command::ResolveCast { player, target } => {
                events_or_reject(self.finish_cast_with_target(player, target, rng))
            }
            Command::Diplomacy(command) => self.diplomacy_command(command, rng),
        }
    }

    pub(crate) fn settle_outpost(&mut self, unit: hecs::Entity, name: String) -> Vec<Event> {
        let (Some(pos), Some(owner)) = (
            self.units().unit_position(unit),
            self.units().unit_owner(unit),
        ) else {
            return vec![Event::Rejected(Rejection::Move(
                unit::movement::MoveError::BadSelection,
            ))];
        };
        if !self.units().unit_is_settler(unit) {
            return vec![Event::Rejected(Rejection::Production(
                city::production::ProductionError::WrongRace,
            ))];
        }
        if self.time_stopper().is_some_and(|keeper| keeper != owner) {
            return vec![Event::Rejected(Rejection::FoundCity(
                city::FoundCityError::TimeStopped,
            ))];
        }
        if let Err(e) = self.can_found_city(pos) {
            return vec![Event::Rejected(Rejection::FoundCity(e))];
        }
        let race = self
            .units()
            .unit_def(unit)
            .and_then(|d| d.race.as_ref())
            .copied();
        let leaves = self
            .units()
            .unit_def(unit)
            .and_then(|d| d.founding_leaves)
            .and_then(|n| self.content.rules.units.id_numbered(n));
        unit::ledger::record(&self.ecs, unit, unit::ledger::Departure::UsedUp);
        self.despawn_with_spells(unit);
        let city = self.found_city(city::growth::Founding::bare(owner, pos, name, race, 0));
        let mut events = vec![Event::CityFounded { city, pos }];
        if let Some(left) = leaves {
            let unit = self.spawn_unit(owner, pos, left);
            events.push(Event::UnitCreated { unit, pos });
        }
        events
    }

    fn do_move(
        &mut self,
        units: &[hecs::Entity],
        to: map::Position,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let from = units.first().and_then(|&u| self.units().unit_position(u));
        match (self.move_stack(units, to), from) {
            (Ok(unit::movement::Entry::Free), Some(from)) => {
                let mut events = vec![Event::UnitsMoved {
                    units: units.to_vec(),
                    from,
                    to,
                }];
                events.extend(self.collect_site(units, to, rng));
                events
            }
            (Ok(unit::movement::Entry::Site(lair)), Some(from)) => vec![Event::SiteEncounter {
                units: units.to_vec(),
                from,
                to,
                lair,
            }],
            (Ok(unit::movement::Entry::Hostile(defenders)), Some(from)) => {
                self.hostile_entry(units, from, to, defenders, rng)
            }
            (Err(e), _) => vec![Event::Rejected(Rejection::Move(e))],
            (Ok(_), None) => Vec::new(),
        }
    }

    pub(crate) fn hostile_entry(
        &mut self,
        units: &[hecs::Entity],
        from: map::Position,
        to: map::Position,
        defenders: Vec<hecs::Entity>,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        if !defenders.is_empty() {
            return vec![Event::AttackRequested {
                attackers: units.to_vec(),
                from,
                to,
                defenders,
            }];
        }
        let Some(owner) = units.first().and_then(|&u| self.units().unit_owner(u)) else {
            return Vec::new();
        };
        if owner == player::MONSTERS {
            if let Some(city) = self.economy().city_at(to) {
                for &u in units {
                    self.put(u, unit::MovesLeft(HalfInt::ZERO));
                }
                return self.rampage_city(city, 0, units, rng);
            }
        }
        for &u in units {
            self.put(u, to);
            self.put(u, unit::MovesLeft(HalfInt::ZERO));
        }
        self.explore(owner, to, map::fog::sight_for(2));
        let mut events = vec![Event::UnitsMoved {
            units: units.to_vec(),
            from,
            to,
        }];
        if let Some(city) = self.economy().city_at(to) {
            events.extend(self.conquer_city(city, owner, 0, rng));
            unit::kept::clear();
        }
        events
    }
}

#[cfg(test)]
mod kept_tests {
    use super::*;
    use crate::world::testutil::{fresh, Table, FRESH_WORLDS};

    /// Indexes must be updated within a command: later walks must not find a fallen unit still hostile.
    #[test]
    fn a_kept_turn_does_not_find_a_city_hostile_after_it_was_walked_into() {
        for (wizards, seed) in FRESH_WORLDS {
            let mut w = fresh(wizards, seed).expect("a fresh game");
            let p = w.wizards()[0];
            let other = w.wizards()[1];
            let (_, home) = w.economy().cities_of(p)[0];
            let (_, target) = w.economy().cities_of(other)[0];
            for u in w.units().units_at(target) {
                w.cheat_remove_unit(u);
            }
            let events = w.apply(Command::CreateUnit {
                owner: p,
                pos: home,
                unit: crate::rules::UnitId::new(104 /* high_men_spearmen */),
            });
            let walker = w.units().units_at(home).into_iter().next_back();
            let walker = walker.unwrap_or_else(|| panic!("no unit was made: {events:?}"));
            w.keep_for_turn(p);
            assert!(
                w.economy().hostile_at(target, p).is_some(),
                "{wizards} wizards, seed {seed}: the city is hostile"
            );
            let Table { world, rng, .. } = &mut w;
            world.hostile_entry(&[walker], home, target, Vec::new(), rng);
            assert!(
                !w.economy().hostile_squares(p).contains(&target),
                "{wizards} wizards, seed {seed}: the city is ours now"
            );
            w.drop_kept();
        }
    }
}
