//! Players.

pub mod entity;
pub mod finance;
pub mod offer;
pub mod race_player;
pub mod shortfall;
pub mod upkeep;
pub mod view;

use crate::unit::ledger::ArmyLedger;
use f4x_def::half_int::HalfInt;

pub use f4x_def::id::PlayerId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WizardLink(pub hecs::Entity);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner(pub hecs::Entity);

pub fn id_of(ecs: &hecs::World, player: hecs::Entity) -> Option<PlayerId> {
    ecs.get::<&PlayerId>(player).ok().map(|id| *id)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerKind {
    Wizard { human: bool },
    Race(crate::rules::RaceId),
    Monsters,
}

impl PlayerKind {
    pub fn is_neutral(self) -> bool {
        !matches!(self, Self::Wizard { .. })
    }

    pub fn is_human(self) -> bool {
        self == Self::Wizard { human: true }
    }
}

pub use f4x_def::id::MONSTERS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Treasury {
    pub gold: HalfInt,
    pub mana: HalfInt,
}

impl Treasury {
    pub fn take_half_gold(&mut self) -> HalfInt {
        let half = self.gold / 2;
        self.gold -= half;
        half
    }

    pub fn take_half_mana(&mut self) -> HalfInt {
        let half = self.mana / 2;
        self.mana -= half;
        half
    }
}

impl Default for Treasury {
    fn default() -> Self {
        Self {
            gold: HalfInt::ZERO,
            mana: HalfInt::ZERO,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tax(pub u8);

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History(pub Vec<u8>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrandVizier;

/// The player has the console's cheats switched on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cheating;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offers(pub Vec<crate::player::offer::Offer>);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Defeat {
    pub by: Option<PlayerId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bonus {
    pub growth: i32,
    pub outpost_growth: i32,
    pub production: i32,
    pub gold: i32,
    pub mana: i32,
    pub food: i32,
    pub research: i32,
    pub maintenance: i32,
    pub unit_upkeep: i32,
    pub spell_cost: i32,
    pub hero_xp: i32,
    pub unit_cost_cut: i32,
    /// Food and production of every city on top, and power of the fortress.
    pub city_food: i32,
    pub city_production: i32,
    pub fortress_power: i32,
    pub skill_more: i32,
    pub unrest: i32,
    /// People a turn in a city of a rival of the other plane (`AiSettings`).
    pub myrran_growth: i32,
    pub arcanian_growth: i32,
    pub cuts: Cuts,
}

/// What a level of difficulty takes from the cities of a player, in percent of what they give.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Cuts {
    pub production: i32,
    pub gold: i32,
    pub food: i32,
    pub research: i32,
}

impl Cuts {
    /// What is left of an amount; whole points are taken, and nothing of a loss.
    pub fn left(percent: i32, amount: HalfInt) -> HalfInt {
        amount - HalfInt::from_int(amount.floor().max(0) * percent / 100)
    }
}

impl Default for Bonus {
    fn default() -> Self {
        Self {
            growth: 100,
            outpost_growth: 100,
            production: 100,
            gold: 100,
            mana: 100,
            food: 100,
            research: 100,
            maintenance: 100,
            unit_upkeep: 100,
            spell_cost: 100,
            hero_xp: 100,
            unit_cost_cut: 0,
            city_food: 0,
            city_production: 0,
            fortress_power: 0,
            skill_more: 0,
            unrest: 0,
            myrran_growth: 0,
            arcanian_growth: 0,
            cuts: Cuts::default(),
        }
    }
}

impl Bonus {
    pub fn of_half(percent: i32, value: HalfInt) -> HalfInt {
        if percent == 100 {
            value
        } else {
            value.percent(percent)
        }
    }

    pub fn of(percent: i32, value: i32) -> i32 {
        if percent == 100 {
            value
        } else {
            value * percent / 100
        }
    }
}

pub const NEUTRAL_BANNER: u8 = 10;

pub const BANNER_CHOICES: u8 = 10;

pub fn bundle(
    id: PlayerId,
    tax: u8,
    gold: i32,
) -> (PlayerId, Treasury, Tax, Bonus, History, Offers, ArmyLedger) {
    (
        id,
        Treasury {
            gold: HalfInt::from_int(gold),
            mana: HalfInt::ZERO,
        },
        Tax(tax),
        Bonus::default(),
        History::default(),
        Offers::default(),
        ArmyLedger::default(),
    )
}

#[cfg(test)]
pub fn test_bundle(id: PlayerId) -> (PlayerId, Treasury, Tax, Bonus, History, Offers, ArmyLedger) {
    let wizard = &f4x_def::testdir::shipped().rules.config.wizard;
    bundle(id, wizard.start_tax_rate, wizard.start_gold)
}

pub fn find_entity(ecs: &hecs::World, id: PlayerId) -> Option<hecs::Entity> {
    thread_local! {
        static SEEN: [std::cell::Cell<Option<hecs::Entity>>; 256] =
            const { [const { std::cell::Cell::new(None) }; 256] };
    }
    let slot = usize::from(id.0);
    let seen = SEEN.with(|s| s.get(slot).and_then(std::cell::Cell::get));
    if let Some(e) = seen.filter(|&e| ecs.get::<&PlayerId>(e).is_ok_and(|p| *p == id)) {
        return Some(e);
    }
    let found = ecs
        .query::<(hecs::Entity, &PlayerId)>()
        .iter()
        .find(|(_, &p)| p == id)
        .map(|(e, _)| e);
    SEEN.with(|s| {
        if let Some(cell) = s.get(slot) {
            cell.set(found);
        }
    });
    found
}

pub fn component<C: hecs::Component>(ecs: &hecs::World, id: PlayerId) -> Option<hecs::Ref<'_, C>> {
    ecs.get::<&C>(find_entity(ecs, id)?).ok()
}

pub fn ids(ecs: &hecs::World) -> Vec<PlayerId> {
    let mut ids: Vec<PlayerId> = ecs
        .query::<(hecs::Entity, &PlayerId)>()
        .iter()
        .map(|(_, &p)| p)
        .filter(|&p| p != MONSTERS)
        .collect();
    ids.sort();
    ids
}
