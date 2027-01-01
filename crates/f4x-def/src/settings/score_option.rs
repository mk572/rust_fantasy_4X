//! Score options: choices of a new game that a mod offers in place of the custom settings. Each changes the
//! score and some rows of the settings (`docs/game-settings.md` section 5.4).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::row::{rows, Kind, Row};
use super::set::SetValue;
use super::{GameSettings, SettingsDef};
use crate::issue::{ContentIssue, IssueKind, Issues};
use crate::map::{FeatureId, TerrainClass};
use crate::rules::battle_ground::BattleOptions;
use crate::rules::lair::Treasure;
use crate::rules::realm::Realm;
use crate::rules::temperament::{Objective, Personality};
use crate::rules::{Ability, BuildingId, Id, RaceId, Rarity, RetortDef, SpellId};

/// The numbers of the options a game is played with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(from = "Vec<u8>", into = "Vec<u8>")]
pub struct ChosenOptions(u128);

impl ChosenOptions {
    pub fn has(self, num: u8) -> bool {
        self.0 & Self::bit(num) != 0
    }

    pub fn with(self, num: u8) -> Self {
        Self(self.0 | Self::bit(num))
    }

    pub fn without(self, num: u8) -> Self {
        Self(self.0 & !Self::bit(num))
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn nums(self) -> impl Iterator<Item = u8> {
        (0..u128::BITS as u8).filter(move |&n| self.has(n))
    }

    fn bit(num: u8) -> u128 {
        1u128.checked_shl(num.into()).unwrap_or(0)
    }
}

impl From<Vec<u8>> for ChosenOptions {
    fn from(nums: Vec<u8>) -> Self {
        nums.into_iter().fold(Self::default(), Self::with)
    }
}

impl From<ChosenOptions> for Vec<u8> {
    fn from(chosen: ChosenOptions) -> Self {
        chosen.nums().collect()
    }
}

/// What an option does to a row of the settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum OptionChange {
    Set(SetValue),
    /// So many percent of what the level and the map give.
    Percent(u32),
    /// The same, but never below the second number.
    PercentAtLeast(u32, i32),
}

impl OptionChange {
    fn value(&self, row: &Row, now: i32) -> Result<i32, String> {
        let percent = |p: u32| {
            let n = (i64::from(now) * i64::from(p) + 50) / 100;
            i32::try_from(n).unwrap_or(i32::MAX)
        };
        let Kind::Num { min, max, .. } = row.kind else {
            return match self {
                OptionChange::Set(value) => value.number(row),
                _ => Err("Set(..)".into()),
            };
        };
        match self {
            OptionChange::Set(value) => value.number(row),
            OptionChange::Percent(p) => Ok(percent(*p).clamp(min, max)),
            OptionChange::PercentAtLeast(p, least) => Ok(percent(*p).max(*least).clamp(min, max)),
        }
    }
}

/// On which plane the computer wizards start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartPlanes {
    /// Half of them on each.
    Even,
    /// As many on the plane of the human as would start on the other one, and the other way round.
    Inverted,
    /// All on the plane the human is not on.
    HumanAlone,
    /// All on the plane of the human.
    Together,
}

/// How a spell differs in the game.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpellChange {
    pub spell: SpellId,
    #[serde(default)]
    pub cost_percent: Option<u32>,
    #[serde(default)]
    pub research_percent: Option<u32>,
    #[serde(default)]
    pub rarity: Option<Rarity>,
}

/// How many of a treasure of the plan (`treasure_plan` of `lairs.ron`) a new world has: `percent` of what the plan
/// rolls, `flat` more, and `per_wizard` for each other wizard.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TreasureChange {
    pub what: Treasure,
    #[serde(default)]
    pub percent: Option<u32>,
    #[serde(default)]
    pub flat: i32,
    #[serde(default)]
    pub per_wizard: i32,
}

/// What the wizards that are made from nothing get in place of `scratch_wizards` of `rules.ron`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScratchChange {
    /// The books of a wizard of one realm and of each realm of a pair: the fewest and the most.
    pub focused_books: (u8, u8),
    pub paired_books: (u8, u8),
    pub top_up_most_books: u8,
    /// Retorts that are drawn once more, on the levels up to this rank.
    pub lottery_more: Vec<Id<RetortDef>>,
    pub lottery_more_up_to: u8,
}

