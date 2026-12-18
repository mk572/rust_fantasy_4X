//! Guarded sites: who guards towers, magic nodes and encounter sites, what treasure they hold,
//! and what clearing one does.
//!
//! The original gives every tower, node and encounter site a record with up to two kinds of
//! guard and a hoard, made from a budget when the map is generated (ReMoM `Create_Lair`).
//! The guards are not on the map: they are created as neutral units when a stack enters the
//! site (`Lair_Make_Guardians`), fight the stack, and are removed again afterwards. A stack that
//! wins takes the hoard and the site is cleared; an encounter site then disappears from the map.
//!
//! Differences from the original are listed in `docs/lairs.md`.
//!
//! Tests: `tests/it/c9_feature.rs`.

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

/// Units that can guard a site of `realm`: summoned creatures of that realm that are not
/// transports, with their costs, in the data's order.
pub fn candidates(content: &Content, realm: Realm) -> Vec<(UnitId, i32)> {
    content
        .rules
        .units
        .defs()
        .iter()
        .filter(|d| {
            d.kind == UnitKind::Summoned
                && d.realm == Some(realm)
                && d.stats.get(&Stat::Transport).map_or(0, |v| v.floor()) == 0
        })
        .map(|d| (UnitId::new(d.num), d.cost as i32))
        .collect()
}

/// What the loot a winner cannot use turns into: the hoard's own table over `value`, without
/// the kinds a winner has no use for. Gold and mana are always of use; an item only when `items`
/// has room (at most that many, and each of `item_min` or more); no spell, book, retort or
/// prisoner. The table, the prices and the least value are those of `lairs.ron`. Returns the
/// gold, the mana and the values of the items.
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
    // A bound on the rounds of the table, against a table that never pays.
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
    // A value too small for the table pays out as gold (`unused_gold_percent` of it), so that
    // nothing is lost to the roll.
    if gold + mana == 0 && made.is_empty() {
        gold = (value.max(0) * rules.unused_gold_percent / 100) as u32;
    }
    (gold, mana, made)
}

/// What a guarded site holds: its treasure. Its guards are units of the monsters' player standing on
/// its square, hiding until a stack tries to enter (`unit::Hiding`). Towers, magic nodes and the encounter
/// sites each have one, a component of their entity.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lair {
    /// False once cleared.
    pub intact: bool,
    pub gold: u32,
    pub mana: u32,
    /// The value of each magic item inside (items themselves wait for the hero tasks).
    pub items: Vec<u32>,
    /// A hero is held prisoner here.
    pub prisoner: bool,
    /// 0 nothing, 1 to 4 a spell of that rarity (1 common), 5 a spell book or a retort,
    /// 6 a spell book or retort worth two picks.
    pub special: u8,
    /// The players who have fought for this site once, or been shown its guards (Earth Lore in
    /// Caster of Magic): they know what guards it.
    #[serde(default)]
    pub fought_by: Vec<PlayerId>,
    /// What the guards looked to be worth when they came ([`apparent_strength`]): what a player
    /// that has not seen them judges the site by. `None` only until the site is placed.
    #[serde(default)]
    pub apparent: Option<u32>,
}

/// What a new set of `guards` on `at` looks to be worth: their strength
/// (`Rules::unit_worth`) times one of the percentages of
/// `LairRules::apparent_percent`, in whole spearmen (it is a guess anyway). Which one follows from the square and the guards, so it draws
/// from no stream of the game and the same site looks the same every time.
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
    /// The guards are new on `at`: judge how strong they look.
    pub(crate) fn look(&mut self, content: &Content, at: Position, guards: &[(UnitId, u32)]) {
        self.apparent = Some(apparent_strength(content, at, guards));
    }
}

/// What a cleared site gave its conqueror.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Loot {
    pub gold: u32,
    pub mana: u32,
    /// The magic items found, made from the values in the hoard; they are in the armory.
    pub items: Vec<crate::item::Item>,
    /// A prisoner hero was found and freed: it now serves the winner on the square of the lair.
    pub prisoner: bool,
    pub spell: Option<SpellId>,
    /// Spell books gained, by realm.
    pub books: Vec<Realm>,
    pub retorts: Vec<crate::wizard::magic::Retort>,
}

