//! The game: a world and the flow that advances it (task 822, `docs/turn-structure.md` section 10).
//!
//! A [`Game`] reads like its [`World`] (it dereferences to it), but whoever holds one changes the
//! world only by sending a command ([`Game::apply`]). Setting up a world, cheats and tests have a
//! way of their own, [`Game::world_mut`] and, for what draws, [`Game::world_and_rng`].
//!
//! The random numbers are the game's: it hands its generator to each world operation that draws.
//!
//! The turn order (`game/step.rs`), what a player may do on another's turn (`game/reaction.rs`),
//! the attacks that wait for an answer (`game/attack.rs`),
//! the end of the game (`game/end.rs`), the saved game (`game/save.rs`), undo (`game/undo.rs`)
//! and replays (`game/replay.rs`) are the game's: they see every command.
//!
//! Tests: in tests/it.

pub mod attack;
pub mod end;
pub mod reaction;
pub mod replay;
pub mod save;
pub mod step;
pub mod undo;

use f4x_battle::battle::{Battle, BattleCommand};
use f4x_core::battle::world::{ActiveBattle, BattleStartError};
use f4x_core::player::PlayerId;
use f4x_core::world::rng::GameRng;
use f4x_core::world::{Command, Event, Rejection, World};

/// The battle order a command is, and whether the caster confirmed it (`Command::Anyway`).
fn battle_order(command: &Command) -> Option<(BattleCommand, bool)> {
    match command {
        Command::Battle(order) => Some((order.clone(), false)),
        Command::Anyway(inner) => match &**inner {
            Command::Battle(order) => Some((order.clone(), true)),
            _ => None,
        },
        _ => None,
    }
}

/// Whether the command fights a battle to its end: an auto-resolve, or the answer to an attack
/// that leaves the fight to the computer.
fn auto_fights(command: &Command, by_human: bool) -> bool {
    match command {
        Command::Anyway(inner) => auto_fights(inner, by_human),
        Command::AutoResolve { .. } | Command::Defend { auto: true, .. } => true,
        // A computer player's entry of a site is fought for it; a human fights it on the screen.
        Command::EnterSite { .. } => !by_human,
        _ => false,
    }
}

/// A game being played.
pub struct Game {
    world: World,
    /// The battle being fought, which the game holds and the world's operations take as an
    /// argument (task 941). A save taken in one holds it.
    battle: Option<ActiveBattle>,
    /// Playing a replay: a battle an entry auto-resolves is only begun, the entries after it
    /// play it.
    replaying: bool,
    /// The battle an attack begins is left open, for the master to fight
    /// ([`Controller::defers_fights`]).
    defer_fights: bool,
    /// What plays the sides nobody sits for (a human's auto-resolve, a seat that sends nothing):
    /// named by the host ([`Game::set_battle_brain`]), never kept in a save.
    brain: Option<Box<dyn BattleBrain>>,
    state: save::GameState,
    recording: Option<replay::Recording>,
    history: undo::History,
}

/// Plays the side to play of a battle nobody sits for: the host names one for its game
/// ([`Game::set_battle_brain`]). The scripted battle AI is `f4x_ai::battle::brain`; a learned one
/// (`f4x-learn`) plugs in the same way.
pub trait BattleBrain {
    /// The next command for the side to play in `battle`, the battle in progress; `None` when it
    /// has none, and the side then flees.
    fn command(&mut self, battle: &Battle) -> Option<BattleCommand>;
}

impl Game {
    /// A game of this world in its first round, with undo off and nothing recorded. `rng` is the
    /// generator all its random numbers come from; one that made the world goes on from there.
    pub fn new(world: World, rng: GameRng) -> Self {
        let state = save::GameState::first_round(rng, step::turn_players(&world));
        world.set_round(state.round);
        Self {
            world,
            battle: None,
            replaying: false,
            defer_fights: false,
            brain: None,
            state,
            recording: None,
            history: undo::History::default(),
        }
    }

