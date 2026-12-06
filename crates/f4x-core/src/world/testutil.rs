//! Content for unit tests: [`shipped`] is the game's own `content/`. [`Table`] is a world with
//! the dice a test rolls for it, and [`fresh`] loads one that `new_game` made.
//!
//! Tests: none, because this is test support.

pub mod sweep;

use crate::player::PlayerId;
use crate::world::rng::GameRng;
use crate::world::World;
use crate::world::{Command, Event};
use f4x_def::content::Content;
/// An entity, as [`drawing_ops`](crate::drawing_ops) names it for the crate that expands it.
pub use hecs::Entity;

/// The game's own `content/` folder, loaded by the real loader (`f4x_def::testdir::shipped`), as
/// a copy for a `World`, which owns its content.
pub fn shipped() -> Content {
    crate::battle::world::set_battle_ai(battle_policy);
    f4x_def::testdir::shipped().clone()
}

/// The battle player of core's own tests: every unit hits what is next to it, shoots what it can
/// or walks at the nearest enemy, with no walls and no spells. It stands in for the scripted
/// battle AI (`f4x_ai::battle`), which core cannot use, wherever a test only needs a fight to
/// get played to the end.
pub fn battle_policy(
    _world: &crate::world::World,
    battle: &crate::battle::Battle,
) -> Option<crate::battle::BattleCommand> {
    use crate::battle::{BattleCommand, RangedKind};
    use f4x_battle::map::distance;
    let side = battle.active;
    for unit in battle.active_units(side) {
        if unit.moves_left == 0 {
            continue;
        }
        let Some(enemy) = battle
            .active_units(side.other())
            .filter(|e| battle.seen_by(side, e.id))
            .min_by_key(|e| (distance(unit.cell, e.cell), e.id))
        else {
            return Some(BattleCommand::EndTurn);
        };
        if unit.can_attack() {
            if distance(unit.cell, enemy.cell) == 1 {
                return Some(BattleCommand::Attack {
                    unit: unit.id,
                    target: enemy.id,
                });
            }
            let shoots = matches!(unit.ranged_kind, RangedKind::Missile | RangedKind::Magic)
                && unit.own_ranged > 0
                && unit.ammo > 0;
            if shoots && !battle.blocked_by_darkness(unit.id, enemy.id) {
                return Some(BattleCommand::Shoot {
                    unit: unit.id,
                    target: enemy.id,
                });
            }
        }
        if unit.moves_left > 0 {
            let here = distance(unit.cell, enemy.cell);
            let best = battle
                .reachable(unit.id)
                .into_iter()
                .min_by_key(|&(p, cost)| (distance(p, enemy.cell), cost, p));
            if let Some((to, _)) = best {
                if distance(to, enemy.cell) < here {
                    return Some(BattleCommand::Move { unit: unit.id, to });
                }
            }
        }
        return Some(BattleCommand::Done { unit: unit.id });
    }
    Some(BattleCommand::EndTurn)
}

/// The saved fresh games of [`fresh`]: (computer wizards, seed).
pub const FRESH_WORLDS: [(u8, u64); 4] = [(2, 7), (3, 3), (3, 7), (3, 11)];

/// Where the saved fresh games of [`fresh`] are (`crates/f4x-core/tests/saves`).
pub fn saves_dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/saves")
}

/// The file of the fresh game with `wizards` computer wizards on `seed`.
pub fn fresh_file(wizards: u8, seed: u64) -> std::path::PathBuf {
    saves_dir().join(format!("fresh_w{wizards}_s{seed}.save"))
}

/// A new game of `wizards` computer wizards on `seed`, on the shipped content, loaded from its
/// save: the world `f4x_newgame::setup::new_game` made, with a real map, cities, units and wizards,
/// and the generator where the setup left it.
/// Core cannot make one itself (the crate that does sits above it); the test `fixtures` of
/// `f4x-newgame` keeps these files equal to what it makes, and rewrites them with
/// `F4X_REFRESH_FIXTURES=1 cargo test -p f4x-newgame --test it fixtures`.
pub fn fresh(wizards: u8, seed: u64) -> Result<Table, String> {
    let path = fresh_file(wizards, seed);
    let failed = |e: String| {
        format!(
            "{}: {e} (rewrite the fresh games with F4X_REFRESH_FIXTURES=1 cargo test -p f4x-newgame --test it fixtures)",
            path.display()
        )
    };
    let (world, _) =
        crate::world::save::file::load_game(&path, shipped()).map_err(|e| failed(e.to_string()))?;
    let dice =
        std::fs::read_to_string(path.with_extension("rng")).map_err(|e| failed(e.to_string()))?;
    let rng = ron::from_str(&dice).map_err(|e| failed(e.to_string()))?;
    Ok(Table::new(world, rng))
}

