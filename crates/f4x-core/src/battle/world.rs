//! Joining battles to the game: building one from overland units, running it through
//! commands, and writing its results back.
//!
//! Tests: in battle/tests.rs.

use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::Ability;
use crate::rules::{Stat, UnitId};
use crate::unit::Hurt;
use crate::world::rng::GameRng;
use crate::world::{Event, World};
use f4x_def::half_int::HalfInt;
use rand::RngCore as _;

use super::{Battle, BattleCommand, BattleError, Side, Status};
use f4x_battle::battle::outcome::{BattleOutcome, Raised, UnitOutcome};

/// Which unit of the world each unit of a battle's outcome was (`UnitOutcome::source` indexes
/// `sources`), and the units that did not fight.
pub struct Roster {
    pub sources: Vec<hecs::Entity>,
    pub lair: Option<hecs::Entity>,
    pub left_out: Vec<(Side, hecs::Entity)>,
    pub benched: Vec<hecs::Entity>,
}

/// A battle in progress and the overland units its fighters were copied from. The game holds it
/// (`f4x-master`); the world's operations take it as an argument.
pub struct ActiveBattle {
    pub battle: Battle,
    /// `BattleUnit::source` indexes this list.
    pub sources: Vec<hecs::Entity>,
    /// Units that stayed out of a fight on the sea (land units aboard a ship): they share the
    /// fate of their side.
    pub left_out: Vec<(Side, hecs::Entity)>,
    /// Defenders that stood on the square but are not among the nine who fight. They stay out
    /// of the battle; if the defence loses they flee (`World::bench_flees`), if it wins they stay.
    pub benched: Vec<hecs::Entity>,
    /// The lair being assaulted, if this is a fight against a site's guards (`Battle::site` is
    /// the square the fight is on).
    pub lair: Option<hecs::Entity>,
}

impl ActiveBattle {
    /// The overland unit battle unit `id` was copied from (`None` for a unit made in the fight,
    /// such as a summon).
    pub fn unit_source(&self, id: usize) -> Option<hecs::Entity> {
        let index = self.battle.unit(id)?.source?;
        self.sources.get(index).copied()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BattleStartError {
    /// A battle is already being fought.
    InProgress,
    /// A side is empty, or its units are not one player's on one square.
    BadSides,
    /// An auto-resolved attack must come from an adjacent square.
    NotAdjacent,
    /// The sides have a pact or an alliance: it has to be broken first, by a player.
    Treaty,
    /// No attack of those units waits for these defenders' answer.
    NoSuchAttack,
    /// The attackers, or some of them, cannot move onto the defenders' square (land units onto
    /// the sea, ships onto land).
    CannotReach,
}

impl BattleStartError {
    /// The key of its sentence in `content/text`.
    pub fn key(self) -> &'static str {
        match self {
            Self::InProgress => "refuse_map.battle_start_error_in_progress",
            Self::BadSides => "refuse_map.battle_start_error_bad_sides",
            Self::NotAdjacent => "refuse_map.battle_start_error_not_adjacent",
            Self::Treaty => "refuse_map.battle_start_error_treaty",
            Self::NoSuchAttack => "refuse_map.battle_start_error_no_such_attack",
            Self::CannotReach => "refuse_map.battle_start_error_cannot_reach",
        }
    }
}

pub use f4x_battle::weapon::{caster_mana_of, ranged_kind_of, weapon_attack_of, weapon_shot_of};

/// Something that plays a wizard's side of a battle: it is asked for one command at a time.
/// The scripted player is `f4x_ai::battle`, set once with [`set_battle_ai`]; a learned one
/// (`f4x-learn`) is plugged in with [`World::set_battle_brain`]. The brain sees the whole game, as
/// a player does.
pub trait BattleBrain {
    /// The next command for the side to play in `battle`, the battle in progress.
    fn command(&mut self, world: &World, battle: &Battle) -> BattleCommand;
}

/// The orders of auto-resolved battles, which a replay records and gives back
/// (`f4x-master`, `game/replay.rs`). Not part of a save.
#[derive(Default)]
pub(crate) struct AutoOrders {
    /// Orders for the next auto-resolved battle, given in place of asking for them.
    script: Option<Vec<BattleCommand>>,
    /// The orders asked for in the last one.
    given: Option<Vec<BattleCommand>>,
}

/// The scripted battle player that plays every side no brain was set for.
static BATTLE_AI: std::sync::OnceLock<fn(&World, &Battle) -> Option<BattleCommand>> =
    std::sync::OnceLock::new();

/// Name the scripted battle player: `f4x_ai::battle::install` calls this once. The battle AI is
/// behaviour, so it lives in the AI crate; the game only asks it for the next command. Without
/// one (and without a brain for the side) a battle has no next command.
pub fn set_battle_ai(ai: fn(&World, &Battle) -> Option<BattleCommand>) {
    let _ = BATTLE_AI.set(ai);
}

impl World {
    /// Let `brain` play the battles of `player` (an AI wizard) from now on; `None` goes back to
    /// the scripted battle AI.
    pub fn set_battle_brain(&mut self, player: PlayerId, brain: Option<Box<dyn BattleBrain>>) {
        let Some(player) = self.player_entity(player) else {
            return;
        };
        self.battle_brains.retain(|(p, _)| *p != player);
        if let Some(b) = brain {
            self.battle_brains.push((player, b));
        }
    }

