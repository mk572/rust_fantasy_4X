//! Dispelling: the one formula, the spells that use it, and Spell Blast.
//!
//! A dispel of strength `s` against a spell of difficulty `d` works with chance `s / (s + d)`
//! (the original rolls 1 to 250 against `250 s / (s + d)`). A spell's difficulty is its cost,
//! doubled again for each of its caster's masteries that applies: the mastery of the spell's
//! realm (nature, sorcery, chaos) and Archmage each add one more times the cost. A spell's
//! dispel strength is the mana put into it: overland its base cost and the extra mana the caster adds (`CastSpell::extra`), in a battle whatever the
//! wizard puts in (`battle/spells.rs`); the "True" spells count every point as three.
//!
//! Users: Dispel Magic (units), Disenchant Area and True (a map square), Disjunction and True
//! (an enemy wizard's global enchantment), Spell Binding (the same, but the caster takes the
//! spell), Suppress Magic (a standing strength-500 dispel against enemy overland spells),
//! Counter Magic (a battlefield reserve, `battle::Battle::counter_magic_stops`) and
//! nightshade (`city/nightshade.rs`). Spell Blast cancels the spell another wizard is casting.
//!
//! Tests: `tests/it/c9_spell.rs`, and the counters of Suppress Magic, Life Force and Tranquility in
//! `tests/it/c9_spell_global.rs`.

use crate::world::rng::GameRng;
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

/// Enchantments with the wizard who cast each.
pub(crate) type Spells = Vec<(SpellId, PlayerId)>;

impl World {
    /// A wizard turns off one of their own spells on a city (the city screen's list of
    /// enchantments): it ends, and so does its upkeep.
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

