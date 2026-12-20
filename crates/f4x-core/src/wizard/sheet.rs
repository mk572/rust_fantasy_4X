//! What a wizard is as components of its entity: spell books, retorts, casting skill,
//! the split of power, research, the spells known and researchable, the offer for research and
//! fame. [`Wizard`] reads them (the cost of a spell, the research income, may the wizard cast it)
//! and [`WizardMut`] changes them (research, casting, power). The cast in progress, with the item
//! being made and the hero being raised, is a spell instance (`spell/instance.rs`).
//!
//! Formulas follow the original game's code (see `docs/magic.md` for the list and for where this
//! differs).
//!
//! Tests: `tests/it/c9_wizard.rs`, `tests/it/c9_spell.rs`.

use f4x_def::half_int::HalfInt;
use std::collections::{BTreeMap, BTreeSet};

use crate::rules::{Rarity, Realm, Rules, SpellDef, SpellId, Stat};
use crate::spell::instance::{Owed, Spells};
use crate::wizard::entity::Wizard;
use crate::wizard::magic::{
    base_casting_skill, default_spells, open_spells_of, pick_spells, skill_points_for, CastStart,
    Casting, MagicError, PowerShares, Retort,
};
use crate::wizard::magic::{is_crafting, is_summoning};
use crate::wizard::retort;
use crate::world::rng::GameRng;
use crate::world::setting::SpellLibraryDef;
use f4x_def::content::Content;
use f4x_def::rules::effects::Effect;
use f4x_def::rules::{CastContext, FavoredSpells, LibraryFavor};

/// Spell books per realm id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Books(pub BTreeMap<Realm, u8>);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Retorts(pub BTreeSet<Retort>);

/// Casting skill is not stored directly: the total of invested `points` maps to it through
/// triangular numbers (see [`base_casting_skill`]). `left` is the skill still available this turn
/// for instant casting (the original's "Skill_Left"); it can be negative after a spell was
/// finished on next turn's skill.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Skill {
    pub points: i32,
    pub left: i32,
}

/// Share of the power base (percent) going to mana, research and casting skill.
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

// The books that take research points off the Spell of Mastery are `mastery_discount_books` and
// `mastery_discount` of `wizard` in `rules.ron`.
/// The original's figure for `WizardSettings::max_books_total`: a wizard with more books than
/// this finds no more in treasure (`Book_Count > 12`), so the most is one above it.
pub const BOOKS_BEFORE_LIMIT: i32 = f4x_def::settings::DEFAULT_MAX_BOOKS_TOTAL as i32;

/// The spell being researched and the research points still to pay for it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Research {
    pub spell: Option<SpellId>,
    pub remaining: i32,
}

/// Spells the wizard can cast, and spells it may research (never both).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownSpells {
    pub known: BTreeSet<SpellId>,
    pub researchable: BTreeSet<SpellId>,
    /// The spells the wizard started with (they do not count towards the Spell of Mastery's cost).
    pub starting: BTreeSet<SpellId>,
}

/// The spells on offer for research now (at most [`RESEARCH_SLOTS`]), fastest first: the wizard
/// picks the next research from these (`KnownSpells::researchable` is what the books allow in
/// all).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Candidates(pub Vec<SpellId>);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Fame(pub i32);

/// What a wizard keeps from its start and gathers for its heroes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Origin {
    /// The realm of the most books when the wizard was made.
    pub primary: Option<Realm>,
    /// Levels gained by hero types waiting to be hired (`hero_growth`).
    pub hero_gain: BTreeMap<usize, u32>,
}

/// The components of a wizard's sheet, empty.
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
) {
    Default::default()
}

impl<'a> Wizard<'a> {
    /// `base` changed by what the wizard's retorts say about `stat` (`retorts.ron`).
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

    /// Books per realm id.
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

    /// Casting skill still available this turn for instant casting.
    pub fn skill_left(&self) -> i32 {
        self.component::<Skill>().map_or(0, |s| s.left)
    }