/// A world, the generator its tests draw from and the round: what a game holds, without the flow
/// of the game. It reads and changes like its [`World`]; what draws is given the generator, and a
/// command the round.
pub struct Table {
    pub world: World,
    pub rng: GameRng,
    pub round: u32,
    /// The battle being fought, which a game holds beside its world.
    pub battle: Option<crate::battle::world::ActiveBattle>,
}

impl Table {
    /// In the first round.
    pub fn new(world: World, rng: GameRng) -> Self {
        Self {
            world,
            rng,
            round: crate::world::FIRST_ROUND,
            battle: None,
        }
    }

    /// A world with nothing in it, with dice from `seed`.
    pub fn empty(seed: u64) -> Self {
        Self::new(World::new(), GameRng::new(seed))
    }

    /// The world and the generator, for an operation that has no method here.
    pub fn world_and_rng(&mut self) -> (&mut World, &mut GameRng) {
        (&mut self.world, &mut self.rng)
    }

    pub fn seed(&self) -> u64 {
        self.rng.seed()
    }

    pub fn draws(&self) -> u64 {
        self.rng.draws()
    }

    pub fn apply(&mut self, command: Command) -> Vec<Event> {
        // A battle's commands are played by the holder of the battle, not by the world.
        if let Command::Battle(command) = command {
            return self
                .battle_command(command)
                .unwrap_or_else(|e| vec![Event::Rejected(crate::world::Rejection::Battle(e))]);
        }
        // As the game does, one that auto-resolves a battle is fought out.
        let fights = matches!(
            command,
            Command::AutoResolve { .. } | Command::Defend { auto: true, .. }
        );
        let mut events = self
            .world
            .apply_in(&mut self.battle, command, self.round, &mut self.rng);
        if fights && !events.iter().any(|e| matches!(e, Event::Rejected(_))) {
            events.extend(self.play_out());
        }
        events
    }

    /// The battle being fought.
    pub fn battle(&self) -> Option<&crate::battle::Battle> {
        self.battle.as_ref().map(|a| &a.battle)
    }

    /// Whether a battle is being fought.
    pub fn in_battle(&self) -> bool {
        self.battle.is_some()
    }

    /// The player a command acts for ([`World::command_actor_in`]).
    pub fn command_actor(&self, command: &Command) -> Option<PlayerId> {
        self.world.command_actor_in(self.battle(), command)
    }

    /// Whether the command is the player's to give ([`World::may_command_in`]).
    pub fn may_command(&self, player: PlayerId, command: &Command) -> bool {
        self.world.may_command_in(self.battle(), player, command)
    }

    /// Everything needed to continue this game later, the battle included.
    pub fn snapshot(&self) -> crate::world::save::Snapshot {
        self.world.snapshot_in(self.battle.as_ref())
    }

    /// Scenario setup: change the battle on the table (its map, where its units stand). Does
    /// nothing when there is no battle.
    pub fn scenario_edit_battle(&mut self, change: impl FnOnce(&mut crate::battle::Battle)) {
        if let Some(a) = self.battle.as_mut() {
            change(&mut a.battle);
        }
    }

    /// Give the wizard of `side` in the battle on the table `mana` to cast with and the same to
    /// spend, with a casting skill of ten.
    pub fn scenario_battle_caster(&mut self, side: crate::battle::Side, mana: i32) {
        self.scenario_edit_battle(|b| {
            b.set_caster(
                side,
                f4x_battle::battlemagic::caster::BattleCaster::new(mana, mana, 10),
            );
        });
    }

