//! Guarded sites: guards, treasure and clearing.

use crate::world::rng::GameRng;
use rand::{Rng, RngExt, SeedableRng};
use rand_pcg::Pcg64Mcg;
use serde::{Deserialize, Serialize};

use crate::feature::def::FeatureKind;
use crate::feature::entity::LairInfo;
use crate::item::make::{make_item, Grade};
use crate::map::Position;
use crate::player::{PlayerId, MONSTERS};
use crate::rules::lair::LairStyle;
use f4x_def::content::Content;

use crate::rules::{Rarity, Realm, SpellId, Stat, UnitId, UnitKind};
use crate::unit::movement::MoveError;

use crate::wizard::{all_retorts, retort_available, retort_cost, retort_excluded, retort_in_game};
use crate::world::{Event, World};

/// The creatures of a realm with their costs.
pub fn candidates(content: &Content, realm: Realm) -> Vec<(UnitId, i32)> {
    creatures(content, realm)
        .map(|d| (UnitId::new(d.num), d.cost as i32))
        .collect()
}

/// The creatures of a realm that may leave a lair, with what each costs.
pub fn roamers(content: &Content, realm: Realm) -> Vec<(UnitId, i32)> {
    let mut all = candidates(content, realm);
    all.retain(|&(id, _)| !content.rules.units.get(id).guard.never_roams);
    all
}

/// The creatures of a realm with what each takes of a lair's budget.
pub(crate) fn guard_candidates(content: &Content, realm: Realm) -> Vec<(UnitId, i32)> {
    creatures(content, realm)
        .map(|d| (UnitId::new(d.num), guard_cost(d)))
        .collect()
}

pub(crate) fn guard_cost(def: &crate::rules::UnitDef) -> i32 {
    def.lair_cost.unwrap_or(def.cost) as i32
}

fn creatures(content: &Content, realm: Realm) -> impl Iterator<Item = &crate::rules::UnitDef> {
    content.rules.units.defs().iter().filter(move |d| {
        d.kind == UnitKind::Summoned
            && !d.guard.never
            && d.realm == Some(realm)
            && d.stats.get(&Stat::Transport).map_or(0, |v| v.floor()) == 0
    })
}