    /// Casting skill now.
    pub fn casting_skill(&self, rules: &crate::rules::Rules) -> i32 {
        base_casting_skill(
            self.skill_points(),
            self.stat(rules, crate::rules::Stat::CastingSkill, 0),
        )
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

    /// May the wizard research `spell` (it is not known yet)?
    pub fn can_research(&self, spell: SpellId) -> bool {
        self.component::<KnownSpells>()
            .is_some_and(|k| k.researchable.contains(&spell))
    }

    /// The spells the wizard can cast.
    pub fn known(&self) -> BTreeSet<SpellId> {
        self.component::<KnownSpells>()
            .map(|k| k.known.clone())
            .unwrap_or_default()
    }

    /// The spells the wizard may research, not yet known.
    pub fn researchable(&self) -> BTreeSet<SpellId> {
        self.component::<KnownSpells>()
            .map(|k| k.researchable.clone())
            .unwrap_or_default()
    }

    /// The spells the wizard started with.
    pub fn starting_spells(&self) -> BTreeSet<SpellId> {
        self.component::<KnownSpells>()
            .map(|k| k.starting.clone())
            .unwrap_or_default()
    }

    /// The offer for research, fastest first.
    pub fn candidates(&self) -> Vec<SpellId> {
        self.component::<Candidates>()
            .map(|c| c.0.clone())
            .unwrap_or_default()
    }

    pub fn researching(&self) -> Option<SpellId> {
        self.component::<Research>().and_then(|r| r.spell)
    }

    /// Research points still to pay for the spell being researched.
    pub fn research_remaining(&self) -> i32 {
        self.component::<Research>().map_or(0, |r| r.remaining)
    }

    pub fn fame(&self) -> i32 {
        self.component::<Fame>().map_or(0, |f| f.0)
    }

    /// The spell being cast overland, with the mana still to pay.
    pub fn casting(&self) -> Option<Casting> {
        let spells = Spells::new(self.ecs());
        let cast = spells.cast_of(self.entity())?;
        Some(Casting {
            spell: spells.def(cast)?,
            remaining: self.ecs().get::<&Owed>(cast).ok()?.0,
        })
    }

    /// The item Enchant Item or Create Artifact is making while its cost is paid.
    pub fn crafting(&self) -> Option<crate::item::Item> {
        let player = crate::wizard::entity::player_id_of(self.ecs(), self.entity())?;
        crate::item::entity::crafting_of(self.ecs(), player).map(|(_, item)| item)
    }

    /// Lasting spells on the wizard (or the whole world) that cost mana every turn.
    pub fn global(&self) -> Vec<SpellId> {
        self.global_instances()
            .into_iter()
            .map(|(s, _)| s)
            .collect()
    }

    pub fn has_global(&self, spell: SpellId) -> bool {
        self.global_instances().iter().any(|&(s, _)| s == spell)
    }

    /// Mana needed to cast `def`. Overland casting of a spell that can also be cast in battle
    /// costs five times the battle price; reductions come from books beyond seven and from the
    /// retorts (`retorts.ron`). `evil_omens`: life and nature spells cost half as much again (for
    /// every wizard, the caster too; the game says whether Evil Omens is in force).
    pub fn casting_cost(
        &self,
        rules: &Rules,
        def: &SpellDef,
        in_battle: bool,
        evil_omens: bool,
    ) -> i32 {
        casting_cost(rules, Some(self), def, in_battle, evil_omens)
    }

    /// Percent off the cost of `def`: the books beyond seven in its realm, and the retorts.
    pub fn cost_reduction(&self, rules: &Rules, def: &SpellDef, in_battle: bool) -> i32 {
        combined_cut(rules, &self.cost_cuts(rules, def, in_battle))
    }

    /// Each percent off the cost of `def` by itself: the books, then each retort.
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

    /// The levels a waiting hero type has gained for this wizard.
    pub fn hero_gain(&self, kind: usize) -> u32 {
        self.component::<Origin>()
            .and_then(|o| o.hero_gain.get(&kind).copied())
            .unwrap_or(0)
    }

    /// Every gain of [`Self::hero_gain`], by hero type.
    pub fn hero_gains(&self) -> Vec<(usize, u32)> {
        self.component::<Origin>().map_or_else(Vec::new, |o| {
            o.hero_gain.iter().map(|(&k, &n)| (k, n)).collect()
        })
    }

    /// The realm of the most books when the wizard was made.
    pub fn starting_primary_realm(&self) -> Option<Realm> {
        self.component::<Origin>().and_then(|o| o.primary)
    }

    /// What the retorts give for `realm` when it is the wizard's primary realm (the most books).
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

    /// Percent by which the wizard's spells of `realm` resist dispelling more.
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
        // What the reforms the wizard knows add for the realm (Warlord's Masteries).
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

    /// Books beyond the seventh in the realm of `def` (none for the arcane spells).
    fn extra_books(&self, rules: &Rules, def: &SpellDef) -> i32 {
        if def.realm == Realm::Arcane {
            0
        } else {
            (self.books_in(def.realm) - rules.config.wizard.book_steps_from).max(0)
        }
    }

    /// Percent added to research of `def`: the books beyond seven in its realm, and the retorts.
    pub fn research_bonus(&self, rules: &Rules, def: &SpellDef) -> i32 {
        self.extra_books(rules, def) * rules.config.wizard.book_step_percent
            + retort::research_bonus(rules, &self.retorts(), &self.known(), def)
            + self
                .primary(rules, def.realm)
                .map(|p| p.research_percent)
                .sum::<i32>()
    }

    /// The power base split by the wizard's percentages. Rounding goes to research; if the
    /// research share is switched off, what it would have been goes to skill (or to mana
    /// when skill is off too). Mana Focusing adds a quarter to mana. `city_research` is what
    /// the wizard's cities produce, added to the research share.
    pub fn split_power(&self, rules: &Rules, power: HalfInt, city_research: i32) -> PowerShares {
        self.split_power_by(rules, power, city_research, self.power_split())
    }

    /// [`Self::split_power`] by `split` in place of the wizard's own (a preview, task 906).
    pub fn split_power_by(
        &self,
        rules: &Rules,
        power: HalfInt,
        city_research: i32,
        split: PowerSplit,
    ) -> PowerShares {
        // The mana share keeps halves; the skill and research points are whole, so the halves
        // they would have had stay with the research (or with the mana, when it takes the rest).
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

    /// Research points that will be paid next turn change, with bonuses.
    pub fn research_income(&self, content: &Content, split: &PowerShares) -> i32 {
        let bonus = self.researching().map_or(0, |s| {
            self.research_bonus(&content.rules, content.rules.spells.get(s))
        });
        let research = split.research.max(0);
        research + research * bonus / 100
    }

    /// What researching `spell` costs this wizard. The Spell of Mastery's cost is its listed
    /// 60,000 less `mastery_gained_percent` (half) of the research cost of every spell gained since the start (the original
    /// takes that off as each spell is gained; the starting ones do not count, as the wiki
    /// says), and 3,000 less for a wizard with eleven books of one realm (the wiki; in the
    /// original the test needs eleven in all five realms, so it never applies). Any other
    /// spell costs its listed amount.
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

    /// May the wizard hold `def`? A realm needs a book: with one book up to uncommon spells,
    /// with two up to rare ones (`Calc_Spell_Value`); arcane spells need none. Conquest and
    /// the exchange between wizards give only such spells.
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

    /// The spells the books would let the wizard add to the offer next (the original's
    /// `Build_Research_List`): in each realm every researchable spell of the lowest rarity that
    /// still has one, so a realm's commons are offered before its uncommons. Arcane spells go
    /// in three steps (the first three, the next five, then the rest).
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
            // Patch 1.40: while another realm has something to research, only so many arcane
            // spells are on offer at once (a setting, off by default).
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

    /// The spell that has been paid for, if there is one.
    pub fn casting_paid(&self) -> Option<SpellId> {
        self.casting().filter(|c| c.remaining <= 0).map(|c| c.spell)
    }

    /// May the wizard begin casting `spell` now?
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

    /// Skill and mana the wizard can put into a spell at once.
    pub fn instant_budget(&self, reserve: i32) -> i32 {
        self.skill_left().min(reserve).max(0)
    }

    /// How a spell costing `cost` begins: at once if the skill and mana on hand pay for it.
    pub fn cast_start(&self, cost: i32, reserve: i32) -> CastStart {
        if cost <= self.instant_budget(reserve) {
            CastStart::Now
        } else {
            CastStart::Paid
        }
    }

    /// Percent of the spell upkeep the wizard pays: 100, half of it for a Channeler.
    pub fn upkeep_percent(&self, rules: &Rules) -> i32 {
        self.stat(rules, Stat::SpellUpkeepPercent, 100)
    }

    /// The percent of a unit's mana upkeep the wizard pays: 75 for a Conjurer.
    pub fn unit_upkeep_percent(&self, rules: &Rules) -> i32 {
        self.stat(rules, Stat::UnitManaUpkeepPercent, 100)
    }
}

/// The mana a spell costs `wizard` (a player without a wizard pays the listed cost).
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
        // Spellweaver: overland, and not for summoning or making items.
        if !in_battle && !is_summoning(def) && !is_crafting(def) {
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

/// A write handle on one wizard.
pub struct WizardMut<'a> {
    ecs: &'a mut hecs::World,
    entity: hecs::Entity,
}

impl<'a> WizardMut<'a> {
    pub(crate) fn new(ecs: &'a mut hecs::World, entity: hecs::Entity) -> Self {
        Self { ecs, entity }
    }

    /// A component of the wizard, to change.
    ///
    /// # Panics
    /// If the wizard has no such component (every wizard has all of the sheet's).
    pub fn get_mut<T: hecs::Component>(&mut self) -> hecs::RefMut<'_, T> {
        self.ecs
            .get::<&mut T>(self.entity)
            .expect("a wizard has all the components of its sheet")
    }

    /// Give the wizard a component, or take it away (`None`) when it is an optional one.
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

    /// The wizard's read handle (for a moment: it ends before the next change).
    pub fn view(&self) -> Wizard<'_> {
        Wizard::new(self.ecs, self.entity)
    }

