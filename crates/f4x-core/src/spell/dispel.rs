//! Dispelling: chance `s / (s + d)`.

use crate::spell::terraform::TerrainEffect;
use crate::world::rng::GameRng;
use f4x_def::rules::unit_effect::UnitEffect;
use rand::Rng;

use crate::map::Position;
use crate::player::PlayerId;
use crate::rules::exec::Target;
use crate::rules::{DispelSquare, SpellId};
use crate::spell::global_enchantment::GlobalEffect;
use crate::spell::instance::SpellTarget;
use crate::spell::target_error::TargetError;
use crate::wizard::magic::MagicError;
use crate::world::{DispelSite, Event, World};
pub use f4x_def::rules::counter_effect::{CounterEffect, COUNTER_EFFECT};
pub use f4x_def::rules::resistance::dispel_roll;

pub(crate) type Spells = Vec<(SpellId, PlayerId)>;

impl World {
    pub fn turn_off_city_spell(
        &mut self,
        player: PlayerId,
        city: hecs::Entity,
        spell: SpellId,
    ) -> Result<Vec<Event>, crate::wizard::magic::MagicError> {
        if !self.turn_off_enchantment(SpellTarget::City(city), player, spell) {
            return Err(MagicError::Target(TargetError::SpellNotThere));
        }
        if crate::spell::city::CityEffect::SpellWard.is_in(self.content.rules.spells.get(spell)) {
            self.strip::<crate::spell::city::SpellWards>(city);
        }
        Ok(vec![Event::EnchantmentLapsed { player, spell }])
    }

    pub fn drowned_if_off(&mut self, unit: hecs::Entity, spell: SpellId) -> usize {
        let held: Vec<hecs::Entity> = self
            .spells()
            .on(SpellTarget::Unit(unit))
            .into_iter()
            .filter(|&i| self.spells().def(i) == Some(spell))
            .collect();
        crate::spell::instance::set_listed(&mut self.ecs, unit, &held, false);
        let owner = self.units().unit_owner(unit);
        let lost = self.economy().stranded(owner).len();
        crate::spell::instance::set_listed(&mut self.ecs, unit, &held, true);
        lost
    }