pub(crate) fn reroll_hoard(
    rules: &crate::rules::lair::LairRules,
    rng: &mut impl RngExt,
    value: i32,
    items: usize,
) -> (u32, u32, Vec<u32>) {
    use crate::rules::lair::HoardKind;
    let total: u32 = rules.hoard.iter().map(|&(_, w)| w).sum();
    let mut loot = value;
    let (mut gold, mut mana) = (0, 0);
    let mut made = Vec::new();
    for _ in 0..2000 {
        if loot < rules.min_loot || total == 0 {
            break;
        }
        let mut slot = rng.random_range(0..total);
        let kind = rules.hoard.iter().find_map(|&(kind, w)| {
            if slot < w {
                Some(kind)
            } else {
                slot -= w;
                None
            }
        });
        match kind {
            Some(HoardKind::Gold) => {
                let price = rng.random_range(1..=rules.coin_rolls) * rules.coin_step;
                loot -= rules.coin_cost;
                gold += price.min(loot.max(0) + rules.coin_cost) as u32 / 10 * 10;
            }
            Some(HoardKind::Mana) => {
                let price = rng.random_range(1..=rules.coin_rolls) * rules.coin_step;
                loot -= rules.coin_cost;
                mana += price.min(loot.max(0) + rules.coin_cost) as u32 / 10 * 10;
            }
            Some(HoardKind::Item) if made.len() < items && loot >= rules.item_min => {
                let price = (rules.item_base
                    + rng.random_range(1..=rules.item_rolls) * rules.item_step)
                    .min(loot)
                    / 10
                    * 10;
                loot -= price;
                made.push(price as u32);
            }
            _ => {}
        }
    }
    if gold + mana == 0 && made.is_empty() {
        gold = (value.max(0) * rules.unused_gold_percent / 100) as u32;
    }
    (gold, mana, made)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lair {
    pub intact: bool,
    pub gold: u32,
    pub mana: u32,
    pub items: Vec<u32>,
    pub prisoner: bool,
    pub special: u8,
    /// The rarity of a spell beside the books or retorts of `special`.
    #[serde(default)]
    pub spell: u8,
    #[serde(default)]
    pub vial: bool,
    #[serde(default)]
    pub fought_by: Vec<PlayerId>,
    #[serde(default)]
    pub apparent: Option<u32>,
}

pub fn apparent_strength(content: &Content, at: Position, guards: &[(UnitId, u32)]) -> u32 {
    let rules = &content.rules;
    let strength: f32 = guards
        .iter()
        .map(|&(id, n)| rules.unit_worth(rules.units.get(id), 0) * n as f32)
        .sum();
    let mix = guards.iter().fold(
        (at.plane as u64) << 40 | u64::from(at.x) << 20 | u64::from(at.y),
        |h, &(id, n)| {
            (h ^ (u64::from(id.num()) << 8 | u64::from(n))).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        },
    );
    let roll = Pcg64Mcg::seed_from_u64(mix).next_u64();
    let table = &rules.lairs.apparent_percent;
    let percent = table
        .get((roll % table.len().max(1) as u64) as usize)
        .map_or(100, |&p| p);
    (strength * percent as f32 / 100.0).round() as u32
}

impl Lair {
    pub(crate) fn look(&mut self, content: &Content, at: Position, guards: &[(UnitId, u32)]) {
        self.apparent = Some(apparent_strength(content, at, guards));
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Loot {
    pub gold: u32,
    pub mana: u32,
    pub items: Vec<crate::item::Item>,
    pub prisoner: bool,
    pub spell: Option<SpellId>,
    pub books: Vec<Realm>,
    pub retorts: Vec<crate::wizard::magic::Retort>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteError {
    Move(MoveError),
    NoSite,
    Busy,
}

impl SiteError {
    pub fn key(self) -> &'static str {
        match self {
            Self::Move(e) => e.key(),
            Self::NoSite => "refuse_map.site_error_no_site",
            Self::Busy => "refuse_map.site_error_busy",
        }
    }
}

/// ReMoM `WIZ_RollSpellReward`; its inverted realm test and muddled index are not copied.
pub(crate) fn award_spell(
    wizard: &mut crate::wizard::sheet::WizardMut<'_>,
    content: &Content,
    rng: &mut crate::world::rng::GameRng,
    rarity: i32,
) -> Option<SpellId> {
    let mut realms: Vec<Realm> = crate::rules::BOOK_REALMS
        .iter()
        .copied()
        .filter(|&r| wizard.view().books_in(r) > 0)
        .collect();
    realms.push(Realm::Arcane);
    while !realms.is_empty() {
        let r = rng.roll(realms.len() as u32) as usize - 1;
        let realm = realms.remove(r);
        let caps = &content.rules.lairs.spell_rarity_caps;
        let cap = if realm == Realm::Arcane {
            content.rules.lairs.arcane_rarity_cap
        } else {
            let books = wizard.view().books_in(realm).max(1) as usize;
            caps.get(books - 1).or(caps.last()).copied().unwrap_or(1)
        };
        let first = rarity.min(cap);
        for step in (first..=cap).chain((1..first).rev()) {
            let level = match step {
                1 => Rarity::Common,
                2 => Rarity::Uncommon,
                3 => Rarity::Rare,
                _ => Rarity::VeryRare,
            };
            let pool: Vec<SpellId> = crate::wizard::magic::open_spells_of(content, realm, level)
                .into_iter()
                .filter(|s| !wizard.view().knows(*s))
                .filter(|s| !content.settings.spell_library.arcane_closed.contains(s))
                .collect();
            if !pool.is_empty() {
                let spell = pool[rng.roll(pool.len() as u32) as usize - 1];
                let mut spells = wizard.get_mut::<crate::wizard::sheet::KnownSpells>();
                spells.researchable.remove(&spell);
                spells.known.insert(spell);
                drop(spells);
                wizard.discount_mastery_research(content, spell);
                return Some(spell);
            }
        }
    }
    None
}

fn retort_clash(
    rules: &crate::rules::Rules,
    retort: crate::wizard::magic::Retort,
    held: &std::collections::BTreeSet<crate::wizard::magic::Retort>,
) -> bool {
    match &rules.lairs.retort_clashes {
        Some(pairs) => pairs.iter().any(|&(a, b)| {
            let (r, a, b) = (retort.num(), a, b);
            held.iter()
                .any(|h| (r == a && h.num() == b) || (r == b && h.num() == a))
        }),
        None => retort_excluded(rules, retort, held),
    }
}

/// The original's version loops and awards oddly (its own comments call these bugs).
#[allow(clippy::too_many_arguments)]
pub(crate) fn award_special(
    rules: &crate::rules::Rules,
    wizard: &mut crate::wizard::sheet::WizardMut<'_>,
    rng: &mut crate::world::rng::GameRng,
    lair: &LairInfo,
    picks: u8,
    books_limit: i32,
    heroes: bool,
    loot: &mut Loot,
) -> u8 {
    let (life, death) = (Realm::Life, Realm::Death);
    let realm = match lair.reward {
        Some(realm) => realm,
        None => crate::rules::BOOK_REALMS[rng.roll(5) as usize - 1],
    };
    let mut left = picks;
    let mut wasted = 0;
    while left > 0 {
        let wants_retort = if wizard.view().retorts().len() >= rules.config.wizard.max_retorts {
            false
        } else if wizard.view().total_books() > books_limit {
            true
        } else {
            rng.roll(100) > rules.lairs.book_percent
        };
        if wants_retort {
            let (view, books) = (wizard.view(), wizard.view().books());
            let options: Vec<_> = all_retorts(rules)
                .filter(|r| !view.has(*r) && retort_available(rules, *r, &books))
                .filter(|&r| !retort_clash(rules, r, &view.retorts()))
                .filter(|&r| retort_in_game(rules, r, heroes))
                .filter(|r| !rules.lairs.retort_never.contains(&r.num()))
                .filter(|&r| retort_cost(rules, r) <= left)
                .collect();
            if !options.is_empty() {
                let r = options[rng.roll(options.len() as u32) as usize - 1];
                wizard
                    .get_mut::<crate::wizard::sheet::Retorts>()
                    .0
                    .insert(r);
                loot.retorts.push(r);
                left -= retort_cost(rules, r);
                continue;
            }
        }
        left -= 1;
        let clash = !rules.lairs.life_death_books_mix
            && ((realm == life && wizard.view().books_in(death) > 0)
                || (realm == death && wizard.view().books_in(life) > 0));
        if clash || wizard.view().total_books() > books_limit {
            wasted += 1;
            continue;
        }
        *wizard
            .get_mut::<crate::wizard::sheet::Books>()
            .0
            .entry(realm)
            .or_insert(0) += 1;
        loot.books.push(realm);
    }
    wasted
}

/// What a lair holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Hoard {
    pub gold: u32,
    pub mana: u32,
    pub items: Vec<u32>,
    pub prisoner: bool,
    /// The rarity of its spell, 0 for none.
    pub spell: u8,
    pub picks: u8,
    pub vial: bool,
}

impl World {
    pub fn set_hoard(&mut self, site: hecs::Entity, hoard: Hoard) {
        let spells = self.content.rules.lairs.spell_total as u8;
        if let Ok(mut lair) = self.ecs.get::<&mut Lair>(site) {
            let picks = hoard.picks > 0;
            (lair.special, lair.spell) = if picks {
                (spells + hoard.picks, hoard.spell)
            } else {
                (hoard.spell, 0)
            };
            (lair.gold, lair.mana) = (hoard.gold, hoard.mana);
            lair.items = hoard.items;
            lair.prisoner = hoard.prisoner;
            lair.vial = hoard.vial;
        }
    }

    pub fn enter_site(
        &mut self,
        slot: &mut Option<crate::battle::world::ActiveBattle>,
        units: &[hecs::Entity],
        to: Position,
        rng: &mut GameRng,
    ) -> Result<Vec<Event>, SiteError> {
        if slot.is_some() {
            return Err(SiteError::Busy);
        }
        let lair = self.economy().lair_at(to).ok_or(SiteError::NoSite)?;
        let site = lair.entity;
        if lair.guards.is_empty() {
            return Err(SiteError::NoSite);
        }
        let (_, entry) = self
            .economy()
            .plan_step(units, to)
            .map_err(SiteError::Move)?;
        if !matches!(entry, crate::unit::movement::Entry::Site(e) if e == site) {
            return Err(SiteError::NoSite);
        }
        let mut defenders: Vec<hecs::Entity> = self
            .units()
            .units_at(lair.pos)
            .into_iter()
            .filter(|&u| {
                self.units().unit_owner(u) == Some(MONSTERS) && self.units().unit_is_hiding(u)
            })
            .collect();
        self.units().sort_by_serial(&mut defenders);
        match self.start_battle(slot, units, &defenders, rng) {
            Ok(events) => {
                if let Some(player) = units.first().and_then(|&u| self.units().unit_owner(u)) {
                    if let Ok(mut l) = self.ecs.get::<&mut Lair>(site) {
                        if !l.fought_by.contains(&player) {
                            l.fought_by.push(player);
                        }
                    }
                }
                if let Some(active) = slot.as_mut() {
                    active.lair = Some(site);
                }
                Ok(events)
            }
            Err(_) => Err(SiteError::Busy),
        }
    }

    pub(crate) fn collect_site(
        &mut self,
        units: &[hecs::Entity],
        to: Position,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let Some(owner) = units.first().and_then(|&u| self.units().unit_owner(u)) else {
            return Vec::new();
        };
        if owner == MONSTERS {
            return self.occupy_zone(units, to, rng);
        }
        match self.economy().lair_at(to) {
            Some(l) if l.guards.is_empty() => self.claim_lair(l.entity, owner, false, rng),
            _ => Vec::new(),
        }
    }

    pub(crate) fn lair_style(&self) -> LairStyle {
        LairStyle {
            stronger: self.settings.rules.stronger_lairs,
            treasure: self.settings.rules.treasure_patch_150,
            no_heroes: !self.settings.world.heroes_enabled,
            realms_off: self.settings.world.lair_realms_off,
        }
    }

    pub(crate) fn clear_site(&mut self, entity: hecs::Entity) -> Option<LairInfo> {
        let lair = self.economy().lair_of(entity).filter(|l| l.intact)?;
        if let Ok(mut l) = self.ecs.get::<&mut Lair>(entity) {
            l.intact = false;
        }
        let is_encounter = self.content.features.try_get(lair.site).map(|d| d.kind)
            == Some(FeatureKind::Encounter);
        if is_encounter {
            self.despawn_feature(entity);
        }
        Some(lair)
    }

    fn can_free_prisoner(&self, player: PlayerId) -> bool {
        self.settings.world.heroes_enabled
            && self
                .units()
                .hero_summonable(player, crate::hero::kind::Class::Any)
    }

    pub(crate) fn claim_lair(
        &mut self,
        site: hecs::Entity,
        player: PlayerId,
        guarded: bool,
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let Some(mut lair) = self.clear_site(site) else {
            return Vec::new();
        };
        let pos = lair.pos;
        let wizard = self.wizard(player).is_some();
        let content = std::sync::Arc::clone(&self.content);
        let lair_rules = &content.rules.lairs;
        if let Some(young) = lair_rules.young_game {
            let limit = young.limit(i32::from(self.difficulty_level()));
            let round = i64::from(self.turn_progress(self.round()));
            let rarity = if lair.spell > 0 {
                lair.spell
            } else {
                lair.special
            };
            if rarity == 4 && round < i64::from(limit) {
                // Beside a book it is another pick.
                lair.special = if lair.spell > 0 { lair.special + 1 } else { 5 };
                lair.spell = 0;
            } else if rarity == 3 && round < i64::from(limit - young.rare_earlier) {
                if lair.spell > 0 {
                    lair.spell = 2;
                } else {
                    lair.special = 2;
                }
                if self.settings.world.heroes_enabled && lair.items.len() < lair_rules.max_items {
                    lair.items.push(young.rare_item);
                } else {
                    lair.mana += young.rare_item;
                }
            }
        }
        let special_kind = lair.special;
        let mut unused = 0i32;
        let mut prisoner = false;
        if lair.prisoner {
            prisoner = self.can_free_prisoner(player);
            if !prisoner {
                unused += lair_rules.prisoner_cost;
            }
        }
        if !wizard {
            unused += match lair.special {
                1..=4 => i32::from(lair.special) * i32::from(lair.special) * lair_rules.spell_cost,
                0 => 0,
                _ => lair_rules.special_cost,
            } + i32::from(lair.spell).pow(2) * lair_rules.spell_cost;
            (lair.special, lair.spell) = (0, 0);
        }
        let mut spell = None;
        let rarity = if matches!(lair.special, 1..=4) {
            std::mem::take(&mut lair.special)
        } else {
            std::mem::take(&mut lair.spell)
        };
        if wizard && rarity > 0 {
            spell = self.award_lair_spell(player, rarity, rng);
            if spell.is_none() {
                if let Some(failed) = lair_rules.failed_reward {
                    let value = failed.spell_per_tier * u32::from(rarity);
                    if self.settings.world.heroes_enabled && lair.items.len() < lair_rules.max_items
                    {
                        lair.items.push(value);
                    } else {
                        lair.mana += value;
                    }
                } else {
                    unused += i32::from(rarity).pow(2) * lair_rules.spell_cost;
                }
            }
        }
        let heroes = self.settings.world.heroes_enabled;
        let has_hero =
            heroes && (wizard || prisoner || !self.units().hero_units(player).is_empty());
        if !has_hero {
            unused += lair.items.iter().map(|&v| v as i32).sum::<i32>();
            lair.items.clear();
            if std::mem::take(&mut lair.vial) {
                let vials = &content.rules.config.item.vials;
                unused += vials.as_ref().map_or(0, |v| v.cost as i32);
            }
        }
        if unused > 0 {
            let room = if has_hero {
                lair_rules.max_items - lair.items.len().min(lair_rules.max_items)
            } else {
                0
            };
            let (gold, mana, items) = reroll_hoard(lair_rules, rng, unused, room);
            lair.gold += gold;
            lair.mana += mana;
            lair.items.extend(items);
        }
        let mut loot = Loot {
            gold: lair.gold,
            mana: lair.mana,
            spell,
            ..Loot::default()
        };
        let mut items: Vec<crate::item::Item> = Vec::new();
        let round = self.turn_progress(self.round());
        for &value in &lair.items {
            items.push(make_item(
                rng,
                &self.content.rules,
                Grade::Any,
                value,
                round,
                &mut self.prefab_taken,
            ));
        }
        if let Some(t) = self.treasury_mut(player) {
            t.gold += lair.gold as i32;
            t.mana += lair.mana as i32;
        }
        let mut wasted = 0;
        if let Some(mut w) = self
            .player_index
            .get(&player)
            .and_then(|&e| crate::wizard::entity::of_player(&self.ecs, e))
            .map(|e| crate::wizard::sheet::WizardMut::new(&mut self.ecs, e))
        {
            if lair.special >= 5 {
                let picks = lair.special - 4;
                wasted = award_special(
                    &self.content.rules,
                    &mut w,
                    rng,
                    &lair,
                    picks,
                    lair_rules
                        .found_book_limit
                        .unwrap_or_else(|| i32::from(self.settings.wizards.max_books_total)),
                    self.settings.world.heroes_enabled,
                    &mut loot,
                );
                for &realm in &loot.books {
                    w.open_book_spells(&self.content, rng, realm);
                }
                let fame = crate::wizard::retort::stat(
                    &self.content.rules,
                    &loot.retorts.iter().copied().collect(),
                    &std::collections::BTreeSet::new(),
                    crate::rules::Stat::StartingFame,
                    0,
                );
                w.get_mut::<crate::wizard::sheet::Fame>().0 += fame;
            }
        }
        let found: Vec<_> = loot.retorts.clone();
        let gifted: Vec<SpellId> = found
            .into_iter()
            .flat_map(|r| self.grant_retort_spells(player, r))
            .collect();
        if !loot.books.is_empty() || !gifted.is_empty() {
            self.refill_research(player, rng);
        }
        // The original writes past its item list here (ReMoM marks it a bug).
        if wasted > 0 {
            let lair_rules = &self.content.rules.lairs;
            if heroes && items.len() < lair_rules.max_items {
                let value = match lair_rules.failed_reward {
                    Some(f) => f.special_item[usize::from(special_kind >= 6)],
                    None => lair_rules.wasted_pick_item,
                };
                items.push(make_item(
                    rng,
                    &self.content.rules,
                    Grade::Any,
                    value,
                    round,
                    &mut self.prefab_taken,
                ));
            } else {
                let mana = lair_rules.wasted_pick_mana;
                loot.mana += mana;
                if let Some(t) = self.treasury_mut(player) {
                    t.mana += mana as i32;
                }
            }
        }
        if lair.vial {
            let round = self.turn_progress(self.round());
            items.extend(crate::item::vial::make_vial(
                rng,
                &self.content.rules,
                round,
            ));
        }
        for item in &items {
            self.give_item(player, item.clone());
        }
        loot.items = items;
        // As in the original, the square may hold more than a stack walks in with.
        if prisoner {
            if let Some(kind) = self.pick_hero(player, true, crate::hero::kind::Class::Any, rng) {
                loot.prisoner = self.spawn_hero(player, pos, kind).is_ok();
            }
        }
        let mut events = vec![Event::SiteCleared {
            player,
            pos,
            site: lair.site,
            guarded,
            loot,
        }];
        if let Some(Event::SiteCleared { loot, .. }) = events.first() {
            if let Some(spell) = loot.spell {
                events.push(Event::SpellLearned { player, spell });
            }
        }
        events
    }

    fn award_lair_spell(
        &mut self,
        player: PlayerId,
        rarity: u8,
        rng: &mut GameRng,
    ) -> Option<SpellId> {
        let entity = self.player_index.get(&player).copied()?;
        let wizard = crate::wizard::entity::of_player(&self.ecs, entity)?;
        let mut w = crate::wizard::sheet::WizardMut::new(&mut self.ecs, wizard);
        award_spell(&mut w, &self.content, rng, i32::from(rarity))
    }

    pub(crate) fn finish_site_battle(
        &mut self,
        site: hecs::Entity,
        winner: Option<PlayerId>,
        attackers: &[hecs::Entity],
        guards: &[hecs::Entity],
        rng: &mut GameRng,
    ) -> Vec<Event> {
        let Some(lair) = self.economy().lair_of(site) else {
            return Vec::new();
        };
        let pos = lair.pos;
        // Those who stayed out of a fight they lost their site in leave.
        if winner.is_some_and(|w| w != MONSTERS && self.wild_of(w).is_some()) {
            for u in self.units().units_at(pos) {
                if self.units().unit_owner(u) == Some(MONSTERS) && !guards.contains(&u) {
                    self.remove_unit_to(u, crate::hero::Fate::Gone, None);
                }
            }
        }
        let mut left = false;
        for u in self.units().units_at(pos) {
            if self.units().unit_owner(u) != Some(MONSTERS) {
                continue;
            }
            left = true;
            self.strip::<crate::unit::Hiding>(u);
        }
        let Some(winner) = winner.filter(|&w| w != MONSTERS) else {
            return Vec::new();
        };
        if left {
            return Vec::new();
        }
        let survivors: Vec<hecs::Entity> = attackers
            .iter()
            .copied()
            .filter(|&u| self.ecs.contains(u))
            .collect();
        let mut events = self.claim_lair(site, winner, true, rng);
        if !survivors.is_empty() {
            let from = self.units().unit_position(survivors[0]);
            if self.move_stack(&survivors, pos).is_ok() {
                if let Some(from) = from {
                    events.push(Event::UnitsMoved {
                        units: survivors,
                        from,
                        to: pos,
                    });
                }
            }
        }
        events
    }
}

pub mod create;

impl World {
    pub(crate) fn grant_retort_spells(
        &mut self,
        player: PlayerId,
        retort: crate::wizard::magic::Retort,
    ) -> Vec<SpellId> {
        let spells = self
            .content
            .settings
            .spell_library
            .retort_known
            .get(&retort)
            .cloned()
            .unwrap_or_default();
        let content = std::sync::Arc::clone(&self.content);
        let Some(mut w) = self.wizard_mut(player) else {
            return Vec::new();
        };
        let new: Vec<SpellId> = spells.into_iter().filter(|&s| !w.view().knows(s)).collect();
        for &spell in &new {
            w.learn(&content, spell);
        }
        new
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_winner_cannot_use_is_rerolled_into_tens_and_items_of_the_least_worth_within_the_value(
    ) {
        let content = f4x_def::testdir::shipped();
        let rules = &content.rules.lairs;
        let (mut items, mut coins) = (0, 0);
        for seed in 0..60u64 {
            let mut rng = Pcg64Mcg::seed_from_u64(seed);
            for value in [0, 100, 300, 700, 1500, 4000] {
                let (gold, mana, made) = reroll_hoard(rules, &mut rng, value, 3);
                let what =
                    format!("seed {seed}, value {value}: {gold} gold, {mana} mana, {made:?}");
                assert_eq!(gold % 10, 0, "{what}");
                assert_eq!(mana % 10, 0, "{what}");
                assert!(made.len() <= 3, "{what}");
                for &v in &made {
                    assert_eq!(v % 10, 0, "{what}");
                    assert!(
                        v as i32 >= rules.item_min,
                        "{what}: an item below the least"
                    );
                }
                assert!(made.iter().sum::<u32>() as i32 <= value, "{what}");
                items += made.len();
                coins += usize::from(gold + mana > 0);
            }
        }
        assert!(items > 0 && coins > 0, "{items} items, {coins} coin piles");
    }
}
