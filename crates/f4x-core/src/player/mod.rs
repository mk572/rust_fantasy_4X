//! Players: each one is an entity with a [`PlayerId`] and the components below.
//!
//! Tests: none, because it only declares the player components.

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

/// On the player: the wizard entity it plays as. Absent on the monsters' owner and on an
/// independent city's player.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WizardLink(pub hecs::Entity);

/// On a unit, hero or city: the player entity it belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Owner(pub hecs::Entity);

/// The [`PlayerId`] of a player entity.
pub fn id_of(ecs: &hecs::World, player: hecs::Entity) -> Option<PlayerId> {
    ecs.get::<&PlayerId>(player).ok().map(|id| *id)
}

/// On every player: what kind of player it is (task 908). Every rule that tells the kinds apart
/// reads this, never the player's number. A race's player and the monsters are the neutral players:
/// no wizard, no magic, no victory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerKind {
    /// A wizard: the human's at the screen, or a computer's (`World::set_human`).
    Wizard { human: bool },
    /// The player of a race: every independent city of the race (`race_player`).
    Race(crate::rules::RaceId),
    /// The monsters' owner: lairs, nodes, towers and the roaming monsters.
    Monsters,
}

impl PlayerKind {
    /// A race's player or the monsters: no wizard.
    pub fn is_neutral(self) -> bool {
        !matches!(self, Self::Wizard { .. })
    }

    /// The human's wizard.
    pub fn is_human(self) -> bool {
        self == Self::Wizard { human: true }
    }
}

pub use f4x_def::id::MONSTERS;

/// On a player: its gold and mana.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Treasury {
    pub gold: HalfInt,
    pub mana: HalfInt,
}

impl Treasury {
    /// Take half the gold (rounded down) out of the treasury and return it.
    pub fn take_half_gold(&mut self) -> HalfInt {
        let half = self.gold / 2;
        self.gold -= half;
        half
    }

    /// Take half the mana (rounded down) out of the treasury and return it.
    pub fn take_half_mana(&mut self) -> HalfInt {
        let half = self.mana / 2;
        self.mana -= half;
        half
    }
}

/// An empty treasury: what a player nobody knows of has.
impl Default for Treasury {
    fn default() -> Self {
        Self {
            gold: HalfInt::ZERO,
            mana: HalfInt::ZERO,
        }
    }
}

/// On a player: the index into the tax table in the rules config.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tax(pub u8);

/// On a player: the wizard's power at each turn, for the History screen; the last 288
/// turns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct History(pub Vec<u8>);

/// On a player whose Grand Vizier chooses what its cities build next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GrandVizier;

/// On a player: what this turn's merchant, mercenaries and hero asked of the wizard and is waiting
/// for an answer; they lapse at the next turn change.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offers(pub Vec<crate::player::offer::Offer>);

/// On a player that has lost everything: who took its last city.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Defeat {
    pub by: Option<PlayerId>,
}

/// On a player: what its cities and army are multiplied by, in percent (100 changes nothing). The
/// original gives these to computer wizards by difficulty (`difficulty_modifiers_table`). Set from
/// the game's settings (`World::apply_wizard_settings`), not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bonus {
    pub growth: i32,
    pub outpost_growth: i32,
    pub production: i32,
    pub gold: i32,
    pub mana: i32,
    pub food: i32,
    pub research: i32,
    /// Building maintenance.
    pub maintenance: i32,
    /// Gold upkeep of units.
    pub unit_upkeep: i32,
    /// The mana an overland spell costs, as a percent (a computer wizard's difficulty).
    pub spell_cost: i32,
    /// The experience a hero gets from a won battle, as a percent (a computer wizard's difficulty).
    pub hero_xp: i32,
    /// Percent off what its units cost (a computer wizard's difficulty), on top of the other cuts.
    pub unit_cost_cut: i32,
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
        }
    }
}

impl Bonus {
    /// `value` as a percent of itself.
    pub fn of_half(percent: i32, value: HalfInt) -> HalfInt {
        if percent == 100 {
            value
        } else {
            value.percent(percent)
        }
    }

    /// `value` as a percent of itself.
    pub fn of(percent: i32, value: i32) -> i32 {
        if percent == 100 {
            value
        } else {
            value * percent / 100
        }
    }
}

/// The banner of the neutral player and of monsters.
pub const NEUTRAL_BANNER: u8 = 10;

/// How many banners wizards can choose from.
pub const BANNER_CHOICES: u8 = 10;

/// A new player: the components every player starts with. A wizard's player gets its `PlayerKind`
/// and `WizardLink` when the game adds it.
///
/// `tax` is the rate everyone starts with (`start_tax_rate` of `wizard` in `rules.ron`).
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

/// A new player for a test world with no game: the start tax rate of the shipped rules.
#[cfg(test)]
pub fn test_bundle(id: PlayerId) -> (PlayerId, Treasury, Tax, Bonus, History, Offers, ArmyLedger) {
    let wizard = &f4x_def::testdir::shipped().rules.config.wizard;
    bundle(id, wizard.start_tax_rate, wizard.start_gold)
}

/// The player entity with this id. The world has no index of its own (`World` keeps one), so this
/// remembers the last answer per id on the thread and checks it against the world: an entity that
/// still carries the id is the player (an id is made once), anything else is a scan. A wrong or
/// stale memory costs a scan, never a wrong answer.
pub fn find_entity(ecs: &hecs::World, id: PlayerId) -> Option<hecs::Entity> {
    thread_local! {
        static SEEN: std::cell::RefCell<std::collections::HashMap<PlayerId, hecs::Entity>> =
            std::cell::RefCell::new(std::collections::HashMap::new());
    }
    let seen = SEEN.with(|s| s.borrow().get(&id).copied());
    if let Some(e) = seen.filter(|&e| ecs.get::<&PlayerId>(e).is_ok_and(|p| *p == id)) {
        return Some(e);
    }
    let found = ecs
        .query::<(hecs::Entity, &PlayerId)>()
        .iter()
        .find(|(_, &p)| p == id)
        .map(|(e, _)| e);
    if let Some(e) = found {
        SEEN.with(|s| s.borrow_mut().insert(id, e));
    }
    found
}

/// A component of the player with this id.
pub fn component<C: hecs::Component>(ecs: &hecs::World, id: PlayerId) -> Option<hecs::Ref<'_, C>> {
    ecs.get::<&C>(find_entity(ecs, id)?).ok()
}

/// Every player id but the monsters' owner, ascending (ids are handed out in the order players
/// are made).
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