    /// The next command for the side to play: from the brain of its wizard if it has one, else
    /// from the scripted battle AI ([`set_battle_ai`]). `None` when no battle is on or there is no AI.
    pub fn next_battle_command(&mut self, battle: &Battle) -> Option<BattleCommand> {
        let player = battle.player_of(battle.active);
        let owner = self.player_entity(player);
        if let Some(k) = self
            .battle_brains
            .iter()
            .position(|(p, _)| Some(*p) == owner)
        {
            // Take the brain out while it looks at the game.
            let (p, mut brain) = self.battle_brains.swap_remove(k);
            let c = brain.command(self, battle);
            self.battle_brains.push((p, brain));
            return Some(c);
        }
        BATTLE_AI.get().and_then(|ai| ai(self, battle))
    }

    /// Give the next auto-resolved battle these orders, in place of asking the brains and the
    /// battle AI; when they run out, the battle ends as it does with nobody to ask. `None` goes
    /// back to asking.
    pub fn script_battle_orders(&mut self, orders: Option<Vec<BattleCommand>>) {
        self.auto_orders.script = orders;
    }

    /// The orders asked for in the last auto-resolved battle, in order, the one the rules
    /// refused included; `None` when none was fought since they were last taken.
    pub fn take_battle_orders(&mut self) -> Option<Vec<BattleCommand>> {
        self.auto_orders.given.take()
    }

    /// Is a battle being fought? (The game holds it: `f4x-master`'s `Game::battle`.)
    pub fn in_battle(&self) -> bool {
        self.battle_between.is_some()
    }

    /// What a strategic battle (the battle AI playing for `player` in the background) may spend
    /// of the mana reserve unless the player says otherwise: the lower of the casting skill and
    /// a part of the reserve (`background_mana_percent`), at least one. `None` when the wizard has no mana or knows no spell
    /// that can be cast in a battle: there is nothing to ask.
    pub fn strategic_mana_default(&self, player: PlayerId) -> Option<u32> {
        let mana = u32::try_from(self.player(player)?.treasury().mana.floor()).ok()?;
        if mana == 0 || self.known_battle_spells(player).is_empty() {
            return None;
        }
        let skill = self
            .wizard(player)?
            .casting_skill(&self.content.rules)
            .max(0) as u32;
        let share = mana.saturating_mul(self.content.rules.battle.background_mana_percent) / 100;
        Some(skill.min(share).max(1).min(mana))
    }

    /// Hurt an overland unit with a damage spell of `strength`, by the dice of a battle: its
    /// figures and wounds are those of the unit, and a unit that loses its last figure is
    /// destroyed. Returns whether it was.
    pub(crate) fn spell_hit_overland_unit(
        &mut self,
        unit: hecs::Entity,
        strength: i32,
        traits: &crate::rules::effects::DamageTraits,
        nature: f4x_def::rules::attack_nature::AttackNature,
        rng: &mut dyn rand::RngCore,
    ) -> bool {
        let Some(mut state) = self.overland_defender(unit) else {
            return false;
        };
        let _ = f4x_battle::battlemagic::casting::damage_state_with_spell(
            &self.content.rules,
            &mut state,
            strength,
            traits,
            nature,
            rng,
        );
        if state.figures == 0 {
            self.remove_unit(unit, crate::hero::Fate::Slain);
            return true;
        }
        let hurt = state.figures_max as i32 * state.hits - state.hit_points();
        self.put(unit, Hurt(hurt.max(0) as u32));
        false
    }

    /// The odds of [`Self::spell_hit_overland_unit`] on a unit (task 886), struck `bolts` times
    /// in a row until it dies (Chaos Rift strikes five times): over `samples` strikes on copies
    /// of the unit, drawn from a stream of their own (the game's is not touched), the share that
    /// kill it, and the mean share of its full hit points lost in the others (counted as none
    /// where it dies). `None` for something that is not a unit.
    pub(crate) fn overland_hit_odds(
        &self,
        unit: hecs::Entity,
        strength: i32,
        traits: &crate::rules::effects::DamageTraits,
        nature: f4x_def::rules::attack_nature::AttackNature,
        bolts: u32,
        samples: u32,
    ) -> Option<(f32, f32)> {
        use rand::SeedableRng;
        let start = self.overland_defender(unit)?;
        let full = (start.figures_max as i32 * start.hits).max(1) as f32;
        let mut rng = rand_pcg::Pcg64Mcg::seed_from_u64(0x0DD5 ^ unit.to_bits().get());
        let (mut deaths, mut wounds) = (0u32, 0.0f32);
        for _ in 0..samples {
            let mut state = start.clone();
            for _ in 0..bolts {
                let _ = f4x_battle::battlemagic::casting::damage_state_with_spell(
                    &self.content.rules,
                    &mut state,
                    strength,
                    traits,
                    nature,
                    &mut rng,
                );
                if state.figures == 0 {
                    break;
                }
            }
            if state.figures == 0 {
                deaths += 1;
            } else {
                wounds += (start.hit_points() - state.hit_points()).max(0) as f32 / full;
            }
        }
        let n = samples.max(1) as f32;
        Some((deaths as f32 / n, wounds / n))
    }