    /// The world as it is.
    pub fn world(&self) -> &World {
        &self.world
    }

    /// The battle being fought.
    pub fn battle(&self) -> Option<&f4x_battle::battle::Battle> {
        self.battle.as_ref().map(|a| &a.battle)
    }

    /// The battle with the overland units its fighters were copied from.
    pub fn active_battle(&self) -> Option<&ActiveBattle> {
        self.battle.as_ref()
    }

    /// Whether a battle is being fought.
    pub fn in_battle(&self) -> bool {
        self.battle.is_some()
    }

    /// The player a command acts for ([`World::command_actor_in`]): for a battle order, the side
    /// to play in the battle this game holds.
    pub fn command_actor(&self, command: &Command) -> Option<PlayerId> {
        self.world.command_actor_in(self.battle(), command)
    }

    /// Whether the command is the player's to give ([`World::may_command_in`]).
    pub fn may_command(&self, player: PlayerId, command: &Command) -> bool {
        self.world.may_command_in(self.battle(), player, command)
    }

    /// While set, a command that auto-resolves a battle only begins it: the master fights it
    /// (`Controller::defers_fights`).
    pub fn set_defer_fights(&mut self, on: bool) {
        self.defer_fights = on;
    }

    /// The battle, to change by hand (a cheat, a scenario or a test).
    pub fn battle_mut(&mut self) -> Option<&mut f4x_battle::battle::Battle> {
        self.battle.as_mut().map(|a| &mut a.battle)
    }

    /// The spells `player` knows that can be cast in a battle, in the order of the spell list. While
    /// the player fights in the battle, `castable` says whether the wizard can cast each now.
    pub fn battle_spells(&self, player: PlayerId) -> Vec<f4x_core::battle::spell::BattleSpell> {
        match self.battle().and_then(|b| Some((b, b.side_of(player)?))) {
            Some((battle, side)) => battle.battle_spells(side),
            None => self.world.known_battle_spells(player),
        }
    }

    /// The most mana the wizard can put into the spell now (its cost, if it takes no extra).
    pub fn battle_spell_most_mana(&self, player: PlayerId, spell: f4x_core::rules::SpellId) -> i32 {
        self.battle().map_or(0, |b| {
            b.side_of(player)
                .map_or(0, |side| b.spell_most_mana(side, spell))
        })
    }

    /// The casts the wizard of the side to play may make now.
    pub fn legal_battle_casts(&self) -> Vec<f4x_core::battle::spell::LegalCast> {
        self.battle().map_or_else(Vec::new, |b| b.legal_casts())
    }

    /// The spells a battle unit can cast, in the order of its sources.
    pub fn battle_unit_spells(&self, unit: usize) -> Vec<f4x_core::battle::spell::UnitSpell> {
        self.battle().map_or_else(Vec::new, |b| b.unit_spells(unit))
    }

    /// The spells a battle unit casts by charges, with the charges left and the turns until the
    /// next one comes back.
    pub fn battle_unit_charges(&self, unit: usize) -> Vec<f4x_core::battle::spell::SpellCharge> {
        self.battle()
            .map_or_else(Vec::new, |b| b.unit_charges(unit))
    }

    /// The casts the units of the side to play may make now.
    pub fn legal_unit_casts(&self) -> Vec<(usize, f4x_core::battle::spell::LegalCast)> {
        self.battle()
            .map_or_else(Vec::new, |b| b.legal_unit_casts())
    }

    /// Whether a unit can summon a demon now.
    pub fn can_summon_demon(&self, unit: usize) -> bool {
        self.battle().is_some_and(|b| b.demon_squares(unit).is_ok())
    }

    /// The combat information window for `viewer`, a wizard in the battle.
    pub fn battle_info(&self, viewer: PlayerId) -> Option<f4x_core::battle::info::BattleInfo> {
        self.world.battle_info(self.battle()?, viewer)
    }

