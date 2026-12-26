//! Score options: choices of a new game that a mod offers in place of the custom settings. Each changes the
//! score and some rows of the settings (`docs/game-settings.md` section 5.4).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::row::{rows, Kind, Row};
use super::set::SetValue;
use super::{GameSettings, SettingsDef};
use crate::issue::{ContentIssue, IssueKind, Issues};
use crate::rules::temperament::Personality;
use crate::rules::SpellId;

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
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScoreOption {
    pub num: u8,
    /// A line of the list that names the options after it and cannot be chosen.
    #[serde(default)]
    pub heading: bool,
    /// The score of the game is so many percent; a heading has none.
    #[serde(default)]
    pub score_percent: Option<u16>,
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

impl ScoreOption {
    pub fn is_built(&self) -> bool {
        !self.heading && (!self.changes.is_empty() || self.rules != OptionRules::default())
    }
}

impl SettingsDef {
    pub fn offers_score_options(&self) -> bool {
        !self.score_options.is_empty()
    }

    pub fn score_option(&self, num: u8) -> Option<&ScoreOption> {
        self.score_options.iter().find(|o| o.num == num)
    }

    pub fn score_option_pages(&self) -> Vec<&[ScoreOption]> {
        let on_page = usize::from(self.score_options_on_page).max(1);
        self.score_options.chunks(on_page).collect()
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
            all * f64::from(o.score_percent.unwrap_or(100)) / 100.0
        });
        percent.round() as i32
    }

    pub(super) fn validate_score_options(&self, file: &str, problems: &mut Issues) {
        if self.offers_score_options() && self.score_options_on_page == 0 {
            problems.missing(file, "", "score_options_on_page");
        }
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
            if option.heading == option.score_percent.is_some() {
                problems.missing(file, at.clone(), "score_percent");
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
    }
}