/// Gold or a spell given to a computer wizard out of war binds it to peace. A step of gold is so many percent of
/// the turn, and of the gold the receiver has beyond the first part of `wealth_per_turn` a turn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TributePeace {
    pub step_percent: i32,
    pub wealth_percent: i32,
    pub wealth_per_turn: i32,
    pub turns_per_step: u32,
    /// For each step of rarity of a spell, and one more.
    pub turns_per_rarity: u32,
}

/// From a turn on all other wizards ally and declare war on the human whose standing passes so many percent of all
/// the others' together, or of the best one's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinalWar {
    pub from_turn: u32,
    pub all_percent: i32,
    pub best_percent: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FortressOf {
    Human,
    Computers,
    All,
}

/// What the human and the computer wizards are to each other as the game starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum StartRelations {
    Allied,
    AtWar,
}

/// When a master wizard with room for another retort takes one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MasterRetort {
    Personality(Personality),
    Objective(Objective),
    Any,
}

/// One computer wizard who knows the spells of every realm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MasterWizard {
    /// So many of each realm.
    pub books: u8,
    pub never: Vec<Personality>,
    /// One of these in place of what it never is.
    pub instead: Vec<Personality>,
    pub drops: Vec<Id<RetortDef>>,
    /// In this order, up to so many in all.
    pub retorts: Vec<(MasterRetort, Id<RetortDef>)>,
    pub retorts_up_to: usize,
}

/// Computer wizards become Outlanders by the sum of the `outlander_odds` of their retorts, but none with a retort the
/// Outlander excludes; if there is no other, the last one is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OutlanderOdds {
    /// The sum it takes to have a chance.
    pub least: u32,
    /// The sum has to reach a number from 0 to one below this.
    pub die: u32,
    /// The last wizard gets these in place of the excluded ones, in this order, up to so many in all.
    pub fills: Vec<Id<RetortDef>>,
    pub retorts_up_to: usize,
}

/// What a wizard's fall gives of its spell books.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct BookPrize {
    /// One number of so many is drawn, and the first ones stand for the realms: a book of the realm goes over if the
    /// loser has one. Then only `spells` counts of the rest, and the loser can still research what it could.
    pub one_in: Option<u32>,
    /// While the loser has a city left there are twice as many tries as one die shows more than another.
    pub die: u32,
    pub percent: u32,
    /// Who has so many takes none.
    pub total_below: i32,
    pub realm_below: i32,
    /// With the retort; who lacks it and has `realm_below` books gets it in place of the book.
    pub retort: Option<Id<RetortDef>>,
    pub realm_below_with_retort: i32,
    /// The spells of each rarity that come with the first, second... book of a realm; the last row is for all above.
    pub spells: Vec<[u8; 4]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Land {
    Water,
    River,
    Volcano,
    Terrain(TerrainClass),
}

/// How a race likes the land of its outposts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RaceLand {
    pub race: RaceId,
    /// More or fewer people a turn on such a square.
    pub below: Vec<(Land, i32)>,
    /// Half percents of the chance to shrink, for each such square in its area.
    pub around: Vec<(Land, i32)>,
}

/// What the fortresses of some wizards start with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FortressGift {
    pub of: FortressOf,
    /// The land it stands on; on a river the land around a human's changes instead, and a computer's stays.
    #[serde(default)]
    pub ground: Option<TerrainClass>,
    /// In place of the ground.
    #[serde(default)]
    pub volcano: bool,
    /// They cost nothing as long as they stand in the fortress city.
    #[serde(default)]
    pub free_buildings: Vec<BuildingId>,
    #[serde(default)]
    pub buildings: Vec<BuildingId>,
    /// For a city of the race.
    #[serde(default)]
    pub race_buildings: Vec<(RaceId, BuildingId)>,
    /// Each turn, as long as the fortress stands.
    #[serde(default)]
    pub gold: i32,
    #[serde(default)]
    pub power: i32,
    /// Casting skill, on the map and in battle.
    #[serde(default)]
    pub skill: i32,
    /// Below it, or beside it where something else is in the ground.
    #[serde(default)]
    pub ore: Option<FeatureId>,
    /// What the first normal units carry.
    #[serde(default)]
    pub weapons: u8,
    #[serde(default)]
    pub armor: Vec<Ability>,
    /// A Spell of Return brings the ground and the free buildings to the new fortress too.
    #[serde(default)]
    pub after_return: bool,
}

impl FortressGift {
    pub fn is_for(&self, human: bool) -> bool {
        match self.of {
            FortressOf::Human => human,
            FortressOf::Computers => !human,
            FortressOf::All => true,
        }
    }
}

