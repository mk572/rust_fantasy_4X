//! The game: a world and the flow that advances it (`docs/turn-structure.md` section 10). Holders
//! change the world by commands ([`Game::apply`]); setup, cheats and tests use [`Game::world_mut`].
//! The random numbers are the game's.

pub mod attack;
pub mod end;
mod mail;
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

fn auto_fights(command: &Command, by_human: bool) -> bool {
    match command {
        Command::Anyway(inner) => auto_fights(inner, by_human),
        Command::AutoResolve { .. } | Command::Defend { auto: true, .. } => true,
        // A computer player's entry of a site is fought for it; a human fights it on the screen.
        Command::EnterSite { .. } => !by_human,
        _ => false,
    }
}

fn starts_battle(command: &Command) -> bool {
    match command {
        Command::Anyway(inner) => starts_battle(inner),
        Command::BeginBattle { .. } | Command::Defend { .. } | Command::EnterSite { .. } => true,
        _ => false,
    }
}

pub struct Game {
    world: World,
    battle: Option<ActiveBattle>,
    replaying: bool,
    defer_fights: bool,
    brain: Option<Box<dyn BattleBrain>>,
    /// The sides whose computer player had a spell refused: they fight this battle out without spells.
    without_spells: [bool; 2],
    state: save::GameState,
    recording: Option<replay::Recording>,
    history: undo::History,
    mail: mail::Mail,
}

pub trait BattleBrain {
    fn command(&mut self, battle: &Battle) -> Option<BattleCommand>;

    /// The order of a side that casts no more spells.
    fn plain_command(&mut self, _battle: &Battle) -> Option<BattleCommand> {
        None
    }
}

impl Game {
    pub fn new(world: World, rng: GameRng) -> Self {
        let state = save::GameState::first(rng, step::turn_players(&world));
        Self {
            world,
            battle: None,
            replaying: false,
            defer_fights: false,
            brain: None,
            without_spells: [false; 2],
            state,
            recording: None,
            history: undo::History::default(),
            mail: mail::Mail::default(),
        }
    }

    pub fn world(&self) -> &World {
        &self.world
    }

    pub fn battle(&self) -> Option<&f4x_battle::battle::Battle> {
        self.battle.as_ref().map(|a| &a.battle)
    }

    pub fn active_battle(&self) -> Option<&ActiveBattle> {
        self.battle.as_ref()
    }

    pub fn in_battle(&self) -> bool {
        self.battle.is_some()
    }

    pub fn command_actor(&self, command: &Command) -> Option<PlayerId> {
        self.world.command_actor_in(self.battle(), command)
    }

    pub fn may_command(&self, player: PlayerId, command: &Command) -> bool {
        self.world.may_command_in(self.battle(), player, command)
    }

    pub fn set_defer_fights(&mut self, on: bool) {
        self.defer_fights = on;
    }

    pub fn battle_mut(&mut self) -> Option<&mut f4x_battle::battle::Battle> {
        self.battle.as_mut().map(|a| &mut a.battle)
    }

    pub fn battle_spells(&self, player: PlayerId) -> Vec<f4x_core::battle::spell::BattleSpell> {
        match self.battle().and_then(|b| Some((b, b.side_of(player)?))) {
            Some((battle, side)) => battle.battle_spells(side),
            None => self.world.known_battle_spells(player),
        }
    }

    pub fn battle_spell_most_mana(&self, player: PlayerId, spell: f4x_core::rules::SpellId) -> i32 {
        self.battle().map_or(0, |b| {
            b.side_of(player)
                .map_or(0, |side| b.spell_most_mana(side, spell))
        })
    }

    pub fn legal_battle_casts(&self) -> Vec<f4x_core::battle::spell::LegalCast> {
        self.battle().map_or_else(Vec::new, |b| b.legal_casts())
    }

    pub fn battle_unit_spells(&self, unit: usize) -> Vec<f4x_core::battle::spell::UnitSpell> {
        self.battle().map_or_else(Vec::new, |b| b.unit_spells(unit))
    }

    pub fn battle_unit_charges(&self, unit: usize) -> Vec<f4x_core::battle::spell::SpellCharge> {
        self.battle()
            .map_or_else(Vec::new, |b| b.unit_charges(unit))
    }