    /// The overland unit battle unit `id` was copied from (`None` for one made in the fight).
    pub fn battle_unit_source(&self, id: usize) -> Option<hecs::Entity> {
        self.battle.as_ref()?.unit_source(id)
    }

    /// The world to change by hand: for setting one up, for cheats and for tests. A player sends
    /// commands ([`Game::apply`]) instead.
    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    /// The world and the generator, to change the world by hand in a way that draws.
    pub fn world_and_rng(&mut self) -> (&mut World, &mut GameRng) {
        (&mut self.world, &mut self.state.rng)
    }

    /// The seed this game started from.
    pub fn seed(&self) -> u64 {
        self.state.rng.seed()
    }

    /// How many random numbers have been drawn.
    pub fn draws(&self) -> u64 {
        self.state.rng.draws()
    }

    /// A command `player` sends: run, written down when the game is recording, and kept for
    /// undo. Refused when the game has ended, when the game does not have the player, when the
    /// command only sets a world up, when it is another player's to give
    /// ([`World::may_command`]), and on another player's turn ([`Game::turn`]) when it is no
    /// reaction (`game/reaction.rs`). What opens or answers a reaction ends the undo history.
    /// An attack on the human is not fought but held until it answers (`game/attack.rs`): such a
    /// command has no events of its own.
    pub fn apply(&mut self, player: PlayerId, command: Command) -> Vec<Event> {
        // A refusal changes nothing and records nothing.
        if let Some(why) = self.refusal(player, &command) {
            return vec![Event::Rejected(why)];
        }
        self.record_command(player, &command);
        let reacting = self.turn().is_some_and(|active| active != player);
        let requests = self.world.diplomacy.proposals().to_vec();
        let answered = self.answered_attack(&command);
        let mut events = match self.attack_to_hold(&command) {
            Some((attackers, defenders)) => match self.hold_attack(attackers, defenders) {
                Ok(()) => {
                    self.forget_history();
                    Vec::new()
                }
                Err(why) => vec![Event::Rejected(Rejection::BattleStart(why))],
            },
            None => self.run_fight_or_undoable(player, command.clone()),
        };
        // A refused command changed nothing, so it is not part of the record.
        if events.iter().any(|e| matches!(e, Event::Rejected(_))) {
            self.forget_last_command();
        } else {
            if let Some(at) = answered {
                self.state.attacks.remove(at);
            }
            let opened = self.open_reactions(&events);
            if opened || reacting || requests != self.world.diplomacy.proposals() {
                self.forget_history();
            }
        }
        events.extend(self.check_end());
        events
    }

    /// Run a command. One that auto-resolves a battle only begins it, and the game then plays the
    /// battle out with the battle AI, each command as one of its own (so each is recorded, and a
    /// replay needs no AI). A replay plays only the beginning: its next entries are the commands.
    fn run_fight_or_undoable(&mut self, player: PlayerId, command: Command) -> Vec<Event> {
        // A battle order is played by the game on the battle it holds; the world is told only
        // when the battle is over.
        if let Some((order, confirmed)) = battle_order(&command) {
            return self.play_battle(order, confirmed);
        }
        if !auto_fights(&command, self.world.human() == Some(player)) {
            return self.run_undoable(command);
        }
        let mut events = self.run_undoable(command);
        if !self.replaying
            && !self.defer_fights
            && !events.iter().any(|e| matches!(e, Event::Rejected(_)))
        {
            events.extend(self.fight_out());
        }
        events
    }

    /// Play one command of the battle on the battle itself. When it settles the winner the world
    /// is told to write it back ([`World::end_battle`]); either way it tidies up after the
    /// command, and the wizards' reserves follow the battle's mana.
    fn play_battle(&mut self, command: BattleCommand, confirmed: bool) -> Vec<Event> {
        let played = f4x_core::battle::world::play_battle(
            &mut self.world,
            &mut self.battle,
            command,
            confirmed,
            &mut self.state.rng,
        );
        played.unwrap_or_else(|e| vec![Event::Rejected(Rejection::Battle(e))])
    }

