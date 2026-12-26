//! Guards and hoards of sites as data (`lairs.ron`; `docs/game-flow.md` 12).

use super::{Id, UnitDef};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Roll {
    pub base: i32,
    pub rolls: i32,
    pub step: i32,
}

impl Roll {
    pub const fn new(base: i32, rolls: i32, step: i32) -> Self {
        Self { base, rolls, step }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct NodeTiles {
    pub base: i32,
    pub rolls: i32,
    pub step: i32,
    pub plane_less: [i32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct YoungGame {
    pub limit_months: i32,
    pub limit_steps: i32,
    pub level_from: i32,
    pub rare_earlier: i32,
    pub rare_item: u32,
}

impl YoungGame {
    pub fn limit(&self, level: i32) -> i32 {
        self.limit_months * (self.limit_steps - (level - self.level_from).max(0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct FailedReward {
    pub spell_per_tier: u32,
    pub special_item: [u32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum HoardKind {
    Gold,
    Mana,
    Item,
    Prisoner,
    Spell,
    Special,
}

pub type RealmWeights = Vec<(super::Realm, u32)>;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LairStyle {
    pub stronger: bool,
    pub treasure: bool,
    pub no_heroes: bool,
}

/// The wiki's Encounter Zone ranges fix these; the budget steps are fitted to them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Patch150Rules {
    pub tower_budget: Roll,
    pub strong_budget: [Roll; 2],
    pub weak_budget: [Roll; 2],
    pub max_first_guards: i32,
    pub first_spread: i32,
    pub second_spread: i32,
    pub costs: Vec<(Id<UnitDef>, i32)>,
    pub second_share: i32,
    pub plane_loot_percent: [i32; 2],
    pub bonus: i32,
    pub hoard: Vec<(HoardKind, u32)>,
    pub coin_rolls: i32,
    pub gold_step: i32,
    pub mana_step: i32,
    pub item_base: i32,
    pub item_rolls: i32,
    pub item_step: i32,
    pub item_max_percent: i32,
    pub prisoner_cost: i32,
    pub spell_cost: i32,
    pub special_cost: i32,
    pub special_discard_percent: i32,
    pub special_double_sure: i32,
}

/// So many lairs within `near` squares of the city, and at least `rim` rows from the edge of the map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StartLairs {
    pub count: u32,
    pub budget: Roll,
    pub near: u32,
    pub rim: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct LairRules {
    #[serde(default)]
    pub wording_from: Vec<u32>,
    pub max_guards: u32,
    pub max_first_guards: i32,
    pub first_spread: i32,
    pub second_spread: i32,
    pub tower_realms: RealmWeights,
    pub holy_realms: RealmWeights,
    pub wild_realms: RealmWeights,
    pub node_own_realms: Vec<super::Realm>,
    pub node_other: super::Realm,
    pub tower_budget: Roll,
    pub node_base: i32,
    pub node_rolls: i32,
    pub node_cap: i32,
    #[serde(default)]
    pub node_tiles: Option<NodeTiles>,
    pub strong_budget: [Roll; 2],
    pub weak_budget: [Roll; 2],
    /// Weak lairs around every wizard's first city.
    #[serde(default)]
    pub start_lairs: Option<StartLairs>,
    /// A site other than a tower with a budget of at most the second number has no guard dearer than the first.
    #[serde(default)]
    pub dear_guards: Option<(i32, i32)>,
    pub second_share: i32,
    pub plane_loot: [Roll; 2],
    pub min_loot: i32,
    pub max_items: usize,
    pub hoard: Vec<(HoardKind, u32)>,
    pub coin_rolls: i32,
    pub coin_step: i32,
    pub coin_cost: i32,
    pub item_min: i32,
    pub item_base: i32,
    pub item_rolls: i32,
    pub item_step: i32,
    pub prisoner_min: i32,
    pub prisoner_cost: i32,
    pub spell_rarities: i32,
    pub spell_cost: i32,
    pub spell_total: i32,
    pub tower_spell_refund: i32,
    pub special_cost: i32,
    pub double_chance: i32,
    pub special_double_min: i32,
    pub special_double_sure: i32,
    pub special_min: i32,
    pub unused_gold_percent: i32,
    pub spell_rarity_caps: Vec<i32>,
    pub arcane_rarity_cap: i32,
    pub book_percent: u32,
    pub wasted_pick_item: u32,
    pub wasted_pick_mana: u32,
    #[serde(default)]
    pub life_death_books_mix: bool,
    #[serde(default)]
    pub retort_never: Vec<u16>,
    #[serde(default)]
    pub retort_clashes: Option<Vec<(u16, u16)>>,
    #[serde(default)]
    pub young_game: Option<YoungGame>,
    #[serde(default)]
    pub failed_reward: Option<FailedReward>,
    #[serde(default)]
    pub found_book_limit: Option<i32>,
    pub patch_150: Patch150Rules,
    pub apparent_percent: Vec<u32>,
}

impl LairRules {
    pub fn wording(&self, guards: u32) -> u32 {
        self.wording_from
            .iter()
            .filter(|&&from| guards >= from)
            .count() as u32
    }

    pub fn realm_for(weights: &RealmWeights, roll: u32) -> super::Realm {
        let mut left = roll;
        for (realm, weight) in weights {
            if left <= *weight {
                return *realm;
            }
            left -= weight;
        }
        weights.last().map_or_else(Default::default, |&(r, _)| r)
    }

    pub fn total(weights: &RealmWeights) -> u32 {
        weights.iter().map(|(_, w)| w).sum()
    }
}