    pub fn turn_off_unit_spell(
        &mut self,
        player: PlayerId,
        unit: hecs::Entity,
        spell: SpellId,
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, crate::wizard::magic::MagicError> {
        if !self.turn_off_enchantment(SpellTarget::Unit(unit), player, spell) {
            return Err(MagicError::Target(TargetError::SpellNotThere));
        }
        let mut events = vec![Event::EnchantmentLapsed { player, spell }];
        events.extend(self.drown_stranded(None, rng));
        Ok(events)
    }

    /// How strongly the enchantments of a realm resist a dispel, in percent of their price.
    pub fn dispel_percent(
        &self,
        realm: Option<crate::rules::Realm>,
        caster: Option<PlayerId>,
    ) -> u32 {
        let facts = crate::rules::exec::Facts {
            realm,
            ..Default::default()
        };
        self.resistance(&facts, None, caster)
    }

    /// The same for one spell: some resist more by themselves, and some rules ask what it is cast on.
    pub fn dispel_percent_of(&self, spell: SpellId, caster: Option<PlayerId>) -> u32 {
        let def = self.content.rules.spells.get(spell);
        self.resistance(&crate::wizard::retort::facts(def, false), Some(def), caster)
    }

    /// `DResist.CAS`: what adds up is added up, then what multiplies the whole.
    fn resistance(
        &self,
        facts: &crate::rules::exec::Facts,
        def: Option<&crate::rules::SpellDef>,
        caster: Option<PlayerId>,
    ) -> u32 {
        use crate::rules::Stat;
        use f4x_def::rules::stats::compute;
        let rules = &self.content.rules;
        let base = def.and_then(|d| d.dispel_percent).unwrap_or(100);
        let Some((player, m)) = caster.and_then(|c| Some((c, self.wizard(c)?))) else {
            return base;
        };
        let kept = f4x_def::rules::retort_stat::kept_modifiers(
            rules,
            m.global_instances().into_iter().map(|(s, _)| s),
            facts,
        );
        let kept_extra = compute(Stat::DispelResistPercent, 0, &kept).max(0) as u32;
        let mut changes = f4x_def::rules::retort_stat::stat_modifiers(
            rules,
            m.retorts().iter().copied(),
            m.known().iter().copied(),
            facts,
        );
        changes.extend(kept);
        let times = u32::try_from(compute(Stat::DispelMultiplier, 1, &changes)).unwrap_or(1);
        let extra = m.dispel_resist_percent(rules, facts.realm)
            + kept_extra
            + self.events.dispel_resist_percent(&rules.config.events);
        let worn = if def.is_some_and(|d| d.is_global()) {
            self.worn_by_globals(player)
        } else {
            0
        };
        let percent = times * (base + extra).saturating_sub(worn);
        let is_curse = def.is_some_and(|d| d.target == crate::rules::SpellTarget::EnemyCity);
        let left = rules.config.spell_effects.changes.banished_curse_percent;
        let percent = match left.filter(|_| is_curse && m.is_banished()) {
            Some(left) => percent * left / 100,
            None => percent,
        };
        percent.max(1)
    }

    /// What the kept global enchantments take off the resistance of the player's own ones
    /// (`SpellDef::wears_globals`): the player's in full, the others' divided by the rivals still in the game.
    fn worn_by_globals(&self, player: PlayerId) -> u32 {
        let spells = &self.content.rules.spells;
        let mut own = 0;
        let mut others = 0;
        let mut rivals = 0;
        for (p, m) in crate::wizard::entity::by_player(&self.ecs) {
            let weight: u32 = m
                .global_instances()
                .into_iter()
                .map(|(s, _)| spells.get(s).wears_globals)
                .sum();
            if p == player {
                own += weight;
            } else {
                others += weight;
                rivals += u32::from(!self.player(p).is_some_and(|x| x.is_defeated()));
            }
        }
        own + others / rivals.max(1)
    }

    /// What a dispel must beat to take a Spell Lock, which then guards the rest.
    pub(crate) fn lock_difficulty(&self, lock: SpellId, caster: PlayerId) -> u32 {
        let rules = &self.content.rules;
        if rules.spells.get(lock).dispel_percent.is_some() {
            return self.dispel_difficulty(lock, Some(caster));
        }
        rules.config.spell_effects.spell_lock_difficulty
            * self.dispel_percent(Some(crate::rules::Realm::Sorcery), Some(caster))
            / 100
    }

    /// How strong the wizard's dispels are, in percent of their own strength.
    pub fn dispel_power_percent(&self, player: PlayerId) -> u32 {
        let Some(m) = self.wizard(player) else {
            return 100;
        };
        let times = crate::wizard::retort::stat_with(
            &self.content.rules,
            &m.retorts(),
            &m.known(),
            crate::rules::Stat::DispelPower,
            1,
            &crate::rules::exec::Facts::default(),
        );
        let own = u32::try_from(times).unwrap_or(1).max(1) * 100;
        let numbers = &self.content.rules.config.spell_effects;
        let kept: u32 = [
            (GlobalEffect::AetherBinding, numbers.aether_dispel_percent),
            (GlobalEffect::PowerLink, numbers.power_link_dispel_percent),
        ]
        .into_iter()
        .filter(|&(effect, percent)| percent > 0 && self.has_global_effect(player, effect))
        .map(|(_, percent)| percent)
        .sum();
        if numbers.dispel_bonuses_add {
            own + kept
        } else {
            own * (100 + kept) / 100
        }
    }

    pub fn global_attack_strength(&self, by: PlayerId, spell: SpellId, extra: u32) -> Option<u32> {
        let def = self.content.rules.spells.get(spell);
        let (effect, number) = CounterEffect::of(def)?;
        let power = match effect {
            CounterEffect::Disjunction => self.dispel_power_percent(by),
            CounterEffect::SpellBinding => 100,
            CounterEffect::Dispel | CounterEffect::CounterMagic => return None,
        };
        Some((def.cost + extra) * number.max(1) * power / 100)
    }

    pub(crate) fn dispel_boost(def: &crate::rules::SpellDef, extra: u32) -> u32 {
        match CounterEffect::of(def) {
            Some((CounterEffect::Dispel, strength)) if def.cost > 0 => extra * strength / def.cost,
            _ => 0,
        }
    }

    pub fn dispel_strength(&self, by: PlayerId, spell: SpellId, extra: u32) -> Option<u32> {
        let def = self.content.rules.spells.get(spell);
        match CounterEffect::of(def)? {
            (CounterEffect::Dispel, number) => {
                let strength = number + Self::dispel_boost(def, extra);
                Some(strength * self.dispel_power_percent(by) / 100)
            }
            (CounterEffect::CounterMagic, _) => None,
            _ => self.global_attack_strength(by, spell, extra),
        }
    }

    pub fn dispel_odds(
        &self,
        by: PlayerId,
        spell: SpellId,
        held: SpellId,
        caster: PlayerId,
    ) -> f32 {
        if self.global_attack_certain(spell) {
            return 1.0;
        }
        let ratio = self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .disjunction_percent;
        let disjoins = matches!(
            CounterEffect::of(self.content.rules.spells.get(spell)),
            Some((CounterEffect::Disjunction, _))
        );
        self.dispel_strength(by, spell, 0).map_or(0.0, |s| {
            if let Some(percent) = ratio.filter(|_| disjoins) {
                let whole = (self.dispel_difficulty(held, Some(caster)) * percent / 100).max(1);
                return (s as f32 / whole as f32).min(1.0);
            }
            f4x_def::rules::resistance::dispel_chance(
                &self.content.rules.battle,
                s,
                self.dispel_difficulty(held, Some(caster)),
            )
        })
    }

    /// Patch 1.50, note 269.
    pub fn global_attack_certain(&self, spell: SpellId) -> bool {
        let def = self.content.rules.spells.get(spell);
        matches!(
            CounterEffect::of(def),
            Some((CounterEffect::SpellBinding, _))
        ) && self.settings.rules.spell_binding_always_succeeds
    }

    /// An enchantment cast on the map resists with its price there: one on a unit in every version (`ReMoM`,
    /// `Spells131.c`), the city's walls where the version says so.
    pub fn dispel_difficulty(&self, spell: SpellId, caster: Option<PlayerId>) -> u32 {
        let rules = &self.content.rules;
        let def = rules.spells.get(spell);
        let base = if def.is_on_unit() || rules.battle.changes.city_walls_resist_as_overland {
            def.overland_price(&rules.config)
        } else {
            def.cost
        };
        base * self.dispel_percent_of(spell, caster) / 100
    }

    pub(crate) fn dispel_list(
        &self,
        list: Vec<(SpellId, PlayerId)>,
        strength: u32,
        by: PlayerId,
        guarded_by_lock: bool,
        rng: &mut dyn Rng,
    ) -> (Spells, Spells) {
        let lock = UnitEffect::SpellLock.spell_in(&self.content.rules);
        if guarded_by_lock {
            if let Some(&(held, caster)) = list.iter().find(|&&(s, c)| Some(s) == lock && c != by) {
                let difficulty = self.lock_difficulty(held, caster);
                if dispel_roll(&self.content.rules.battle, strength, difficulty, rng) {
                    let (gone, kept) = list.into_iter().partition(|&(s, _)| Some(s) == lock);
                    return (kept, gone);
                }
                return (list, Vec::new());
            }
        }
        let mut kept = Vec::new();
        let mut removed = Vec::new();
        for (spell, caster) in list {
            let difficulty = self.dispel_difficulty(spell, Some(caster));
            if caster != by && dispel_roll(&self.content.rules.battle, strength, difficulty, rng) {
                removed.push((spell, caster));
            } else {
                kept.push((spell, caster));
            }
        }
        (kept, removed)
    }

    pub(crate) fn dispel_target(
        &mut self,
        who: Target,
        strength: u32,
        by: PlayerId,
        rng: &mut dyn Rng,
        gone: &mut Vec<Event>,
    ) -> u32 {
        match who {
            Target::Unit(u) => {
                self.dispel_enchantments(SpellTarget::Unit(u), strength, by, false, rng, gone)
            }
            Target::City(c) => {
                self.dispel_enchantments(SpellTarget::City(c), strength, by, false, rng, gone)
            }
            Target::Tile(at) => {
                let mut removed = self.dispel_node(at, strength, rng);
                removed += self.dispel_road(at, strength, rng);
                if let Some(c) = self.economy().city_at(at) {
                    removed += self.dispel_enchantments(
                        SpellTarget::City(c),
                        strength,
                        by,
                        true,
                        rng,
                        gone,
                    );
                }
                for u in self.units().units_at(at) {
                    removed += self.dispel_enchantments(
                        SpellTarget::Unit(u),
                        strength,
                        by,
                        true,
                        rng,
                        gone,
                    );
                }
                removed
            }
            _ => 0,
        }
    }

    fn dispel_enchantments(
        &mut self,
        target: SpellTarget,
        strength: u32,
        by: PlayerId,
        of_the_square: bool,
        rng: &mut dyn Rng,
        gone: &mut Vec<Event>,
    ) -> u32 {
        let on_unit = matches!(target, SpellTarget::Unit(_));
        let site = if on_unit {
            DispelSite::Unit
        } else {
            DispelSite::City
        };
        let mut list = self.spells().dispellable_on(target);
        list.retain(|&(s, _)| !self.content.rules.spells.get(s).undispellable);
        if of_the_square && self.area_dispel_spares_blessings() {
            let owner = self.target_owner(target);
            list.retain(|&(_, caster)| Some(caster) != owner);
        }
        let (_, removed) = self.dispel_list(list, strength, by, on_unit, rng);
        for &(spell, victim) in &removed {
            self.remove_enchantment(target, spell, victim);
        }
        gone.extend(
            removed
                .iter()
                .map(|&(spell, victim)| Event::EnchantmentDispelled {
                    victim,
                    spell,
                    site,
                }),
        );
        removed.len() as u32
    }

    /// The original's enchanted roads cannot be dispelled (divergence 27).
    fn dispel_road(&mut self, at: Position, strength: u32, rng: &mut dyn Rng) -> u32 {
        let enchanted = self.map.as_ref().is_some_and(|m| {
            m.plane(at.plane)
                .has_enchanted_road(at.x as i32, at.y as i32)
        });
        if !enchanted {
            return 0;
        }
        let difficulty = TerrainEffect::EnchantRoad
            .spell_in(&self.content.rules)
            .map_or(100, |s| self.dispel_difficulty(s, None));
        if !dispel_roll(&self.content.rules.battle, strength, difficulty, rng) {
            return 0;
        }
        if let Some(m) = self.map.as_mut() {
            m.plane_mut(at.plane).set_enchanted_road(at.x, at.y, false);
        }
        1
    }

    fn dispel_node(&mut self, at: Position, strength: u32, rng: &mut dyn Rng) -> u32 {
        let warp = self
            .content
            .rules
            .spells
            .iter()
            .find(|(_, d)| crate::spell::terraform::TerrainEffect::WarpNode.is_in(d))
            .map_or(300, |(_, s)| s.cost);
        let Some(node) = self.economy().node_at(at) else {
            return 0;
        };
        if node.warped && dispel_roll(&self.content.rules.battle, strength, warp, rng) {
            if let Ok(mut n) = self.ecs.get::<&mut crate::feature::node::Node>(node.entity) {
                n.warped = false;
            }
            return 1;
        }
        0
    }

    pub(crate) fn attack_global(
        &mut self,
        by: PlayerId,
        instance: hecs::Entity,
        strength: u32,
        steal: bool,
        rng: &mut dyn Rng,
    ) -> Option<bool> {
        let spells = self.spells();
        if spells.target(instance)? != SpellTarget::Global {
            return None;
        }
        let (spell, victim) = (spells.def(instance)?, spells.caster_player(instance)?);
        if victim == by {
            return None;
        }
        let difficulty = self.dispel_difficulty(spell, Some(victim));
        if steal
            && self
                .content
                .rules
                .config
                .spell_effects
                .changes
                .binding_copies
                .is_some()
        {
            self.bind_copy(by, spell);
            return Some(true);
        }
        let certain = steal && self.settings.rules.spell_binding_always_succeeds;
        let ratio = self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .disjunction_percent;
        let beaten = match ratio {
            _ if certain => true,
            Some(percent) if !steal => {
                rng.next_u32() % (difficulty * percent / 100).max(1) < strength
            }
            _ => dispel_roll(&self.content.rules.battle, strength, difficulty, rng),
        };
        if !beaten {
            return Some(false);
        }
        self.despawn_spell(instance);
        if steal {
            self.add_global(by, spell);
            self.reveal_for_globals(by);
        }
        Some(true)
    }

    fn bind_copy(&mut self, by: PlayerId, spell: SpellId) {
        let content = std::sync::Arc::clone(&self.content);
        if let Some(mut w) = self.wizard_mut(by) {
            w.learn(&content, spell);
        }
        let round = self.tally().round;
        let uses = self.extras.bindings.entry(by).or_default();
        *uses = (uses.0 + 1, round);
    }

    pub fn binding_recharges(&self, by: PlayerId) -> bool {
        let Some((first, later, most)) = self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .binding_copies
        else {
            return false;
        };
        self.extras.bindings.get(&by).is_some_and(|&(uses, round)| {
            let wait = if uses > 1 { later } else { first };
            uses >= most || self.tally().round < round + wait
        })
    }

    pub fn mana_spent_casting(&self, victim: PlayerId) -> Option<i32> {
        let c = self.wizard(victim)?.casting()?;
        Some((self.casting_cost(victim, c.spell, false) - c.remaining).max(0))
    }

    pub(crate) fn spell_blast(&mut self, by: PlayerId, victim: PlayerId) -> Option<(SpellId, i32)> {
        if victim == by {
            return None;
        }
        let spent = self.mana_spent_casting(victim)?;
        if self.player(by)?.treasury().mana < spent {
            return None;
        }
        let spell = self.wizard(victim)?.casting()?.spell;
        self.treasury_mut(by)?.mana -= spent;
        self.wizard_mut(victim)?.clear_casting();
        Some((spell, spent))
    }

    fn area_dispel_spares_blessings(&self) -> bool {
        self.content
            .rules
            .config
            .spell_effects
            .changes
            .area_dispel_curses_only
    }

    fn target_owner(&self, target: SpellTarget) -> Option<PlayerId> {
        match target {
            SpellTarget::City(c) => Some(self.economy().city_owner(c)).flatten(),
            SpellTarget::Unit(u) => self.units().unit_owner(u),
            _ => None,
        }
    }

    pub fn check_dispel_area(
        &self,
        at: Position,
        by: PlayerId,
        spell: SpellId,
    ) -> Result<(), TargetError> {
        let asked = self
            .content
            .rules
            .config
            .spell_effects
            .changes
            .dispel_squares
            .iter()
            .find(|&&(s, _)| s == spell)
            .map(|&(_, square)| square);
        if let Some(square) = asked {
            let fits = |owner: Option<PlayerId>| match square {
                DispelSquare::Own => owner == Some(by),
                DispelSquare::Foreign => owner.is_some_and(|o| o != by),
            };
            let city = self
                .economy()
                .city_at(at)
                .is_some_and(|c| fits(self.economy().city_owner(c)));
            let unit = self
                .units()
                .units_at(at)
                .into_iter()
                .any(|u| fits(self.units().unit_owner(u)));
            let node =
                square == DispelSquare::Own && self.economy().node_at(at).is_some_and(|n| n.warped);
            if !(city || unit || node) {
                return Err(TargetError::NothingToDispel);
            }
        }
        let theirs = |t: SpellTarget| {
            let owner = self
                .area_dispel_spares_blessings()
                .then(|| self.target_owner(t))
                .flatten();
            self.spells().dispellable_on(t).iter().any(|&(s, caster)| {
                caster != by
                    && Some(caster) != owner
                    && !self.content.rules.spells.get(s).undispellable
            })
        };
        let node = self.economy().node_at(at).is_some_and(|n| n.warped);
        let road = self.map.as_ref().is_some_and(|m| {
            m.plane(at.plane)
                .has_enchanted_road(at.x as i32, at.y as i32)
        });
        let city = self
            .economy()
            .city_at(at)
            .is_some_and(|c| theirs(SpellTarget::City(c)));
        let unit = self
            .units()
            .units_at(at)
            .into_iter()
            .any(|u| theirs(SpellTarget::Unit(u)));
        if node || road || city || unit {
            Ok(())
        } else {
            Err(TargetError::NothingToDispel)
        }
    }

    /// Patch 1.50, note 270.
    pub(crate) fn suppressed_at_cost(
        &mut self,
        caster: PlayerId,
        spell: SpellId,
        cost: Option<u32>,
        rng: &mut GameRng,
    ) -> Option<(PlayerId, SpellId)> {
        let rules = &self.content.rules;
        let def = rules.spells.get(spell);
        // Patch IW114.
        if self.settings.rules.suppress_spares_return
            && def.has_hook(crate::spell::special::SPELL_OF_RETURN)
        {
            return None;
        }
        let guards: Vec<SpellId> = rules
            .spells
            .iter()
            .filter(|(_, guard)| guard.suppresses.contains(&def.realm))
            .map(|(id, _)| id)
            .collect();
        let holders: Vec<(PlayerId, SpellId)> = self
            .player_ids()
            .into_iter()
            .filter(|&p| p != caster)
            .flat_map(|p| {
                let has = &guards;
                has.iter()
                    .filter(|&&g| self.has_global(p, g))
                    .map(move |&g| (p, g))
                    .collect::<Vec<_>>()
            })
            .collect();
        let difficulty = match cost {
            Some(cost) => cost * self.dispel_percent_of(spell, Some(caster)) / 100,
            None => self.dispel_difficulty(spell, Some(caster)),
        };
        for (holder, guard) in holders {
            let die = self.content.rules.config.spell_effects.suppress_magic_die;
            let chance = u64::from(die)
                * u64::from(
                    self.content
                        .rules
                        .config
                        .spell_effects
                        .suppress_magic_strength,
                )
                / u64::from(
                    self.content
                        .rules
                        .config
                        .spell_effects
                        .suppress_magic_strength
                        + difficulty,
                );
            if u64::from(rng.roll(die)) <= chance {
                return Some((holder, guard));
            }
        }
        None
    }
}

pub(crate) fn global_attack_events(
    by: PlayerId,
    victim: PlayerId,
    spell: SpellId,
    result: Option<bool>,
    steal: bool,
) -> Vec<Event> {
    match result {
        Some(true) if steal => vec![Event::GlobalSpellTaken {
            player: by,
            victim,
            spell,
        }],
        Some(true) => vec![Event::GlobalSpellRemoved {
            player: by,
            victim,
            spell,
        }],
        Some(false) => vec![Event::DispelFailed { player: by, spell }],
        None => Vec::new(),
    }
}
