//! Joins battles to the game: build, run, write results back.

use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::unit_flag::UnitFlag;
use crate::rules::{Stat, UnitId};
use crate::unit::Hurt;
use crate::world::rng::GameRng;
use crate::world::{Event, World};
use f4x_def::half_int::HalfInt;
use rand::Rng as _;

use super::{Battle, BattleCommand, BattleError, Side, Status};
use f4x_battle::battle::outcome::{BattleOutcome, Raised, UnitOutcome};

pub struct Roster {
    pub sources: Vec<hecs::Entity>,
    pub lair: Option<hecs::Entity>,
    pub left_out: Vec<(Side, hecs::Entity)>,
    pub benched: Vec<hecs::Entity>,
}

pub struct ActiveBattle {
    pub battle: Battle,
    pub sources: Vec<hecs::Entity>,
    pub left_out: Vec<(Side, hecs::Entity)>,
    pub benched: Vec<hecs::Entity>,
    pub lair: Option<hecs::Entity>,
}

pub fn play_battle(
    world: &mut World,
    slot: &mut Option<ActiveBattle>,
    command: BattleCommand,
    confirmed: bool,
    rng: &mut GameRng,
) -> Result<Vec<Event>, BattleError> {
    let played = match slot.as_mut() {
        Some(active) => active.play(command, confirmed),
        None => Err(BattleError::Over),
    };
    let mut events = played.clone().unwrap_or_default();
    if slot.as_ref().is_some_and(|a| a.battle.winner.is_some()) {
        if let Some(active) = slot.take() {
            events.extend(world.end_battle(active, rng));
        }
    }
    world.sync_battle_mana(slot.as_ref());
    world.settle_battle(&mut events);
    played.map(|_| events)
}

impl ActiveBattle {
    pub fn play(
        &mut self,
        command: BattleCommand,
        confirmed: bool,
    ) -> Result<Vec<Event>, BattleError> {
        self.battle.confirmed = confirmed;
        let casting = match command {
            BattleCommand::Cast { spell, aim, mana } => self.battle.cast(spell, aim, mana)?,
            BattleCommand::UnitCast {
                unit,
                spell,
                aim,
                mana,
            } => self.battle.unit_cast(unit, spell, aim, mana)?,
            BattleCommand::SummonDemon { unit } => {
                return Ok(vec![Event::Battle(self.battle.summon_demon(unit)?)]);
            }
            other => {
                let events = self.battle.apply(other)?;
                return Ok(events.into_iter().map(Event::Battle).collect());
            }
        };
        let mut out = super::spell::battle_event_list(&self.battle, casting.events);
        out.extend(casting.ended.into_iter().map(Event::Battle));
        Ok(out)
    }

