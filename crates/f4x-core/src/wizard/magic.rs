//! Books, retorts, power, research, casting and upkeep (`docs/magic.md`).

use f4x_def::half_int::HalfInt;
use std::collections::BTreeSet;

use crate::spell::cast::UpkeepItem;

use crate::rules::effects::Effect;
use crate::rules::{Id, Rarity, Realm, RetortDef, SpellDef, SpellId};
use crate::world::rng::GameRng;
use f4x_def::content::Content;

pub type Retort = Id<RetortDef>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Casting {
    pub spell: SpellId,
    pub remaining: i32,
}

pub fn base_casting_skill(points: i32, bonus: i32) -> i32 {
    let (mut skill, mut step, mut threshold) = (0, 0, 0);
    while points > threshold {
        skill += 1;
        step += 2;
        threshold += step;
    }
    skill + bonus
}

pub fn skill_points_for(target: i32, bonus: i32) -> i32 {
    let mut points = 0;
    while base_casting_skill(points, bonus) < target {
        points += 1;
    }
    points
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PowerShares {
    pub mana: HalfInt,
    pub skill: i32,
    pub research: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MagicError {
    UnknownPlayer,
    UnknownRealm,
    NotAvailable,
    AlreadyResearching,
    AlreadyCasting,
    BadSplit,
    NotOverland,
    Target(crate::spell::target_error::TargetError),
    AlreadyEnchanted,
    NotCumulative,
    AlreadyAble,
    NeedsTarget,
    NothingToResolve,
    NotEnoughGold,
    NotEnoughMana,
    Banished,
}

impl MagicError {
    pub fn is_pointless(self) -> bool {
        matches!(self, Self::AlreadyEnchanted | Self::AlreadyAble)
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::UnknownPlayer => "refuse_wizard.magic_error_unknown_player",
            Self::UnknownRealm => "refuse_wizard.magic_error_unknown_realm",
            Self::NotAvailable => "refuse_wizard.magic_error_not_available",
            Self::AlreadyResearching => "refuse_wizard.magic_error_already_researching",
            Self::AlreadyCasting => "refuse_wizard.magic_error_already_casting",
            Self::BadSplit => "refuse_wizard.magic_error_bad_split",
            Self::NotOverland => "refuse_wizard.magic_error_not_overland",
            Self::Target(e) => e.key(),
            Self::AlreadyEnchanted => "refuse_wizard.magic_error_already_enchanted",
            Self::NotCumulative => "refuse_wizard.magic_error_not_cumulative",
            Self::AlreadyAble => "refuse_wizard.magic_error_already_able",
            Self::NeedsTarget => "refuse_wizard.magic_error_needs_target",
            Self::NothingToResolve => "refuse_wizard.magic_error_nothing_to_resolve",
            Self::NotEnoughGold => "refuse_wizard.magic_error_not_enough_gold",
            Self::NotEnoughMana => "refuse_wizard.magic_error_not_enough_mana",
            Self::Banished => "refuse_wizard.magic_error_banished",
        }
    }
}

pub(crate) fn is_summoning(def: &SpellDef) -> bool {
    def.effects
        .iter()
        .any(|r| matches!(r.effect, Effect::Summon { .. }))
}

pub(crate) fn is_crafting(def: &SpellDef) -> bool {
    matches!(def.id.as_str(), "enchant_item" | "create_artifact")
}

pub fn spells_of(content: &Content, realm: Realm, rarity: Rarity) -> Vec<SpellId> {
    content
        .rules
        .spells
        .iter()
        .filter(|(_, d)| d.realm == (realm) && d.rarity == rarity)
        .map(|(id, _)| id)
        .collect()
}

pub(crate) fn open_spells_of(content: &Content, realm: Realm, rarity: Rarity) -> Vec<SpellId> {
    let library = &content.settings.spell_library;
    spells_of(content, realm, rarity)
        .into_iter()
        .filter(|&s| library.is_open(content.rules.spells.get(s)))
        .collect()
}

pub fn default_spells(content: &Content, realm: Realm, rarity: Rarity) -> Vec<SpellId> {
    let Some(def) = content.rules.realms.try_get(realm) else {
        return Vec::new();
    };
    let pool = spells_of(content, realm, rarity);
    def.default_spells
        .iter()
        .copied()
        .filter(|s| pool.contains(s))
        .collect()
}

pub(crate) fn pick_spells(
    rng: &mut GameRng,
    pool: &[SpellId],
    have: &BTreeSet<SpellId>,
    count: usize,
) -> Vec<SpellId> {
    let mut left: Vec<SpellId> = pool.iter().copied().filter(|s| !have.contains(s)).collect();
    let mut out = Vec::new();
    while out.len() < count && !left.is_empty() {
        let i = rng.roll(left.len() as u32) as usize - 1;
        out.push(left.remove(i));
    }
    out
}

pub fn upkeep_release_order(entries: &[(i32, i32)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..entries.len()).collect();
    order.sort_by_key(|&i| {
        let (mana, cost) = entries[i];
        (std::cmp::Reverse(mana), cost, std::cmp::Reverse(i))
    });
    order
}

pub(crate) fn unit_upkeep(mana: i32, percent: i32) -> i32 {
    (mana * percent + 99) / 100
}

pub(crate) fn upkeep_plan(
    items: &[UpkeepItem],
    percent: i32,
    reserve: HalfInt,
) -> (Vec<UpkeepItem>, HalfInt) {
    let part = |mana: i32| HalfInt::from_int(mana).percent(percent);
    let mut owed: HalfInt = part(items.iter().map(|i| i.mana).sum::<i32>());
    let entries: Vec<(i32, i32)> = items.iter().map(|i| (i.mana, i.cost)).collect();
    let mut dropped = Vec::new();
    for i in upkeep_release_order(&entries) {
        if owed <= reserve {
            break;
        }
        owed -= part(items[i].mana);
        dropped.push(items[i]);
    }
    (dropped, owed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastStart {
    Now,
    Paid,
}