/// What an option changes that no row of the settings holds. The options of a game are put together: lists and
/// numbers are added, and of a choice the last one counts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OptionRules {
    pub start_planes: Option<StartPlanes>,
    /// The budget for the guards of the towers.
    pub tower_guard_percent: Option<u16>,
    /// The human starts on the largest continent of its plane.
    pub human_on_largest_land: bool,
    /// The numbers of the races no computer wizard starts with.
    pub ai_races_banned: Vec<u16>,
    /// What no computer wizard is.
    pub ai_never: Vec<Personality>,
    /// Added to a computer wizard's wish for war on the human.
    pub ai_war_on_human: i32,
    /// Every wizard starts with these known and cast.
    pub spells_cast_at_start: Vec<SpellId>,
    /// No wizard can get these.
    pub spells_banned: Vec<SpellId>,
    pub spell_changes: Vec<SpellChange>,
    /// Every battle is worked out at once.
    pub battles_automatic: bool,
    /// What comes with the turns comes so many turns later.
    pub turns_later: u32,
    /// The figures a first city has less.
    pub capital_people_less: u32,
    /// The part of the root of the casting skill the wizards start with (`skill_start` of `rules.ron`), and of the
    /// power of a fortress.
    pub start_skill_percent: Option<u16>,
    pub fortress_power_percent: Option<u16>,
    /// More units in a raid, and where the raiders' clock starts again after one.
    pub raiders_more: u32,
    pub raider_clock_from: u32,
    pub monster_budget_percent: Option<u16>,
    /// The die of a Monster Invasion.
    pub invasion_die_percent: Option<u16>,
    pub treasure: Vec<TreasureChange>,
    /// Picks for books and retorts on each plane: the percent of the plan, and more for each other wizard.
    pub picks_percent: Option<u16>,
    pub picks_per_wizard: i32,
    /// More of them on the plane the human does not start on, for a human on Arcanus and one on Myrror: so many and
    /// a number below that of the other wizards.
    pub picks_beyond: Option<(i32, i32)>,
    /// A tower may have only cheap guards.
    pub tower_any_guards: bool,
    pub scratch_wizards: Option<ScratchChange>,
    /// Computer wizards found no city so near one of the human.
    pub ai_keeps_off_human: u32,
    /// Computer wizards declare no war on the human, but may answer a trespass with one.
    pub ai_spares_human: bool,
    /// Spells can be given, but not traded.
    pub no_spell_trade: bool,
    pub tribute_peace: Option<TributePeace>,
    /// All other wizards are allied and at war with the human from the start, and there is no diplomacy.
    pub all_against_human: bool,
    /// All wizards know each other from the start and are this to each other; what they make of it is theirs.
    pub start_relations: Option<StartRelations>,
    /// What the computer wizards feel about every other wizard as the game starts, -100 to 100.
    pub start_feeling: Option<i32>,
    /// The hero who serves the human from the start, by the race of the first city.
    pub human_start_hero: Vec<(RaceId, crate::rules::UnitId)>,
    pub final_war: Option<FinalWar>,
    pub fortress: Vec<FortressGift>,
    /// Each square of land is corrupted at the start with so many percent for each level of difficulty.
    pub corrupted_percent_per_level: u32,
    /// Distance and sieges cost a city nothing, and settlers cost the same however many cities there are.
    pub perfect_administration: bool,
    /// Lairs give their rare spells from the first turn (`young_game` of `lairs.ron`).
    pub rare_spells_at_once: bool,
    /// The spells marked `optional` are in the game.
    pub optional_spells: bool,
    /// A wizard without a book of the realm can research one of these, an Outlander none.
    pub bookless_spells: Vec<(Realm, Vec<SpellId>)>,
    /// The human knows from the start what it could research, but for the Spell of Mastery and the `optional` spells.
    pub human_knows_spells: bool,
    pub battle: BattleOptions,
    pub master_wizard: Option<MasterWizard>,
    pub outlander_odds: Option<OutlanderOdds>,
    pub book_prize: Option<BookPrize>,
    pub outpost_land: Vec<RaceLand>,
}