    pub fn legal_unit_casts(&self) -> Vec<(usize, f4x_core::battle::spell::LegalCast)> {
        self.battle()
            .map_or_else(Vec::new, |b| b.legal_unit_casts())
    }

    pub fn can_summon_demon(&self, unit: usize) -> bool {
        self.battle().is_some_and(|b| b.demon_squares(unit).is_ok())
    }

    pub fn battle_info(&self, viewer: PlayerId) -> Option<f4x_core::battle::info::BattleInfo> {
        self.world.battle_info(self.battle()?, viewer)
    }

    pub fn battle_unit_source(&self, id: usize) -> Option<hecs::Entity> {
        self.battle.as_ref()?.unit_source(id)
    }

    pub fn world_mut(&mut self) -> &mut World {
        &mut self.world
    }

    pub fn world_and_rng(&mut self) -> (&mut World, &mut GameRng) {
        (&mut self.world, &mut self.state.rng)
    }

    pub fn seed(&self) -> u64 {
        self.state.rng.seed()
    }

    pub fn draws(&self) -> u64 {
        self.state.rng.draws()
    }

    pub fn is_cheating(&self, player: PlayerId) -> bool {
        self.world.player(player).is_some_and(|p| p.is_cheating())
    }

    /// Switches a player's cheats on, which marks the game for good, or off. False where the game allows none.
    /// Nothing before a switch can be undone: that would take the mark away.
    pub fn set_cheating(&mut self, player: PlayerId, on: bool) -> bool {
        if on && !self.world.settings().console_cheats {
            return false;
        }
        if on != self.is_cheating(player) {
            self.world.set_cheating(player, on);
            if on {
                let entry = format!("turn {}: mode override", self.world.round());
                self.world.record_override(&entry);
            }
            self.forget_history();
        }
        true
    }

    /// An attack on the human is held until answered (`game/attack.rs`): such a command has no events.
    pub fn apply(&mut self, player: PlayerId, command: Command) -> Vec<Event> {
        if !self.keeps_mail() {
            return self.apply_command(player, command);
        }
        let mut witnesses = self.fighters();
        witnesses.push(player);
        self.mail.depth += 1;
        let events = self.apply_command(player, command);
        self.mail.depth -= 1;
        if self.mail.depth == 0 {
            witnesses.extend(self.fighters());
            self.post(&events, &witnesses);
        }
        events
    }