    /// Begin a battle between two stacks.
    pub fn start_battle(
        &mut self,
        attackers: &[Entity],
        defenders: &[Entity],
    ) -> Result<Vec<Event>, crate::battle::world::BattleStartError> {
        self.world
            .start_battle(&mut self.battle, attackers, defenders, &mut self.rng)
    }

    /// Carry out a battle command, as the game that holds the battle does.
    pub fn battle_command(
        &mut self,
        command: f4x_battle::battle::BattleCommand,
    ) -> Result<Vec<Event>, f4x_battle::battle::BattleError> {
        crate::battle::world::play_battle(
            &mut self.world,
            &mut self.battle,
            command,
            false,
            &mut self.rng,
        )
    }

    /// Fight a battle to the end with the battle AI.
    pub fn auto_resolve(&mut self, attackers: &[Entity], defenders: &[Entity]) -> Vec<Event> {
        self.auto_resolve_with(attackers, defenders, None)
    }

    /// [`Table::auto_resolve`] with a limit on what one wizard may spend of the mana reserve.
    pub fn auto_resolve_with(
        &mut self,
        attackers: &[Entity],
        defenders: &[Entity],
        mana_budget: Option<(PlayerId, u32)>,
    ) -> Vec<Event> {
        let mut events = self.world.begin_auto_battle(
            &mut self.battle,
            attackers,
            defenders,
            mana_budget,
            &mut self.rng,
        );
        events.extend(self.play_out());
        events
    }

    /// Play the battle on the table to its end with the battle AI.
    fn play_out(&mut self) -> Vec<Event> {
        use f4x_battle::battle::BattleCommand;
        let mut events = Vec::new();
        for _ in 0..20_000 {
            let Some(active) = self.battle.as_ref() else {
                break;
            };
            let Some(command) = self.world.next_battle_command(&active.battle) else {
                break;
            };
            match self.battle_command(command) {
                Ok(e) => events.extend(e),
                Err(_) => break,
            }
        }
        // A battle that somehow stalls ends with the active side fleeing.
        while self.battle.is_some() {
            match self.battle_command(BattleCommand::Flee) {
                Ok(e) => events.extend(e),
                Err(_) => break,
            }
        }
        events
    }

    /// Fight the guards of a site.
    pub fn enter_site(
        &mut self,
        units: &[Entity],
        to: crate::map::Position,
    ) -> Result<Vec<Event>, crate::feature::lair::SiteError> {
        self.world
            .enter_site(&mut self.battle, units, to, &mut self.rng)
    }

    pub fn start_round(&mut self, round: u32) -> Vec<Event> {
        self.world.start_round(round, &mut self.rng)
    }

    pub fn start_player_turn(&mut self, player: PlayerId, round: u32) -> Vec<Event> {
        self.world.start_player_turn(player, round, &mut self.rng)
    }

    pub fn end_player_turn(&mut self, player: PlayerId) -> Vec<Event> {
        self.world.end_player_turn(player, &mut self.rng)
    }

    pub fn end_round(&mut self) -> Vec<Event> {
        self.world.end_round(&mut self.rng)
    }
}

impl From<(World, GameRng)> for Table {
    fn from((world, rng): (World, GameRng)) -> Self {
        Self::new(world, rng)
    }
}

impl std::ops::Deref for Table {
    type Target = World;

    fn deref(&self) -> &World {
        &self.world
    }
}

impl std::ops::DerefMut for Table {
    fn deref_mut(&mut self) -> &mut World {
        &mut self.world
    }
}

crate::drawing_ops!(Table);

