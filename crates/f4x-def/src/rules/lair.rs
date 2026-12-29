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
    /// The levels below this one count as `level_from`.
    #[serde(default)]
    pub level_least: i32,
    pub rare_earlier: i32,
    pub rare_item: u32,
}

impl YoungGame {
    pub fn limit(&self, level: i32) -> i32 {
        let above = if level < self.level_least {
            0
        } else {
            (level - self.level_from).max(0)
        };
        self.limit_months * (self.limit_steps - above)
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

/// Whose creatures stay out of the lairs and towers of a new world. Nodes keep their own realm.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RealmsOff {
    pub nature: bool,
    pub sorcery: bool,
    pub chaos: bool,
    pub life: bool,
    pub death: bool,
}

impl RealmsOff {
    pub fn allows(self, realm: super::Realm) -> bool {
        match realm {
            super::Realm::Nature => !self.nature,
            super::Realm::Sorcery => !self.sorcery,
            super::Realm::Chaos => !self.chaos,
            super::Realm::Life => !self.life,
            super::Realm::Death => !self.death,
            super::Realm::Arcane => false,
        }
    }

    /// The table with the allowed realms only. Where it has none of them they come in equal parts; with none
    /// allowed the table stands.
    pub fn of(self, weights: &RealmWeights) -> RealmWeights {
        let kept: RealmWeights = weights
            .iter()
            .copied()
            .filter(|&(r, w)| w > 0 && self.allows(r))
            .collect();
        if !kept.is_empty() {
            return kept;
        }
        let allowed: RealmWeights = super::Realm::BOOKS
            .into_iter()
            .filter(|&r| self.allows(r))
            .map(|r| (r, 1))
            .collect();
        if allowed.is_empty() {
            weights.clone()
        } else {
            allowed
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LairStyle {
    pub stronger: bool,
    pub treasure: bool,
    pub no_heroes: bool,
    pub realms_off: RealmsOff,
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
    /// What a reward of two picks costs where it is not `special_cost`.
    #[serde(default)]
    pub special_double_cost: Option<i32>,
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

/// `flat` and `per_wizard_percent` of the other wizards, and a number below `rolls` and
/// `rolls_per_wizard_percent` of them; or so many percent for one, for two and so on.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct Count {
    #[serde(default)]
    pub flat: i32,
    #[serde(default)]
    pub per_wizard_percent: i32,
    #[serde(default)]
    pub rolls: i32,
    #[serde(default)]
    pub rolls_per_wizard_percent: i32,
    #[serde(default)]
    pub chances: Vec<u32>,
}

/// A plain number, one for each other wizard, and one for each of them that starts on Myrror.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct ByWizards(pub i32, pub i32, pub i32);

impl ByWizards {
    pub fn of(self, others: i32, beyond: i32) -> i32 {
        self.0 + self.1 * others + self.2 * beyond
    }
}

/// `flat + (base + a number below rolls) * times`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct PickCount {
    pub flat: i32,
    pub base: i32,
    pub rolls: ByWizards,
    pub times: ByWizards,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Treasure {
    /// A spell of this rarity, from 1 for a common one.
    Spell(u8),
    /// Picks for books and retorts.
    Picks(u8),
    /// An item worth between the two, taken off the lair.
    Item(i32, i32),
    /// An item worth all the lair has left, up to this.
    RichItem(i32),
    Prisoner,
    /// A vial that teaches a hero (`ItemRules::vials`).
    Vial,
}

/// Into a lair with at least `least` left, which it takes `takes` off; an item takes its worth.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Handout {
    pub what: Treasure,
    #[serde(default)]
    pub count: Count,
    #[serde(default)]
    pub least: i32,
    #[serde(default)]
    pub takes: i32,
}

/// Guards drawn at random and thrown back until what they are worth is near enough to the budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GuardPairs {
    /// How far off the budget it may be, in percent, and how much more after each round without a find.
    pub within_percent: i32,
    pub loosen_percent: i32,
    /// The pairs drawn in a round, and the numbers drawn for each.
    pub pairs: u32,
    pub numbers: u32,
    /// A tower has a creature that costs more than this.
    pub tower_dearer_than: i32,
}

/// The vials of a plane, by its picks. They go into lairs outside its towers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaneVials {
    pub flat: i32,
    pub per_pick_percent: i32,
    pub least: i32,
    pub takes: i32,
}

/// Treasure handed out over all lairs of a new world. Each has what its guards are worth to spend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreasurePlan {
    pub least_worth: i32,
    /// For a human who starts on Arcanus and one who starts on Myrror: the picks on Arcanus and on Myrror.
    pub picks: [[PickCount; 2]; 2],
    /// What picks become, by weight. One of a rarity counts as one pick. None of it lies in a tower.
    pub picks_become: Vec<(u32, Handout)>,
    /// After the picks and before the rest.
    #[serde(default)]
    pub vials: Option<PlaneVials>,
    /// In this order, over both planes.
    pub handouts: Vec<Handout>,
    /// The rarity of the spell of a tower that has none yet.
    pub tower_spell: u8,
    pub rest: RestOfTreasure,
}

/// What a lair has left becomes gold, mana, both, or items by `item_weight` against one for each of the others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RestOfTreasure {
    /// Less than this is nothing.
    pub least: i32,
    pub both_from: i32,
    /// Of gold and mana together, neither is below this.
    pub pile: Roll,
    pub gold_percent: i32,
    pub mana_percent: i32,
    pub item_weight: u32,
    pub item: (i32, i32),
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
    /// Where given, guards are two creatures and numbers of them drawn until they are worth the budget.
    #[serde(default)]
    pub guard_pairs: Option<GuardPairs>,
    /// Where given, a new world's hoards are handed out by it and not rolled lair by lair.
    #[serde(default)]
    pub treasure_plan: Option<TreasurePlan>,
    /// The kind whose creature costs more is the first, the one a scout sees.
    #[serde(default)]
    pub dearer_guard_first: bool,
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
    /// A tower's spell gets less rare until the hoard can pay it, and a further spell makes the first one rarer: what
    /// that cost is given back, and the rarest the hoard can pay is taken.
    #[serde(default)]
    pub spells_fit_hoard: bool,
    /// A book or retort takes all that is left, and is two picks where the whole hoard was `special_double_sure`.
    #[serde(default)]
    pub special_takes_all: bool,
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