    /// How many land units would drown if `spell` were turned off on `unit`: the question the
    /// sheet asks before it warns the wizard. Nothing is changed.
    pub fn drowned_if_off(&mut self, unit: hecs::Entity, spell: SpellId) -> usize {
        // The spell is taken off for a moment: the unit's list of instances goes without it.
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

    /// Turn off one of the wizard's own spells on a unit (`UV_Remove_Unit_Enchantment`). The
    /// unit may be left at sea without what kept it afloat; it drowns at once, and with it
    /// any other land unit of the square that no longer has what it needs.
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

    /// The percent of its cost a spell cast by `caster` resists a dispel with: 100 times one,
    /// plus one for the caster's mastery of its realm and one for Archmage
    /// (`DispelMultiplier`), and more by the percents of Runemaster and Specialist.
    pub fn dispel_percent(
        &self,
        realm: Option<crate::rules::Realm>,
        caster: Option<PlayerId>,
    ) -> u32 {
        let Some(m) = caster.and_then(|c| self.wizard(c)) else {
            return 100;
        };
        let facts = crate::rules::exec::Facts {
            realm,
            ..Default::default()
        };
        // The retorts and reforms, and the global enchantments the wizard keeps (Domain of Enchanter).
        let mut changes = f4x_def::rules::retort_stat::stat_modifiers(
            &self.content.rules,
            m.retorts().iter().copied(),
            m.known().iter().copied(),
            &facts,
        );
        changes.extend(f4x_def::rules::retort_stat::kept_modifiers(
            &self.content.rules,
            m.global_instances().into_iter().map(|(s, _)| s),
            &facts,
        ));
        let times =
            f4x_def::rules::stats::compute(crate::rules::Stat::DispelMultiplier, 1, &changes);
        let extra = m.dispel_resist_percent(&self.content.rules, realm);
        u32::try_from(times).unwrap_or(1) * (100 + extra)
    }

    /// How many times as strong the dispels `player` casts are (Runemaster and AEther Binding: twice each). The same for
    /// every wizard, human or AI, overland and in a battle; it is for Dispel Magic, Disenchant
    /// Area and Disjunction and their True versions, which count it on top of their own factor
    /// (the wiki: a Runemaster's Disenchant True works as six times the mana).
    pub fn dispel_power(&self, player: PlayerId) -> u32 {
        let Some(m) = self.wizard(player) else {
            return 1;
        };
        let times = crate::wizard::retort::stat_with(
            &self.content.rules,
            &m.retorts(),
            &m.known(),
            crate::rules::Stat::DispelPower,
            1,
            &crate::rules::exec::Facts::default(),
        );
        let bound = if self.has_global_effect(player, GlobalEffect::AetherBinding) {
            self.content.rules.config.spell_effects.aether_dispel_power
        } else {
            1
        };
        u32::try_from(times).unwrap_or(1).max(1) * bound
    }

    /// The strength `by` attacks a global enchantment with when it casts `spell` with `extra`
    /// mana put in: the mana times the spell's factor, and for Disjunction (not Spell Binding)
    /// times the caster's `dispel_power`. `None` for a spell that makes no such attack.
    pub fn global_attack_strength(&self, by: PlayerId, spell: SpellId, extra: u32) -> Option<u32> {
        let def = self.content.rules.spells.get(spell);
        let (effect, number) = CounterEffect::of(def)?;
        let power = match effect {
            CounterEffect::Disjunction => self.dispel_power(by),
            CounterEffect::SpellBinding => 1,
            CounterEffect::Dispel | CounterEffect::CounterMagic => return None,
        };
        Some((def.cost + extra) * number.max(1) * power)
    }

    /// What the extra mana adds to the strength of an overland dispel (Disenchant Area and True):
    /// in proportion to the spell's cost.
    pub(crate) fn dispel_boost(def: &crate::rules::SpellDef, extra: u32) -> u32 {
        match CounterEffect::of(def) {
            Some((CounterEffect::Dispel, strength)) if def.cost > 0 => extra * strength / def.cost,
            _ => 0,
        }
    }

    /// The strength of `spell` cast overland by `by` with `extra` mana against an enchantment: a
    /// dispel's number and boost times the caster's dispel power, an attack on a global
    /// enchantment [`World::global_attack_strength`]; `None` for a spell that dispels nothing.
    pub fn dispel_strength(&self, by: PlayerId, spell: SpellId, extra: u32) -> Option<u32> {
        let def = self.content.rules.spells.get(spell);
        match CounterEffect::of(def)? {
            (CounterEffect::Dispel, number) => {
                Some((number + Self::dispel_boost(def, extra)) * self.dispel_power(by))
            }
            (CounterEffect::CounterMagic, _) => None,
            _ => self.global_attack_strength(by, spell, extra),
        }
    }

    /// The chance (0 to 1) that `spell` cast overland by `by` ends `held`, cast by `caster`.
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

    /// Whether the attack `spell` makes on a global enchantment cannot fail: Spell Binding, when
    /// the setting says so (patch 1.50, note 269).
    pub fn global_attack_certain(&self, spell: SpellId) -> bool {
        let def = self.content.rules.spells.get(spell);
        matches!(
            CounterEffect::of(def),
            Some((CounterEffect::SpellBinding, _))
        ) && self.settings.rules.spell_binding_always_succeeds
    }

    /// The difficulty of dispelling `spell` cast by `caster` (`None` for no caster's retorts).
    pub fn dispel_difficulty(&self, spell: SpellId, caster: Option<PlayerId>) -> u32 {
        let def = self.content.rules.spells.get(spell);
        let base = if def.dispel_difficulty > 0 {
            def.dispel_difficulty
        } else {
            def.cost
        };
        base * self.dispel_percent(Some(def.realm), caster) / 100
    }

    /// Try each enchantment in `list` cast by someone other than `by`; returns what is left
    /// and what was removed. A unit under another wizard's Spell Lock can only have the
    /// lock attacked, at difficulty 150.
    pub(crate) fn dispel_list(
        &self,
        list: Vec<(SpellId, PlayerId)>,
        strength: u32,
        by: PlayerId,
        guarded_by_lock: bool,
        rng: &mut dyn Rng,
    ) -> (Spells, Spells) {
        let lock = self.content.rules.spells.id_numbered(53) /* spell_lock */;
        if guarded_by_lock {
            if let Some(&(_, caster)) = list.iter().find(|&&(s, c)| Some(s) == lock && c != by) {
                let difficulty = self
                    .content
                    .rules
                    .config
                    .spell_effects
                    .spell_lock_difficulty
                    * self.dispel_percent(Some(crate::rules::Realm::Sorcery), Some(caster))
                    / 100;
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

    /// A dispel of `strength` by wizard `by` on a unit, a city or everything on a map square
    /// (the city, the units, a warped node). Only enchantments cast by other wizards are
    /// attacked. Returns how many were removed, and notes each spell that went in `gone`.
    pub(crate) fn dispel_target(
        &mut self,
        who: Target,
        strength: u32,
        by: PlayerId,
        rng: &mut dyn Rng,
        gone: &mut Vec<Event>,
    ) -> u32 {
        match who {
            // Spell Lock guards a unit's spells, not a city's.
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

    /// A dispel attacks the enchantments on a unit or a city, cast by other wizards.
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

    /// Dispel an enchanted road on the square, against the difficulty of Enchant Road. The
    /// road keeps no caster, so any dispel may attack it (the original's cannot be dispelled
    /// at all; divergence 27). Myrror's roads are magic by the plane and stay so.
    fn dispel_road(&mut self, at: Position, strength: u32, rng: &mut dyn Rng) -> u32 {
        let enchanted = self.map.as_ref().is_some_and(|m| {
            m.plane(at.plane)
                .has_enchanted_road(at.x as i32, at.y as i32)
        });
        if !enchanted {
            return 0;
        }
        let difficulty = self
            .content
            .rules
            .spells
            .id_numbered(54) /* enchant_road */
            .map_or(100, |s| self.dispel_difficulty(s, None));
        if !dispel_roll(&self.content.rules.battle, strength, difficulty, rng) {
            return 0;
        }
        if let Some(m) = self.map.as_mut() {
            m.plane_mut(at.plane).set_enchanted_road(at.x, at.y, false);
        }
        1
    }

    /// Dispel a warped node on the square, against the cost of Warp Node.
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

    /// Disjunction and Spell Binding: attack the global enchantment `instance` of another
    /// wizard with a dispel of `strength`. When `steal` is set, a success hands the spell to `by`
    /// (the instance gets a new caster) instead of ending it. Returns whether it worked, or
    /// `None` if the instance is no global enchantment of another wizard.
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
        // Spell Binding never fails when the setting says so (`global_attack_certain`).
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
        // Under `disjunction_percent` the chance is the strength over so much of the difficulty.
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

    /// Spell Binding under `binding_copies`: `by` learns the spell, its owner keeps it, and the
    /// next use waits.
    fn bind_copy(&mut self, by: PlayerId, spell: SpellId) {
        let content = std::sync::Arc::clone(&self.content);
        if let Some(mut w) = self.wizard_mut(by) {
            w.learn(&content, spell);
        }
        let round = self.tally().round;
        let uses = self.extras.bindings.entry(by).or_default();
        *uses = (uses.0 + 1, round);
    }

    /// Whether Spell Binding's wizard must still wait, or has used it for the last time.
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

    /// Spell Blast: the mana `victim` has put into the spell being cast, if any.
    pub fn mana_spent_casting(&self, victim: PlayerId) -> Option<i32> {
        let c = self.wizard(victim)?.casting()?;
        Some((self.casting_cost(victim, c.spell, false) - c.remaining).max(0))
    }

    /// Spell Blast by `by` on `victim`: pays as much mana as the victim has spent on the spell
    /// being cast and ends it. Returns the spell and the mana paid, or `None` if the victim
    /// is casting nothing or `by` cannot pay.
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

    /// Disenchant Area needs something of another wizard's to attack on the square: an
    /// enchantment on the city or a unit there, a warped node or an enchanted road.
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
            self.spells()
                .dispellable_on(t)
                .iter()
                .any(|&(_, caster)| caster != by && Some(caster) != owner)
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

    /// Another wizard's standing dispel of strength 500 against every overland spell cast:
    /// Suppress Magic against all spells, Life Force against death spells, Tranquility against
    /// chaos spells. Returns the wizard whose enchantment stopped `spell`, and that enchantment,
    /// if any. The dispel difficulty is read from `cost` when given: a crafting spell is
    /// resisted at the mana the item costs, not at the spell's own small cost (patch 1.50, note
    /// 270); `None`: the spell's own difficulty.
    pub(crate) fn suppressed_at_cost(
        &mut self,
        caster: PlayerId,
        spell: SpellId,
        cost: Option<u32>,
        rng: &mut GameRng,
    ) -> Option<(PlayerId, SpellId)> {
        if self.settings.rules.suppress_spares_return && spell == SpellId::new(213) {
            return None; // spell_of_return (patch IW114)
        }
        let realm = self.content.rules.spells.get(spell).realm;
        let guards: Vec<SpellId> = [
            SpellId::new(78),  /* suppress_magic */
            SpellId::new(155), /* life_force */
            SpellId::new(156), /* tranquility */
        ]
        .into_iter()
        .filter(|&g| {
            let effects = &self.content.rules.config.spell_effects;
            match g.num() {
                155 /* life_force */ => effects.life_force_realms.contains(&realm),
                156 /* tranquility */ => effects.tranquility_realms.contains(&realm),
                _ => true,
            }
        })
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
            Some(cost) => {
                cost * self.dispel_percent(
                    Some(self.content.rules.spells.get(spell).realm),
                    Some(caster),
                ) / 100
            }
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

/// What a hook reports about the attack on a global enchantment.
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