    /// An overland unit as a defender: what its numbers are now, with the global enchantments of
    /// its owner, and the wounds it has.
    fn overland_defender(&self, unit: hecs::Entity) -> Option<super::attack::DefenderState> {
        let view = self.units();
        view.unit_def(unit)?;
        let rules = &self.content.rules;
        let abilities = view.unit_abilities(unit);
        let enchantments = view.unit_enchantment_ids(unit);
        let hits = view.unit_stat(unit, Stat::MaxHp).max(1);
        let figures = view.unit_stat(unit, Stat::Figures).max(1) as u32;
        let hurt = self
            .ecs
            .get::<&Hurt>(unit)
            .map_or(0, |h| h.0 as i32)
            .min(hits * figures as i32 - 1);
        let lucky = abilities.contains(&Ability::new(39 /* lucky */));
        let figures_left = ((hits * figures as i32 - hurt + hits - 1) / hits) as u32;
        Some(super::attack::DefenderState {
            hits,
            extra_hits: 0,
            defense: view.unit_stat(unit, Stat::Defense),
            immunities: f4x_def::rules::immunity::Immunities::of(&abilities, &enchantments, rules),
            resistance: view.unit_stat(unit, Stat::Resistance),
            effects: view.unit_effects(unit),
            realm: view.unit_realm(unit),
            undead: view.unit_counts_as_undead(unit),
            figures_max: figures,
            to_block: if lucky {
                rules.battle.lucky.to_block
            } else {
                0
            },
            figures: figures_left,
            front_damage: figures_left as i32 * hits - (figures as i32 * hits - hurt),
            lucky,
            enchantments,
        })
    }