    /// Play the battle out with the battle AI, giving each command for the side to play. A battle
    /// that stalls ends with the side to play fleeing.
    fn fight_out(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        for _ in 0..20_000 {
            let Some(command) = self.next_battle_command() else {
                break;
            };
            if !self.send_battle(command, &mut events) {
                break;
            }
        }
        while self.in_battle() && self.send_battle(BattleCommand::Flee, &mut events) {}
        events
    }

    /// Play the next command of the battle being fought with the battle AI, for the side to play
    /// (the master's, when no controller takes the fight, [`Controller::fight`]). A side the AI
    /// has no command for, or whose command the game refuses, flees.
    pub fn play_battle_command(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        let taken = match self.next_battle_command() {
            Some(command) => self.send_battle(command, &mut events),
            None => false,
        };
        if !taken && self.in_battle() {
            self.send_battle(BattleCommand::Flee, &mut events);
        }
        events
    }

    /// Send a battle command for the side to play; whether the game took it.
    fn send_battle(&mut self, command: BattleCommand, events: &mut Vec<Event>) -> bool {
        let command = Command::Battle(command);
        let Some(player) = self.command_actor(&command) else {
            return false;
        };
        let out = self.apply(player, command);
        let taken = !out.iter().any(|e| matches!(e, Event::Rejected(_)));
        events.extend(out);
        taken
    }

    /// Why the game itself turns `command` of `player` down, before the world sees it.
    fn refusal(&self, player: PlayerId, command: &Command) -> Option<Rejection> {
        if self.state.game_over.is_some() {
            Some(Rejection::GameOver)
        } else if self.world.player(player).is_none() {
            Some(Rejection::NoSuchPlayer)
        } else if command.is_setup() {
            Some(Rejection::SetupOnly)
        } else if !self.world.may_command_in(self.battle(), player, command) {
            Some(Rejection::NotYourCommand)
        } else if self.turn().is_some_and(|active| active != player)
            && !self.is_reaction(player, command)
        {
            Some(Rejection::NotYourTurn)
        } else if matches!(command, Command::Defend { .. })
            && self.answered_attack(command).is_none()
        {
            Some(Rejection::BattleStart(BattleStartError::NoSuchAttack))
        } else {
            None
        }
    }

    /// Name what plays the sides nobody sits for: the scripted battle AI (`f4x_ai::battle::brain`)
    /// for the client, the console and the tools, a test's own for a test. Without one such a side
    /// flees.
    pub fn set_battle_brain(&mut self, brain: Option<Box<dyn BattleBrain>>) {
        self.brain = brain;
    }

    /// The next command of the brain for the side to play in the battle being fought; `None`
    /// without a battle, a brain, or a command from it.
    fn next_battle_command(&mut self) -> Option<BattleCommand> {
        let battle = &self.battle.as_ref()?.battle;
        self.brain.as_mut()?.command(battle)
    }
}

impl std::ops::Deref for Game {
    type Target = World;

    fn deref(&self) -> &World {
        &self.world
    }
}

/// Tests put a game in the round they need.
#[cfg(feature = "testutil")]
impl Game {
    /// Skip to `round` without playing the rounds between: the clock moves, the wars are as
    /// much older or younger, and the round's tally is worked out as a round's start does.
    pub fn set_round(&mut self, round: u32) {
        let skipped = i64::from(round) - i64::from(self.state.round);
        self.world.scenario_age_wars(skipped);
        self.world.scenario_reckon_tally(round);
        self.world.set_round(round);
        self.state.round = round;
    }
}