    /// Set the sheet up for a new wizard: books and retorts, and the starting casting skill
    /// (twice the books, plus what the retorts add: `StartingSkill`), found by growing the invested
    /// total until the skill reaches it; a Famous wizard starts with a fame of 10. The spell
    /// library comes with [`WizardMut::init_library`].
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
        let total: i32 = sheet.0.values().map(|&n| i32::from(n)).sum();
        let retorts = Retorts(retorts.iter().copied().collect());
        let stat =
            |s, base| crate::wizard::retort::stat(rules, &retorts.0, &BTreeSet::new(), s, base);
        let bonus = stat(crate::rules::Stat::CastingSkill, 0);
        let target = stat(
            crate::rules::Stat::StartingSkill,
            rules.config.wizard.skill_per_book * total,
        );
        let points = skill_points_for(target, bonus);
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

    /// Change the books and retorts of a wizard already made (the console's cheats): the casting
    /// skill is worked out from them as [`WizardMut::found`] does, so the wizard has the skill of
    /// such a build. The spell library, the fame and the power split stay as they are.
    pub fn set_sheet(
        &mut self,
        rules: &crate::rules::Rules,
        books: BTreeMap<Realm, u8>,
        retorts: BTreeSet<Retort>,
    ) {
        let books = Books(books.into_iter().filter(|&(_, n)| n > 0).collect());
        let total: i32 = books.0.values().map(|&n| i32::from(n)).sum();
        let retorts = Retorts(retorts);
        let stat =
            |s, base| crate::wizard::retort::stat(rules, &retorts.0, &BTreeSet::new(), s, base);
        let bonus = stat(crate::rules::Stat::CastingSkill, 0);
        let target = stat(
            crate::rules::Stat::StartingSkill,
            rules.config.wizard.skill_per_book * total,
        );
        let points = skill_points_for(target, bonus);
        *self.get_mut::<Books>() = books;
        *self.get_mut::<Retorts>() = retorts;
        *self.get_mut::<Skill>() = Skill {
            points,
            left: base_casting_skill(points, bonus),
        };
    }

