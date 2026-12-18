//! The game itself: [`World`] owns the world and every domain's state and turns a [`Command`]
//! into [`Event`]s. Around it are the parts that keep a game going: setting one up, saving,
//! replaying and undoing.
//!
//! Tests: in world/tests.rs, and in the tests of the modules that add methods to `World`.

pub(crate) mod access;
pub mod actor;
pub mod cheat;
pub mod command;
pub mod endgame;
pub mod event;
pub mod extras;
pub mod rng;
pub mod save;
pub mod serial;
pub mod setting;
pub mod stable_ref;
pub mod tally;
#[cfg(any(test, feature = "testutil"))]
pub mod testutil;
pub mod view;

use crate::world::rng::GameRng;
use crate::{battle, city, diplomacy, map, player, threat, unit, wizard, world, world_event};
use f4x_def::content;
use f4x_def::half_int::HalfInt;

pub use command::Command;
pub use event::{DispelSite, Event, LossCause, Rejection, Shortage};

/// The number of the round a game begins in.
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

/// See [`World::net_gold_memo`].
#[derive(Debug, Clone, Copy, Default)]
pub(crate) enum NetGoldMemo {
    #[default]
    Off,
    Empty,
    Known(player::PlayerId, f4x_def::half_int::HalfInt),
}

/// How many map locations a player can save.
pub const MAP_LOCATIONS: u8 = 8;

pub struct World {
    pub(crate) ecs: hecs::World,
    pub(crate) map: Option<map::Map>,
    pub(crate) content: std::sync::Arc<content::Content>,
    /// The name lists the game draws city, hero and rival names from (`NameBundle`). They are not
    /// saved: the names drawn are in the state, and whoever loads a game hands the lists in again
    /// with [`World::set_names`] (without them a new city is `<race id>_city_00`, and so on).
    pub(crate) names: f4x_def::names::NameBundle,
    /// The one neutral player that owns the monsters (`player::MONSTERS`); it has no
    /// data, so it is in no list of players.
    pub(crate) monsters: hecs::Entity,
    /// The player entity of each [`player::PlayerId`].
    pub(crate) player_index: std::collections::HashMap<player::PlayerId, hecs::Entity>,
    pub(crate) fog: map::fog::Fog,
    /// The vision of the computer wizard that is playing, kept for its turn (`map::vision`).
    pub(crate) vision: std::cell::RefCell<map::vision::VisionCache>,
    /// The player's net gold, worked out once while a player's cities build (`turn.rs`), for the
    /// auto-builder, which asks for it in every city. Cleared when something is completed, since
    /// that changes the upkeep. `None` outside that pass: nothing is kept.
    pub(crate) net_gold_memo: std::cell::Cell<NetGoldMemo>,
    /// The round the last command or round start named (the host owns the round; this is a copy for
    /// rules that read the turn, like a lair's tiers). Not saved: the next command sets it.
    pub(crate) round: std::cell::Cell<u32>,
    /// The squares where a unit was put since the last command ended (`unit/sanity.rs`): the only
    /// squares that command can have pushed over the sanity limit.
    pub(crate) tile_watch: Vec<map::Position>,
    /// Who stands on each square (`unit/occupancy.rs`, task 901).
    pub(crate) occupancy: unit::occupancy::Occupancy,
    /// The city on each square (`city/index.rs`, task 966).
    pub(crate) city_index: city::index::CityIndex,
    /// The figures the budget is made of while a player's cities build, patched after each
    /// completed item instead of worked out afresh (`World::kept_budget`).
    pub(crate) budget_parts: std::cell::RefCell<Option<player::finance::BudgetParts>>,
    /// What every city made and how strong every player was as the round began (`tally.rs`).
    pub(crate) tally: world::tally::RoundTally,
    /// The state of behaviour a rule set switches on (`world/extras.rs`).
    pub(crate) extras: world::extras::Extras,
    pub(crate) next_serial: u64,
    /// What the game is played with (difficulty, node strength, ...). Chosen when the game is
    /// made and fixed after that; read through [`World::settings`].
    pub(crate) settings: world::setting::GameSettings,
    /// A battle is being fought. The battle itself is the game's (`f4x-master`), which hands it to
    /// the operations that need it ([`battle::world::ActiveBattle`]); the world only knows that
    /// one is on, to leave the units alone that are in it.
    pub(crate) battle_between: Option<(player::PlayerId, player::PlayerId)>,
    /// Who has completed the Spell of Mastery. The game decides what that ends (`f4x-master`).
    pub(crate) mastery: Option<player::PlayerId>,
    /// Contact, relations, treaties and proposals between wizards.
    pub diplomacy: diplomacy::Diplomacy,
    /// The random events that are going on.
    pub(crate) events: world_event::Events,
    /// The clocks of the raiders and the roaming monsters.
    pub(crate) threat: threat::Threat,
    /// The map locations each player saved to come back to, by slot (see [`World::locations`]).
    locations: Vec<(player::PlayerId, u8, map::Position)>,
    /// Items that fell to wizards from slain heroes since the last command ended: the wizard,
    /// the item's name and whether the armory had room for it.
    pub(crate) item_awards: Vec<(hecs::Entity, String, bool)>,
    /// Every override (cheat) command that changed the game, oldest first.
    pub(crate) override_log: Vec<String>,
    /// The prefab items given out so far, by id (`Make_Item` gives each once a game).
    pub(crate) prefab_taken: Vec<crate::rules::ItemId>,
    /// Set while a command the caster confirmed runs (`Command::Anyway`): a spell that would do
    /// nothing is cast anyway.
    pub(crate) confirmed: bool,
}

