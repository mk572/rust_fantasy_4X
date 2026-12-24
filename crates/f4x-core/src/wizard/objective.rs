//! Personality and objective (`Init_Magic_Personalities_Objectives`, `INITGAME.c`).

use serde::{Deserialize, Serialize};

use crate::player::PlayerId;
use crate::rules::UnitId;
use crate::wizard::entity::Wizard;
use crate::world::World;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Personality {
    Maniacal,
    Ruthless,
    Aggressive,
    #[default]
    Chaotic,
    Lawful,
    Peaceful,
}

impl Personality {
    pub fn key(self) -> &'static str {
        match self {
            Personality::Maniacal => "personality.maniacal",
            Personality::Ruthless => "personality.ruthless",
            Personality::Aggressive => "personality.aggressive",
            Personality::Chaotic => "personality.chaotic",
            Personality::Lawful => "personality.lawful",
            Personality::Peaceful => "personality.peaceful",
        }
    }

    /// `TBL_AI_PRS_IDK_Mod`.
    pub fn modifier(self) -> i32 {
        self as i32 * 10
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Hash,
    Serialize,
    Deserialize,
    strum::EnumIter,
)]
pub enum Objective {
    Pragmatist,
    Militarist,
    Theurgist,
    Perfectionist,
    Expansionist,
}

impl Objective {
    pub fn all() -> impl Iterator<Item = Objective> {
        <Objective as strum::IntoEnumIterator>::iter()
    }

    pub fn key(self) -> &'static str {
        match self {
            Objective::Pragmatist => "personality.pragmatist",
            Objective::Militarist => "personality.militarist",
            Objective::Theurgist => "personality.theurgist",
            Objective::Perfectionist => "personality.perfectionist",
            Objective::Expansionist => "personality.expansionist",
        }
    }
}

impl Wizard<'_> {
    pub fn personality(&self) -> Personality {
        self.component::<Personality>()
            .map_or_else(Default::default, |p| *p)
    }

    pub fn objective(&self) -> Option<Objective> {
        self.component::<Objective>().map(|o| *o)
    }
}

impl World {
    pub fn wizard_heroes(&self, wizard: PlayerId) -> Vec<UnitId> {
        let units = self.units();
        units
            .player_units(wizard)
            .into_iter()
            .filter_map(|u| units.unit_def(u))
            .filter(|d| d.kind == crate::rules::UnitKind::Hero)
            .map(|d| UnitId::new(d.num))
            .collect()
    }
}