    /// The units that fight when more than nine could, strongest first: heroes first; then units
    /// with an attack by strength, the more experienced first among equals; settlers, engineers
    /// and the other units with no attack last. The first nine fight.
    pub fn fighter_preset(&self, units: &[hecs::Entity]) -> Vec<hecs::Entity> {
        use crate::rules::{Stat, UnitKind};
        let mut sorted = units.to_vec();
        self.units().sort_by_serial(&mut sorted);
        let class = |u: hecs::Entity| {
            let hero = self
                .units()
                .unit_def(u)
                .is_some_and(|d| d.kind == UnitKind::Hero);
            let combat = self.units().unit_stat(u, Stat::Melee) > 0
                || self.units().unit_stat(u, Stat::Ranged) > 0;
            (!hero, !combat)
        };
        let mut keyed: Vec<_> = sorted
            .into_iter()
            .map(|u| {
                let units = self.units();
                (class(u), units.unit_power(u), units.unit_experience(u), u)
            })
            .collect();
        keyed.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)).then(b.2.cmp(&a.2)));
        keyed.into_iter().map(|(.., u)| u).collect()
    }

    /// The (at most nine) units that fight out of those sent: all of them up to nine, else the
    /// preset's nine. The rest are the second list.
    pub(super) fn pick_fighters(
        &self,
        units: &[hecs::Entity],
    ) -> (Vec<hecs::Entity>, Vec<hecs::Entity>) {
        let side = self.max_battle_side();
        if units.len() <= side {
            return (units.to_vec(), Vec::new());
        }
        let mut order = self.fighter_preset(units);
        let rest = order.split_off(side);
        (order, rest)
    }

    /// The defenders who fight, and the units of the defending player on the square who do not.
    /// The caller names who fights (the pick screen); a square with more than nine units where
    /// fewer are named leaves the others out, and more than nine named are cut to the preset.
    pub(super) fn pick_defenders(
        &self,
        named: &[hecs::Entity],
        owner: PlayerId,
        site: Position,
    ) -> (Vec<hecs::Entity>, Vec<hecs::Entity>) {
        let (fighters, _) = self.pick_fighters(named);
        let there: Vec<hecs::Entity> = self
            .economy()
            .army_at(site)
            .into_iter()
            .filter(|&u| self.units().unit_owner(u) == Some(owner))
            .collect();
        if there.len() <= self.max_battle_side() {
            return (named.to_vec(), Vec::new());
        }
        let rest = there
            .into_iter()
            .filter(|u| !fighters.contains(u))
            .collect();
        (fighters, rest)
    }

    /// Defenders that sat a lost battle out run as fleeing units do: some are lost, fewer of the
    /// heroes (`flee` of `battle.ron`), the rest are driven to a free neighbouring square (lost if there is none).
    fn bench_flees(&mut self, benched: &[hecs::Entity], victor: PlayerId, rng: &mut GameRng) {
        use crate::rules::UnitKind;
        let mut benched = benched.to_vec();
        self.units().sort_by_serial(&mut benched);
        for unit in benched {
            let (Some(at), Some(owner)) = (
                self.units().unit_position(unit),
                self.units().unit_owner(unit),
            ) else {
                continue;
            };
            let hero = self.units().unit_def(unit).map(|d| d.kind) == Some(UnitKind::Hero);
            let percent = self.content.rules.battle.flee.percent(hero);
            let landing = crate::unit::pathing::neighbours(self, at)
                .into_iter()
                .find(|&next| self.free_landing(next, at, owner, &[unit]));
            match landing {
                Some(next) if rng.roll(100) > percent => {
                    crate::unit::ledger::end_order(&self.ecs, unit);
                    self.put(unit, next);
                }
                _ => self.remove_unit_to(unit, crate::hero::Fate::Slain, Some(victor)),
            }
        }
    }

    /// Whether `units` could go where they attack: onto the sea only a stack that can move there
    /// as a whole (`Economy::can_all_go_to_sea`), onto land only one whose ships can go there
    /// (`Economy::can_all_ships_go_ashore`).
    pub fn can_attack_onto(&self, units: &[hecs::Entity], site: Position) -> bool {
        let economy = self.economy();
        if economy.terrain_class_at(site) == Some(crate::map::terrain::TerrainClass::Ocean) {
            economy.can_all_go_to_sea(units, site)
        } else {
            economy.can_all_ships_go_ashore(units, site)
        }
    }

    /// The units of `units` that can attack `site`: all of them when they can go there together
    /// (a ship and its passengers, a Wind Walker's company), else those that can on their own.
    pub fn attackers_reaching(&self, units: &[hecs::Entity], site: Position) -> Vec<hecs::Entity> {
        if self.can_attack_onto(units, site) {
            return units.to_vec();
        }
        units
            .iter()
            .copied()
            .filter(|&u| self.can_attack_onto(&[u], site))
            .collect()
    }

    /// Who attacks whom and on which square, if the two stacks can fight: each one player's on
    /// one square, the two players different and not bound by a treaty, and the attackers able
    /// to go where the defenders stand.
    pub(super) fn battle_sides(
        &self,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
    ) -> Result<(PlayerId, PlayerId, Position), BattleStartError> {
        let side_info = |world: &World, units: &[hecs::Entity]| -> Option<(PlayerId, Position)> {
            let first = *units.first()?;
            let pos = world.units().unit_position(first)?;
            let owner = world.units().unit_owner(first)?;
            // A stack in a tower is on both planes: its units may stand on either.
            let mirror = world.economy().tower_mirror(pos);
            units
                .iter()
                .all(|&u| {
                    let at = world.units().unit_position(u);
                    (at == Some(pos) || (mirror.is_some() && at == mirror))
                        && world.units().unit_owner(u) == Some(owner)
                })
                .then_some((owner, pos))
        };
        let (a_owner, a_pos) = side_info(self, attackers).ok_or(BattleStartError::BadSides)?;
        let (d_owner, site) = side_info(self, defenders).ok_or(BattleStartError::BadSides)?;
        // The attacker came from its own plane: the fight is on the tower square of that plane.
        let site = if site.plane == a_pos.plane {
            site
        } else {
            self.economy()
                .tower_mirror(site)
                .filter(|m| m.plane == a_pos.plane)
                .unwrap_or(site)
        };
        if a_owner == d_owner {
            return Err(BattleStartError::BadSides);
        }
        if self.bound_by_treaty(a_owner, d_owner) {
            return Err(BattleStartError::Treaty);
        }
        if a_pos != site && !self.can_attack_onto(attackers, site) {
            return Err(BattleStartError::CannotReach);
        }
        Ok((a_owner, d_owner, site))
    }

    /// Whether the two stacks stand on neighbouring squares (or on one); `None` when that
    /// cannot be told.
    fn stacks_near(&self, attackers: &[hecs::Entity], defenders: &[hecs::Entity]) -> Option<bool> {
        let a = self.units().unit_position(*attackers.first()?)?;
        let mut d = self.units().unit_position(*defenders.first()?)?;
        // The same tower square, seen from the attacker's plane.
        if d.plane != a.plane {
            d = self
                .economy()
                .tower_mirror(d)
                .filter(|m| m.plane == a.plane)
                .unwrap_or(d);
        }
        let map = self.map.as_ref()?;
        Some(a.plane == d.plane && map.plane(a.plane).chebyshev((a.x, a.y), (d.x, d.y)) <= 1)
    }

    /// Whether `attackers` can attack `defenders` from where they stand: the sides of a battle,
    /// next to each other. A battle that is being fought does not count.
    pub fn check_attack(
        &self,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
    ) -> Result<(), BattleStartError> {
        if self.stacks_near(attackers, defenders) == Some(false) {
            return Err(BattleStartError::NotAdjacent);
        }
        self.battle_sides(attackers, defenders).map(|_| ())
    }

    /// The units are committed to an attack that waits for its defender: they move no further
    /// this turn.
    pub fn commit_attackers(&mut self, attackers: &[hecs::Entity]) {
        for &u in attackers {
            self.put(u, crate::unit::MovesLeft(HalfInt::ZERO));
        }
    }

    /// Begin a battle between two stacks. The defenders' square decides the terrain.
    pub fn start_battle(
        &mut self,
        slot: &mut Option<ActiveBattle>,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, BattleStartError> {
        if slot.is_some() {
            return Err(BattleStartError::InProgress);
        }
        let mut gathered = self.gather_battle(attackers, defenders)?;
        gathered.facts.seed = rng.next_u64();
        let (a_owner, d_owner) = (
            gathered.facts.attackers.player,
            gathered.facts.defenders.player,
        );
        let site = gathered.facts.site;
        let built = Battle::from_facts(&gathered.facts);
        let mut battle = built.battle;
        let entity_of = |side: Side, i: usize| match side {
            Side::Attacker => gathered.attackers[i],
            Side::Defender => gathered.defenders[i],
        };
        let sources = built
            .fighters
            .iter()
            .map(|&(s, i)| entity_of(s, i))
            .collect();
        let left_out = built
            .left_out
            .iter()
            .map(|&(s, i)| (s, entity_of(s, i)))
            .collect();
        // The first turn begins once the battle is set up, and what it does is told.
        let opening = battle.start();
        self.battle_between = Some((a_owner, d_owner));
        *slot = Some(ActiveBattle {
            battle,
            sources,
            lair: None,
            left_out,
            benched: gathered.benched,
        });
        self.attack_relations(a_owner, d_owner);
        let mut events = vec![Event::BattleStarted {
            attacker: a_owner,
            defender: d_owner,
            site,
        }];
        events.extend(opening.into_iter().map(Event::Battle));
        // A side with no one to fight (all left out) has lost before the first blow.
        self.finish_if_over(slot, &mut events, rng);
        Ok(events)
    }

    /// Carry out a battle command; when it ends the battle, apply the results.
    pub fn battle_command(
        &mut self,
        slot: &mut Option<ActiveBattle>,
        command: BattleCommand,
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, BattleError> {
        let result = self.run_battle_command(slot, command, rng);
        self.sync_battle_mana(slot.as_ref());
        result
    }

    /// Each wizard's reserve in the game is what the battle says it is. The battle holds the
    /// mana and spends it; the game is told after every command only because the battle AI still
    /// reads the reserves from the world (task 943 ends that, and the outcome alone writes them).
    fn sync_battle_mana(&mut self, active: Option<&ActiveBattle>) {
        let Some(active) = active else {
            return;
        };
        let reserves: Vec<(PlayerId, f4x_def::half_int::HalfInt)> =
            [Side::Attacker, Side::Defender]
                .into_iter()
                .filter_map(|s| Some((active.battle.player_of(s), active.battle.mana_of(s)?)))
                .collect();
        for (player, mana) in reserves {
            if let Some(t) = self.treasury_mut(player) {
                t.mana = mana;
            }
        }
    }

    fn run_battle_command(
        &mut self,
        slot: &mut Option<ActiveBattle>,
        command: BattleCommand,
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, BattleError> {
        if let Some(a) = slot.as_mut() {
            a.battle.confirmed = self.confirmed;
        }
        if let BattleCommand::Cast { spell, aim, mana } = command {
            return self.battle_cast(slot, spell, aim, mana, rng);
        }
        if let BattleCommand::SummonDemon { unit } = command {
            return self.battle_summon_demon(slot, unit);
        }
        if let BattleCommand::UnitCast {
            unit,
            spell,
            aim,
            mana,
        } = command
        {
            return self.battle_unit_cast(slot, unit, spell, aim, mana, rng);
        }
        let active = slot.as_mut().ok_or(BattleError::Over)?;
        let events = active.battle.apply(command)?;
        let mut out: Vec<Event> = events.iter().cloned().map(Event::Battle).collect();
        self.finish_if_over(slot, &mut out, rng);
        Ok(out)
    }

    /// A battle whose winner is settled is written back, whatever settled it. (A cast, an end of
    /// turn effect or the start of the battle can settle it without the command's own events
    /// saying so, and a battle left open this way blocks every later fight.)
    pub(crate) fn finish_if_over(
        &mut self,
        slot: &mut Option<ActiveBattle>,
        out: &mut Vec<Event>,
        rng: &mut GameRng,
    ) {
        if slot.as_ref().is_some_and(|a| a.battle.winner.is_some()) {
            out.extend(self.finish_battle(slot, rng));
        }
    }

    /// What the defender lost, for the AI to weigh (`End_Of_Combat`, `f4x-ai/src/opinion.rs`): the heroes,
    /// the other units and the settlers that fell or fled. The units of the field that were summoned in the
    /// fight do not count.
    fn battle_loss_relations(&mut self, outcome: &BattleOutcome) {
        let (mut heroes, mut others, mut settlers) = (0, 0, 0);
        for u in outcome
            .units
            .iter()
            .filter(|u| u.side == Side::Defender)
            .filter(|u| matches!(u.status, Status::Dead | Status::Fled))
        {
            heroes += u32::from(u.hero);
            others += u32::from(!u.hero);
            settlers += u32::from(u.settler);
        }
        if heroes + others > 0 {
            self.report_diplomacy(crate::diplomacy::DiplomacyEvent::BattleLosses {
                attacker: outcome.attacker,
                defender: outcome.defender,
                heroes,
                others,
                settlers,
            });
        }
    }

    /// Write a finished battle back: wounds, deaths, and who won.
    pub(crate) fn finish_battle(
        &mut self,
        slot: &mut Option<ActiveBattle>,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let Some(active) = slot.take() else {
            return Vec::new();
        };
        self.battle_between = None;
        let outcome = active.battle.outcome(&self.content.rules);
        let roster = Roster {
            sources: active.sources,
            lair: active.lair,
            left_out: active.left_out,
            benched: active.benched,
        };
        self.apply_battle_outcome(&outcome, roster, rng)
    }

    /// Write what a battle came to into the world: wounds, deaths, items, the spoils, the
    /// relations, the winner moving in, conquest. `roster` says which unit of the world each unit
    /// of the outcome is (task 939).
    pub fn apply_battle_outcome(
        &mut self,
        outcome: &BattleOutcome,
        roster: Roster,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let Roster {
            sources,
            lair,
            left_out,
            benched,
        } = roster;
        let entity_of = |source: usize| sources.get(source).copied();
        let winner = outcome.winner;
        // What the wizards have left of their reserves (the battle held them while it was on).
        for side in [Side::Attacker, Side::Defender] {
            if let Some(mana) = outcome.mana[side.index()] {
                if let Some(t) = self.treasury_mut(outcome.player_of(side)) {
                    t.mana = mana;
                }
            }
        }
        // The defenders that did not fight flee if the defence lost (before the square is
        // taken, so that nobody is left on it).
        if winner == Some(Side::Attacker) {
            self.bench_flees(&benched, outcome.attacker, rng);
        }
        // The units that sat the fight out go down with a side that lost it.
        let mut fallen: std::collections::BTreeMap<crate::player::PlayerId, u32> =
            std::collections::BTreeMap::new();
        if let Some(winner) = winner {
            for (side, unit) in left_out {
                if side != winner {
                    *fallen.entry(outcome.player_of(side)).or_default() += 1;
                    self.remove_unit_to(
                        unit,
                        crate::hero::Fate::Slain,
                        Some(outcome.player_of(winner)),
                    );
                }
            }
        }
        let mut events = Vec::new();
        // The units of the army that fell in the fight (a summoned creature is no unit of the army,
        // and one that regenerates or comes back is not lost): counted by who owned them.
        for u in &outcome.units {
            if u.status == Status::Dead && !(u.regenerates && u.revived) {
                *fallen.entry(outcome.player_of(u.side)).or_default() += 1;
            }
        }
        events.extend(
            fallen
                .into_iter()
                .map(|(player, units)| Event::BattleCasualties { player, units }),
        );
        self.battle_loss_relations(outcome);
        let survivors: Vec<hecs::Entity> = outcome
            .units
            .iter()
            .filter(|u| Some(u.side) == winner && (u.status == Status::Active || u.revived))
            .filter_map(|u| entity_of(u.source))
            .collect();
        // Units drained to death on the losing side join the winner as undead, in a fight at a
        // lair as on the map.
        let mut drained = Vec::new();
        let mut zombified = std::collections::HashSet::new();
        for u in &outcome.units {
            let Some(entity) = entity_of(u.source) else {
                continue;
            };
            // The charges an item's spell has left stay on the item.
            for c in &u.item_charges {
                if let Ok(mut item) = self.ecs.get::<&mut crate::item::Item>(c.item) {
                    if let Some((_, charges)) = item.charges.as_mut() {
                        *charges = c.charges;
                    }
                }
            }
            // A spell of the battle brought it back: its wounds and lasting spells are gone (the
            // wounds it took after that are written below), and an animated unit is undead.
            if let Some(how) = u.resurrected {
                self.ecs.remove_one::<Hurt>(entity).ok();
                crate::spell::instance::remove_on(
                    &mut self.ecs,
                    crate::spell::instance::SpellTarget::Unit(entity),
                    |_, _| true,
                );
                if how == f4x_battle::unit::Resurrection::Animated {
                    self.make_undead(entity);
                }
            }
            // Lasting spells a Dispel in the battle took off it.
            for &(spell, victim) in &u.dispelled {
                self.remove_unit_enchantment(entity, spell, victim);
            }
            // Chaos Channels in the battle mutated it for good.
            if let Some(mutation) = u.mutation {
                self.apply_mutation(entity, mutation);
            }
            // Regeneration heals the unit completely after the fight, and brings back one that
            // was slain (not drained or destroyed) if its side won.
            if u.regenerates && (u.revived || u.status != Status::Dead) {
                self.put(entity, Hurt(0));
            } else if u.status == Status::Dead {
                if u.raised != Raised::No {
                    drained.push(entity);
                    if u.raised == Raised::Zombie {
                        zombified.insert(entity);
                    }
                } else {
                    // Disintegrate and the other spells that destroy leave a hero gone for good,
                    // with its items; a slain one's items go to the winner.
                    let fate = if u.fate == super::Fate::Gone {
                        crate::hero::Fate::Gone
                    } else {
                        crate::hero::Fate::Slain
                    };
                    self.remove_unit_to(entity, fate, outcome.winner_player());
                }
            } else {
                // The hit points a lasting spell cast in the battle gave (Lionheart) end with
                // it, and the extras of life steal were never the unit's. The damage it took
                // stays, and a unit that cannot stand it without them is dead
                // (`divergences.md` 45): the sweep after this command removes it, as it does
                // when a spell like that is dispelled on the map.
                self.put(entity, Hurt(u.lost.max(0) as u32));
            }
        }
        // A unit that stood on hit points a spell of the battle gave is dead now.
        events.extend(self.remove_units_without_hit_points());
        // Passengers of a ship that went down in the fight scramble ashore or drown.
        events.extend(self.drown_stranded(None, rng));
        if let Some(side) = winner {
            events.push(Event::BattleEnded {
                winner: outcome.player_of(side),
                loser: outcome.player_of(side.other()),
            });
        }
        events.extend(self.give_spoils(outcome, &survivors));
        if lair.is_none() {
            // A city that held against a wizard's attack costs the attacker its owner's goodwill.
            if let (Some(Side::Defender), Some(pos)) = (winner, outcome.site) {
                if let Some(city) = self.economy().city_at(pos) {
                    let (attacker, defender) = (outcome.attacker, outcome.defender);
                    if self.economy().citizens(city) > 0
                        && self.economy().city_owner(city) == Some(defender)
                    {
                        let fortress = self.economy().is_fortress_city(city);
                        self.city_held_relations(attacker, defender, fortress);
                    }
                }
            }
            events.extend(self.overland_aftermath(outcome, &sources, rng));
            events.extend(self.raise_drained(outcome, drained, &zombified, &sources));
        } else {
            // They stand on the site when the winner's survivors move in.
            events.extend(self.raise_drained(outcome, drained, &zombified, &sources));
        }
        if let Some(index) = lair {
            let attackers: Vec<hecs::Entity> = outcome
                .units
                .iter()
                .filter(|u| u.side == Side::Attacker)
                .filter_map(|u| entity_of(u.source))
                .collect();
            let winner = outcome
                .winner
                .filter(|&s| s == Side::Attacker)
                .map(|s| outcome.player_of(s));
            let guards: Vec<hecs::Entity> = outcome
                .units
                .iter()
                .filter(|u| u.side == Side::Defender)
                .filter_map(|u| entity_of(u.source))
                .collect();
            events.extend(self.finish_site_battle(index, winner, &attackers, &guards, rng));
        }
        events
    }

    /// The winner's unit that made the undead: the costliest with Life Steal or Create Undead.
    fn undead_creator(&self, outcome: &BattleOutcome, sources: &[hecs::Entity]) -> Option<UnitId> {
        let index = outcome
            .units
            .iter()
            .filter(|u| u.creates_undead)
            .filter_map(|u| {
                let def = self.units().unit_def(*sources.get(u.source)?)?;
                Some((u.source, def.cost))
            })
            .max_by(|a, b| a.1.cmp(&b.1))
            .map(|(i, _)| i)?;
        Some(self.ecs.get::<&crate::unit::Unit>(sources[index]).ok()?.0)
    }

    /// Put the drained dead on the winner's square as undead units. All of them rise: they are
    /// forced there, so a full square is no bar.
    fn raise_drained(
        &mut self,
        outcome: &BattleOutcome,
        mut dead: Vec<hecs::Entity>,
        zombified: &std::collections::HashSet<hecs::Entity>,
        sources: &[hecs::Entity],
    ) -> Vec<Event> {
        let creator = self.undead_creator(outcome, sources);
        let winner = outcome.winner_player();
        let (Some(player), Some(pos)) = (winner, outcome.site) else {
            for u in dead {
                self.remove_unit_to(u, crate::hero::Fate::Slain, winner);
            }
            return Vec::new();
        };
        self.units().sort_by_serial(&mut dead);
        let (mut raised, mut zombies) = (0, 0);
        for unit in dead {
            self.make_undead(unit);
            self.strip::<Hurt>(unit);
            // Its owner lost it in the fight, though it now rises for the winner.
            self.change_sides(unit, player, crate::unit::ledger::Departure::Slain);
            self.put(unit, pos);
            self.put(unit, crate::unit::MovesLeft(HalfInt::ZERO));
            if zombified.contains(&unit) {
                zombies += 1;
            } else {
                raised += 1;
            }
        }
        let mut events = Vec::new();
        if zombies > 0 {
            events.push(Event::UndeadRaised {
                player,
                units: zombies,
                zombies: true,
                creator: None,
            });
        }
        if raised > 0 {
            events.push(Event::UndeadRaised {
                player,
                units: raised,
                zombies: false,
                creator,
            });
        }
        events
    }

    /// What a battle on the overland map leaves behind: units that fled lose some of their
    /// number, and an attacker who won and cleared the square moves in and takes a city.
    fn overland_aftermath(
        &mut self,
        outcome: &BattleOutcome,
        sources: &[hecs::Entity],
        rng: &mut GameRng,
    ) -> Vec<Event> {
        use crate::rules::UnitKind;
        let mut events = Vec::new();
        let source_of = |u: &UnitOutcome| sources.get(u.source).copied();

        // Fleeing costs half the units and a quarter of the heroes. Units that are
        // asleep, confused or webbed are always lost, and on Intro and Easy the player whose
        // turn it is (the attacker: a battle starts on its mover's turn) loses nothing else
        // (`Combat.c`).
        // Heroes taken off the field by Recall Hero are at the summoning circle now.
        for u in outcome
            .units
            .iter()
            .filter(|u| u.status == Status::Recalled)
        {
            let to = u
                .recalled_to
                .or_else(|| self.summon_point(outcome.player_of(u.side)));
            if let (Some(unit), Some(to)) = (source_of(u), to) {
                self.put(unit, to);
            }
        }
        for side in [Side::Attacker, Side::Defender] {
            let mut fled: Vec<(hecs::Entity, bool)> = outcome
                .units
                .iter()
                .filter(|u| u.side == side && u.fled)
                .filter_map(|u| source_of(u).map(|e| (e, u.held)))
                .collect();
            if fled.is_empty() {
                continue;
            }
            fled.sort_by_key(|&(e, _)| (self.units().serial_of(e), e.id()));
            let human = outcome.player_of(side) == self.human().unwrap_or(PlayerId(u8::MAX));
            let safe = side == Side::Attacker && self.settings.rules.safe_flee.of(human);
            let mut lost = 0;
            for (unit, held) in fled {
                let hero = self.units().unit_def(unit).map(|d| d.kind) == Some(UnitKind::Hero);
                let percent = self.content.rules.battle.flee.percent(hero);
                if held || (!safe && rng.roll(100) <= percent) {
                    self.remove_unit_to(unit, crate::hero::Fate::Slain, outcome.winner_player());
                    lost += 1;
                }
            }
            if lost > 0 {
                events.push(Event::UnitsLostFleeing {
                    player: outcome.player_of(side),
                    units: lost,
                });
            }
        }

        // The winner takes the square if no enemy is left on it.
        let (Some(Side::Attacker), Some(pos)) = (outcome.winner, outcome.site) else {
            return events;
        };
        let attacker = outcome.attacker;
        let hostile_left = self
            .economy()
            .army_at(pos)
            .into_iter()
            .any(|u| self.units().unit_owner(u).is_some_and(|o| o != attacker));
        if hostile_left {
            return events;
        }
        let movers: Vec<hecs::Entity> = outcome
            .units
            .iter()
            .filter(|u| u.side == Side::Attacker && (u.status == Status::Active || u.revived))
            .filter_map(source_of)
            .filter(|&u| self.units().unit_position(u).is_some())
            .collect();
        // Monsters that have beaten a city's defenders wreck it and stay outside.
        if attacker == crate::player::MONSTERS {
            if let Some(city) = self.economy().city_at(pos) {
                if self
                    .economy()
                    .city_owner(city)
                    .is_some_and(|o| o != attacker)
                {
                    events.extend(self.rampage_city(city, outcome.city_damage, &movers, rng));
                    return events;
                }
            }
        }
        if let Some(&first) = movers.first() {
            let from = self.units().unit_position(first).unwrap_or(pos);
            for &u in &movers {
                self.put(u, pos);
            }
            self.explore(attacker, pos, crate::map::fog::sight_for(2));
            // A stack that ends its move in a tower holds it.
            self.claim_tower(&movers, pos);
            events.push(Event::UnitsMoved {
                units: movers,
                from,
                to: pos,
            });
        }
        if let Some(city) = self.economy().city_at(pos) {
            if self
                .economy()
                .city_owner(city)
                .is_some_and(|o| o != attacker)
            {
                events.extend(self.conquer_city(city, attacker, outcome.city_damage, rng));
            }
        }
        events
    }

    /// Fight a battle to the end with the battle AI playing both sides, or with the orders of
    /// [`World::script_battle_orders`].
    pub fn auto_resolve(
        &mut self,
        slot: &mut Option<ActiveBattle>,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
        rng: &mut GameRng,
    ) -> Vec<Event> {
        self.auto_resolve_with(slot, attackers, defenders, None, rng)
    }

    /// [`World::auto_resolve`] with a limit on the mana one wizard may spend from the reserve
    /// (strategic combat, `Command::AutoResolve::mana_budget`).
    pub fn auto_resolve_with(
        &mut self,
        slot: &mut Option<ActiveBattle>,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
        mana_budget: Option<(PlayerId, u32)>,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        // A script is for this battle, whether it starts or not.
        let mut script = self.auto_orders.script.take().map(Vec::into_iter);
        if self.stacks_near(attackers, defenders) == Some(false) {
            return vec![Event::Rejected(crate::world::Rejection::BattleStart(
                BattleStartError::NotAdjacent,
            ))];
        }
        let mut events = match self.start_battle(slot, attackers, defenders, rng) {
            Ok(e) => e,
            Err(e) => return vec![Event::Rejected(crate::world::Rejection::BattleStart(e))],
        };
        if let Some((player, mana)) = mana_budget {
            if let Some(a) = slot.as_mut() {
                if let Some(side) = a.battle.side_of(player) {
                    a.battle.set_mana_budget(side, Some(mana));
                }
            }
        }
        let mut given = Vec::new();
        for _ in 0..20_000 {
            let next = match script.as_mut() {
                Some(orders) => orders.next(),
                None => match slot.take() {
                    Some(active) => {
                        let command = self.next_battle_command(&active.battle);
                        *slot = Some(active);
                        command
                    }
                    None => None,
                },
            };
            let Some(command) = next else {
                break;
            };
            given.push(command.clone());
            match self.battle_command(slot, command, rng) {
                Ok(e) => events.extend(e),
                Err(_) => break,
            }
        }
        // A battle that somehow stalls ends with the active side fleeing.
        while slot.is_some() {
            match self.battle_command(slot, BattleCommand::Flee, rng) {
                Ok(e) => events.extend(e),
                Err(_) => break,
            }
        }
        self.finish_if_over(slot, &mut events, rng);
        self.auto_orders.given = Some(given);
        events
    }
}
