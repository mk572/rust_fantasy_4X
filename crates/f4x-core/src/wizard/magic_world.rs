//! The game's side of magic.

use crate::player::PlayerId;
use crate::rules::{
    CastContext, Duration, KeptBy, PriceCause, Realm, SpellDef, SpellId, SpellTarget,
};
use crate::wizard::magic::{
    base_casting_skill, upkeep_plan, CastStart, MagicError, PowerShares, Retort,
};
use crate::world::rng::GameRng;
use crate::world::{Event, World};
use f4x_def::half_int::HalfInt;

impl World {
    pub fn init_wizard(
        &mut self,
        player: PlayerId,
        books: &[(Realm, u8)],
        retorts: &[Retort],
        start_spells: Option<&[SpellId]>,
        rng: &mut GameRng,
    ) -> Result<(), MagicError> {
        let content = &self.content;
        let most = self.settings.wizards.max_books_per_realm;
        let books: Vec<(Realm, u8)> = books.iter().map(|&(r, n)| (r, n.min(most))).collect();
        let entity = self
            .player_index
            .get(&player)
            .and_then(|&e| crate::wizard::entity::of_player(&self.ecs, e))
            .ok_or(MagicError::UnknownPlayer)?;
        let mut w = crate::wizard::sheet::WizardMut::new(&mut self.ecs, entity);
        w.found(&content.rules, &books, retorts);
        w.init_library(content, rng, start_spells);
        self.refill_research(player, rng);
        Ok(())
    }

    pub fn make_outlander(
        &mut self,
        player: PlayerId,
        drop: &[Retort],
        rng: &mut GameRng,
    ) -> Result<bool, MagicError> {
        let Some(outlander) = self.content.rules.config.wizard.outlander else {
            return Ok(false);
        };
        let held = self
            .wizard(player)
            .ok_or(MagicError::UnknownPlayer)?
            .retorts();
        let mut retorts: Vec<Retort> = held.into_iter().filter(|r| !drop.contains(r)).collect();
        if !retorts.contains(&outlander) {
            retorts.push(outlander);
        }
        self.init_wizard(player, &[], &retorts, Some(&[]), rng)?;
        Ok(true)
    }

    pub fn casting_return(&self, player: PlayerId) -> bool {
        self.wizard(player)
            .and_then(|w| w.casting())
            .is_some_and(|c| {
                self.content
                    .rules
                    .spells
                    .get(c.spell)
                    .has_hook(crate::spell::special::SPELL_OF_RETURN)
            })
    }

    pub fn spell_takes_extra_mana(&self, spell: SpellId) -> bool {
        let def = self.content.rules.spells.get(spell);
        def.contexts.contains(&CastContext::Overland)
            && (crate::spell::dispel::CounterEffect::of(def)
                .is_some_and(|(e, _)| e.takes_extra_mana())
                || crate::spell::wizard::CityStrike::Disillusion.is_in(def))
    }

    /// How often the wizard may cast the spell for nothing.
    pub fn free_casts(&self, player: PlayerId, spell: SpellId) -> u32 {
        self.extras
            .free_casts
            .get(&player)
            .and_then(|m| m.get(&spell))
            .copied()
            .unwrap_or(0)
    }

    pub(crate) fn spend_free_cast(&mut self, player: PlayerId, spell: SpellId) {
        let Some(owed) = self.extras.free_casts.get_mut(&player) else {
            return;
        };
        if let Some(left) = owed.get_mut(&spell) {
            *left -= 1;
            if *left > 0 {
                return;
            }
            owed.remove(&spell);
        }
        if owed.is_empty() {
            self.extras.free_casts.remove(&player);
        }
        if let Some(mut w) = self.wizard_mut(player) {
            w.take_back(spell);
        }
    }

    /// A free casting not used by the end of the turn is lost.
    pub(crate) fn lapse_free_casts(&mut self, player: PlayerId) {
        let owed = self.extras.free_casts.remove(&player).unwrap_or_default();
        if let Some(mut w) = self.wizard_mut(player) {
            for spell in owed.into_keys() {
                w.take_back(spell);
            }
        }
    }