/// Give `entity` a component. Hecs refuses only when the entity is gone, which for a caller that
/// has just used the entity is a bug that would otherwise vanish: dev and test builds stop on it
/// (`debug_assert!`), a release build goes on, as it did before the helper (task 554).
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

/// Take a component off `entity`. A component that is not there is fine (that is what this is
/// for: "make sure it is off"); an entity that is gone is a bug, as for [`put_in`].
#[track_caller]
pub(crate) fn strip_in<C: hecs::Component>(ecs: &mut hecs::World, entity: hecs::Entity) {
    let taken = ecs.remove_one::<C>(entity);
    debug_assert!(
        !matches!(taken, Err(hecs::ComponentError::NoSuchEntity)),
        "no such entity to take a component off"
    );
}

/// Give `entity` a bundle of components; see [`put_in`].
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
    /// Give `entity` a component (or replace it); see [`put_in`].
    #[track_caller]
    pub(crate) fn put<C: hecs::Component>(&mut self, entity: hecs::Entity, component: C) {
        // A unit given a square is a unit put on it: the sanity limit looks at that square.
        if let Some(&at) = (&component as &dyn std::any::Any).downcast_ref::<map::Position>() {
            self.watch_tile(at);
            let from = self.units().unit_position(entity);
            self.occupancy.moved(entity, from, at, &self.ecs);
        }
        // A city that is given an owner this way is the owner's in the city index too.
        if let Some(&player::Owner(owner)) = (&component as &dyn std::any::Any).downcast_ref() {
            self.city_index.owned_by(entity, owner);
        }
        let becomes_unit = std::any::TypeId::of::<C>() == std::any::TypeId::of::<unit::Unit>();
        put_in(&mut self.ecs, entity, component);
        // A unit's parts can come one at a time: it is on its square from the moment it is a unit.
        if becomes_unit {
            if let Some(at) = self.units().unit_position(entity) {
                self.occupancy.moved(entity, None, at, &self.ecs);
            }
        }
    }

    /// Take a component off `entity` if it has it; see [`strip_in`].
    #[track_caller]
    pub(crate) fn strip<C: hecs::Component>(&mut self, entity: hecs::Entity) {
        // A unit without its square or its unit parts is on no square.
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

    /// Give `entity` a bundle of components; see [`put_in`].
    #[track_caller]
    pub(crate) fn put_bundle(&mut self, entity: hecs::Entity, bundle: impl hecs::DynamicBundle) {
        let from = self.units().unit_position(entity);
        put_bundle_in(&mut self.ecs, entity, bundle);
        // A bundle with a square puts the entity on it, as `put` does.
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
            round: Default::default(),
            tile_watch: Vec::new(),
            occupancy: Default::default(),
            city_index: Default::default(),
            budget_parts: Default::default(),
            tally: Default::default(),
            extras: Default::default(),
            next_serial: 1,
            // The Average level of the shipped rules; a game made for play gets its level from
            // `f4x_newgame::setup::new_game`.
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

    /// The map locations a player saved, as (slot, square) in the order of the slots. A square
    /// that is not on the map any more (a save of another map) is left out.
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

    /// Take over the saved map locations of `other`, the same game at another moment: an undo
    /// takes back orders, not the bookmarks of the view.
    pub fn keep_locations_of(&mut self, other: &World) {
        self.locations.clone_from(&other.locations);
    }

    /// Save a map location in a slot (0 to [`MAP_LOCATIONS`] - 1) of a player, replacing what
    /// the slot held. Returns false, and changes nothing, for a slot out of range or a square
    /// that is not on the map.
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

    /// The settings the game is played with.
    pub fn settings(&self) -> &world::setting::GameSettings {
        &self.settings
    }

    /// Whether a city could be founded at `pos` right now.
    pub fn can_found_city(&self, pos: map::Position) -> Result<(), city::FoundCityError> {
        // The cities are read only when the ground and the features allow a city: the AI asks
        // about many squares, most of them water or blocked, and a query costs more than the
        // check.
        let economy = self.economy();
        city::check_site(&economy, pos, || {
            economy.city_rows().iter().map(|row| row.at).collect()
        })
    }

    /// Let `player` see the tiles within `sight` (squares) of `at`.
    pub fn explore(&mut self, player: player::PlayerId, at: map::Position, sight: HalfInt) {
        if let (Some(map), true) = (self.map.as_ref(), self.fog.is_empty()) {
            self.fog = map::fog::Fog::new(map.width(), map.height());
        }
        self.fog
            .explore(player, at, sight, self.settings.basic.diagonal_extra_cost);
        self.contact_near(player, at, map::fog::squares_seen(sight));
    }

    /// What kind of player `id` is, if the game has it.
    pub fn player_kind(&self, id: player::PlayerId) -> Option<player::PlayerKind> {
        let e = self.player_entity(id)?;
        self.ecs.get::<&player::PlayerKind>(e).ok().map(|k| *k)
    }

    /// Whether `id` is the monsters' owner or a race's player: not a wizard.
    pub fn is_neutral_player(&self, id: player::PlayerId) -> bool {
        self.player_kind(id)
            .is_some_and(player::PlayerKind::is_neutral)
    }

    /// Make the player entity for `id`, and with it a wizard called `name`.
    pub fn add_player(&mut self, id: player::PlayerId, name: impl Into<String>) -> hecs::Entity {
        debug_assert!(
            self.player_entity(id).is_none(),
            "player {id:?} is made twice"
        );
        let wizard = &self.content.rules.config.wizard;
        let e = self
            .ecs
            .spawn(player::bundle(id, wizard.start_tax_rate, wizard.start_gold));
        let _ = self
            .ecs
            .insert_one(e, player::PlayerKind::Wizard { human: false });
        let w = self.ecs.spawn(wizard::entity::bundle(
            id,
            name.into(),
            e,
            self.content.rules.wizards.defs(),
        ));
        let _ = self.ecs.insert_one(e, player::WizardLink(w));
        self.player_index.insert(id, e);
        e
    }

    /// Make the player of `race`, numbered [`player::race_player::race_player_id`]: it has a
    /// treasury and pays its way like a wizard, but is no wizard (no magic, no victory).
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
        let _ = self.ecs.insert_one(e, player::PlayerKind::Race(race));
        self.player_index.insert(id, e);
        e
    }

    /// The read handle on a player (the monsters' owner too).
    pub fn player(&self, id: player::PlayerId) -> Option<player::entity::Player<'_>> {
        Some(player::entity::Player::new(
            &self.ecs,
            self.player_entity(id)?,
            id,
        ))
    }

    /// The wizard of a player, if it has one.
    pub fn wizard(&self, id: player::PlayerId) -> Option<wizard::entity::Wizard<'_>> {
        let w = wizard::entity::of_player(&self.ecs, self.player_entity(id)?)?;
        Some(wizard::entity::Wizard::new(&self.ecs, w))
    }

    /// A write handle on the wizard of a player, if it has one.
    pub fn wizard_mut(&mut self, id: player::PlayerId) -> Option<wizard::sheet::WizardMut<'_>> {
        let w = wizard::entity::of_player(&self.ecs, self.player_entity(id)?)?;
        Some(wizard::sheet::WizardMut::new(&mut self.ecs, w))
    }

    /// A write handle on the wizard of a player, with the rules it plays by.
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

    /// Change a wizard's fame by `change`; it stays above zero.
    pub fn add_fame(&mut self, id: player::PlayerId, change: i32) {
        if let Some(mut w) = self.wizard_mut(id) {
            let mut fame = w.get_mut::<wizard::sheet::Fame>();
            fame.0 = (fame.0 + change).max(0);
        }
    }

    /// Set a wizard's fame.
    pub fn set_fame(&mut self, id: player::PlayerId, fame: i32) {
        if let Some(mut w) = self.wizard_mut(id) {
            *w.get_mut::<wizard::sheet::Fame>() = wizard::sheet::Fame(fame);
        }
    }

    /// How a player is called: its wizard's name, or its city's.
    /// The banner colour of a player; the neutral banner if it has no wizard.
    /// The wizard picture of a player.
    /// Change the wizard's components.
    pub(crate) fn wizard_set<C: hecs::Component>(&mut self, id: player::PlayerId, value: C) {
        if let Some(w) = self
            .player_entity(id)
            .and_then(|p| wizard::entity::of_player(&self.ecs, p))
        {
            let _ = self.ecs.insert_one(w, value);
        }
    }

    /// Hand a unit or city to a player: its [`player::Owner`] becomes the player's entity.
    pub(crate) fn set_owner(&mut self, thing: hecs::Entity, player: player::PlayerId) {
        if self.ecs.satisfies::<&unit::Unit>(thing) {
            self.change_sides(thing, player, unit::ledger::Departure::ChangedSides);
        } else if let Some(owner) = self.player_entity(player) {
            // A city that changes hands loses its build queue.
            let before = self.ecs.get::<&player::Owner>(thing).map(|o| o.0).ok();
            if before != Some(owner) {
                self.strip::<city::production::BuildQueue>(thing);
            }
            let _ = self.ecs.insert_one(thing, player::Owner(owner));
            self.city_index.owned_by(thing, owner);
        }
    }

    /// Give a unit to `player`; its old owner's ledger records it as having left as `how` says.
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

    /// Whether `id` is a player of the game: a wizard's or an independent city's (not the
    /// monsters' owner).
    pub fn has_player(&self, id: player::PlayerId) -> bool {
        self.player_index.contains_key(&id)
    }

    /// The entity of a player.
    pub fn player_entity(&self, id: player::PlayerId) -> Option<hecs::Entity> {
        if id == player::MONSTERS {
            return Some(self.monsters);
        }
        self.player_index.get(&id).copied()
    }

    /// A component of a player (`Tax`, `Bonus`, `History`, `Offers`, `Defeat`, ...).
    pub fn player_component<C: hecs::Component>(
        &self,
        id: player::PlayerId,
    ) -> Option<hecs::Ref<'_, C>> {
        self.ecs.get::<&C>(self.player_entity(id)?).ok()
    }

    /// A component of a player, to change.
    pub fn player_component_mut<C: hecs::Component>(
        &mut self,
        id: player::PlayerId,
    ) -> Option<&mut C> {
        let e = self.player_entity(id)?;
        self.ecs.query_one_mut::<&mut C>(e).ok()
    }

    /// A player's gold and mana.
    /// A player's gold and mana, to change.
    pub fn treasury_mut(&mut self, id: player::PlayerId) -> Option<&mut player::Treasury> {
        self.player_component_mut(id)
    }

    /// The human wizard, whose defeat ends the game at once.
    pub fn human(&self) -> Option<player::PlayerId> {
        self.ecs
            .query::<(hecs::Entity, (&player::PlayerId, &player::PlayerKind))>()
            .iter()
            .find(|(_, (_, k))| k.is_human())
            .map(|(_, (&id, _))| id)
    }

    /// Make this player the human wizard and every other one a computer wizard (`None`: all
    /// computer wizards).
    pub fn set_human(&mut self, human: Option<player::PlayerId>) {
        for (_, (&id, kind)) in self
            .ecs
            .query_mut::<(hecs::Entity, (&player::PlayerId, &mut player::PlayerKind))>()
        {
            if let player::PlayerKind::Wizard { human: h } = kind {
                *h = Some(id) == human;
            }
        }
    }

    /// Make this player the human wizard when the game has none yet.
    pub fn ensure_human(&mut self, id: player::PlayerId) {
        if self.human().is_none() {
            self.set_human(Some(id));
        }
    }

    /// The wizard's power at each turn, for the History screen.
    /// Does the player's Grand Vizier choose what its cities build next?
    pub(crate) fn set_grand_vizier(&mut self, id: player::PlayerId, on: bool) {
        let Some(e) = self.player_entity(id) else {
            return;
        };
        if on {
            let _ = self.ecs.insert_one(e, player::GrandVizier);
        } else {
            let _ = self.ecs.remove_one::<player::GrandVizier>(e);
        }
    }

    /// Every player's id: wizards and independent cities' players, ascending.
    pub fn player_ids(&self) -> Vec<player::PlayerId> {
        let mut ids: Vec<_> = self.player_index.keys().copied().collect();
        ids.sort();
        ids
    }

    /// Run a command in the round `round`. Whether the game still takes commands is the game's
    /// to say (`f4x-master`), and so is the round.
    pub fn apply(&mut self, command: Command, round: u32, rng: &mut GameRng) -> Vec<Event> {
        self.execute(&mut None, command, round, rng)
    }

    /// [`World::apply`] with the battle in progress, which the commands of a fight start, play and
    /// end: `battle` is the game's, and holds the fight afterwards if it is not over.
    pub fn apply_in(
        &mut self,
        battle: &mut Option<battle::world::ActiveBattle>,
        command: Command,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        self.execute(battle, command, round, rng)
    }

    /// Everything the players have explored, summed: it only ever grows.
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
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        self.round.set(round);
        // A command for a player the game does not have is refused before anything runs.
        if self
            .command_actor(&cmd)
            .is_some_and(|p| self.player_entity(p).is_none())
        {
            return vec![Event::Rejected(Rejection::NoSuchPlayer)];
        }
        // So is one that names a square off the map.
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
        // A change of a player's unit tasks writes those records only, which none of the checks
        // after a command reads, and the change before it has had its checks. A computer player
        // sends hundreds a turn.
        if matches!(cmd, Command::Task { .. }) {
            return self.execute_command(cmd, round, rng);
        }
        let vision = map::vision::VisionEffect::of(&cmd);
        let _paused = unit::kept::pause();
        let mut events = if cmd.is_fight() {
            self.execute_fight(battle, cmd, rng)
        } else {
            self.execute_command(cmd, round, rng)
        };
        self.settle(vision, &mut events);
        events
    }

    /// The commands that start or answer a battle, which the game holds. A battle is played by
    /// the game, not here: its commands (`Command::Battle`) never reach the world.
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
            // Played by the game that holds the battle.
            Command::Battle(_) => vec![Event::Rejected(Rejection::Battle(
                battle::BattleError::Over,
            ))],
            _ => Vec::new(),
        }
    }

    /// Advance the world by what the turn order does to it: `steps` calls one or more of the
    /// turn operations ([`World::start_round`] and the others), and the world is tidied up once
    /// afterwards, as after a command. The order of the steps is the caller's (`f4x-master`).
    pub fn advance(&mut self, steps: impl FnOnce(&mut Self) -> Vec<Event>) -> Vec<Event> {
        let _paused = unit::kept::pause();
        let mut events = steps(self);
        self.settle(map::vision::VisionEffect::Recount, &mut events);
        events
    }

    /// What the world settles after a command, whatever it was.
    pub(crate) fn settle_all(&mut self, events: &mut Vec<Event>) {
        self.settle(map::vision::VisionEffect::Recount, events);
    }

    /// What follows every change of the world: the dead and the misplaced units go, and what the
    /// change raised is told.
    fn settle(&mut self, vision: map::vision::VisionEffect, events: &mut Vec<Event>) {
        events.extend(self.remove_units_without_hit_points());
        events.extend(self.enforce_tile_sanity());
        self.end_dormant_relations();
        // What hooks in battles, spells and the turn raised between wizards comes last.
        events.extend(self.drain_diplomacy_events());
        events.extend(self.drain_item_awards());
        self.end_patrols_on_sight();
        self.end_orders_on_sight(events);
        self.vision_after(vision, events);
        #[cfg(any(test, feature = "testutil"))]
        debug_assert_eq!(
            crate::check::army_problems(self),
            Vec::<String>::new(),
            "a unit changed hands past the ledger"
        );
    }

    pub(crate) fn execute_command(
        &mut self,
        cmd: Command,
        round: u32,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        match cmd {
            Command::CreateUnit { owner, pos, unit } => {
                let unit = self.spawn_unit(owner, pos, unit);
                vec![Event::UnitCreated { unit, pos }]
            }
            Command::MoveStack { units, to } => {
                // Moving ends a unit's standby, but a move the game refuses changes nothing.
                let standing: Vec<_> = units
                    .iter()
                    .filter_map(|&u| Some((u, self.units().unit_standby(u)?)))
                    .collect();
                // And its standing order: the player has taken it over.
                let ordered: Vec<_> = units
                    .iter()
                    .filter_map(|&u| {
                        let order = unit::ledger::order_of(&self.ecs, u)?;
                        Some((u, order, unit::ledger::seen_of(&self.ecs, u)))
                    })
                    .collect();
                for &u in &units {
                    let _ = self.ecs.remove_one::<unit::Standby>(u);
                }
                self.end_orders_of_moved(&units);
                self.start_from_tower_on(&units, to);
                let events = self.do_move(&units, to, rng);
                if events.iter().any(|e| matches!(e, Event::Rejected(_))) {
                    for (u, standby) in standing {
                        let _ = self.ecs.insert_one(u, standby);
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
                    match standby {
                        Some(s) => {
                            // Done is for this turn only: a patrol stays one (see ReMoM
                            // `MainScr.c`, `Stack_Action`).
                            if s == unit::Standby::Done
                                && self.units().unit_standby(u) == Some(unit::Standby::Patrol)
                            {
                                continue;
                            }
                            // A patrol takes the place of an order: the unit stays where it is.
                            if s == unit::Standby::Patrol {
                                unit::ledger::end_order(&self.ecs, u);
                                let _ = self.ecs.insert_one(u, unit::PatrolSeen(seen.clone()));
                            }
                            let _ = self.ecs.insert_one(u, s);
                        }
                        None => {
                            let _ = self.ecs.remove_one::<unit::Standby>(u);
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
            } => self.walk_tasks(&units, door, round, rng),
            Command::CheckTasks {
                player,
                check,
                door,
            } => self.check_tasks(player, &check, door, round, rng),
            Command::ClearOrders { units } => {
                for u in units {
                    unit::ledger::end_order(&self.ecs, u);
                }
                Vec::new()
            }
            // The commands of a fight are run by `execute_fight`, which has the battle.
            Command::BeginBattle { .. }
            | Command::AutoResolve { .. }
            | Command::Defend { .. }
            | Command::EnterSite { .. }
            | Command::Battle(_) => Vec::new(),
            Command::Anyway(inner) => {
                self.confirmed = true;
                let events = self.execute_command(*inner, round, rng);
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
                let _ = self
                    .ecs
                    .insert_one(city, city::economy::Farmers(farmers.clamp(min, figures)));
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

    /// A stack moved into hostile units or a hostile city. Against units it asks for a battle;
    /// an enemy city with no unit in it is simply walked into and taken.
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
        // Monsters do not hold a city: they wreck it and stay outside.
        if owner == player::MONSTERS {
            if let Some(city) = self.economy().city_at(to) {
                for &u in units {
                    let _ = self.ecs.insert_one(u, unit::MovesLeft(HalfInt::ZERO));
                }
                return self.rampage_city(city, 0, units, rng);
            }
        }
        for &u in units {
            self.put(u, to);
            let _ = self.ecs.insert_one(u, unit::MovesLeft(HalfInt::ZERO));
        }
        self.explore(owner, to, map::fog::sight_for(2));
        let mut events = vec![Event::UnitsMoved {
            units: units.to_vec(),
            from,
            to,
        }];
        if let Some(city) = self.economy().city_at(to) {
            events.extend(self.conquer_city(city, owner, 0, rng));
            // A walk is no change of the world to what a computer wizard keeps, but this one
            // took a hostile city: the squares with something hostile on them, the grids and the
            // cities' figures are stale for the walks that follow in the same command (a task
            // check sends many units). `F4X_CHECK_UNITS=1` found it.
            unit::kept::clear();
        }
        events
    }
}

#[cfg(test)]
mod kept_tests {
    use super::*;
    use crate::world::testutil::{fresh, Table, FRESH_WORLDS};

    /// A walk into a city nobody holds takes it in the middle of a command, and the walks that
    /// follow in that command (a task check sends many units) must not find it hostile still:
    /// found by `F4X_CHECK_UNITS=1` in a soak (task 903).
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
                unit: crate::rules::UnitId::new(104),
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