    fn apply_command(&mut self, player: PlayerId, command: Command) -> Vec<Event> {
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

    /// An auto-resolved battle is recorded command by command, so a replay needs no AI.
    fn run_fight_or_undoable(&mut self, player: PlayerId, command: Command) -> Vec<Event> {
        if let Some((order, confirmed)) = battle_order(&command) {
            return self.play_battle(order, confirmed);
        }
        let auto = auto_fights(&command, self.world.is_human(player))
            || (starts_battle(&command) && self.world.option_rules().battles_automatic);
        let mut events = self.run_undoable(command);
        if !auto {
            return events;
        }
        if !self.replaying
            && !self.defer_fights
            && !events.iter().any(|e| matches!(e, Event::Rejected(_)))
        {
            events.extend(self.fight_out());
        }
        events
    }

    fn play_battle(&mut self, command: BattleCommand, confirmed: bool) -> Vec<Event> {
        let played = f4x_core::battle::world::play_battle(
            &mut self.world,
            &mut self.battle,
            command,
            confirmed,
            &mut self.state.rng,
        );
        if self.battle.is_none() {
            self.without_spells = [false; 2];
        }
        played.unwrap_or_else(|e| vec![Event::Rejected(Rejection::Battle(e))])
    }

    fn fight_out(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        for _ in 0..20_000 {
            let Some(command) = self.next_battle_command() else {
                break;
            };
            if !self.send_computer(command, &mut events) {
                break;
            }
        }
        while self.in_battle() && self.send_battle(BattleCommand::Flee, &mut events) {}
        events
    }

    pub fn play_battle_command(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        let mut taken = false;
        // A second time only after a refused spell.
        for _ in 0..2 {
            let given_up = self.spells_given_up();
            taken = match self.next_battle_command() {
                Some(command) => self.send_computer(command, &mut events),
                None => false,
            };
            if given_up == self.spells_given_up() {
                break;
            }
        }
        if !taken && self.in_battle() {
            self.send_battle(BattleCommand::Flee, &mut events);
        }
        events
    }

    /// A refused spell is no end of the fight, but the side casts no more.
    fn send_computer(&mut self, command: BattleCommand, events: &mut Vec<Event>) -> bool {
        let spell = command.is_spell();
        self.send_battle(command, events) || (spell && self.give_up_spells())
    }

    /// Whether the side whose turn it is casts no more spells in this battle.
    pub fn spells_given_up(&self) -> bool {
        self.battle()
            .is_some_and(|b| self.without_spells[b.active.index()])
    }

    /// The computer player of the side whose turn it is had a spell refused. False if it had given up already.
    pub fn give_up_spells(&mut self) -> bool {
        let Some(side) = self.battle().map(|b| b.active.index()) else {
            return false;
        };
        !std::mem::replace(&mut self.without_spells[side], true)
    }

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
        } else if self.turn() == Some(player)
            && !self.in_battle()
            && self.waiting_attack().is_some()
        {
            Some(Rejection::BattleStart(BattleStartError::InProgress))
        } else if matches!(command, Command::Defend { .. })
            && self.answered_attack(command).is_none()
        {
            Some(Rejection::BattleStart(BattleStartError::NoSuchAttack))
        } else {
            None
        }
    }

    pub fn set_battle_brain(&mut self, brain: Option<Box<dyn BattleBrain>>) {
        self.brain = brain;
    }

    fn next_battle_command(&mut self) -> Option<BattleCommand> {
        let battle = &self.battle.as_ref()?.battle;
        let plain = self.without_spells[battle.active.index()];
        let brain = self.brain.as_mut()?;
        if plain {
            brain.plain_command(battle)
        } else {
            brain.command(battle)
        }
    }
}

impl std::ops::Deref for Game {
    type Target = World;

    fn deref(&self) -> &World {
        &self.world
    }
}

#[cfg(feature = "testutil")]
impl Game {
    pub fn set_round(&mut self, round: u32) {
        let skipped = i64::from(round) - i64::from(self.round());
        self.world.scenario_age_wars(skipped);
        self.world.set_round(round);
        self.world.scenario_reckon_tally();
    }
}

#[cfg(feature = "testutil")]
impl Game {
    pub fn command(&mut self, command: Command) -> Vec<Event> {
        if command.is_setup() {
            let mut events = self
                .world
                .apply_in(&mut self.battle, command, &mut self.state.rng);
            events.extend(self.check_end());
            return events;
        }
        let player = self.world.command_actor_in(self.battle(), &command);
        let player = player.or_else(|| self.world.player_ids().first().copied());
        self.apply(player.unwrap_or(f4x_core::player::MONSTERS), command)
    }
}

#[cfg(feature = "testutil")]
f4x_core::drawing_ops!(Game);

#[cfg(feature = "testutil")]
impl Game {
    pub fn start_battle(
        &mut self,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
    ) -> Result<Vec<Event>, BattleStartError> {
        self.world
            .start_battle(&mut self.battle, attackers, defenders, &mut self.state.rng)
    }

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

    pub fn auto_resolve(
        &mut self,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
    ) -> Vec<Event> {
        self.auto_resolve_with(attackers, defenders, None)
    }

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

    pub fn enter_site(
        &mut self,
        units: &[hecs::Entity],
        to: f4x_core::map::Position,
    ) -> Result<Vec<Event>, f4x_core::feature::lair::SiteError> {
        self.world
            .enter_site(&mut self.battle, units, to, &mut self.state.rng)
    }

    pub fn scenario_edit_battle(&mut self, change: impl FnOnce(&mut f4x_battle::battle::Battle)) {
        if let Some(a) = self.battle.as_mut() {
            change(&mut a.battle);
        }
    }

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

#[cfg(feature = "testutil")]
impl std::ops::DerefMut for Game {
    fn deref_mut(&mut self) -> &mut World {
        &mut self.world
    }
}