    /// A great spell of one who keeps a spell that follows such up earns its free casting.
    pub fn earn_follow_up(&mut self, player: PlayerId, great: SpellId) {
        let cost = self.content.rules.spells.get(great).cost;
        let earned: Vec<SpellId> = self
            .wizard(player)
            .map(|w| w.global())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|s| self.content.rules.spells.get(s).follow_up)
            .filter(|f| cost >= f.cost_at_least)
            .map(|f| f.spell)
            .collect();
        for spell in earned {
            if let Some(mut w) = self.wizard_mut(player) {
                w.lend(spell);
            }
            *self
                .extras
                .free_casts
                .entry(player)
                .or_default()
                .entry(spell)
                .or_default() += 1;
        }
    }

    pub fn casting_cost_with_extra(&self, player: PlayerId, spell: SpellId, extra: i32) -> i32 {
        if self.free_casts(player, spell) > 0 {
            return 0;
        }
        let mut def = self.content.rules.spells.get(spell).clone();
        def.cost += extra.max(0) as u32;
        let evil_omens = self.evil_omens_against(player);
        let cost = crate::wizard::sheet::casting_cost(
            &self.content.rules,
            self.wizard(player).as_ref(),
            &def,
            false,
            evil_omens,
        );
        let cost = self.event_cost(&def, cost);
        let cost = self.divine_order_cost(&def, cost, false);
        let cost = self.difficulty_cost(player, &def, cost, false);
        self.priced(player, spell, cost, false)
    }

    fn difficulty_cost(&self, player: PlayerId, def: &SpellDef, cost: i32, in_battle: bool) -> i32 {
        if in_battle || def.ai_cost_exempt {
            return cost;
        }
        let percent = crate::player::component::<crate::player::Bonus>(&self.ecs, player)
            .map_or(100, |b| b.spell_cost);
        crate::player::Bonus::of(percent, cost)
    }

    /// The cost after the `spell_prices` of the rules.
    fn priced(&self, player: PlayerId, spell: SpellId, cost: i32, in_battle: bool) -> i32 {
        let rules = &self.content.rules;
        let def = rules.spells.get(spell);
        if def.fixed_cost {
            return cost;
        }
        rules
            .config
            .spell_prices
            .iter()
            .filter(|price| price.holds_for(spell, def, in_battle))
            .fold(cost, |cost, price| {
                price.of(cost, self.price_steps(player, &price.cause))
            })
    }

    fn price_steps(&self, player: PlayerId, cause: &PriceCause) -> i32 {
        match cause {
            PriceCause::Kept(global, by) => {
                let keeps = |p| self.wizard(p).is_some_and(|w| w.has_global(*global));
                let holds = match by {
                    KeptBy::Anyone => true,
                    KeptBy::Payer => keeps(player),
                    KeptBy::Others => !keeps(player),
                };
                if holds {
                    self.player_ids().into_iter().filter(|&p| keeps(p)).count() as i32
                } else {
                    0
                }
            }
            PriceCause::Event(kind) => i32::from(self.events.is_ongoing(*kind)),
            PriceCause::TimeStopCasts => self.extras.time_stop_casts as i32,
            PriceCause::World {
                land_from,
                opponents_over,
            } => {
                let land = self.settings.basic.land_percent;
                let land = 1 + land_from.iter().filter(|&&f| land >= f).count() as i32;
                let opponents = i32::from(self.settings.basic.opponents);
                let crowd = (opponents - *opponents_over as i32).max(1);
                if land * crowd == 1 {
                    0
                } else {
                    land * crowd
                }
            }
        }
    }

    fn event_cost(&self, def: &SpellDef, cost: i32) -> i32 {
        if def.fixed_cost {
            return cost;
        }
        let enchantment = def.target == SpellTarget::OwnUnit && def.duration == Duration::Permanent;
        self.events
            .cost_cuts(&self.content.rules.config.events, cost, enchantment)
    }

    pub fn casting_cost(&self, player: PlayerId, spell: SpellId, in_battle: bool) -> i32 {
        let def = self.content.rules.spells.get(spell);
        if !in_battle && self.free_casts(player, spell) > 0 {
            return 0;
        }
        let evil_omens = self.evil_omens_against(player);
        let cost = crate::wizard::sheet::casting_cost(
            &self.content.rules,
            self.wizard(player).as_ref(),
            def,
            in_battle,
            evil_omens,
        );
        let cost = self.event_cost(def, cost);
        let cost = self.divine_order_cost(def, cost, in_battle);
        let cost = self.difficulty_cost(player, def, cost, in_battle);
        self.priced(player, spell, cost, in_battle)
    }

    pub fn set_research(&mut self, player: PlayerId, spell: SpellId) -> Result<(), MagicError> {
        let content = &self.content;
        let mut w = self
            .player_index
            .get(&player)
            .and_then(|&e| crate::wizard::entity::of_player(&self.ecs, e))
            .map(|e| crate::wizard::sheet::WizardMut::new(&mut self.ecs, e))
            .ok_or(MagicError::UnknownPlayer)?;
        w.choose_research(content, spell)
    }

    pub(crate) fn learn_spell(&mut self, player: PlayerId, spell: SpellId, rng: &mut GameRng) {
        let content = std::sync::Arc::clone(&self.content);
        let Some(mut w) = self.wizard_mut(player) else {
            return;
        };
        w.learn(&content, spell);
        self.refill_research(player, rng);
    }

    pub fn refill_research(&mut self, player: PlayerId, rng: &mut GameRng) {
        let income = self.income(player).research;
        let mastery_open = self.mastery_open_to(player);
        let content = &self.content;
        if let Some(mut w) = self
            .player_index
            .get(&player)
            .and_then(|&e| crate::wizard::entity::of_player(&self.ecs, e))
            .map(|e| crate::wizard::sheet::WizardMut::new(&mut self.ecs, e))
        {
            w.refill_research(content, rng, income, mastery_open);
        }
    }

    pub fn alchemy_percent(&self, player: PlayerId) -> i32 {
        let base = self.content.rules.config.wizard.alchemy_percent;
        self.wizard(player).map_or(base, |w| {
            w.stat(
                &self.content.rules,
                crate::rules::Stat::AlchemyPercent,
                base,
            )
        })
    }

    pub(crate) fn process_research(&mut self, player: PlayerId, rng: &mut GameRng) -> Vec<Event> {
        let mut events = Vec::new();
        if let Some(spell) = self
            .wizard_mut(player)
            .and_then(|mut w| w.finish_research())
        {
            events.push(Event::SpellLearned { player, spell });
        }
        let before = self.wizard(player).map(|w| w.known()).unwrap_or_default();
        self.refill_research(player, rng);
        let after = self.wizard(player).map(|w| w.known()).unwrap_or_default();
        for &spell in after.difference(&before) {
            events.push(Event::SpellLearned { player, spell });
        }
        events
    }

    pub(crate) fn process_magic(&mut self, player: PlayerId, rng: &mut GameRng) -> Vec<Event> {
        let mut events = Vec::new();
        self.resume_return(player);
        let stopper = self.time_stopper();
        if stopper != Some(player) {
            let income = self.income(player);
            self.collect_power(player, &income.split, income.research);
        }
        events.extend(self.apply_mana_upkeep(player));
        if stopper.is_none_or(|s| s == player) {
            if let Some((spell, paid)) = self.aimless_cast(player) {
                if !paid {
                    events.push(Event::NoTargetForCast { player, spell });
                }
            } else {
                let added = self.hero_casting_skill(player)
                    + self.overland_building_skill(player)
                    + self.difficulty_skill(player)
                    - self.overland_skill_lost(player)
                    - self.time_stop_skill_lost(player);
                self.pay_for_casting(player, added);
                events.extend(self.finish_casting(player, rng));
            }
        }
        events
    }

    /// Casting skill on the map a computer wizard has from the difficulty.
    pub fn difficulty_skill(&self, player: PlayerId) -> i32 {
        let more = crate::player::component::<crate::player::Bonus>(&self.ecs, player)
            .map_or(0, |b| b.skill_more);
        let own = |w: crate::wizard::entity::Wizard<'_>| w.casting_skill(&self.content.rules);
        (self.wizard(player).map_or(0, own) - self.overland_skill_lost(player)) * more / 100
    }

    /// Casting skill on the map that a wizard's many books take.
    pub fn overland_skill_lost(&self, player: PlayerId) -> i32 {
        let per = self
            .content
            .rules
            .config
            .wizard
            .books_per_overland_skill_lost;
        per.zip(self.wizard(player))
            .map_or(0, |(per, w)| w.total_books() / per.max(1))
    }

    /// Casting skill on the map the keeper of Time Stop has lost since it stopped the time.
    pub fn time_stop_skill_lost(&self, player: PlayerId) -> i32 {
        let changes = &self.content.rules.config.spell_effects.changes;
        let Some((each, most)) = changes.time_stop_skill_loss else {
            return 0;
        };
        if self.time_stopper() != Some(player) {
            return 0;
        }
        let percent = (each * self.extras.time_stop_turns as i32).min(most);
        let own = |w: crate::wizard::entity::Wizard<'_>| w.casting_skill(&self.content.rules);
        let skill = self.wizard(player).map_or(0, own)
            + self.overland_building_skill(player)
            + self.difficulty_skill(player)
            - self.overland_skill_lost(player);
        skill * percent / 100
    }

    pub fn overland_building_skill(&self, player: PlayerId) -> i32 {
        let economy = self.economy();
        economy.building_total(player, crate::rules::Stat::OverlandSkill)
            + economy.building_total(player, crate::rules::Stat::CastingSkill)
    }

    pub fn combat_casting_skill(&self, player: PlayerId) -> i32 {
        let Some(wizard) = self.wizard(player) else {
            return 0;
        };
        let rules = &self.content.rules;
        let pool = self
            .economy()
            .building_total(player, crate::rules::Stat::CombatSkillPool);
        let more = self.economy().admin_casting_percent(player);
        let pool = pool * (100 + more) / 100;
        let built = self
            .economy()
            .building_total(player, crate::rules::Stat::CastingSkill);
        base_casting_skill(
            wizard.skill_points().saturating_add(pool),
            wizard.stat(rules, crate::rules::Stat::CastingSkill, 0),
        ) + built
    }

    fn collect_power(&mut self, player: PlayerId, split: &PowerShares, research: i32) {
        let skill_times = self.events.skill_times(&self.content.rules.config.events);
        let linked = self.link_power(player);
        self.drain_link(player, linked);
        let drawn = self.rune_power(player);
        if drawn > 0 {
            if let Some((mut w, _)) = self.wizard_mut_with_rules(player) {
                w.get_mut::<crate::wizard::sheet::PowerStores>().runes -= drawn;
            }
        }
        let mana = match self.wizard_mut_with_rules(player) {
            Some((mut w, rules)) => w.take_power(rules, split, research, skill_times),
            None => split.mana,
        };
        if let Some(t) = self.treasury_mut(player) {
            t.mana += mana;
        }
    }

    fn pay_for_casting(&mut self, player: PlayerId, heroes: i32) {
        let Some(reserve) = self.player(player).map(|p| p.treasury().mana) else {
            return;
        };
        let Some((mut w, rules)) = self.wizard_mut_with_rules(player) else {
            return;
        };
        w.add_skill_left(heroes);
        let reserve = w.pay_casting(rules, reserve);
        if let Some(t) = self.treasury_mut(player) {
            t.mana = reserve;
        }
    }

    fn apply_mana_upkeep(&mut self, player: PlayerId) -> Vec<Event> {
        let items = self.upkeep_items(player);
        let reserve = self
            .player(player)
            .map_or(HalfInt::ZERO, |p| p.treasury().mana);
        let (dropped, owed) = upkeep_plan(
            &items,
            self.wizard(player)
                .map_or(100, |w| w.upkeep_percent(&self.content.rules)),
            reserve,
        );
        let mut events = Vec::new();
        if !dropped.is_empty() {
            events.push(Event::Shortage {
                player,
                what: crate::world::Shortage::Mana,
            });
        }
        for item in dropped {
            events.extend(self.drop_upkeep_item(player, item));
        }
        if let Some(t) = self.treasury_mut(player) {
            t.mana = (t.mana - owed).max(HalfInt::ZERO);
        }
        events
    }

    fn finish_casting(&mut self, player: PlayerId, rng: &mut GameRng) -> Vec<Event> {
        let Some(spell) = self.wizard(player).and_then(|w| w.casting_paid()) else {
            return Vec::new();
        };
        if self.spell_needs_target(player, spell) {
            return vec![if self.spell_has_target(player, spell) {
                Event::SpellReady { player, spell }
            } else {
                Event::NoTargetForCast { player, spell }
            }];
        }
        self.resolve_cast(player, spell, None, rng)
    }

    fn aimless_cast(&self, player: PlayerId) -> Option<(SpellId, bool)> {
        let c = self.wizard(player)?.casting()?;
        let aimless =
            self.spell_needs_target(player, c.spell) && !self.spell_has_target(player, c.spell);
        aimless.then_some((c.spell, c.remaining <= 0))
    }

    pub fn spell_has_target(&self, player: PlayerId, spell: SpellId) -> bool {
        use crate::map::{Plane, Position};
        use crate::rules::exec::Target;
        if !self.spell_needs_target(player, spell) {
            return true;
        }
        if crate::spell::hero::HeroSummon::Resurrection.is_in(self.content.rules.spells.get(spell))
        {
            return !self.units().raisable_heroes(player).is_empty();
        }
        let ok = |t: Target| self.check_target(player, spell, Some(t)).is_ok();
        if self
            .units()
            .all_units()
            .into_iter()
            .any(|u| ok(Target::Unit(u)))
            || self.player_ids().into_iter().any(|p| ok(Target::Player(p)))
            || self
                .rival_globals(player)
                .into_iter()
                .any(|i| ok(Target::Spell(i)))
        {
            return true;
        }
        let cities = self.economy().cities();
        if cities.iter().any(|&(c, ..)| {
            ok(Target::City(c)) || Realm::ALL.iter().any(|&r| ok(Target::CityRealm(c, r)))
        }) {
            return true;
        }
        let Some(map) = self.map.as_ref() else {
            return false;
        };
        [Plane::Arcanus, Plane::Myrror].into_iter().any(|plane| {
            (0..map.height())
                .any(|y| (0..map.width()).any(|x| ok(Target::Tile(Position { plane, x, y }))))
        })
    }

    pub fn start_cast(
        &mut self,
        player: PlayerId,
        spell: SpellId,
        target: Option<crate::rules::exec::Target>,
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, MagicError> {
        self.start_cast_with(player, spell, target, 0, rng)
    }

    pub fn start_cast_with(
        &mut self,
        player: PlayerId,
        spell: SpellId,
        target: Option<crate::rules::exec::Target>,
        extra: i32,
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, MagicError> {
        if extra < 0 || (extra > 0 && !self.spell_takes_extra_mana(spell)) {
            return Err(MagicError::NotAvailable);
        }
        let def = self.content.rules.spells.get(spell);
        let extra = extra.min((def.cost * def.extra_times.unwrap_or(1)) as i32);
        let cost = self.casting_cost_with_extra(player, spell, extra);
        let reserve = self
            .player(player)
            .ok_or(MagicError::UnknownPlayer)?
            .treasury()
            .mana;
        let def = self.content.rules.spells.get(spell);
        if !def.contexts.contains(&CastContext::Overland) {
            return Err(MagicError::NotOverland);
        }
        if def.has_hook(crate::spell::special::SPELL_OF_MASTERY) && !self.mastery_open_to(player) {
            return Err(MagicError::NotAvailable);
        }
        if matches!(
            crate::spell::dispel::CounterEffect::of(def),
            Some((crate::spell::dispel::CounterEffect::SpellBinding, _))
        ) && self.binding_recharges(player)
        {
            return Err(MagicError::NotAvailable);
        }
        let needs_target = self.spell_needs_target(player, spell);
        if self.spell_has_hook(spell, crate::item::crafting::CRAFT_ITEM) {
            return Err(MagicError::NotAvailable);
        }
        if crate::spell::hero::HeroSummon::of(self.content.rules.spells.get(spell)).is_some()
            && self.units().hero_spell_blocked(player, spell).is_some()
        {
            return Err(MagicError::NotAvailable);
        }
        if self
            .content
            .rules
            .spells
            .get(spell)
            .has_hook(crate::spell::special::SPELL_OF_RETURN)
        {
            return Err(MagicError::NotAvailable);
        }
        let start = {
            let w = self.wizard(player).ok_or(MagicError::UnknownPlayer)?;
            w.check_can_cast(spell)?;
            w.cast_start(cost, reserve.floor())
        };
        match start {
            CastStart::Now => {
                if needs_target && target.is_none() {
                    return Err(MagicError::NeedsTarget);
                }
                self.check_target(player, spell, target)?;
                if let Some(mut w) = self.wizard_mut(player) {
                    w.spend_skill(cost);
                }
                if let Some(t) = self.treasury_mut(player) {
                    t.mana -= cost;
                }
                self.begin_cast_relations(player, spell);
                let mut events = self.mastery_announcement(player, spell);
                events.extend(self.resolve_cast_with(player, spell, target, extra, rng));
                Ok(events)
            }
            CastStart::Paid => {
                self.begin_casting_with(player, spell, cost, extra);
                self.begin_cast_relations(player, spell);
                Ok(self.mastery_announcement(player, spell))
            }
        }
    }

    pub fn finish_cast_with_target(
        &mut self,
        player: PlayerId,
        target: crate::rules::exec::Target,
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, MagicError> {
        let spell = self
            .wizard(player)
            .and_then(|w| w.casting_paid())
            .ok_or(MagicError::NothingToResolve)?;
        self.check_target(player, spell, Some(target))?;
        Ok(self.resolve_cast(player, spell, Some(target), rng))
    }
}