/// Why a stack could not enter a site.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SiteError {
    Move(MoveError),
    /// No guarded site on that square.
    NoSite,
    /// A battle is already being fought.
    Busy,
}

impl SiteError {
    /// The key of its sentence in `content/text`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Move(e) => e.key(),
            Self::NoSite => "refuse_map.site_error_no_site",
            Self::Busy => "refuse_map.site_error_busy",
        }
    }
}

/// A random spell of about `rarity` from a realm the wizard has books in, or arcane, that the
/// wizard does not know yet; the wizard learns it. A realm with one book gives up to uncommon
/// spells, two books up to rare, more up to very rare; arcane up to rare (ReMoM
/// `WIZ_RollSpellReward`, whose realm test is inverted and whose index arithmetic is muddled:
/// this follows its rarity caps and gives only spells the wizard can use). When the rarity has
/// nothing new, dearer ones are tried, then cheaper ones; none at all gives `None`.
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
                .filter(|s| {
                    !matches!(
                        content.rules.spells.get(*s).id.as_str(),
                        "spell_of_mastery" | "spell_of_return"
                    )
                })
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

/// Whether a retort found in a site clashes with one the wizard holds: the pairs of `retort_clashes` when the
/// rules name them, else the retorts' own `excludes`.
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

/// Spell book and retort treasure, pick by pick: three times in four a book of the site's realm
/// (never life with death or the reverse, nor to a wizard with more than `books_limit` books
/// already, `max_books_total`), otherwise a retort. A two-pick retort needs both picks. The
/// original's version loops and awards oddly (its own comments call these bugs). Returns the
/// picks that gave nothing.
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
        // A book turns to the other kind when the wizard is at the limit of six retorts or more
        // than twelve books.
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

impl World {
    /// Fight the guards of the site on `to`, which a stack next to it has been stopped at.
    /// The guards are created as neutral units on the site for the battle.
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
        // The stack must be able to make the step (adjacent, moves left, and so on).
        let (_, entry) = self
            .economy()
            .plan_step(units, to)
            .map_err(SiteError::Move)?;
        if !matches!(entry, crate::unit::movement::Entry::Site(e) if e == site) {
            return Err(SiteError::NoSite);
        }
        // The guards are the monsters' units standing on the site: all of them defend, those that
        // do not fit in the battle wait as a reserve like other defenders.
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
                // Whoever fights for a site, win or lose, knows what guards it from then on.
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

    /// A stack that has just arrived on a square with an unguarded site takes the treasure.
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

    /// The lair rules this game's settings pick.
    pub(crate) fn lair_style(&self) -> LairStyle {
        LairStyle {
            stronger: self.settings.rules.stronger_lairs,
            treasure: self.settings.rules.treasure_patch_150,
            no_heroes: !self.settings.world.heroes_enabled,
        }
    }

    /// Clear the guarded site on an entity: it stops being intact, and an encounter site vanishes
    /// from the map (towers and nodes stay). Returns the site as it was, with its treasure;
    /// `None` if there is none or it is cleared already.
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

    /// Whether a prisoner of the lair can be freed for `player`: a hero is left to free (every one
    /// serves, or is gone for good). Otherwise the prisoner is rerolled into the hoard.
    fn can_free_prisoner(&self, player: PlayerId) -> bool {
        self.settings.world.heroes_enabled
            && self
                .units()
                .hero_summonable(player, crate::hero::kind::Class::Any)
    }