/// For a test type with a `world_and_rng` method: the world operations that draw, as methods that
/// hand them the generator. A test then calls them as it calls any other.
#[macro_export]
macro_rules! drawing_ops {
    ($kind:ty) => {
        $crate::drawing_ops! { $kind;
            autobuild_choice(city: $crate::world::testutil::Entity, owner: $crate::player::PlayerId) -> Option<$crate::city::production::ProductionItem>;
            set_autobuild(city: $crate::world::testutil::Entity, plan: Option<$crate::city::autobuild::BuildPlan>) -> Result<(), $crate::city::production::ProductionError>;
            conquer_city(city: $crate::world::testutil::Entity, winner: $crate::player::PlayerId, city_damage: u32) -> Vec<$crate::world::Event>;
            raze_city(player: $crate::player::PlayerId, city: $crate::world::testutil::Entity) -> Vec<$crate::world::Event>;
            found_neutral_city(pos: $crate::map::Position, race: $crate::rules::RaceId) -> $crate::world::testutil::Entity;
            apply_production(city: $crate::world::testutil::Entity, production: f4x_def::half_int::HalfInt) -> Option<$crate::city::production::Finished>;
            declare_peace(a: $crate::player::PlayerId, b: $crate::player::PlayerId) -> ();
            meld(units: &[$crate::world::testutil::Entity]) -> Result<Vec<$crate::world::Event>, $crate::feature::node::MeldError>;
            add_hero(kind: usize) -> Option<$crate::world::testutil::Entity>;
            pick_hero(player: $crate::player::PlayerId, zero_cost: bool, class: $crate::hero::kind::Class) -> Option<usize>;
            cheat_offer(player: $crate::player::PlayerId, what: $crate::player::offer::OfferKind, round: u32) -> Option<$crate::player::offer::Offer>;
            turn_off_unit_spell(player: $crate::player::PlayerId, unit: $crate::world::testutil::Entity, spell: $crate::rules::SpellId) -> Result<Vec<$crate::world::Event>, $crate::wizard::magic::MagicError>;
            capture_city(city: $crate::world::testutil::Entity, winner: $crate::player::PlayerId) -> Vec<$crate::world::Event>;
            resign(player: $crate::player::PlayerId) -> Result<Vec<$crate::world::Event>, $crate::wizard::fortress::FortressError>;
            destroy_city(city: $crate::world::testutil::Entity) -> Result<Vec<$crate::world::Event>, $crate::wizard::fortress::FortressError>;
            init_wizard(player: $crate::player::PlayerId, books: &[($crate::rules::Realm, u8)], retorts: &[$crate::wizard::magic::Retort], start_spells: Option<&[$crate::rules::SpellId]>) -> Result<(), $crate::wizard::magic::MagicError>;
            refill_research(player: $crate::player::PlayerId) -> ();
            start_cast(player: $crate::player::PlayerId, spell: $crate::rules::SpellId, target: Option<$crate::rules::exec::Target>) -> Result<Vec<$crate::world::Event>, $crate::wizard::magic::MagicError>;
            start_cast_with(player: $crate::player::PlayerId, spell: $crate::rules::SpellId, target: Option<$crate::rules::exec::Target>, extra: i32) -> Result<Vec<$crate::world::Event>, $crate::wizard::magic::MagicError>;
            finish_cast_with_target(player: $crate::player::PlayerId, target: $crate::rules::exec::Target) -> Result<Vec<$crate::world::Event>, $crate::wizard::magic::MagicError>;
            create_wizard(player: $crate::player::PlayerId, build: &$crate::wizard::WizardBuild) -> Result<(), $crate::wizard::BuildError>;
            cheat_defeat_player(loser: $crate::player::PlayerId, winner: $crate::player::PlayerId) -> Vec<$crate::world::Event>;
            cheat_eliminate(player: $crate::player::PlayerId, by: $crate::player::PlayerId) -> Vec<$crate::world::Event>;
            cheat_add_lair(pos: $crate::map::Position, feature: $crate::map::FeatureId, strong: bool) -> Result<(), String>;
            cheat_reroll_hero(kind: usize) -> Result<(), String>;
            cheat_event(kind: $crate::world_event::EventKind, victim: $crate::player::PlayerId) -> Result<Vec<$crate::world::Event>, String>;
        }
    };
    ($kind:ty; $($name:ident($($arg:ident: $of:ty),*) -> $ret:ty;)*) => {
        impl $kind {
            $(
                #[allow(clippy::unused_unit)]
                pub fn $name(&mut self, $($arg: $of),*) -> $ret {
                    let (world, rng) = self.world_and_rng();
                    world.$name($($arg,)* rng)
                }
            )*

            /// Uniform random integer in `1..=n`, from the test's generator.
            pub fn roll(&mut self, n: u32) -> u32 {
                self.world_and_rng().1.roll(n)
            }

            /// The next value of the test's generator.
            pub fn next_u64(&mut self) -> u64 {
                $crate::world::rng::RngCore::next_u64(self.world_and_rng().1)
            }
        }
    };
}
