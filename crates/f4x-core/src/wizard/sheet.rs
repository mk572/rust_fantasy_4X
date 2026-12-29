//! The wizard's components and the [`Wizard`] reads.

use crate::spell::special::SPELL_OF_MASTERY;
use f4x_def::half_int::HalfInt;
use std::collections::{BTreeMap, BTreeSet};

use crate::rules::effects::SpellTag;
use crate::rules::{Rarity, Realm, Rules, SpellDef, SpellId, Stat};
use crate::spell::instance::{Owed, Spells};
use crate::wizard::entity::Wizard;
use crate::wizard::magic::{
    base_casting_skill, default_spells, open_spells_of, pick_spells, skill_points_for, CastStart,
    Casting, MagicError, PowerShares, Retort,
};
use crate::wizard::retort;
use crate::world::rng::GameRng;
use crate::world::setting::SpellLibraryDef;
use f4x_def::content::Content;
use f4x_def::rules::effects::Effect;
use f4x_def::rules::{CastContext, FavoredSpells, LibraryFavor};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Books(pub BTreeMap<Realm, u8>);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Retorts(pub BTreeSet<Retort>);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Skill {
    pub points: i32,
    pub left: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PowerSplit {
    pub mana: u8,
    pub research: u8,
    pub skill: u8,
}

impl Default for PowerSplit {
    fn default() -> Self {
        Self {
            mana: 33,
            research: 34,
            skill: 33,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Research {
    pub spell: Option<SpellId>,
    pub remaining: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownSpells {
    pub known: BTreeSet<SpellId>,
    pub researchable: BTreeSet<SpellId>,
    pub starting: BTreeSet<SpellId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Candidates(pub Vec<SpellId>);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Fame(pub i32);

/// Power stored from the spells of others: by a rune array, and in the pool of a power link.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PowerStores {
    pub runes: i32,
    pub link: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Origin {
    pub primary: Option<Realm>,
    pub hero_gain: BTreeMap<usize, u32>,
}

pub(crate) fn bundle() -> (
    Books,
    Retorts,
    Skill,
    PowerSplit,
    Research,
    KnownSpells,
    Candidates,
    Fame,
    Origin,
    PowerStores,
) {
    Default::default()
}

impl<'a> Wizard<'a> {
    pub fn stat(&self, rules: &crate::rules::Rules, stat: crate::rules::Stat, base: i32) -> i32 {
        crate::wizard::retort::stat(rules, &self.retorts(), &self.known(), stat, base)
    }

    pub fn has(&self, retort: Retort) -> bool {
        self.component::<Retorts>()
            .is_some_and(|r| r.0.contains(&retort))
    }

    pub fn books_in(&self, realm: Realm) -> i32 {
        self.component::<Books>()
            .and_then(|b| b.0.get(&realm).copied())
            .map_or(0, i32::from)
    }

    pub fn total_books(&self) -> i32 {
        self.component::<Books>()
            .map_or(0, |b| b.0.values().map(|&n| i32::from(n)).sum())
    }

    pub fn books(&self) -> BTreeMap<Realm, u8> {
        self.component::<Books>()
            .map(|b| b.0.clone())
            .unwrap_or_default()
    }

    pub fn retorts(&self) -> BTreeSet<Retort> {
        self.component::<Retorts>()
            .map(|r| r.0.clone())
            .unwrap_or_default()
    }

    pub fn skill_points(&self) -> i32 {
        self.component::<Skill>().map_or(0, |s| s.points)
    }

    pub fn skill_left(&self) -> i32 {
        self.component::<Skill>().map_or(0, |s| s.left)
    }

    pub fn casting_skill(&self, rules: &crate::rules::Rules) -> i32 {
        base_casting_skill(
            self.skill_points(),
            self.stat(rules, crate::rules::Stat::CastingSkill, 0),
        )
    }

    /// Power put into the casting skill raises it: some retorts ask for books first.
    pub fn trains_skill(&self, rules: &crate::rules::Rules) -> bool {
        let retorts = self.retorts();
        let defs = retorts.iter().filter_map(|&r| rules.retorts.try_get(r));
        let needed = defs.map(|d| i32::from(d.skill_books)).max().unwrap_or(0);
        self.total_books() >= needed
    }

    pub fn power_split(&self) -> PowerSplit {
        self.component::<PowerSplit>()
            .map(|s| *s)
            .unwrap_or_default()
    }

    pub fn knows(&self, spell: SpellId) -> bool {
        self.component::<KnownSpells>()
            .is_some_and(|k| k.known.contains(&spell))
    }

    pub fn can_research(&self, spell: SpellId) -> bool {
        self.component::<KnownSpells>()
            .is_some_and(|k| k.researchable.contains(&spell))
    }

    pub fn known(&self) -> BTreeSet<SpellId> {
        self.component::<KnownSpells>()
            .map(|k| k.known.clone())
            .unwrap_or_default()
    }

    /// The reforms the wizard knows, in the order of their numbers.
    pub(crate) fn known_reforms(&self, rules: &crate::rules::Rules) -> Vec<SpellId> {
        self.known_of(&rules.reforms)
    }

    pub(crate) fn known_unit_reforms(&self, rules: &crate::rules::Rules) -> Vec<SpellId> {
        if rules.unit_reforms.is_empty() {
            return Vec::new();
        }
        // A wizard knows far fewer spells than there are reforms.
        self.component::<KnownSpells>().map_or_else(Vec::new, |k| {
            let known = k.known.iter().copied();
            known.filter(|&s| rules.is_unit_reform(s)).collect()
        })
    }

    fn known_of(&self, listed: &[SpellId]) -> Vec<SpellId> {
        if listed.is_empty() {
            return Vec::new();
        }
        self.component::<KnownSpells>().map_or_else(Vec::new, |k| {
            let listed = listed.iter().copied();
            listed.filter(|s| k.known.contains(s)).collect()
        })
    }

    pub fn researchable(&self) -> BTreeSet<SpellId> {
        self.component::<KnownSpells>()
            .map(|k| k.researchable.clone())
            .unwrap_or_default()
    }

    pub fn starting_spells(&self) -> BTreeSet<SpellId> {
        self.component::<KnownSpells>()
            .map(|k| k.starting.clone())
            .unwrap_or_default()
    }

    pub fn candidates(&self) -> Vec<SpellId> {
        self.component::<Candidates>()
            .map(|c| c.0.clone())
            .unwrap_or_default()
    }

    pub fn link_store(&self) -> i32 {
        self.component::<PowerStores>().map_or(0, |s| s.link)
    }

    pub fn rune_store(&self) -> i32 {
        self.component::<PowerStores>().map_or(0, |s| s.runes)
    }

    pub fn researching(&self) -> Option<SpellId> {
        self.component::<Research>().and_then(|r| r.spell)
    }

    pub fn research_remaining(&self) -> i32 {
        self.component::<Research>().map_or(0, |r| r.remaining)
    }

    pub fn fame(&self) -> i32 {
        self.component::<Fame>().map_or(0, |f| f.0)
    }

    pub fn casting(&self) -> Option<Casting> {
        let spells = Spells::new(self.ecs());
        let cast = spells.cast_of(self.entity())?;
        Some(Casting {
            spell: spells.def(cast)?,
            remaining: self.ecs().get::<&Owed>(cast).ok()?.0,
        })
    }

    pub fn crafting(&self) -> Option<crate::item::Item> {
        let player = crate::wizard::entity::player_id_of(self.ecs(), self.entity())?;
        crate::item::entity::crafting_of(self.ecs(), player).map(|(_, item)| item)
    }

    pub fn global(&self) -> Vec<SpellId> {
        self.global_instances()
            .into_iter()
            .map(|(s, _)| s)
            .collect()
    }

    pub fn has_global(&self, spell: SpellId) -> bool {
        self.global_instances().iter().any(|&(s, _)| s == spell)
    }

    pub fn casting_cost(
        &self,
        rules: &Rules,
        def: &SpellDef,
        in_battle: bool,
        evil_omens: bool,
    ) -> i32 {
        casting_cost(rules, Some(self), def, in_battle, evil_omens)
    }

    pub fn cost_reduction(&self, rules: &Rules, def: &SpellDef, in_battle: bool) -> i32 {
        combined_cut(rules, &self.cost_cuts(rules, def, in_battle))
    }

    fn cost_cuts(&self, rules: &Rules, def: &SpellDef, in_battle: bool) -> Vec<i32> {
        let mut cuts = vec![self.extra_books(rules, def) * rules.config.wizard.book_step_percent];
        cuts.extend(self.primary(rules, def.realm).map(|p| p.cost_cut));
        cuts.extend(retort::cost_cuts(
            rules,
            &self.retorts(),
            &self.known(),
            def,
            in_battle,
        ));
        cuts
    }

    pub fn hero_gain(&self, kind: usize) -> u32 {
        self.component::<Origin>()
            .and_then(|o| o.hero_gain.get(&kind).copied())
            .unwrap_or(0)
    }

    pub fn hero_gains(&self) -> Vec<(usize, u32)> {
        self.component::<Origin>().map_or_else(Vec::new, |o| {
            o.hero_gain.iter().map(|(&k, &n)| (k, n)).collect()
        })
    }

    pub fn starting_primary_realm(&self) -> Option<Realm> {
        self.component::<Origin>().and_then(|o| o.primary)
    }

    fn primary<'r>(
        &self,
        rules: &'r Rules,
        realm: Realm,
    ) -> impl Iterator<Item = f4x_def::rules::PrimaryRealm> + 'r {
        let most = self.starting_primary_realm().or_else(|| {
            f4x_def::rules::primary_realm(|r| u32::try_from(self.books_in(r)).unwrap_or(0))
        });
        let retorts = if most == Some(realm) {
            self.retorts()
        } else {
            BTreeSet::new()
        };
        retorts
            .into_iter()
            .filter_map(move |r| rules.retorts.try_get(r).and_then(|d| d.primary_realm))
    }

    pub fn dispel_resist_percent(&self, rules: &Rules, realm: Option<Realm>) -> u32 {
        let all: u32 = self
            .retorts()
            .iter()
            .filter_map(|&r| rules.retorts.try_get(r))
            .map(|d| d.dispel_resist_percent)
            .sum();
        let primary: u32 = realm.map_or(0, |realm| {
            self.primary(rules, realm)
                .map(|p| p.dispel_resist_percent)
                .sum()
        });
        let by_realm = realm.map_or(0, |realm| {
            let facts = crate::rules::exec::Facts {
                realm: Some(realm),
                ..Default::default()
            };
            retort::stat_with(
                rules,
                &BTreeSet::new(),
                &self.known(),
                Stat::DispelResistPercent,
                0,
                &facts,
            )
        });
        all + primary + u32::try_from(by_realm).unwrap_or(0)
    }

    fn extra_books(&self, rules: &Rules, def: &SpellDef) -> i32 {
        if def.realm == Realm::Arcane {
            0
        } else {
            (self.books_in(def.realm) - rules.config.wizard.book_steps_from).max(0)
        }
    }

    pub fn research_bonus(&self, rules: &Rules, def: &SpellDef) -> i32 {
        let w = &rules.config.wizard;
        let books = match w.book_research {
            Some(_) if def.realm == Realm::Arcane => 0,
            Some((beyond, percent)) => (self.books_in(def.realm) - beyond).max(0) * percent,
            None => self.extra_books(rules, def) * w.book_step_percent,
        };
        books
            + retort::research_bonus(rules, &self.retorts(), &self.known(), def)
            + self
                .primary(rules, def.realm)
                .map(|p| p.research_percent)
                .sum::<i32>()
    }

    pub fn split_power(&self, rules: &Rules, power: HalfInt, city_research: i32) -> PowerShares {
        self.split_power_by(rules, power, city_research, self.power_split())
    }

    pub fn split_power_by(
        &self,
        rules: &Rules,
        power: HalfInt,
        city_research: i32,
        split: PowerSplit,
    ) -> PowerShares {
        let mut mana = power.percent_nearest(i32::from(split.mana));
        let mut skill = power.percent_nearest(i32::from(split.skill)).floor();
        let mut research = (power - mana - HalfInt::from_int(skill)).floor();
        if split.research == 0 && research > 0 {
            if split.skill == 0 {
                mana += HalfInt::from_int(research);
            } else {
                skill += research;
            }
            research = 0;
        }
        mana = retort::stat_half(
            rules,
            &self.retorts(),
            &self.known(),
            Stat::ManaIncome,
            mana,
        );
        PowerShares {
            mana,
            skill,
            research: research + city_research,
        }
    }

    pub fn research_income(&self, content: &Content, split: &PowerShares) -> i32 {
        let bonus = self.researching().map_or(0, |s| {
            self.research_bonus(&content.rules, content.rules.spells.get(s))
        });
        let research = split.research.max(0);
        research + research * bonus / 100
    }

    /// The original takes this off as each spell is gained; starting spells do not count.
    pub fn research_cost(&self, content: &Content, spell: SpellId) -> i32 {
        let spells = &content.rules.spells;
        let rule = &content.rules.config.wizard;
        let listed = spells.get(spell).research_cost as i32;
        if !spells
            .get(spell)
            .has_hook(crate::spell::special::SPELL_OF_MASTERY)
        {
            return listed;
        }
        let gained: i32 = self.component::<KnownSpells>().map_or(0, |k| {
            k.known
                .difference(&k.starting)
                .map(|&s| spells.get(s).research_cost as i32 * rule.mastery_gained_percent / 100)
                .sum()
        });
        let full_realm = crate::rules::BOOK_REALMS
            .iter()
            .copied()
            .any(|r| self.books_in(r) >= rule.mastery_discount_books);
        let discount = if full_realm { rule.mastery_discount } else { 0 };
        (listed - gained - discount).max(0)
    }

    pub fn books_allow(&self, def: &SpellDef) -> bool {
        if def.realm == Realm::Arcane {
            return true;
        }
        match self.books_in(def.realm) {
            0 => false,
            1 => def.rarity <= Rarity::Uncommon,
            2 => def.rarity <= Rarity::Rare,
            _ => true,
        }
    }

    /// `Build_Research_List`.
    fn research_pool(&self, content: &Content) -> Vec<SpellId> {
        let rules = &content.rules;
        let researchable = self.researchable();
        let candidates = self.candidates();
        let open = |s: &SpellId| researchable.contains(s) && !candidates.contains(s);
        let cap = usize::from(content.settings.spell_library.arcane_candidate_cap);
        let mut pool = Vec::new();
        let realms = crate::rules::BOOK_REALMS
            .iter()
            .copied()
            .chain([Realm::Arcane]);
        for realm in realms {
            let mut of: Vec<(Rarity, SpellId)> = rules
                .spells
                .iter()
                .filter(|(id, d)| d.realm == (realm) && open(id))
                .map(|(id, d)| (d.rarity, id))
                .collect();
            let arcane_on_offer = candidates
                .iter()
                .filter(|&&c| rules.spells.get(c).realm == realm)
                .count();
            if cap > 0 && realm == Realm::Arcane && arcane_on_offer >= cap && !pool.is_empty() {
                continue;
            }
            if let Some(lowest) = of.iter().map(|&(r, _)| r).min() {
                of.retain(|&(r, _)| r == lowest);
                pool.extend(of.into_iter().map(|(_, id)| id));
            }
        }
        pool
    }

    pub fn casting_paid(&self) -> Option<SpellId> {
        self.casting().filter(|c| c.remaining <= 0).map(|c| c.spell)
    }

    pub fn check_can_cast(&self, spell: SpellId) -> Result<(), MagicError> {
        if !self.knows(spell) {
            return Err(MagicError::NotAvailable);
        }
        if self.is_banished() {
            return Err(MagicError::Banished);
        }
        if self.casting().is_some() {
            return Err(MagicError::AlreadyCasting);
        }
        Ok(())
    }

    pub fn instant_budget(&self, reserve: i32) -> i32 {
        self.skill_left().min(reserve).max(0)
    }

    pub fn cast_start(&self, cost: i32, reserve: i32) -> CastStart {
        if cost <= self.instant_budget(reserve) {
            CastStart::Now
        } else {
            CastStart::Paid
        }
    }

    pub fn upkeep_percent(&self, rules: &Rules) -> i32 {
        self.stat(rules, Stat::SpellUpkeepPercent, 100)
    }

    pub fn unit_upkeep_percent(&self, rules: &Rules) -> i32 {
        self.stat(rules, Stat::UnitManaUpkeepPercent, 100)
    }
}

pub fn casting_cost(
    rules: &Rules,
    wizard: Option<&Wizard<'_>>,
    def: &SpellDef,
    in_battle: bool,
    evil_omens: bool,
) -> i32 {
    let mut cost = def.cost as i32;
    if !in_battle && def.overland_x5 {
        cost *= def
            .overland_factor
            .unwrap_or(rules.config.wizard.overland_cost_factor);
    }
    if def.fixed_cost {
        return cost;
    }
    if let Some(w) = wizard {
        let mut cuts = w.cost_cuts(rules, def, in_battle);
        if !in_battle && !def.is(SpellTag::Summoning) && !def.is(SpellTag::Crafting) {
            cuts.extend(
                w.retorts()
                    .iter()
                    .filter_map(|&r| rules.retorts.try_get(r))
                    .map(|d| d.overland_cost_cut),
            );
        }
        cost -= cost * combined_cut(rules, &cuts).min(100) / 100;
    }
    let omened = &rules.config.spell_effects.evil_omens_realms;
    if evil_omens && omened.contains(&def.realm) {
        cost += cost * rules.config.wizard.evil_omens_percent / 100;
    }
    cost
}

fn always_offered<'a>(
    content: &'a Content,
    retorts: &'a BTreeSet<Retort>,
) -> impl Iterator<Item = SpellId> + 'a {
    let held = retorts
        .iter()
        .filter_map(|&r| content.rules.retorts.try_get(r));
    held.flat_map(|d| d.always_offered.iter().copied())
        .filter(|s| content.rules.spells.is_on(s.num()))
}

pub struct WizardMut<'a> {
    ecs: &'a mut hecs::World,
    entity: hecs::Entity,
}

impl<'a> WizardMut<'a> {
    pub(crate) fn new(ecs: &'a mut hecs::World, entity: hecs::Entity) -> Self {
        Self { ecs, entity }
    }

    /// # Panics
    ///
    /// For a component that is not part of the sheet every wizard is made with.
    #[expect(clippy::expect_used, reason = "a wizard is made with its whole sheet")]
    pub fn get_mut<T: hecs::Component>(&mut self) -> hecs::RefMut<'_, T> {
        self.ecs
            .get::<&mut T>(self.entity)
            .expect("a wizard has all the components of its sheet")
    }

    pub fn put<T: hecs::Component>(&mut self, value: Option<T>) {
        match value {
            Some(v) => {
                crate::world::put_in(self.ecs, self.entity, v);
            }
            None => {
                crate::world::strip_in::<T>(self.ecs, self.entity);
            }
        }
    }

    pub fn view(&self) -> Wizard<'_> {
        Wizard::new(self.ecs, self.entity)
    }

    pub fn found(
        &mut self,
        rules: &crate::rules::Rules,
        books: &[(Realm, u8)],
        retorts: &[Retort],
    ) {
        let mut sheet = Books::default();
        for &(realm, n) in books {
            if n > 0 {
                sheet.0.insert(realm, n);
            }
        }
        let retorts = Retorts(retorts.iter().copied().collect());
        let stat =
            |s, base| crate::wizard::retort::stat(rules, &retorts.0, &BTreeSet::new(), s, base);
        let bonus = stat(crate::rules::Stat::CastingSkill, 0);
        let points = starting_points(rules, &sheet, bonus, stat);
        let fame = stat(crate::rules::Stat::StartingFame, 0);
        *self.get_mut::<Books>() = sheet;
        *self.get_mut::<Retorts>() = retorts;
        *self.get_mut::<Skill>() = Skill {
            points,
            left: base_casting_skill(points, bonus),
        };
        *self.get_mut::<PowerSplit>() = PowerSplit::default();
        *self.get_mut::<Fame>() = Fame(fame);
    }

    pub fn set_sheet(
        &mut self,
        rules: &crate::rules::Rules,
        books: BTreeMap<Realm, u8>,
        retorts: BTreeSet<Retort>,
    ) {
        let books = Books(books.into_iter().filter(|&(_, n)| n > 0).collect());
        let retorts = Retorts(retorts);
        let stat =
            |s, base| crate::wizard::retort::stat(rules, &retorts.0, &BTreeSet::new(), s, base);
        let bonus = stat(crate::rules::Stat::CastingSkill, 0);
        let points = starting_points(rules, &books, bonus, stat);
        *self.get_mut::<Books>() = books;
        *self.get_mut::<Retorts>() = retorts;
        *self.get_mut::<Skill>() = Skill {
            points,
            left: base_casting_skill(points, bonus),
        };
    }

    pub(crate) fn grow_hero(&mut self, kind: usize, cap: u32) {
        let mut origin = self.get_mut::<Origin>();
        let gained = origin.hero_gain.entry(kind).or_insert(0);
        if *gained < cap {
            *gained += 1;
        }
    }

    /// `Init_Computer_Players_Spell_Library`.
    pub fn init_library(
        &mut self,
        content: &Content,
        rng: &mut GameRng,
        start_spells: Option<&[SpellId]>,
    ) {
        let library = &content.settings.spell_library;
        let (books, retorts) = {
            let w = self.view();
            (w.books(), w.retorts())
        };
        let primary = f4x_def::rules::primary_realm(|r| books.get(&r).map_or(0, |&n| u32::from(n)));
        self.get_mut::<Origin>().primary = primary;
        let favors: Vec<LibraryFavor> = retorts
            .iter()
            .filter_map(|&r| content.rules.retorts.try_get(r))
            .filter_map(|d| d.library_favors)
            .collect();
        let mut known = BTreeSet::new();
        let mut available = BTreeSet::new();
        let mut offered = Vec::new();
        for (realm, n) in books {
            let n = n.max(1);
            let (want, open, picks) = (
                SpellLibraryDef::row(&library.known, n),
                SpellLibraryDef::row(&library.researchable, n),
                SpellLibraryDef::row(&library.chosen, n),
            );
            for (rarity, count, limit, picks) in [
                (Rarity::Common, want.common, open.common, picks.common),
                (
                    Rarity::Uncommon,
                    want.uncommon,
                    open.uncommon,
                    picks.uncommon,
                ),
                (Rarity::Rare, want.rare, open.rare, picks.rare),
                (
                    Rarity::VeryRare,
                    want.very_rare,
                    open.very_rare,
                    picks.very_rare,
                ),
            ] {
                let sure = usize::from(picks.saturating_sub(count));
                let pool = open_spells_of(content, realm, rarity);
                let count = usize::from(count).min(pool.len());
                let start = match start_spells {
                    Some(chosen) => {
                        chosen_spells(content, (realm, rarity), &pool, &known, chosen, count)
                    }
                    None => pick_favored(rng, content, &favors, &pool, &known, count),
                };
                known.extend(start.iter().copied());
                available.extend(start);
                if sure > 0 {
                    let sure = match start_spells {
                        Some(chosen) => {
                            chosen_spells(content, (realm, rarity), &pool, &known, chosen, sure)
                        }
                        None => pick_favored(rng, content, &favors, &pool, &known, sure),
                    };
                    let mut offers = library.offer_chosen_from.iter();
                    if offers.any(|&(of, books)| of == rarity && n >= books) {
                        offered.extend(sure.iter().copied());
                    }
                    available.extend(sure);
                }
                let limit = usize::from(limit).min(pool.len());
                let have = pool.iter().filter(|s| available.contains(s)).count();
                let more = pick_favored(
                    rng,
                    content,
                    &favors,
                    &pool,
                    &available,
                    limit.saturating_sub(have),
                );
                available.extend(more);
            }
        }
        let closed = retorts
            .iter()
            .filter_map(|&r| content.rules.retorts.try_get(r))
            .any(|d| d.closed_library);
        let arcane: Vec<SpellId> = content
            .rules
            .spells
            .iter()
            .filter(|&(id, d)| {
                d.realm == (Realm::Arcane)
                    && !closed
                    && !library.arcane_closed.contains(&id)
                    && library.is_open(d)
            })
            .map(|(id, _)| id)
            .collect();
        available.extend(arcane);
        available.extend(
            content
                .rules
                .spells
                .iter()
                .filter(|&(_, d)| {
                    !library.is_out(d)
                        && d.retorts.iter().any(|r| retorts.contains(r))
                        && d.needs.is_empty()
                        && !d.by_pact
                        && (!d.primary_only || primary == Some(d.realm))
                })
                .map(|(id, _)| id),
        );
        let always: Vec<SpellId> = always_offered(content, &retorts).collect();
        available.extend(always.iter().copied());
        offered.splice(0..0, always);
        let given = library
            .always_known
            .iter()
            .copied()
            .filter(|_| !closed)
            .chain(
                library
                    .retort_known
                    .iter()
                    .filter(|(r, _)| retorts.contains(r))
                    .flat_map(|(_, spells)| spells.iter().copied()),
            );
        known.extend(given);
        offered.retain(|s| !known.contains(s));
        *self.get_mut::<KnownSpells>() = KnownSpells {
            researchable: available.difference(&known).copied().collect(),
            starting: known.clone(),
            known,
        };
        offered.truncate(content.rules.config.wizard.research_slots);
        *self.get_mut::<Candidates>() = Candidates(offered);
    }

    pub fn open_book_spells(&mut self, content: &Content, rng: &mut GameRng, realm: Realm) {
        let open = SpellLibraryDef::row(
            &content.settings.spell_library.researchable,
            self.view().books_in(realm).clamp(0, 255) as u8,
        );
        let mut taken: BTreeSet<SpellId> = {
            let spells = self.get_mut::<KnownSpells>();
            spells.known.union(&spells.researchable).copied().collect()
        };
        for (rarity, limit) in [
            (Rarity::Common, open.common),
            (Rarity::Uncommon, open.uncommon),
            (Rarity::Rare, open.rare),
            (Rarity::VeryRare, open.very_rare),
        ] {
            let pool = open_spells_of(content, realm, rarity);
            let have = pool.iter().filter(|s| taken.contains(s)).count();
            let more = pick_spells(rng, &pool, &taken, usize::from(limit).saturating_sub(have));
            taken.extend(&more);
            self.get_mut::<KnownSpells>().researchable.extend(more);
        }
    }

    /// The wizard can research it, whatever its books say.
    pub fn open_spell(&mut self, spell: SpellId) {
        self.get_mut::<KnownSpells>().researchable.insert(spell);
    }

    /// What it could research it knows from the start, but for the Spell of Mastery and what the options opened.
    pub fn know_the_library(&mut self, content: &Content) {
        let rules = &content.rules.spells;
        let kept = |s: SpellId| {
            let def = rules.get(s);
            def.optional || def.has_hook(crate::spell::special::SPELL_OF_MASTERY)
        };
        let mut spells = self.get_mut::<KnownSpells>();
        let (stay, learned): (BTreeSet<_>, BTreeSet<_>) =
            spells.researchable.iter().partition(|&&s| kept(s));
        spells.researchable = stay;
        spells.known.extend(&learned);
        spells.starting.extend(&learned);
        drop(spells);
        self.get_mut::<Candidates>()
            .0
            .retain(|s| !learned.contains(s));
    }

    /// An Outlander who was a wizard before: it keeps its books and what it could research as known spells.
    pub fn become_outlander(&mut self, content: &Content, outlander: Retort) {
        self.know_the_library(content);
        self.get_mut::<KnownSpells>().researchable.clear();
        *self.get_mut::<Candidates>() = Candidates::default();
        self.get_mut::<Retorts>().0.insert(outlander);
        self.open_with_books(content);
    }

    /// It knows the spells of all realms, those by a pact too, and can research what its retorts and options open.
    pub fn know_all_realms(&mut self, content: &Content) {
        let library = &content.settings.spell_library;
        let retorts = self.view().retorts();
        let mut spells = self.get_mut::<KnownSpells>();
        for (id, def) in content.rules.spells.iter() {
            let of_retort = !def.retorts.is_empty() && !def.by_pact;
            let mastery = def.has_hook(crate::spell::special::SPELL_OF_MASTERY);
            if library.is_out(def) || spells.known.contains(&id) {
                continue;
            }
            if mastery {
                spells.researchable.insert(id);
            } else if !of_retort {
                spells.researchable.remove(&id);
                spells.known.insert(id);
            } else if def.needs.is_empty() && def.retorts.iter().any(|r| retorts.contains(r)) {
                spells.researchable.insert(id);
            }
        }
        let known = spells.known.clone();
        spells.starting.extend(&known);
        drop(spells);
        self.get_mut::<Candidates>()
            .0
            .retain(|s| !known.contains(s));
    }

    pub fn open_with_books(&mut self, content: &Content) {
        let (total, retorts) = {
            let w = self.view();
            (w.total_books(), w.retorts())
        };
        let opened: Vec<SpellId> = retorts
            .iter()
            .filter_map(|&r| content.rules.retorts.try_get(r))
            .flat_map(|d| d.opens_with_books.iter())
            .filter(|o| total >= i32::from(o.books))
            .flat_map(|o| o.spells.iter().copied())
            .filter(|&s| {
                let library = &content.settings.spell_library;
                !library.is_out(content.rules.spells.get(s))
            })
            .collect();
        let (books, known) = {
            let w = self.view();
            (w.books(), w.known())
        };
        let primary = self.get_mut::<Origin>().primary;
        // A retort found during the game opens its spells too.
        let waiting: Vec<SpellId> = content
            .rules
            .spells
            .iter()
            .filter(|(_, d)| {
                !d.by_pact
                    && !content.settings.spell_library.is_out(d)
                    && (!d.primary_only || primary == Some(d.realm))
                    && d.retorts.iter().any(|r| retorts.contains(r))
                    && d.needs.iter().all(|n| n.holds(&books, &known))
            })
            .map(|(id, _)| id)
            .collect();
        let mut spells = self.get_mut::<KnownSpells>();
        for spell in opened.into_iter().chain(waiting) {
            if content.rules.spells.get(spell).known_when_ready {
                spells.researchable.remove(&spell);
                spells.known.insert(spell);
            } else if !spells.known.contains(&spell) {
                spells.researchable.insert(spell);
            }
        }
    }

    pub fn set_split(&mut self, mana: u8, research: u8, skill: u8) -> Result<(), MagicError> {
        if u32::from(mana) + u32::from(research) + u32::from(skill) != 100 {
            return Err(MagicError::BadSplit);
        }
        *self.get_mut::<PowerSplit>() = PowerSplit {
            mana,
            research,
            skill,
        };
        Ok(())
    }

    pub fn choose_research(&mut self, content: &Content, spell: SpellId) -> Result<(), MagicError> {
        let cost = {
            let w = self.view();
            if w.researching().is_some() {
                return Err(MagicError::AlreadyResearching);
            }
            if !w.can_research(spell) || !w.candidates().contains(&spell) {
                return Err(MagicError::NotAvailable);
            }
            w.research_cost(content, spell)
        };
        *self.get_mut::<Research>() = Research {
            spell: Some(spell),
            remaining: cost,
        };
        Ok(())
    }

    pub fn refill_research(
        &mut self,
        content: &Content,
        rng: &mut GameRng,
        income: i32,
        mastery_open: bool,
    ) {
        let slots = content.rules.config.wizard.research_slots;
        self.open_with_books(content);
        let researchable = self.view().researchable();
        let mut candidates: Vec<SpellId> = self
            .view()
            .candidates()
            .into_iter()
            .filter(|s| researchable.contains(s) && content.rules.spells.is_on(s.num()))
            .collect();
        let retorts = self.view().retorts();
        for spell in always_offered(content, &retorts) {
            let open = researchable.contains(&spell) && !candidates.contains(&spell);
            if open && candidates.len() < slots {
                candidates.push(spell);
            }
        }
        *self.get_mut::<Candidates>() = Candidates(candidates.clone());
        while candidates.len() < slots {
            let pool = self.view().research_pool(content);
            if pool.is_empty() {
                break;
            }
            let pick = pool[rng.roll(pool.len() as u32) as usize - 1];
            candidates.push(pick);
            *self.get_mut::<Candidates>() = Candidates(candidates.clone());
        }
        if mastery_open && candidates.len() < slots {
            if let Some(som) = crate::hook::spell_with_hook(&content.rules, SPELL_OF_MASTERY) {
                if !self.view().knows(som)
                    && !candidates.contains(&som)
                    && self.view().research_pool(content).is_empty()
                {
                    self.get_mut::<KnownSpells>().researchable.insert(som);
                    candidates.push(som);
                }
            }
        }
        let income = income.max(0);
        let w = self.view();
        let time = |s: SpellId| {
            let def = content.rules.spells.get(s);
            let bonus = w.research_bonus(&content.rules, def);
            let cost = w.research_cost(content, s) * 100 / (100 + bonus);
            if income == 0 {
                cost
            } else {
                cost / income
            }
        };
        candidates.sort_by_key(|&s| time(s));
        *self.get_mut::<Candidates>() = Candidates(candidates);
    }

    pub fn discount_mastery_research(&mut self, content: &Content, spell: SpellId) {
        let spells = &content.rules.spells;
        let Research {
            spell: Some(current),
            remaining,
        } = *self.get_mut::<Research>()
        else {
            return;
        };
        if !spells
            .get(current)
            .has_hook(crate::spell::special::SPELL_OF_MASTERY)
        {
            return;
        }
        let off = spells.get(spell).research_cost as i32
            * content.rules.config.wizard.mastery_gained_percent
            / 100;
        self.get_mut::<Research>().remaining = (remaining - off).max(0);
    }

    pub fn learn(&mut self, content: &Content, spell: SpellId) {
        self.get_mut::<KnownSpells>().researchable.remove(&spell);
        self.get_mut::<Candidates>().0.retain(|&s| s != spell);
        {
            let mut research = self.get_mut::<Research>();
            if research.spell == Some(spell) {
                *research = Research::default();
            }
        }
        {
            let mut spells = self.get_mut::<KnownSpells>();
            spells.known.insert(spell);
        }
        self.discount_mastery_research(content, spell);
    }

    pub fn gain_skill_points(&mut self, points: i32) {
        self.get_mut::<Skill>().points += points.max(0);
    }

    pub fn take_power(
        &mut self,
        rules: &crate::rules::Rules,
        split: &PowerShares,
        research: i32,
        skill_times: i32,
    ) -> HalfInt {
        let percent = self
            .view()
            .stat(rules, crate::rules::Stat::SkillGainPercent, 100);
        self.add_research(research);
        let skill = if self.view().trains_skill(rules) {
            split.skill.max(0) * skill_times
        } else {
            0
        };
        self.get_mut::<Skill>().points += skill * percent / 100;
        split.mana.max(HalfInt::ZERO)
    }

    pub fn finish_research(&mut self) -> Option<SpellId> {
        let research = *self.get_mut::<Research>();
        match research.spell {
            Some(spell) if research.remaining == 0 => {
                *self.get_mut::<Research>() = Research::default();
                self.get_mut::<KnownSpells>().researchable.remove(&spell);
                self.get_mut::<Candidates>().0.retain(|&s| s != spell);
                self.get_mut::<KnownSpells>().known.insert(spell);
                Some(spell)
            }
            _ => None,
        }
    }

    pub fn pay_casting(&mut self, rules: &crate::rules::Rules, reserve: HalfInt) -> HalfInt {
        let nominal = self.view().casting_skill(rules);
        let half = reserve - HalfInt::from_int(reserve.floor());
        let mut reserve = reserve.floor();
        let mut skill = *self.get_mut::<Skill>();
        if let Some(cast) = self.cast() {
            if let Ok(mut c) = self.ecs.get::<&mut Owed>(cast) {
                let units = skill.left.min(reserve).min(c.0).max(0);
                c.0 -= units;
                reserve -= units;
                skill.left = 0;
                if c.0 > 0 {
                    let units = nominal.min(reserve).min(c.0).max(0);
                    if c.0 - units == 0 {
                        c.0 = 0;
                        reserve -= units;
                        skill.left = -units;
                    }
                }
            }
        }
        if skill.left < 0 {
            skill.left += nominal;
        } else {
            skill.left = nominal;
        }
        *self.get_mut::<Skill>() = skill;
        HalfInt::from_int(reserve) + half
    }

    pub fn add_research(&mut self, points: i32) {
        let mut r = self.get_mut::<Research>();
        if r.spell.is_some() {
            r.remaining = (r.remaining - points).max(0);
        }
    }

    pub fn clear_casting(&mut self) {
        if let Some(cast) = self.cast() {
            crate::world::despawn_in(self.ecs, cast);
        }
        if let Some(player) = crate::wizard::entity::player_id_of(self.ecs, self.entity) {
            if let Some((item, _)) = crate::item::entity::crafting_of(self.ecs, player) {
                crate::item::entity::forget(self.ecs, item);
                crate::world::despawn_in(self.ecs, item);
            }
        }
    }

    fn cast(&self) -> Option<hecs::Entity> {
        Spells::new(self.ecs).cast_of(self.entity)
    }

    pub fn spend_skill(&mut self, cost: i32) {
        self.get_mut::<Skill>().left -= cost;
    }

    pub fn add_skill_left(&mut self, skill: i32) {
        self.get_mut::<Skill>().left += skill;
    }
}