    /// Clear a lair and give `player` its treasure. What the winner cannot use is rerolled from
    /// its value (`reroll_hoard`).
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
        // What a winner cannot use is valued at the hoard's own prices (`lairs.ron`).
        let content = std::sync::Arc::clone(&self.content);
        let lair_rules = &content.rules.lairs;
        // A young game lowers the tiers (task 1084): see `YoungGame`.
        if let Some(young) = lair_rules.young_game {
            let limit = young.limit(i32::from(self.difficulty_level()));
            let round = i64::from(self.round());
            if lair.special == 4 && round < i64::from(limit) {
                lair.special = 5;
            } else if lair.special == 3 && round < i64::from(limit - young.rare_earlier) {
                lair.special = 2;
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
                5 | 6 => lair_rules.special_cost,
                _ => 0,
            };
            lair.special = 0;
        }
        // A wizard's spell comes first: a hoard with no spell the wizard can use pays its value.
        let mut spell = None;
        if wizard && matches!(lair.special, 1..=4) {
            spell = self.award_lair_spell(player, lair.special, rng);
            if spell.is_none() {
                if let Some(failed) = lair_rules.failed_reward {
                    // The program pays an item of 300 a tier (mana when the hoard holds the most items).
                    let value = failed.spell_per_tier * u32::from(lair.special);
                    if self.settings.world.heroes_enabled && lair.items.len() < lair_rules.max_items
                    {
                        lair.items.push(value);
                    } else {
                        lair.mana += value;
                    }
                } else {
                    unused +=
                        i32::from(lair.special) * i32::from(lair.special) * lair_rules.spell_cost;
                }
            }
            lair.special = 0;
        }
        // Nobody to carry an item, or no items in this game: the item's value pays out otherwise.
        let heroes = self.settings.world.heroes_enabled;
        let has_hero =
            heroes && (wizard || prisoner || !self.units().hero_units(player).is_empty());
        if !has_hero {
            unused += lair.items.iter().map(|&v| v as i32).sum::<i32>();
            lair.items.clear();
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
        for &value in &lair.items {
            items.push(make_item(
                rng,
                &self.content.rules,
                Grade::Any,
                value,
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
            match lair.special {
                5 | 6 => {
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
                    // A book found opens more of its realm's spells to research.
                    for &realm in &loot.books {
                        w.open_book_spells(&self.content, rng, realm);
                    }
                    // A retort found may bring fame with it (Famous: ten points).
                    let fame = crate::wizard::retort::stat(
                        &self.content.rules,
                        &loot.retorts.iter().copied().collect(),
                        crate::rules::Stat::StartingFame,
                        0,
                    );
                    w.get_mut::<crate::wizard::sheet::Fame>().0 += fame;
                }
                _ => {}
            }
        }
        // A retort found brings the spells the retort starts a wizard with (an Artificer's
        // Enchant Item and Create Artifact).
        let found: Vec<_> = loot.retorts.clone();
        let gifted: Vec<SpellId> = found
            .into_iter()
            .flat_map(|r| self.grant_retort_spells(player, r))
            .collect();
        if !loot.books.is_empty() || !gifted.is_empty() {
            self.refill_research(player, rng);
        }
        // A book or retort pick that gave nothing pays an item worth `wasted_pick_item` instead (one
        // for the hoard), or `wasted_pick_mana` when the hoard is full of items (the original writes the
        // item past the end of its list: ReMoM marks it a bug) or the game has no items.
        if wasted > 0 {
            let lair_rules = &self.content.rules.lairs;
            if heroes && items.len() < lair_rules.max_items {
                let value = match lair_rules.failed_reward {
                    Some(f) => f.special_item[usize::from(special_kind == 6)],
                    None => lair_rules.wasted_pick_item,
                };
                items.push(make_item(
                    rng,
                    &self.content.rules,
                    Grade::Any,
                    value,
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
        for item in &items {
            self.give_item(player, item.clone());
        }
        loot.items = items;
        // A prisoner is a hero for nothing: freed on the square of the lair, in the service of the
        // winner, as in the original. The square may hold more than a stack walks in with.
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

    /// A spell for the wizard `player` from a hoard of `rarity` (`award_spell`).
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

    /// After a battle at a site: the guards go, and a win clears the site.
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
        // The guards that lived through it stop hiding and await orders on the site (the dead are
        // gone already): the monsters' player garrisons it with them. Other units of the monsters
        // on the square (the undead raised for them) count as guards too.
        let _ = guards;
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
        // The site is cleared when no monster is left on its square.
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
    /// The spells a retort starts a wizard with (`spell_library.retort_known`), taught to a wizard
    /// who gains the retort later and does not know them yet. Returns the spells learned.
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

    /// What a winner who cannot use a lair's loot gets in its place (`reroll_hoard`): the shipped
    /// table, over many values and draws.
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
                // The items are paid out of the value: they never come to more than it.
                assert!(made.iter().sum::<u32>() as i32 <= value, "{what}");
                items += made.len();
                coins += usize::from(gold + mana > 0);
            }
        }
        assert!(items > 0 && coins > 0, "{items} items, {coins} coin piles");
    }
}