    /// A level for the waiting hero type, while it has gained fewer than `cap`.
    pub(crate) fn grow_hero(&mut self, kind: usize, cap: u32) {
        let mut origin = self.get_mut::<Origin>();
        let gained = origin.hero_gain.entry(kind).or_insert(0);
        if *gained < cap {
            *gained += 1;
        }
    }

    /// Known and researchable spells from books and retorts, by the tables in `rules_settings.ron`
    /// (`spell_library`, the original's `Init_Computer_Players_Spell_Library`). In each realm the
    /// known spells are the chosen ones (`start_spells`), then the realm's default list; without
    /// `start_spells` they are drawn at random. The researchable ones are drawn at random up to
    /// the table's count, the known ones included. The arcane spells are open to everyone except
    /// the closed ones; the spells every wizard or a retort starts with are known. The offer
    /// for research is emptied; fill it with [`WizardMut::refill_research`].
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
        for (realm, n) in books {
            let n = n.clamp(1, SpellLibraryDef::MAX_BOOKS as u8);
            let (want, open) = (
                SpellLibraryDef::row(&library.known, n),
                SpellLibraryDef::row(&library.researchable, n),
            );
            for (rarity, count, limit) in [
                (Rarity::Common, want.common, open.common),
                (Rarity::Uncommon, want.uncommon, open.uncommon),
                (Rarity::Rare, want.rare, open.rare),
                (Rarity::VeryRare, want.very_rare, open.very_rare),
            ] {
                let pool = open_spells_of(content, realm, rarity);
                let count = usize::from(count).min(pool.len());
                let start: Vec<SpellId> = match start_spells {
                    Some(chosen) => {
                        let mut start: Vec<SpellId> = chosen
                            .iter()
                            .copied()
                            .filter(|s| pool.contains(s))
                            .take(count)
                            .collect();
                        let defaults = default_spells(content, realm, rarity)
                            .into_iter()
                            .filter(|s| pool.contains(s));
                        for s in defaults.into_iter().chain(pool.iter().copied()) {
                            if start.len() >= count {
                                break;
                            }
                            if !start.contains(&s) {
                                start.push(s);
                            }
                        }
                        start
                    }
                    None => pick_favored(rng, content, &favors, &pool, &known, count),
                };
                known.extend(start.iter().copied());
                available.extend(start);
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
        // A retort may close the library: no arcane spell is open for being arcane (the retort
        // opens its own, `opens_with_books`) and none is known for being known to everyone.
        let closed = retorts
            .iter()
            .filter_map(|&r| content.rules.retorts.try_get(r))
            .any(|d| d.closed_library);
        // Arcane spells are open to everyone, but the closed ones.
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
        // The spells only a retort opens, for the retorts the wizard has.
        available.extend(
            content
                .rules
                .spells
                .iter()
                .filter(|&(_, d)| {
                    !(library.heroes_off && d.needs_heroes)
                        && d.retorts.iter().any(|r| retorts.contains(r))
                        && d.needs.is_empty()
                        && (!d.primary_only || primary == Some(d.realm))
                })
                .map(|(id, _)| id),
        );
        // What everyone, or a retort, starts with.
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
        *self.get_mut::<KnownSpells>() = KnownSpells {
            researchable: available.difference(&known).copied().collect(),
            starting: known.clone(),
            known,
        };
        self.get_mut::<Candidates>().0.clear();
    }

    /// A book of `realm` was found: the realm's table row for its new number of books
    /// (`spell_library.researchable`) lets more of its spells be researched, picked at random
    /// from those not yet known or open. The wizard's offer is refilled by the caller.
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

    /// The spells the wizard's retorts open once its books are enough (`opens_with_books`: the
    /// Outlander's first book opens its arcane spells) become researchable, unless known.
    /// Called with every refill of the offer.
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
                let def = content.rules.spells.get(s);
                !(content.settings.spell_library.heroes_off && def.needs_heroes)
            })
            .collect();
        // The spells of its retorts that wait for others or for books.
        let (books, known) = {
            let w = self.view();
            (w.books(), w.known())
        };
        let waiting: Vec<SpellId> = content
            .rules
            .spells
            .iter()
            .filter(|(_, d)| {
                !d.needs.is_empty()
                    && d.retorts.iter().any(|r| retorts.contains(r))
                    && d.needs.iter().all(|n| n.holds(&books, &known))
            })
            .map(|(id, _)| id)
            .collect();
        let mut spells = self.get_mut::<KnownSpells>();
        for spell in opened.into_iter().chain(waiting) {
            if !spells.known.contains(&spell) {
                spells.researchable.insert(spell);
            }
        }
    }

    /// Change how power is split. The three shares must add up to 100.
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

    /// Choose what to research. The choice stands until the spell is learned.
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

    /// Top the offer for research up to [`RESEARCH_SLOTS`] spells from the pool (the pool is
    /// worked out afresh after each pick, so a realm's next rarity opens as its last cheaper
    /// spell goes on offer), drop spells that are no longer researchable, and sort the offer by
    /// the time each would take at `income` research points a turn. Called each turn, when a
    /// wizard is made and when books are added.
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
        // With nothing left to offer, the Spell of Mastery is: the last thing to research (when
        // the game's rules open it to this wizard).
        if mastery_open && candidates.len() < slots {
            if let Some(som) = content.rules.spells.id_numbered(212)
            /* spell_of_mastery */
            {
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

    /// A spell gained from elsewhere than the research (a gift, an exchange, treasure) lowers what is left
    /// of the Spell of Mastery's research by the same share of its research cost as it lowers that spell's
    /// cost (`research_cost`; `mastery_gained_percent`), when the wizard is researching it now. Call it
    /// after the spell is known.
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

    /// The spell becomes known, as if researched (a gift or an exchange between wizards).
    /// The offer is refilled by the caller; a Spell of Mastery being researched costs less by it.
    pub fn learn(&mut self, content: &Content, spell: SpellId) {
        self.get_mut::<KnownSpells>().researchable.remove(&spell);
        self.get_mut::<Candidates>().0.retain(|&s| s != spell);
        {
            let mut research = self.get_mut::<Research>();
            if research.spell == Some(spell) {
                *research = Research::default();
            }
        }
        self.get_mut::<KnownSpells>().known.insert(spell);
        self.discount_mastery_research(content, spell);
    }

    /// Skill points that come from elsewhere than the power split (drained mana).
    pub fn gain_skill_points(&mut self, points: i32) {
        self.get_mut::<Skill>().points += points.max(0);
    }

    /// The turn's income of research and skill: research goes to the spell, skill points to
    /// casting skill (an archmage gets half as much again: `SkillGainPercent`). Returns the mana for the reserve.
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
        // A retort may hold the casting skill back until the books are there (the Outlander).
        let books_needed = self
            .view()
            .retorts()
            .iter()
            .filter_map(|&r| rules.retorts.try_get(r))
            .map(|d| i32::from(d.skill_books))
            .max()
            .unwrap_or(0);
        let skill = if self.view().total_books() < books_needed {
            0
        } else {
            split.skill.max(0) * skill_times
        };
        self.get_mut::<Skill>().points += skill * percent / 100;
        split.mana.max(HalfInt::ZERO)
    }

    /// The spell being researched is learned if its research is paid for.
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

    /// Spend casting skill and mana on the spell being cast. Returns the reserve left.
    pub fn pay_casting(&mut self, rules: &crate::rules::Rules, reserve: HalfInt) -> HalfInt {
        let nominal = self.view().casting_skill(rules);
        // Skill and mana trade one for one, in whole points; a half point of mana stays.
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

    /// Research points reach the spell being researched (nothing when none is).
    pub fn add_research(&mut self, points: i32) {
        let mut r = self.get_mut::<Research>();
        if r.spell.is_some() {
            r.remaining = (r.remaining - points).max(0);
        }
    }

    /// The spell being cast is cast or given up (the hero stays; an item being made that was not
    /// handed over is lost).
    pub fn clear_casting(&mut self) {
        if let Some(cast) = self.cast() {
            let _ = self.ecs.despawn(cast);
        }
        if let Some(player) = crate::wizard::entity::player_id_of(self.ecs, self.entity) {
            if let Some((item, _)) = crate::item::entity::crafting_of(self.ecs, player) {
                crate::item::entity::forget(self.ecs, item);
                let _ = self.ecs.despawn(item);
            }
        }
    }

    /// The cast being paid for.
    fn cast(&self) -> Option<hecs::Entity> {
        Spells::new(self.ecs).cast_of(self.entity)
    }

    /// Pay for a spell cast at once out of this turn's skill.
    pub fn spend_skill(&mut self, cost: i32) {
        self.get_mut::<Skill>().left -= cost;
    }

    /// Skill added to this turn's (heroes at the fortress add to it).
    pub fn add_skill_left(&mut self, skill: i32) {
        self.get_mut::<Skill>().left += skill;
    }
}

/// The percent off that `cuts` make together (`cost_cuts_multiply`: each of what the others
/// leave, in thousandths as the mod counts; else their sum).
fn combined_cut(rules: &Rules, cuts: &[i32]) -> i32 {
    if !rules.config.wizard.cost_cuts_multiply {
        return cuts.iter().sum();
    }
    let left = cuts
        .iter()
        .fold(1000, |left, &cut| left * (100 - cut.min(100)) / 100);
    (1000 - left) / 10
}

/// [`pick_spells`] for a library that favours some kinds of spell: a spell drawn that is not of a
/// favoured kind is kept one time in its weight, else drawn again.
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

    /// With the arcane cap at its default of nothing, an arcane spell open to research is on the
    /// next offer whenever another realm has one too; with the cap at what is on offer already,
    /// no more arcane spell is added while another realm has something (`research_pool`).
    #[test]
    fn the_arcane_cap_at_nothing_holds_no_arcane_spell_back_and_a_full_cap_holds_them_all() {
        let (mut open_cases, mut held_cases) = (0, 0);
        for (wizards, seed) in FRESH_WORLDS {
            let mut w = fresh(wizards, seed).expect("a fresh game");
            let rules = w.content().rules.clone();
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
                // The cap at the number on offer: no arcane spell joins while another realm's does.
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

    /// A spell gained while the Spell of Mastery is being researched takes its share off what is left of
    /// that research (the same share it takes off the spell's cost); any other research is untouched.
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
                // Researching something else: nothing changes.
                let other = view.researching();
                let left = view.research_remaining();
                w.wizard_mut(p).expect("a wizard").learn(&content, gift);
                let after = w.wizard(p).expect("a wizard");
                assert_eq!(after.researching(), other, "{wizards}/{seed}");
                assert_eq!(after.research_remaining(), left, "{wizards}/{seed}");
                // Researching the Spell of Mastery: the share comes off.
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