/// The skill points a wizard starts with.
fn starting_points(
    rules: &Rules,
    books: &Books,
    bonus: i32,
    stat: impl Fn(Stat, i32) -> i32,
) -> i32 {
    let w = &rules.config.wizard;
    let counts = || books.0.values().map(|&n| i32::from(n));
    let total: i32 = counts().sum();
    let Some(start) = w.skill_start else {
        let target = stat(Stat::StartingSkill, w.skill_per_book * total);
        return skill_points_for(target, bonus);
    };
    if total == 0 {
        return 0;
    }
    let deep: i32 = counts().filter(|&n| n >= start.realm_books).sum();
    let root = (start.base + deep) * i32::from(start.root_percent.unwrap_or(100)) / 100;
    stat(Stat::StartingSkill, root * root)
        + stat(Stat::StartingSkill, total - deep) * start.points_per_other_book
}

fn combined_cut(rules: &Rules, cuts: &[i32]) -> i32 {
    if !rules.config.wizard.cost_cuts_multiply {
        return cuts.iter().sum();
    }
    let left = cuts
        .iter()
        .fold(1000, |left, &cut| left * (100 - cut.min(100)) / 100);
    (1000 - left) / 10
}

/// The chosen spells of the pool, then the realm's default ones, then any, until there are `count`.
fn chosen_spells(
    content: &Content,
    (realm, rarity): (Realm, Rarity),
    pool: &[SpellId],
    have: &BTreeSet<SpellId>,
    chosen: &[SpellId],
    count: usize,
) -> Vec<SpellId> {
    let defaults = default_spells(content, realm, rarity);
    let mut out: Vec<SpellId> = Vec::new();
    for &s in chosen.iter().chain(&defaults).chain(pool) {
        if out.len() >= count {
            break;
        }
        if pool.contains(&s) && !have.contains(&s) && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

fn pick_favored(
    rng: &mut GameRng,
    content: &Content,
    favors: &[LibraryFavor],
    pool: &[SpellId],
    have: &BTreeSet<SpellId>,
    count: usize,
) -> Vec<SpellId> {
    if favors.is_empty() {
        return pick_spells(rng, pool, have, count);
    }
    let mut left: Vec<SpellId> = pool.iter().copied().filter(|s| !have.contains(s)).collect();
    let mut out = Vec::new();
    while out.len() < count && !left.is_empty() {
        let i = rng.roll(left.len() as u32) as usize - 1;
        let def = content.rules.spells.get(left[i]);
        let kept = favors.iter().all(|favor| {
            let matches = match favor.spells {
                FavoredSpells::CombatOnly => def.contexts == [CastContext::Battle],
                FavoredSpells::GlobalEnchantments => def.effects.iter().any(
                    |r| matches!(&r.effect, Effect::Custom { name, .. } if name == "global_effect"),
                ),
            };
            matches || rng.roll(favor.weight.max(1)) == 1
        });
        if kept {
            out.push(left.remove(i));
        }
    }
    out
}

#[cfg(test)]
mod pool_tests {
    use crate::rules::Realm;
    use crate::world::testutil::{fresh, FRESH_WORLDS};

    #[test]
    fn the_arcane_cap_at_nothing_holds_no_arcane_spell_back_and_a_full_cap_holds_them_all() {
        let (mut open_cases, mut held_cases) = (0, 0);
        for (wizards, seed) in FRESH_WORLDS {
            let mut w = fresh(wizards, seed).expect("a fresh game");
            let content = w.content().clone();
            let rules = &content.rules;
            let arcane = |s: &crate::rules::SpellId| rules.spells.get(*s).realm == Realm::Arcane;
            for p in w.wizards() {
                let view = w.wizard(p).expect("a wizard");
                let open_arcane = view
                    .researchable()
                    .iter()
                    .any(|s| arcane(s) && !view.candidates().contains(s));
                let on_offer = view.candidates().iter().filter(|s| arcane(s)).count();
                let pool = view.research_pool(w.content());
                if open_arcane {
                    open_cases += 1;
                    assert!(
                        pool.iter().any(arcane),
                        "{wizards} wizards, seed {seed}: no arcane spell"
                    );
                }
                if on_offer > 0 && pool.iter().any(|s| !arcane(s)) {
                    w.scenario_change_settings(|g| g.rules.arcane_candidate_cap = on_offer as u8);
                    let capped = w.wizard(p).expect("a wizard").research_pool(w.content());
                    assert!(
                        !capped.iter().any(arcane),
                        "{wizards} wizards, seed {seed}: capped"
                    );
                    w.scenario_change_settings(|g| g.rules.arcane_candidate_cap = 0);
                    held_cases += 1;
                }
            }
        }
        assert!(
            open_cases > 0,
            "no wizard had an arcane spell open to research"
        );
        assert!(held_cases > 0, "no wizard had arcane spells on offer");
    }

    #[test]
    fn a_gained_spell_lowers_the_research_left_on_the_spell_of_mastery_only() {
        for (wizards, seed) in FRESH_WORLDS {
            let mut w = fresh(wizards, seed).expect("a fresh game");
            let content = w.shared_content();
            let spells = &content.rules.spells;
            let som = spells
                .iter()
                .find(|(_, d)| d.has_hook(crate::spell::special::SPELL_OF_MASTERY))
                .map(|(id, _)| id)
                .expect("the Spell of Mastery");
            let share = content.rules.config.wizard.mastery_gained_percent;
            for p in w.wizards() {
                let view = w.wizard(p).expect("a wizard");
                let Some(gift) = view
                    .researchable()
                    .into_iter()
                    .filter(|&s| s != som && Some(s) != view.researching())
                    .max_by_key(|&s| spells.get(s).research_cost)
                else {
                    continue;
                };
                let other = view.researching();
                let left = view.research_remaining();
                w.wizard_mut(p).expect("a wizard").learn(&content, gift);
                let after = w.wizard(p).expect("a wizard");
                assert_eq!(after.researching(), other, "{wizards}/{seed}");
                assert_eq!(after.research_remaining(), left, "{wizards}/{seed}");
                w.scenario_set_research(p, som);
                let before = w.wizard(p).expect("a wizard").research_remaining();
                let Some(gift2) = w
                    .wizard(p)
                    .expect("a wizard")
                    .researchable()
                    .into_iter()
                    .find(|&s| s != som)
                else {
                    continue;
                };
                let off = spells.get(gift2).research_cost as i32 * share / 100;
                w.wizard_mut(p).expect("a wizard").learn(&content, gift2);
                let after = w.wizard(p).expect("a wizard").research_remaining();
                assert_eq!(after, (before - off).max(0), "{wizards}/{seed}: {p:?}");
            }
        }
    }
}