impl OptionRules {
    fn add(&mut self, more: &OptionRules) {
        self.start_planes = more.start_planes.or(self.start_planes);
        self.tower_guard_percent = more.tower_guard_percent.or(self.tower_guard_percent);
        self.human_on_largest_land |= more.human_on_largest_land;
        self.ai_races_banned.extend(&more.ai_races_banned);
        self.ai_never.extend(&more.ai_never);
        self.ai_war_on_human += more.ai_war_on_human;
        self.spells_cast_at_start.extend(&more.spells_cast_at_start);
        self.spells_banned.extend(&more.spells_banned);
        self.spell_changes
            .extend(more.spell_changes.iter().cloned());
        self.battles_automatic |= more.battles_automatic;
        self.turns_later += more.turns_later;
        self.capital_people_less += more.capital_people_less;
        self.start_skill_percent = more.start_skill_percent.or(self.start_skill_percent);
        self.fortress_power_percent = more.fortress_power_percent.or(self.fortress_power_percent);
        self.raiders_more += more.raiders_more;
        self.raider_clock_from = self.raider_clock_from.max(more.raider_clock_from);
        self.monster_budget_percent = more.monster_budget_percent.or(self.monster_budget_percent);
        self.invasion_die_percent = more.invasion_die_percent.or(self.invasion_die_percent);
        self.treasure.extend(more.treasure.iter().cloned());
        self.picks_percent = more.picks_percent.or(self.picks_percent);
        self.picks_per_wizard += more.picks_per_wizard;
        self.picks_beyond = more.picks_beyond.or(self.picks_beyond);
        self.tower_any_guards |= more.tower_any_guards;
        self.scratch_wizards = more.scratch_wizards.clone().or(self.scratch_wizards.take());
        self.ai_keeps_off_human = self.ai_keeps_off_human.max(more.ai_keeps_off_human);
        self.ai_spares_human |= more.ai_spares_human;
        self.no_spell_trade |= more.no_spell_trade;
        self.tribute_peace = more.tribute_peace.or(self.tribute_peace);
        self.all_against_human |= more.all_against_human;
        self.start_relations = more.start_relations.or(self.start_relations);
        self.start_feeling = more.start_feeling.or(self.start_feeling);
        self.human_start_hero.extend(&more.human_start_hero);
        self.final_war = more.final_war.or(self.final_war);
        self.fortress.extend(more.fortress.iter().cloned());
        self.corrupted_percent_per_level += more.corrupted_percent_per_level;
        self.perfect_administration |= more.perfect_administration;
        self.rare_spells_at_once |= more.rare_spells_at_once;
        self.optional_spells |= more.optional_spells;
        self.bookless_spells
            .extend(more.bookless_spells.iter().cloned());
        self.human_knows_spells |= more.human_knows_spells;
        self.battle.add(&more.battle);
        self.master_wizard = more.master_wizard.clone().or(self.master_wizard.take());
        self.outlander_odds = more.outlander_odds.clone().or(self.outlander_odds.take());
        self.book_prize = more.book_prize.clone().or(self.book_prize.take());
        self.outpost_land.extend(more.outpost_land.iter().cloned());
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScoreOption {
    pub num: u8,
    /// The score of the game is so many percent.
    pub score_percent: u16,
    /// Shown on this tab, after the options the tab names itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tab: Option<u8>,
    /// The numbers of the options it cannot be chosen with; naming it in one of the two is enough.
    #[serde(default)]
    pub excludes: Vec<u8>,
    /// By the id of the row. Without these and without `rules` the option is not built yet: it is shown, but
    /// cannot be chosen.
    #[serde(default)]
    pub changes: BTreeMap<String, OptionChange>,
    #[serde(default)]
    pub rules: OptionRules,
}

/// The options shown together on the options screen; its name is the text `options.score_tab.NUM`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScoreOptionTab {
    pub num: u8,
    /// The numbers of the options, in the order they are shown.
    pub options: Vec<u8>,
}

impl ScoreOption {
    pub fn is_built(&self) -> bool {
        !self.changes.is_empty() || self.rules != OptionRules::default()
    }
}

impl SettingsDef {
    pub fn offers_score_options(&self) -> bool {
        !self.score_options.is_empty()
    }

    /// The options that name their tab take their places on it.
    pub(crate) fn place_score_options(&mut self) {
        for option in &self.score_options {
            let tab = (self.score_option_tabs.iter_mut()).find(|t| Some(t.num) == option.tab);
            if let Some(tab) = tab.filter(|t| !t.options.contains(&option.num)) {
                tab.options.push(option.num);
            }
        }
    }

    pub fn score_option(&self, num: u8) -> Option<&ScoreOption> {
        self.score_options.iter().find(|o| o.num == num)
    }