/// Tests give the orders of whichever player they need.
#[cfg(feature = "testutil")]
impl Game {
    /// Send `command` as the player it acts for ([`World::command_actor`]), or run it on the
    /// world when it sets the world up ([`Command::is_setup`]).
    pub fn command(&mut self, command: Command) -> Vec<Event> {
        if command.is_setup() {
            let mut events = self.world.apply_in(
                &mut self.battle,
                command,
                self.state.round,
                &mut self.state.rng,
            );
            events.extend(self.check_end());
            return events;
        }
        // One that names nobody is sent by whoever comes first: the world refuses it.
        let player = self.world.command_actor_in(self.battle(), &command);
        let player = player.or_else(|| self.world.player_ids().first().copied());
        self.apply(player.unwrap_or(f4x_core::player::MONSTERS), command)
    }
}

// Tests call the world operations that draw through the game, which hands them its generator.
#[cfg(feature = "testutil")]
f4x_core::drawing_ops!(Game);

/// Tests start and play battles through the game, which holds them.
#[cfg(feature = "testutil")]
impl Game {
    /// Begin a battle between two stacks.
    pub fn start_battle(
        &mut self,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
    ) -> Result<Vec<Event>, BattleStartError> {
        self.world
            .start_battle(&mut self.battle, attackers, defenders, &mut self.state.rng)
    }

    /// Carry out a battle command.
    pub fn battle_command(
        &mut self,
        command: BattleCommand,
    ) -> Result<Vec<Event>, f4x_battle::battle::BattleError> {
        let events = self.play_battle(command, false);
        match events.as_slice() {
            [Event::Rejected(Rejection::Battle(e))] => Err(*e),
            _ => Ok(events),
        }
    }

    /// Fight a battle to the end with the battle AI.
    pub fn auto_resolve(
        &mut self,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
    ) -> Vec<Event> {
        self.auto_resolve_with(attackers, defenders, None)
    }

    /// [`Game::auto_resolve`] with a limit on one wizard's mana.
    pub fn auto_resolve_with(
        &mut self,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
        mana_budget: Option<(PlayerId, u32)>,
    ) -> Vec<Event> {
        let mut events = self.world.begin_auto_battle(
            &mut self.battle,
            attackers,
            defenders,
            mana_budget,
            &mut self.state.rng,
        );
        if !events.iter().any(|e| matches!(e, Event::Rejected(_))) {
            events.extend(self.fight_out());
        }
        events
    }

    /// Fight the guards of a site.
    pub fn enter_site(
        &mut self,
        units: &[hecs::Entity],
        to: f4x_core::map::Position,
    ) -> Result<Vec<Event>, f4x_core::feature::lair::SiteError> {
        self.world
            .enter_site(&mut self.battle, units, to, &mut self.state.rng)
    }

    /// Scenario setup: change the battle on the table.
    pub fn scenario_edit_battle(&mut self, change: impl FnOnce(&mut f4x_battle::battle::Battle)) {
        if let Some(a) = self.battle.as_mut() {
            change(&mut a.battle);
        }
    }

    /// Scenario setup: give the wizard of `side` mana to cast with in the battle on the table.
    pub fn scenario_battle_caster(&mut self, side: f4x_battle::side::Side, mana: i32) {
        self.scenario_edit_battle(|b| {
            b.set_caster(
                side,
                f4x_battle::battlemagic::caster::BattleCaster::new(mana, mana, 10),
            );
        });
    }
}

#[cfg(feature = "testutil")]
impl From<f4x_core::world::testutil::Table> for Game {
    fn from(table: f4x_core::world::testutil::Table) -> Self {
        let mut game = Self::new(table.world, table.rng);
        game.battle = table.battle;
        game
    }
}

impl From<(World, GameRng)> for Game {
    fn from((world, rng): (World, GameRng)) -> Self {
        Self::new(world, rng)
    }
}

/// Tests set a world up and change it through the game.
#[cfg(feature = "testutil")]
impl std::ops::DerefMut for Game {
    fn deref_mut(&mut self) -> &mut World {
        &mut self.world
    }
}