    pub fn unit_source(&self, id: usize) -> Option<hecs::Entity> {
        let index = self.battle.unit(id)?.source?;
        self.sources.get(index).copied()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BattleStartError {
    InProgress,
    BadSides,
    NotAdjacent,
    Treaty,
    NoSuchAttack,
    CannotReach,
}

impl BattleStartError {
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

pub use f4x_def::rules::weapon::{
    caster_mana_of, ranged_kind_of, weapon_attack_of, weapon_shot_of,
};

impl World {
    pub fn in_battle(&self) -> bool {
        self.battle_between.is_some()
    }

    pub fn strategic_mana_default(&self, player: PlayerId) -> Option<u32> {
        let mana = u32::try_from(self.player(player)?.treasury().mana.floor()).ok()?;
        if mana == 0 || self.known_battle_spells(player).is_empty() {
            return None;
        }
        self.wizard(player)?;
        let skill = self.combat_casting_skill(player).max(0) as u32;
        let share = mana.saturating_mul(self.content.rules.battle.background_mana_percent) / 100;
        Some(skill.min(share).max(1).min(mana))
    }

    pub(crate) fn spell_hit_overland_unit(
        &mut self,
        unit: hecs::Entity,
        strength: i32,
        traits: &crate::rules::effects::DamageTraits,
        nature: f4x_def::rules::attack_nature::AttackNature,
        rng: &mut dyn rand::Rng,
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
        let lucky = self
            .content
            .rules
            .flags_of(&abilities)
            .contains(UnitFlag::Lucky);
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

    pub fn can_attack_onto(&self, units: &[hecs::Entity], site: Position) -> bool {
        let economy = self.economy();
        if economy.terrain_class_at(site) == Some(crate::map::terrain::TerrainClass::Ocean) {
            economy.can_all_go_to_sea(units, site)
        } else {
            economy.can_all_ships_go_ashore(units, site)
        }
    }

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

    /// The guards of a site that fight, where the attacker is a friend of the wild; none where all of them do.
    fn joining_guards(
        &self,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
        rng: &mut GameRng,
    ) -> Option<Vec<hecs::Entity>> {
        let owner = self.units().unit_owner(*attackers.first()?)?;
        let percent = self.wild_of(owner)?.abstain_percent;
        let first = *defenders.first()?;
        let at = self.units().unit_position(first)?;
        if self.units().unit_owner(first) != Some(crate::player::MONSTERS)
            || self.economy().lair_at(at).is_none()
        {
            return None;
        }
        let mut joining: Vec<_> = defenders
            .iter()
            .copied()
            .filter(|_| rng.roll(100) > percent)
            .collect();
        if joining.is_empty() {
            joining.push(first);
        }
        Some(joining)
    }

    /// Teaches the spell that summons a creature a pact won over, if the wizard's books reach far enough.
    pub fn learn_by_pact(&mut self, player: PlayerId, creature: hecs::Entity) {
        use f4x_def::rules::effects::Effect;
        let rules = &self.content.rules;
        let Some(tier_books) = rules.spells.iter().find_map(|(_, d)| d.pact_tier_books) else {
            return;
        };
        let units = self.units();
        let Some(def) = units.unit_def(creature) else {
            return;
        };
        let Some(wizard) = self.wizard(player) else {
            return;
        };
        let found = rules.spells.iter().find(|(_, d)| {
            d.effects
                .iter()
                .any(|e| matches!(e.effect, Effect::Summon { unit, .. } if unit.num() == def.num))
        });
        let Some((spell, taught)) = found else {
            return;
        };
        let needed = taught
            .pact_books
            .unwrap_or(tier_books * (taught.rarity as u32 + 1));
        if i64::from(wizard.books_in(taught.realm)) < i64::from(needed) {
            return;
        }
        let content = std::sync::Arc::clone(&self.content);
        if let Some(mut w) = self.wizard_mut(player) {
            w.learn(&content, spell);
        }
    }

    pub(super) fn battle_sides(
        &self,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
    ) -> Result<(PlayerId, PlayerId, Position), BattleStartError> {
        let side_info = |world: &World, units: &[hecs::Entity]| -> Option<(PlayerId, Position)> {
            let first = *units.first()?;
            let pos = world.units().unit_position(first)?;
            let owner = world.units().unit_owner(first)?;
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

    fn stacks_near(&self, attackers: &[hecs::Entity], defenders: &[hecs::Entity]) -> Option<bool> {
        let a = self.units().unit_position(*attackers.first()?)?;
        let mut d = self.units().unit_position(*defenders.first()?)?;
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

    pub fn commit_attackers(&mut self, attackers: &[hecs::Entity]) {
        for &u in attackers {
            self.put(u, crate::unit::MovesLeft(HalfInt::ZERO));
        }
    }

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
        let joining = self.joining_guards(attackers, defenders, rng);
        let defenders = joining.as_deref().unwrap_or(defenders);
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
        self.finish_if_over(slot, &mut events, rng);
        Ok(events)
    }

    pub fn sync_battle_mana(&mut self, active: Option<&ActiveBattle>) {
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

    pub fn settle_battle(&mut self, events: &mut Vec<Event>) {
        self.settle_all(events);
    }

    pub(crate) fn finish_if_over(
        &mut self,
        slot: &mut Option<ActiveBattle>,
        out: &mut Vec<Event>,
        rng: &mut GameRng,
    ) {
        if slot.as_ref().is_some_and(|a| a.battle.winner.is_some()) {
            if let Some(active) = slot.take() {
                out.extend(self.end_battle(active, rng));
            }
        }
    }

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

    pub fn end_battle(&mut self, active: ActiveBattle, rng: &mut GameRng) -> Vec<Event> {
        let _paused = crate::unit::kept::pause();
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
        if self.time_stopper().is_some() {
            self.extras.time_stop_casts += outcome.casts;
        }
        for side in [Side::Attacker, Side::Defender] {
            if let Some(mana) = outcome.mana[side.index()] {
                if let Some(t) = self.treasury_mut(outcome.player_of(side)) {
                    t.mana = mana;
                }
            }
        }
        if winner == Some(Side::Attacker) {
            self.bench_flees(&benched, outcome.attacker, rng);
        }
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
        let booty = self.booty(outcome, &sources, rng);
        let survivors: Vec<hecs::Entity> = outcome
            .units
            .iter()
            .filter(|u| Some(u.side) == winner && (u.status == Status::Active || u.revived))
            .filter_map(|u| entity_of(u.source))
            .collect();
        let mut drained = Vec::new();
        let mut zombified = std::collections::HashSet::new();
        for u in &outcome.units {
            let Some(entity) = entity_of(u.source) else {
                continue;
            };
            for c in &u.item_charges {
                if let Ok(mut item) = self.ecs.get::<&mut crate::item::Item>(c.item) {
                    if let Some((_, charges)) = item.charges.as_mut() {
                        *charges = c.charges;
                    }
                }
            }
            if let Some(how) = u.resurrected {
                self.strip::<Hurt>(entity);
                crate::spell::instance::remove_on(
                    &mut self.ecs,
                    crate::spell::instance::SpellTarget::Unit(entity),
                    |_, _| true,
                );
                if how == f4x_battle::unit::Resurrection::Animated {
                    self.make_undead(entity);
                }
            }
            for &(spell, victim) in &u.dispelled {
                self.remove_unit_enchantment(entity, spell, victim);
            }
            if let Some(rust) = u.rusted {
                self.scenario_set_weapon_quality(entity, 0);
                let lost = self.content.rules.spells.get(rust).strips_for_good.clone();
                for (spell, caster) in self.units().unit_enchantments(entity) {
                    if lost.iter().any(|l| l.num() == spell.num()) {
                        self.remove_unit_enchantment(entity, spell, caster);
                    }
                }
            }
            if u.curses.is_empty() {
                self.strip::<crate::unit::Cursed>(entity);
            } else {
                self.put(entity, crate::unit::Cursed(u.curses.clone()));
            }
            if u.stasis_for_good {
                self.put(entity, crate::unit::stasis::Stasis::Lasting);
            }
            if u.made_undead {
                self.put(entity, crate::unit::undead::Undead);
            }
            if let Some(mutation) = u.mutation {
                self.apply_mutation(entity, mutation);
            }
            for &kept in &u.keeps {
                self.keep_gift(entity, kept);
            }
            if u.pacted && u.status != Status::Dead && outcome.winner == Some(u.side) {
                self.learn_by_pact(outcome.player_of(u.side), entity);
            }
            if u.regenerates && (u.revived || u.status != Status::Dead) {
                self.put(entity, Hurt(0));
            } else if u.status == Status::Dead {
                if u.raised != Raised::No {
                    drained.push(entity);
                    if u.raised == Raised::Zombie {
                        zombified.insert(entity);
                    }
                } else {
                    let fate = if u.fate == super::Fate::Gone {
                        crate::hero::Fate::Gone
                    } else {
                        crate::hero::Fate::Slain
                    };
                    self.remove_unit_to(entity, fate, outcome.winner_player());
                }
            } else {
                // A unit that cannot stand the damage without the lost spells is dead (`divergences.md` 45).
                self.put(entity, Hurt(u.lost.max(0) as u32));
            }
        }
        let dead = self.units_without_hit_points();
        events.extend(self.remove_the_dead(dead));
        events.extend(self.drown_stranded(None, rng));
        if let Some(side) = winner {
            events.push(Event::BattleEnded {
                winner: outcome.player_of(side),
                loser: outcome.player_of(side.other()),
            });
        }
        events.extend(self.give_spoils(outcome, &survivors, booty));
        if winner == Some(Side::Defender) {
            self.arm_victors(outcome, &survivors);
        }
        if lair.is_none() {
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

    fn keep_gift(&mut self, unit: hecs::Entity, kept: f4x_battle::unit::Kept) {
        use f4x_battle::unit::Kept;
        match kept {
            Kept::Weapons(quality) => self.arm_unit(unit, quality, &[]),
            Kept::Armor(armor) => self.arm_unit(unit, 0, &[armor]),
            Kept::Change(change) => {
                self.apply_mutation(unit, change);
            }
            Kept::Enchant(spell, caster) => self.add_unit_enchantment(unit, spell, caster),
        }
    }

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

    fn overland_aftermath(
        &mut self,
        outcome: &BattleOutcome,
        sources: &[hecs::Entity],
        rng: &mut GameRng,
    ) -> Vec<Event> {
        use crate::rules::UnitKind;
        let mut events = Vec::new();
        let source_of = |u: &UnitOutcome| sources.get(u.source).copied();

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
        let fastest = [Side::Attacker, Side::Defender].map(|side| {
            outcome
                .units
                .iter()
                .filter(|u| u.side == side)
                .filter_map(&source_of)
                .map(|e| self.units().unit_max_moves(e).floor())
                .max()
                .unwrap_or(0)
        });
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
                let flee = self.content.rules.battle.flee;
                let moves = self.units().unit_max_moves(unit).floor();
                let theirs = fastest[usize::from(side == Side::Attacker)];
                let percent = flee.loss(hero, moves, theirs);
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
            self.claim_tower(&movers, pos);
            events.push(Event::UnitsMoved {
                units: movers.clone(),
                from,
                to: pos,
            });
            events.extend(self.collect_site(&movers, pos, rng));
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

    pub fn begin_auto_battle(
        &mut self,
        slot: &mut Option<ActiveBattle>,
        attackers: &[hecs::Entity],
        defenders: &[hecs::Entity],
        mana_budget: Option<(PlayerId, u32)>,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        if self.stacks_near(attackers, defenders) == Some(false) {
            return vec![Event::Rejected(crate::world::Rejection::BattleStart(
                BattleStartError::NotAdjacent,
            ))];
        }
        let events = match self.start_battle(slot, attackers, defenders, rng) {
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
        events
    }
}