    pub fn options_of_tab<'a>(&'a self, tab: &'a ScoreOptionTab) -> Vec<&'a ScoreOption> {
        (tab.options.iter())
            .filter_map(|&num| self.score_option(num))
            .collect()
    }

    /// The options an option cannot be chosen with, in the order of the list.
    pub fn excluded_by(&self, num: u8) -> Vec<u8> {
        let own = self.score_option(num).map_or(&[][..], |o| &o.excludes);
        self.score_options
            .iter()
            .filter(|o| o.num != num && (own.contains(&o.num) || o.excludes.contains(&num)))
            .map(|o| o.num)
            .collect()
    }

    /// The choice after a click on an option: on and off, and what it excludes goes off.
    pub fn choose_option(&self, chosen: ChosenOptions, num: u8) -> ChosenOptions {
        if chosen.has(num) {
            return chosen.without(num);
        }
        if !self.score_option(num).is_some_and(ScoreOption::is_built) {
            return chosen;
        }
        self.excluded_by(num)
            .into_iter()
            .fold(chosen.with(num), ChosenOptions::without)
    }

    /// The settings with the chosen options in them. What is not offered or not built is left out.
    pub fn with_score_options(&self, work: GameSettings, chosen: ChosenOptions) -> GameSettings {
        let mut out = work;
        let mut kept = ChosenOptions::default();
        let rows = rows();
        for option in &self.score_options {
            if !chosen.has(option.num) || !option.is_built() {
                continue;
            }
            kept = kept.with(option.num);
            for row in &rows {
                let change = option.changes.get(row.id);
                if let Some(Ok(v)) = change.map(|c| c.value(row, (row.get)(&out))) {
                    (row.set)(&mut out, v);
                }
            }
        }
        out.score_options = kept;
        out
    }

    /// The rules of the options a game is played with.
    pub fn option_rules(&self, game: &GameSettings) -> OptionRules {
        let mut out = OptionRules::default();
        for option in &self.score_options {
            if game.score_options.has(option.num) {
                out.add(&option.rules);
            }
        }
        out
    }

    /// What the score of a game is multiplied with: its level and its options.
    pub fn score_percent(&self, game: &GameSettings) -> i32 {
        let options = self
            .score_options
            .iter()
            .filter(|o| game.score_options.has(o.num));
        let percent = options.fold(f64::from(game.scoring.score_percent), |all, o| {
            all * f64::from(o.score_percent) / 100.0
        });
        percent.round() as i32
    }

    pub(super) fn validate_score_options(&self, file: &str, problems: &mut Issues) {
        let rows = rows();
        let mut seen = std::collections::HashSet::new();
        for option in &self.score_options {
            let at = format!("score option {}", option.num);
            if !seen.insert(option.num) {
                problems.duplicate(file, at.clone(), "num", option.num);
            }
            if u32::from(option.num) >= u128::BITS {
                let allowed = format!("below {}", u128::BITS);
                problems.out_of_range(file, at.clone(), "num", option.num, allowed);
            }
            if !(self.score_option_tabs.iter()).any(|t| t.options.contains(&option.num)) {
                problems.missing(file, at.clone(), "score_option_tabs");
            }
            for other in &option.excludes {
                if *other == option.num || self.score_option(*other).is_none() {
                    let allowed = "the number of another option";
                    problems.out_of_range(file, at.clone(), "excludes", other, allowed);
                }
            }
            for (key, change) in &option.changes {
                let Some(row) = rows.iter().find(|r| r.id == key) else {
                    let issue = ContentIssue::new(file, at.clone(), IssueKind::UnknownKey);
                    problems.push(issue.with([key.clone()]));
                    continue;
                };
                if let Err(allowed) = change.value(row, 0) {
                    problems.out_of_range(file, at.clone(), key, format!("{change:?}"), allowed);
                }
            }
        }
        let (mut tabs, mut shown) = (Vec::new(), Vec::new());
        for tab in &self.score_option_tabs {
            let at = format!("score option tab {}", tab.num);
            if tabs.contains(&tab.num) {
                problems.duplicate(file, at.clone(), "num", tab.num);
            }
            tabs.push(tab.num);
            for &num in &tab.options {
                if self.score_option(num).is_none() {
                    let allowed = "the number of an option";
                    problems.out_of_range(file, at.clone(), "options", num, allowed);
                } else if shown.contains(&num) {
                    problems.duplicate(file, at.clone(), "options", num);
                }
                shown.push(num);
            }
        }
    }
}
